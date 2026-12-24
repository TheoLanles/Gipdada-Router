//! Mise à jour depuis GitHub : téléchargée et vérifiée en arrière-plan, installée par le bouton, ou seule à la fermeture de l'app quand Windows ne demande pas d'accord.
use crate::langue::{f, tr};
use crate::{journal::{noter, Niveau}, modele::*, theme::registre};
use semver::Version;
use serde_json::Value;
use std::{io::{Read, Write}, path::{Path, PathBuf}, process::Command, sync::mpsc::{channel, Receiver, Sender}, thread, time::{Duration, Instant}};

/// « propriétaire/projet », choisi à la compilation. Vide : pas de mise à jour.
const DEPOT: &str = env!("DEPOT_GITHUB");
/// Faux serveur, seulement dans un exe compilé exprès pour un essai.
const ESSAI: Option<&str> = option_env!("RESEAU_MAJ_ESSAI");
const CLE: &str = r"Software\Gipdada\Router";
const RELANCE: &str = "relance.exe";
/// L'app reste souvent ouverte des jours : elle cherche de nouveau, plus tôt après un échec.
const ENCORE: Duration = Duration::from_secs(6 * 3600);
const APRES_ECHEC: Duration = Duration::from_secs(20 * 60);

/// Comment l'app est arrivée sur ce PC : la mise à jour prend le même chemin.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pose { Portable, Exe { pc: bool }, Msi { pc: bool } }

impl Pose {
    pub fn lire() -> Self {
        let Some(ici) = std::env::current_exe().ok().and_then(|e| e.parent().and_then(|p| p.canonicalize().ok())) else { return Pose::Portable };
        for pc in [false, true] {
            let meme = registre(pc, CLE, "Dossier").and_then(|d| Path::new(&d).canonicalize().ok()).is_some_and(|d| d == ici);
            if meme { return if registre(pc, CLE, "Installation").as_deref() == Some("msi") { Pose::Msi { pc } } else { Pose::Exe { pc } } }
        }
        Pose::Portable
    }
    pub fn nom(self) -> &'static str {
        match self { Pose::Portable => tr("sans installation", "portable"), Pose::Exe { pc: true } | Pose::Msi { pc: true } => tr("installée pour tout le PC", "installed for the whole PC"), _ => tr("installée pour cet utilisateur", "installed for this user") }
    }
    /// Pour tout le PC, Windows demande l'accord d'un administrateur à chaque installation : seul le bouton la lance.
    pub fn sans_accord(self) -> bool { matches!(self, Pose::Exe { pc: false } | Pose::Msi { pc: false }) }
    fn suffixe(self) -> &'static str { if matches!(self, Pose::Msi { .. }) { ".msi" } else { ".exe" } }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Suivi { Coupe, Rien, Cherche, AJour, Telecharge(String, f32), Prete(Prete), Echec(String) }

#[derive(Clone, PartialEq, Debug)]
pub struct Prete { pub version: String, fichier: PathBuf, empreinte: String }

pub struct Maj { pub etat: Suivi, pub pose: Pose, rx: Option<Receiver<Suivi>>, cherche: Option<Instant>, lancee: bool }

fn dossier() -> Option<PathBuf> { Some(crate::dossier()?.join("mises-a-jour")) }

/// Version compilée par GitHub : elle sait où chercher.
pub fn possible() -> bool { !DEPOT.is_empty() || ESSAI.is_some() }

/// Grosse mise à jour : le premier ou le deuxième numéro change (0.5.3 → 0.6.0).
pub fn grosse(v: &str) -> bool { saute(env!("CARGO_PKG_VERSION"), v) }
fn saute(de: &str, a: &str) -> bool { matches!((Version::parse(de), Version::parse(a)), (Ok(d), Ok(a)) if (d.major, d.minor) != (a.major, a.minor)) }

impl Maj {
    pub fn new() -> Self {
        // Essais : RESEAU_VOIR_MAJ=0.8.0 montre la bulle de mise à jour. Aucun fichier derrière : rien ne peut s'installer.
        #[cfg(debug_assertions)]
        if let Ok(version) = std::env::var("RESEAU_VOIR_MAJ") { return Self { etat: Suivi::Prete(Prete { version, fichier: PathBuf::new(), empreinte: String::new() }), pose: Pose::Exe { pc: false }, rx: None, cherche: Some(Instant::now()), lancee: false }; }
        Self { etat: Suivi::Rien, pose: Pose::lire(), rx: None, cherche: None, lancee: false }
    }

    pub fn encours(&self) -> bool { self.rx.is_some() }

    /// Recherche automatique : au lancement, puis de temps en temps.
    pub fn a_chercher(&self) -> bool {
        let delai = if matches!(self.etat, Suivi::Echec(_)) { APRES_ECHEC } else { ENCORE };
        possible() && !self.encours() && !matches!(self.etat, Suivi::Prete(_)) && self.cherche.is_none_or(|t| t.elapsed() >= delai)
    }

    pub fn chercher(&mut self, reveiller: impl Fn() + Send + 'static) {
        if self.encours() || matches!(self.etat, Suivi::Prete(_)) { return; }
        if !possible() { self.etat = Suivi::Coupe; return; }
        let ((tx, rx), pose) = (channel(), self.pose);
        (self.rx, self.etat, self.cherche) = (Some(rx), Suivi::Cherche, Some(Instant::now()));
        thread::spawn(move || {
            let (api, page) = match ESSAI {
                Some(b) => (b.to_string(), b.to_string()),
                None => (format!("https://api.github.com/repos/{DEPOT}"), format!("https://github.com/{DEPOT}/")),
            };
            let r = dossier().ok_or(tr("dossier de l'app introuvable", "app folder not found").to_string()).and_then(|d| preparer(&api, &page, &d, pose, env!("CARGO_PKG_VERSION"), &tx, &reveiller));
            let _ = tx.send(match r { Ok(Some(p)) => Suivi::Prete(p), Ok(None) => Suivi::AJour, Err(x) => Suivi::Echec(x) });
            reveiller();
        });
    }

    pub fn suivre(&mut self) {
        let Some(rx) = &self.rx else { return };
        let mut fini = false;
        while let Ok(s) = rx.try_recv() {
            fini = !matches!(s, Suivi::Telecharge(..));
            match &s {
                Suivi::Prete(p) => noter(Niveau::Ok, "App", f!("Version {} prête à installer" => "Version {} ready to install", p.version)),
                Suivi::Echec(x) => noter(Niveau::Attention, "App", f!("Mise à jour : {x}" => "Update: {x}")),
                _ => {}
            }
            self.etat = s;
        }
        if fini { self.rx = None; }
    }

    /// À la fermeture de l'app : installe sans rien afficher et sans la rouvrir, si Windows le permet.
    pub fn installer_en_partant(&mut self) {
        if self.lancee || !self.pose.sans_accord() || !matches!(self.etat, Suivi::Prete(_)) { return; }
        match self.installer(true) {
            Ok(()) => noter(Niveau::Info, "App", tr("Mise à jour installée en arrière-plan, après la fermeture", "Update being installed in the background, after closing")),
            Err(x) => noter(Niveau::Attention, "App", f!("Mise à jour : {x}" => "Update: {x}")),
        }
    }

    /// Lance l'installation dans un autre programme. L'app doit se fermer juste après. `fond` : rien à l'écran, et l'app reste fermée.
    pub fn installer(&mut self, fond: bool) -> Res<()> {
        let Suivi::Prete(p) = &self.etat else { return Err(tr("aucune mise à jour prête", "no update ready").into()) };
        // Vérifié encore : le fichier a pu changer depuis son téléchargement.
        if empreinte(&p.fichier)? != p.empreinte {
            let _ = std::fs::remove_file(&p.fichier);
            self.etat = Suivi::Rien;
            return Err(tr("le fichier de mise à jour a changé, il est effacé. Relance la recherche", "the update file has changed, it was erased. Check again").into());
        }
        if self.pose == Pose::Portable {
            Command::new(&p.fichier).spawn().map_err(|e| e.to_string())?;
            self.lancee = true;
            return Ok(());
        }
        // Une copie de l'app attend sa fermeture, installe, puis la rouvre : l'exe d'origine est libre d'être remplacé.
        let (moi, d) = (std::env::current_exe().map_err(|e| e.to_string())?, dossier().ok_or(tr("dossier de l'app introuvable", "app folder not found"))?);
        let relance = d.join(RELANCE);
        std::fs::copy(&moi, &relance).map_err(|e| e.to_string())?;
        let (genre, pc) = match self.pose { Pose::Msi { pc } => ("msi", pc), Pose::Exe { pc } => ("exe", pc), Pose::Portable => unreachable!() };
        Command::new(relance).arg("--installer").arg(std::process::id().to_string()).args([genre, if pc { "pc" } else { "moi" }]).arg(&p.fichier).arg(moi).args(fond.then_some("fond"))
            .spawn().map_err(|e| e.to_string())?;
        self.lancee = true;
        Ok(())
    }
}

/// Efface les restes de la mise à jour précédente. Une version plus récente déjà téléchargée est gardée.
pub fn ranger() {
    let Some(l) = dossier().and_then(|d| std::fs::read_dir(d).ok()) else { return };
    let ici = Version::parse(env!("CARGO_PKG_VERSION")).ok();
    for f in l.flatten() {
        let n = f.file_name().to_string_lossy().into_owned();
        let v = n.split(['-', '_']).find_map(|m| Version::parse(m.trim_end_matches(".msi").trim_end_matches(".exe")).ok());
        if n == RELANCE || n.ends_with(".partiel") || (v.is_some() && v <= ici) { let _ = std::fs::remove_file(f.path()); }
    }
}

fn hexa(b: &[u8]) -> String { b.iter().map(|b| format!("{b:02x}")).collect() }

fn empreinte(f: &Path) -> Res<String> {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    let mut f = std::fs::File::open(f).map_err(|e| e.to_string())?;
    std::io::copy(&mut f, &mut h).map_err(|e| e.to_string())?;
    Ok(hexa(&h.finalize()))
}

const EMPREINTES: &str = "SHA256SUMS.txt";

/// Empreinte d'un fichier dans une liste au format de sha256sum.
fn annoncee(liste: &str, nom: &str) -> Option<String> { liste.lines().filter_map(|l| l.split_once(char::is_whitespace)).find(|(_, n)| n.trim_start().trim_start_matches('*').trim_end() == nom).map(|x| x.0.to_lowercase()) }

/// Cherche une version plus récente et la télécharge. None : l'app est à jour.
fn preparer(api: &str, page: &str, d: &Path, pose: Pose, actuelle: &str, tx: &Sender<Suivi>, reveiller: &dyn Fn()) -> Res<Option<Prete>> {
    let http = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(30)).user_agent("Gipdada-Router").build();
    let muet = |e: ureq::Error| match e {
        ureq::Error::Status(404, _) => tr("aucune version publiée", "no published version").to_string(),
        ureq::Error::Status(403 | 429, _) => tr("GitHub demande d'attendre, réessaie plus tard", "GitHub asks to wait, try again later").into(),
        ureq::Error::Status(c, _) => f!("GitHub a répondu : erreur {c}" => "GitHub answered: error {c}"),
        ureq::Error::Transport(t) => f!("GitHub injoignable ({})" => "GitHub unreachable ({})", t.kind()),
    };
    let v: Value = http.get(&format!("{api}/releases/latest")).set("Accept", "application/vnd.github+json").call().map_err(muet)?.into_json().map_err(|_| tr("réponse de GitHub illisible", "unreadable answer from GitHub"))?;
    let nouvelle = txt(&v["tag_name"]).trim_start_matches('v').to_string();
    let lire = |t: &str| Version::parse(t).map_err(|_| f!("numéro de version illisible : {t}" => "unreadable version number: {t}"));
    if lire(&nouvelle)? <= lire(actuelle)? { return Ok(None); }
    let a = v["assets"].as_array().into_iter().flatten().find(|a| txt(&a["name"]).ends_with(pose.suffixe())).ok_or(tr("la nouvelle version n'a pas encore d'installateur", "the new version has no installer yet"))?;
    let (nom, url) = (txt(&a["name"]), txt(&a["browser_download_url"]));
    let attendue = txt(&a["digest"]).strip_prefix("sha256:").map(str::to_lowercase).filter(|h| h.len() == 64).ok_or(tr("GitHub ne donne pas l'empreinte du fichier", "GitHub does not give the file's checksum"))?;
    if !url.starts_with(page) || !nom.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) { return Err(tr("adresse de téléchargement inattendue", "unexpected download address").into()); }
    // Le fichier d'empreintes publié avec la version doit dire la même chose que GitHub. Il n'existe que depuis la 0.6.7.
    if let Some(s) = v["assets"].as_array().into_iter().flatten().find(|a| a["name"] == EMPREINTES) {
        let u = txt(&s["browser_download_url"]);
        if !u.starts_with(page) { return Err(tr("adresse de téléchargement inattendue", "unexpected download address").into()); }
        let mut t = String::new();
        http.get(&u).call().map_err(muet)?.into_reader().take(64 << 10).read_to_string(&mut t).map_err(|_| tr("fichier d'empreintes illisible", "unreadable checksum file"))?;
        if annoncee(&t, &nom).as_deref() != Some(attendue.as_str()) { return Err(tr("l'empreinte publiée ne correspond pas au fichier, rien n'est installé", "the published checksum does not match the file, nothing is installed").into()); }
    }
    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    let fichier = d.join(&nom);
    let prete = Prete { version: nouvelle.clone(), fichier: fichier.clone(), empreinte: attendue.clone() };
    // Déjà téléchargée la dernière fois.
    if empreinte(&fichier).is_ok_and(|e| e == attendue) { return Ok(Some(prete)); }
    let partiel = d.join(format!("{nom}.partiel"));
    let r = (|| {
        let total = nombre(&a["size"]).unwrap_or(0).max(1) as f32;
        let mut source = http.get(&url).call().map_err(muet)?.into_reader().take(200 << 20);
        let mut f = std::fs::File::create(&partiel).map_err(|e| e.to_string())?;
        let (mut b, mut fait, mut dit) = (vec![0; 1 << 16], 0usize, -1);
        loop {
            let n = source.read(&mut b).map_err(|_| tr("téléchargement interrompu", "download interrupted"))?;
            if n == 0 { break; }
            f.write_all(&b[..n]).map_err(|e| e.to_string())?;
            fait += n;
            let pct = (fait as f32 / total * 100.0) as i32;
            if pct != dit { dit = pct; let _ = tx.send(Suivi::Telecharge(nouvelle.clone(), (fait as f32 / total).min(1.0))); reveiller(); }
        }
        drop(f);
        if empreinte(&partiel)? != attendue { return Err(tr("fichier téléchargé abîmé, il est effacé", "downloaded file damaged, it was erased").to_string()); }
        std::fs::rename(&partiel, &fichier).map_err(|e| e.to_string())
    })();
    if let Err(x) = r { let _ = std::fs::remove_file(&partiel); return Err(x); }
    Ok(Some(prete))
}

/// Commande qui installe sans poser de question. Pour tout le PC, Windows demande quand même son accord.
fn commande(genre: &str, pc: bool, fichier: &str, fond: bool) -> (String, Vec<String>) {
    let l = |x: &[&str]| x.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    if genre == "msi" {
        let msiexec = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join("msiexec.exe").display().to_string();
        let portee: &[&str] = if pc { &["ALLUSERS=1"] } else { &["ALLUSERS=2", "MSIINSTALLPERUSER=1"] };
        (msiexec, [l(&["/i", fichier, if fond { "/quiet" } else { "/passive" }, "/norestart"]), l(portee)].concat())
    } else {
        // En arrière-plan, ne ferme pas une app que l'utilisateur vient de rouvrir.
        let discret: &[&str] = if fond { &["/VERYSILENT", "/NOCLOSEAPPLICATIONS"] } else { &["/SILENT"] };
        (fichier.into(), [l(discret), l(&["/SUPPRESSMSGBOXES", "/NORESTART", if pc { "/ALLUSERS" } else { "/CURRENTUSER" }])].concat())
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(acces: u32, herite: i32, pid: u32) -> isize;
    fn WaitForSingleObject(h: isize, ms: u32) -> u32;
    fn CloseHandle(h: isize) -> i32;
}
#[link(name = "user32")]
extern "system" { fn GetSystemMetrics(n: i32) -> i32; }

/// L'exe peut être remplacé : aucune fenêtre de l'app ne l'utilise encore.
fn libre(app: &str) -> bool {
    (0..20).any(|n| { if n > 0 { thread::sleep(Duration::from_millis(250)); } std::fs::OpenOptions::new().append(true).open(app).is_ok() })
}

/// Rôle de la copie : `relance.exe --installer <pid> <exe|msi> <pc|moi> <fichier> <app> [fond]`.
pub fn relancer(args: &[String]) -> Res<()> {
    let (args, fond) = match args { [a @ .., f] if f == "fond" => (a, true), a => (a, false) };
    let [pid, genre, portee, fichier, app] = args else { return Err(tr("arguments de mise à jour incomplets", "incomplete update arguments").into()) };
    let h = unsafe { OpenProcess(0x0010_0000, 0, pid.parse().map_err(|_| tr("numéro de processus illisible", "unreadable process number"))?) };
    if h != 0 { unsafe { WaitForSingleObject(h, 30_000); CloseHandle(h); } }
    // Windows s'éteint, ou l'app est déjà rouverte : la mise à jour attend la prochaine fermeture. 0x2000 : SM_SHUTTINGDOWN.
    if fond && (unsafe { GetSystemMetrics(0x2000) } != 0 || !libre(app)) { return Ok(()); }
    let (exe, a) = commande(genre, portee == "pc", fichier, fond);
    let r = Command::new(exe).args(a).status();
    if fond { return r.map(|_| ()).map_err(|e| e.to_string()); }
    // 3010 : installé, un redémarrage de Windows finira le travail.
    let bilan = match r { Ok(s) if s.success() || s.code() == Some(3010) => "ok".into(), Ok(s) => format!("code {}", s.code().unwrap_or(-1)), Err(e) => e.to_string() };
    Command::new(app).arg("--apres-maj").arg(bilan).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::essais::serveur;

    fn essai(nom: &str, tag: &'static str, contenu: &'static str, digest: String) -> (Res<Option<Prete>>, PathBuf) { essai_avec(nom, tag, contenu, digest, None) }
    fn essai_avec(nom: &str, tag: &'static str, contenu: &'static str, digest: String, liste: Option<String>) -> (Res<Option<Prete>>, PathBuf) {
        let d = std::env::temp_dir().join(format!("gipdada-maj-{nom}-{}", std::process::id()));
        let port = std::sync::Arc::new(std::sync::Mutex::new(0u16));
        let p2 = port.clone();
        *port.lock().unwrap() = serveur(move |_, chemin, _| {
            let base = format!("http://127.0.0.1:{}", p2.lock().unwrap());
            let f = |n: &str| serde_json::json!({"name": n, "size": contenu.len(), "digest": digest, "browser_download_url": format!("{base}/f/{n}")});
            if chemin.ends_with(EMPREINTES) { return (200, liste.clone().unwrap()); }
            let mut a = vec![f("Gipdada-Router-9.0.0-x64.msi"), f("Gipdada-Router-9.0.0-x64-setup.exe")];
            if liste.is_some() { a.push(f(EMPREINTES)); }
            (200, if chemin == "/releases/latest" { serde_json::json!({"tag_name": tag, "assets": a}).to_string() } else { contenu.into() })
        });
        let b = format!("http://127.0.0.1:{}", port.lock().unwrap());
        (preparer(&b, &b, &d, Pose::Msi { pc: true }, "0.5.0", &channel().0, &|| ()), d)
    }
    fn sha(t: &str) -> String { use sha2::Digest; format!("sha256:{}", hexa(&sha2::Sha256::digest(t))) }

    #[test]
    fn nouvelle_version_telechargee_et_verifiee() {
        let (r, d) = essai("bon", "v9.0.0", "contenu", sha("contenu"));
        let p = r.unwrap().unwrap();
        assert_eq!((p.version.as_str(), std::fs::read_to_string(&p.fichier).unwrap().as_str()), ("9.0.0", "contenu"));
        assert!(p.fichier.ends_with("Gipdada-Router-9.0.0-x64.msi"));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn fichier_d_empreintes_compare() {
        let bonne = sha("contenu")[7..].to_string();
        let (r, d) = essai_avec("liste", "v9.0.0", "contenu", sha("contenu"), Some(format!("{}  Gipdada-Router-9.0.0-x64-setup.exe\n{bonne}  Gipdada-Router-9.0.0-x64.msi\n", "0".repeat(64))));
        assert!(r.unwrap().is_some());
        std::fs::remove_dir_all(d).unwrap();
        // Autre empreinte, ou fichier absent de la liste : rien n'est téléchargé.
        for l in [format!("{}  Gipdada-Router-9.0.0-x64.msi", "0".repeat(64)), format!("{bonne}  autre.msi"), String::new()] {
            let (r, d) = essai_avec("fausse", "v9.0.0", "contenu", sha("contenu"), Some(l));
            assert!(r.unwrap_err().contains("empreinte") && !d.exists());
        }
    }
    #[test]
    fn fichier_abime_refuse() {
        let (r, d) = essai("abime", "v9.0.0", "autre", sha("contenu"));
        assert!(r.unwrap_err().contains("abîmé"));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        std::fs::remove_dir_all(d).unwrap();
        assert!(essai("sans", "v9.0.0", "x", String::new()).0.is_err());
    }
    #[test]
    fn petite_ou_grosse() { assert!(!saute("0.5.0", "0.5.9") && saute("0.5.9", "0.6.0") && saute("0.5.0", "1.0.0")); }
    #[test]
    fn deja_a_jour() {
        for t in ["v0.5.0", "v0.4.9"] { assert_eq!(essai("ajour", t, "x", sha("x")).0, Ok(None)); }
        assert!(Version::parse("0.10.0").unwrap() > Version::parse("0.9.0").unwrap());
    }
    #[test]
    fn meme_portee_qu_a_l_installation() {
        assert!(commande("exe", false, "x", false).1.contains(&"/CURRENTUSER".into()) && commande("exe", true, "x", false).1.contains(&"/ALLUSERS".into()));
        assert!(commande("msi", true, "x", false).1.contains(&"ALLUSERS=1".into()) && commande("msi", false, "x", false).1.contains(&"MSIINSTALLPERUSER=1".into()));
        assert!(commande("exe", false, "x", true).1.contains(&"/VERYSILENT".into()) && commande("msi", false, "x", true).1.contains(&"/quiet".into()));
    }
    #[test]
    fn arriere_plan_sans_accord_seulement() {
        assert!(Pose::Exe { pc: false }.sans_accord() && Pose::Msi { pc: false }.sans_accord());
        assert!(!Pose::Exe { pc: true }.sans_accord() && !Pose::Msi { pc: true }.sans_accord() && !Pose::Portable.sans_accord());
        // Une version compilée à la main cherche aussi ses mises à jour, puis patiente entre deux recherches.
        let mut m = Maj { etat: Suivi::Rien, pose: Pose::Portable, rx: None, cherche: None, lancee: false };
        assert!(possible() && m.a_chercher());
        m.cherche = Some(Instant::now());
        assert!(!m.a_chercher());
    }
}
