//! Analyse d'un appareil avec le nmap installé sur le PC : ports ouverts, services, et ce que l'appareil est sans doute.
use crate::langue::{f, tr};
use crate::journal::{noter, Niveau};
use crate::modele::{Client, Res};
use std::{io::{BufRead, BufReader, Read}, net::IpAddr, path::PathBuf, process::{Child, Command, Stdio},
    sync::{mpsc::*, Arc, Mutex}, thread, time::{Instant, SystemTime, UNIX_EPOCH}};

/// Ports de l'analyse rapide : ceux qui aident à reconnaître un appareil de la maison.
const PORTS: &str = "21-23,25,53,80-82,88,110,111,135,139,143,443,445,515,548,554,631,873,993,1400,1883,1935,2049,2121,2179,3000,3128,3306,3389,3689,5000,5001,5060,5061,5357,5432,5555,5900,6053,6466,6467,6668,7000,7070,8000,8001,8002,8006,8008,8009,8060,8080,8081,8090,8123,8443,8554,8787,8790,8888,9000,9090,9100,9443,10000,25565,32400,37777,47984,47989,49152,62078";
const PORTS_EN_PLUS: &str = "1-1024,1080,1433,1521,1723,1900,2000,2020,2222,2375,2869,3001,3260,4443,4567,5002-5010,5040,5222,5353,5601,5672,5683,5800,5901,5985,6379,6443,6666,6667,6669,6881,7001,7443,7547,7680,7777,8010,8083-8089,8096,8181,8200,8291,8333,8384,8444,8880,8883,8899,9001,9091,9200,9999,10001,11434,16992,27017,34567,49153-49160,51413,55443";

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Port { pub num: u16, pub service: String, pub produit: String, pub infos: Vec<String> }

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Resultat {
    pub ip: String,
    pub mac: String,
    pub nom: String,
    pub fabricant: String,
    pub systeme: String,
    pub genre: String,
    pub certitude: String,
    pub indices: Vec<String>,
    pub ports: Vec<Port>,
    /// Au moins un port a répondu « fermé » ou « ouvert » : l'appareil est bien là.
    pub repond: bool,
    pub complet: bool,
    /// Analyse allégée (box Internet).
    pub calme: bool,
    pub duree: u64,
    /// Secondes depuis 1970.
    pub quand: u64,
}

#[derive(Clone, Debug)]
pub struct Cible { pub ip: String, pub mac: String, pub nom: String, pub genre: String, pub livebox: bool, pub complet: bool }

impl Cible {
    pub fn de(c: &Client, complet: bool, livebox: bool) -> Self {
        let genre = c.details.iter().find(|(k, _)| k == "Type").map(|(_, v)| v.clone()).unwrap_or_default();
        Self { ip: c.ip.clone(), mac: c.mac.clone(), nom: c.nom.clone(), genre, livebox, complet }
    }

    /// Box Internet, sûre ou supposée d'après son adresse : à ménager, elle porte souvent le téléphone.
    fn calme(&self) -> bool { self.livebox || self.ip.ends_with(".1") || self.ip.ends_with(".254") }
}

pub enum Evt { Avance(String, f32), Fini(Box<Resultat>), Echec(String) }

/// Analyses à la suite, une seule à la fois pour ne pas charger le réseau.
pub struct Analyses {
    tx: Sender<Evt>,
    rx: Receiver<Evt>,
    enfant: Arc<Mutex<Option<Child>>>,
    pub encours: Option<Cible>,
    pub phase: (String, f32),
    pub attente: Vec<Cible>,
    pub resultats: Vec<Resultat>,
    /// Faux : les résultats ne vivent que le temps de la fenêtre.
    garder: bool,
    pub erreur: Option<String>,
    annulee: bool,
}

impl Analyses {
    pub fn new(garder: bool) -> Self {
        let (tx, rx) = channel();
        let resultats = fichier().filter(|_| garder).and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { tx, rx, enfant: Default::default(), encours: None, phase: Default::default(), attente: vec![], resultats, garder, erreur: None, annulee: false }
    }

    pub fn prevue(&self, ip: &str) -> bool { self.encours.iter().chain(&self.attente).any(|c| c.ip == ip) }

    pub fn ajouter(&mut self, c: Cible) { if !self.prevue(&c.ip) { self.erreur = None; self.attente.push(c); } }

    pub fn annuler(&mut self) {
        self.annulee = self.encours.is_some();
        if self.annulee { noter(Niveau::Info, tr("Analyse", "Scan"), tr("Annulée", "Cancelled")); }
        self.attente.clear();
        self.tuer();
    }

    fn tuer(&self) { if let Some(e) = self.enfant.lock().unwrap().as_mut() { let _ = e.kill(); } }

    pub fn enregistrer(&self) {
        if self.garder { let _ = crate::ecrire("analyses.json", &self.resultats); }
    }

    /// Non : le fichier est effacé, les résultats affichés restent jusqu'à la fermeture.
    pub fn garder(&mut self, oui: bool) {
        self.garder = oui;
        if oui { self.enregistrer(); } else { effacer_fichier(); }
    }

    /// Efface tous les résultats. Une analyse en cours continue.
    pub fn vider(&mut self) {
        noter(Niveau::Info, tr("Analyse", "Scan"), f!("{} résultat(s) effacé(s)" => "{} result(s) erased", self.resultats.len()));
        self.resultats.clear();
        self.erreur = None;
        effacer_fichier();
    }

    /// À chaque image : reçoit les nouvelles et lance la suivante. Rend l'IP d'une analyse qui vient de finir.
    pub fn suivre(&mut self, reveiller: impl Fn() + Send + 'static) {
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Evt::Avance(p, f) => self.phase = (p, f),
                Evt::Fini(r) => {
                    self.encours = None;
                    if !std::mem::take(&mut self.annulee) {
                        noter(Niveau::Ok, tr("Analyse", "Scan"), f!("{} : terminée, {} port(s) ouvert(s)" => "{}: finished, {} open port(s)", r.ip, r.ports.len()));
                        self.resultats.retain(|x| x.ip != r.ip);
                        self.resultats.insert(0, *r);
                        self.enregistrer();
                    }
                }
                Evt::Echec(x) => {
                    let ip = self.encours.take().map(|c| c.ip).unwrap_or_default();
                    if !std::mem::take(&mut self.annulee) { noter(Niveau::Erreur, tr("Analyse", "Scan"), f!("{ip} : {x}" => "{ip}: {x}")); self.erreur = Some(f!("{ip} : {x}" => "{ip}: {x}")); }
                }
            }
        }
        if self.encours.is_none() && !self.attente.is_empty() {
            let c = self.attente.remove(0);
            noter(Niveau::Info, tr("Analyse", "Scan"), f!("{} : démarrée{}" => "{}: started{}", c.ip, if c.complet { tr(" (complète)", " (full)") } else { "" }));
            self.encours = Some(c.clone());
            self.phase = (tr("démarrage", "starting").into(), 0.0);
            let (tx, enfant) = (self.tx.clone(), self.enfant.clone());
            thread::spawn(move || {
                let r = scanner(&c, &enfant, |p, f| { let _ = tx.send(Evt::Avance(p, f)); reveiller(); });
                let _ = tx.send(match r { Ok(r) => Evt::Fini(Box::new(r)), Err(x) => Evt::Echec(x) });
                reveiller();
            });
        }
    }
}

/// L'app ne laisse pas de nmap tourner derrière elle.
impl Drop for Analyses { fn drop(&mut self) { self.tuer(); } }

fn effacer_fichier() { if let Some(f) = fichier() { let _ = std::fs::remove_file(f); } }

fn fichier() -> Option<PathBuf> { Some(crate::dossier()?.join("analyses.json")) }

pub fn trouver() -> Option<PathBuf> {
    let fixes = ["ProgramFiles(x86)", "ProgramFiles"].iter().filter_map(|v| std::env::var_os(v)).map(|d| PathBuf::from(d).join("Nmap"));
    let chemin = std::env::var_os("PATH").unwrap_or_default();
    fixes.chain(std::env::split_paths(&chemin).filter(|d| d.is_absolute())).map(|d| d.join("nmap.exe")).find(|f| f.is_file())
}

/// Seulement des adresses de la maison : jamais Internet.
pub fn verifier_ip(ip: &str, connue: bool) -> Res<IpAddr> {
    match ip.parse::<IpAddr>() {
        Ok(IpAddr::V4(a)) if a.is_private() => Ok(a.into()),
        Ok(IpAddr::V6(a)) if a.segments()[0] & 0xffc0 == 0xfe80 => Err(tr("cette adresse IPv6 (fe80…) ne sert qu'en local, nmap ne peut pas l'analyser", "this IPv6 address (fe80…) is link-local only, nmap cannot scan it").into()),
        Ok(IpAddr::V6(a)) if connue => Ok(a.into()),
        Ok(_) => Err(tr("seuls les appareils de la maison peuvent être analysés", "only devices at home can be scanned").into()),
        Err(_) => Err(tr("adresse IP invalide", "invalid IP address").into()),
    }
}

fn arguments(c: &Cible, ip: IpAddr) -> Vec<String> {
    let mut a: Vec<String> = ["--unprivileged", "-sT", "-Pn", "-n", "--max-retries", "1", "--host-timeout", "120s", "--stats-every", "1s", "-oX", "-"].map(String::from).into();
    let ports = if c.complet { format!("{PORTS},{PORTS_EN_PLUS}") } else { PORTS.into() };
    a.extend(["-p".into(), ports]);
    if c.calme() {
        // La box porte le téléphone : pas de questions aux services, pas de ports d'appel, rythme calme.
        a.extend(["-T3", "--max-parallelism", "10", "--exclude-ports", "5060,5061"].map(String::from));
    } else {
        a.extend(["-T4", "-sV", "--version-light", "--script-timeout", "8s", "--script"].map(String::from));
        a.push(if c.complet { "http-title,ssl-cert,smb-os-discovery,nbstat" } else { "http-title" }.into());
    }
    if ip.is_ipv6() { a.push("-6".into()); }
    a.push(ip.to_string());
    a
}

pub fn scanner(c: &Cible, enfant: &Mutex<Option<Child>>, avance: impl Fn(String, f32)) -> Res<Resultat> {
    let ip = verifier_ip(&c.ip, !c.mac.is_empty())?;
    let exe = trouver().ok_or(tr("nmap n'est pas installé", "nmap is not installed"))?;
    let debut = Instant::now();
    let mut cmd = Command::new(&exe);
    cmd.args(arguments(c, ip)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; cmd.creation_flags(0x0800_0000); } // pas de fenêtre noire
    let mut p = cmd.spawn().map_err(|e| f!("nmap ne démarre pas : {e}" => "nmap does not start: {e}"))?;
    let (sortie, erreurs) = (p.stdout.take().unwrap(), p.stderr.take().unwrap());
    *enfant.lock().unwrap() = Some(p);
    let fil = thread::spawn(move || { let mut s = vec![]; let _ = BufReader::new(erreurs).read_to_end(&mut s); String::from_utf8_lossy(&s).into_owned() });
    let mut xml = String::new();
    let mut lecteur = BufReader::new(sortie);
    let mut ligne = vec![];
    while lecteur.read_until(b'\n', &mut ligne).is_ok_and(|n| n > 0) {
        let l = String::from_utf8_lossy(&ligne).into_owned();
        if l.starts_with("<taskprogress") {
            let v = |k: &str| l.split_once(&format!("{k}=\"")).and_then(|(_, r)| r.split_once('"')).map(|(v, _)| v.to_string()).unwrap_or_default();
            let phase = match v("task").as_str() { "Service scan" => tr("identification des services", "identifying services"), "NSE" => tr("derniers détails", "last details"), _ => tr("recherche des ports ouverts", "looking for open ports") };
            avance(phase.into(), v("percent").parse::<f32>().unwrap_or(0.0) / 100.0);
        }
        xml.push_str(&l);
        ligne.clear();
    }
    let fin = enfant.lock().unwrap().take().map(|mut p| p.wait());
    let erreurs = fil.join().unwrap_or_default();
    if !matches!(fin, Some(Ok(s)) if s.success()) {
        let detail = erreurs.lines().rfind(|l| !l.trim().is_empty() && !l.contains("Npcap")).unwrap_or(tr("arrêt inattendu", "unexpected stop"));
        return Err(f!("nmap a échoué : {detail}" => "nmap failed: {detail}"));
    }
    let mut r = lire_xml(&xml)?;
    r.ip = c.ip.clone();
    r.mac = c.mac.clone();
    r.nom = c.nom.clone();
    r.complet = c.complet;
    r.calme = c.calme();
    r.duree = debut.elapsed().as_secs();
    r.quand = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let prefixes = exe.parent().and_then(|d| std::fs::read(d.join("nmap-mac-prefixes")).ok()).unwrap_or_default();
    r.fabricant = fabricant(&c.mac, &String::from_utf8_lossy(&prefixes));
    deviner(&mut r, &c.genre, c.livebox);
    Ok(r)
}

fn lire_xml(xml: &str) -> Res<Resultat> {
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(xml, options).map_err(|e| f!("réponse de nmap illisible : {e}" => "unreadable nmap answer: {e}"))?;
    let hote = doc.descendants().find(|n| n.has_tag_name("host")).ok_or(tr("nmap n'a rien renvoyé pour cet appareil", "nmap returned nothing for this device"))?;
    if hote.attribute("timedout") == Some("true") { return Err(tr("l'appareil répond trop lentement, analyse abandonnée", "the device answers too slowly, scan abandoned").into()); }
    let mut r = Resultat { repond: hote.descendants().any(|n| n.has_tag_name("extraports") && n.attribute("state") == Some("closed")), ..Default::default() };
    let mut systemes: Vec<String> = vec![];
    for p in hote.descendants().filter(|n| n.has_tag_name("port")) {
        let etat = p.children().find(|n| n.has_tag_name("state")).and_then(|n| n.attribute("state")).unwrap_or("");
        if etat == "open" || etat == "closed" { r.repond = true; }
        if etat != "open" { continue; }
        let s = p.children().find(|n| n.has_tag_name("service"));
        let a = |k: &str| s.and_then(|n| n.attribute(k)).unwrap_or("");
        let produit = [a("product"), a("version"), a("extrainfo")].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" ");
        if !a("ostype").is_empty() && !systemes.iter().any(|x| x == a("ostype")) { systemes.push(a("ostype").into()); }
        let infos = p.children().filter(|n| n.has_tag_name("script")).filter_map(|n| script(n.attribute("id")?, n.attribute("output")?)).collect();
        r.ports.push(Port { num: p.attribute("portid").and_then(|x| x.parse().ok()).unwrap_or(0), service: a("name").into(), produit, infos });
    }
    for n in hote.descendants().filter(|n| n.has_tag_name("hostscript")).flat_map(|n| n.children()) {
        let sortie = n.attribute("output").unwrap_or("");
        match n.attribute("id") {
            Some("smb-os-discovery") => if let Some(os) = sortie.lines().find_map(|l| l.trim().strip_prefix("OS: ")) { systemes.insert(0, os.into()); },
            Some("nbstat") => if let Some(x) = sortie.split_once("NetBIOS name: ").and_then(|(_, x)| x.split(',').next()) { r.indices.push(f!("nom Windows : {x}" => "Windows name: {x}")); },
            _ => {}
        }
    }
    r.ports.sort_by_key(|p| p.num);
    r.systeme = systemes.join(", ");
    Ok(r)
}

/// Ne garde que ce qui se lit : le titre d'une page web, le nom d'un certificat.
fn script(id: &str, sortie: &str) -> Option<String> {
    let l = sortie.lines().map(str::trim).find(|l| !l.is_empty())?;
    match id {
        "http-title" if l.contains("doesn't have a title") => None,
        "http-title" => Some(match l.strip_prefix("Did not follow redirect to ") { Some(u) => f!("redirige vers {u}" => "redirects to {u}"), None => f!("page « {l} »" => "page \"{l}\"") }),
        "ssl-cert" => l.split_once("commonName=").map(|(_, x)| f!("certificat « {} »" => "certificate \"{}\"", x.split('/').next().unwrap_or(x))),
        _ => None,
    }
}

fn fabricant(mac: &str, prefixes: &str) -> String {
    let m: String = mac.chars().filter(char::is_ascii_hexdigit).collect::<String>().to_uppercase();
    if m.len() != 12 { return String::new(); }
    // Du préfixe le plus précis au plus large.
    for n in [9, 7, 6] {
        if let Some(f) = prefixes.lines().find_map(|l| l.split_once(' ').filter(|(p, _)| *p == &m[..n]).map(|(_, f)| f.trim())) { return f.into(); }
    }
    if u8::from_str_radix(&m[..2], 16).is_ok_and(|o| o & 2 != 0) { return tr("adresse MAC privée (créée par l'appareil)", "private MAC address (made up by the device)").into(); }
    String::new()
}

/// À quoi sert un port ouvert, en clair.
pub fn role(p: &Port) -> &'static str {
    match p.num {
        21 | 2121 => tr("Transfert de fichiers (FTP)", "File transfer (FTP)"), 22 | 2222 => tr("Accès à distance en ligne de commande (SSH)", "Remote command line (SSH)"), 23 => tr("Accès à distance non chiffré (Telnet)", "Unencrypted remote access (Telnet)"),
        53 => tr("Serveur DNS", "DNS server"), 135 | 5040 | 7680 => tr("Service Windows", "Windows service"), 5357 => tr("Découverte du voisinage Windows", "Windows network discovery"), 139 | 445 => tr("Partage de fichiers (Windows/Samba)", "File sharing (Windows/Samba)"), 111 | 2049 => tr("Partage de fichiers (NFS)", "File sharing (NFS)"), 548 => tr("Partage de fichiers (Apple)", "File sharing (Apple)"),
        515 | 631 | 9100 => tr("Impression", "Printing"), 554 | 8554 => tr("Flux vidéo (RTSP)", "Video stream (RTSP)"), 1400 => tr("Enceinte Sonos", "Sonos speaker"), 1883 | 8883 => tr("Messages d'objets connectés (MQTT)", "Smart device messages (MQTT)"), 2179 => tr("Machines virtuelles Hyper-V", "Hyper-V virtual machines"),
        3306 | 5432 | 1433 | 27017 | 6379 => tr("Base de données", "Database"), 3389 => tr("Bureau à distance Windows", "Windows remote desktop"), 5060 | 5061 => tr("Téléphonie (SIP)", "Telephony (SIP)"), 5555 => tr("Débogage Android (ADB)", "Android debugging (ADB)"), 5900 | 5901 => tr("Écran à distance (VNC)", "Remote screen (VNC)"),
        6053 => "ESPHome", 6466 | 6467 => tr("Télécommande Android TV", "Android TV remote"), 6668 => tr("Objet connecté Tuya", "Tuya smart device"), 8006 => tr("Administration Proxmox", "Proxmox administration"), 8008 | 8009 => "Google Cast", 8123 => "Home Assistant",
        25565 => tr("Serveur Minecraft", "Minecraft server"), 32400 => "Plex", 37777 | 34567 => tr("Caméra / enregistreur", "Camera / recorder"), 47984 | 47989 => tr("Streaming de jeux (Sunshine)", "Game streaming (Sunshine)"), 62078 => tr("Synchronisation iPhone/iPad", "iPhone/iPad sync"),
        _ => match p.service.as_str() {
            s if s.starts_with("http") => tr("Page web", "Web page"), "https" | "ssl" => tr("Page web (chiffrée)", "Web page (encrypted)"), "ssh" => tr("Accès à distance en ligne de commande (SSH)", "Remote command line (SSH)"), "ftp" => tr("Transfert de fichiers (FTP)", "File transfer (FTP)"),
            "rtsp" => tr("Flux vidéo (RTSP)", "Video stream (RTSP)"), "upnp" => tr("Découverte réseau (UPnP)", "Network discovery (UPnP)"), "msrpc" => tr("Service Windows", "Windows service"), "telnet" => tr("Accès à distance non chiffré (Telnet)", "Unencrypted remote access (Telnet)"), _ => "",
        },
    }
}

pub fn a_surveiller(p: &Port) -> Option<&'static str> {
    match p.num {
        23 => Some(tr("Telnet n'est pas chiffré : à désactiver si tu ne t'en sers pas.", "Telnet is not encrypted: disable it if you do not use it.")),
        5555 if p.service.contains("adb") => Some(tr("Le débogage Android est ouvert : n'importe qui sur ton réseau peut tenter de contrôler l'appareil.", "Android debugging is open: anyone on your network can try to control the device.")),
        _ => None,
    }
}

/// Additionne les indices et garde le type d'appareil le plus crédible.
fn deviner(r: &mut Resultat, genre: &str, livebox: bool) {
    let mut votes: Vec<(&str, u32, String)> = vec![];
    let g = match genre {
        "IP Camera" => (tr("Caméra", "Camera"), 3), "Printer" => (tr("Imprimante", "Printer"), 3), "Desktop Windows" => (tr("PC Windows", "Windows PC"), 2), "Nas" => (tr("NAS / serveur de fichiers", "NAS / file server"), 3), "Mobile" => (tr("Téléphone", "Phone"), 3), "Tablet" => (tr("Tablette", "Tablet"), 3),
        "Notebook Linux" => (tr("Ordinateur ou serveur Linux", "Linux computer or server"), 2), "Desktop" | "Computer" => (tr("Ordinateur", "Computer"), 1), "TV" => (tr("Télé ou boîtier TV", "TV or TV box"), 3), "MediaRenderer" | "MediaServer" => (tr("Appareil multimédia", "Media device"), 2), "Set-top Box" => (tr("Décodeur TV", "TV set-top box"), 4),
        "Game Console" => (tr("Console de jeux", "Game console"), 4), "SAH AP" => (tr("Répéteur Wi-Fi", "Wi-Fi repeater"), 4), "HomePlug" => (tr("Prise CPL", "Powerline adapter"), 4), "Simple Button" => (tr("Objet connecté", "Smart device"), 2), _ => ("", 0),
    };
    if g.1 > 0 { votes.push((g.0, g.1, f!("la box le classe « {genre} »" => "the router lists it as \"{genre}\""))); }
    if livebox { votes.push((tr("Box Internet", "Internet router"), 9, tr("c'est ta box", "it is your router").into())); }
    else if r.calme { votes.push((tr("Box Internet", "Internet router"), 3, tr("adresse habituelle d'une box", "usual address of a router").into())); }

    for p in &r.ports {
        let v = match p.num {
            554 | 8554 => (tr("Caméra", "Camera"), 3), 37777 | 34567 => (tr("Caméra", "Camera"), 4), 515 | 9100 => (tr("Imprimante", "Printer"), 4), 631 => (tr("Imprimante", "Printer"), 1), 135 | 3389 => (tr("PC Windows", "Windows PC"), 3), 8006 => (tr("Serveur Proxmox", "Proxmox server"), 6), 8123 => (tr("Serveur Home Assistant", "Home Assistant server"), 6),
            8008 | 8009 | 6466 | 6467 => (tr("Télé ou boîtier TV", "TV or TV box"), 3), 62078 => (tr("iPhone ou iPad", "iPhone or iPad"), 6), 6668 => (tr("Objet connecté", "Smart device"), 5), 6053 => (tr("Objet connecté", "Smart device"), 5), 1400 => (tr("Enceinte Sonos", "Sonos speaker"), 6), 5555 if p.service.contains("adb") => (tr("Télé ou boîtier TV", "TV or TV box"), 2),
            22 => (tr("Ordinateur ou serveur Linux", "Linux computer or server"), 2), 53 => (tr("Routeur ou borne Wi-Fi", "Router or access point"), 2), _ => continue,
        };
        votes.push((v.0, v.1, f!("port {} ouvert ({})" => "port {} open ({})", p.num, role(p))));
    }
    let mots: [(&str, &str, u32); 38] = [
        ("openmediavault", tr("NAS / serveur de fichiers", "NAS / file server"), 6), ("synology", tr("NAS / serveur de fichiers", "NAS / file server"), 6), ("qnap", tr("NAS / serveur de fichiers", "NAS / file server"), 6), ("truenas", tr("NAS / serveur de fichiers", "NAS / file server"), 6),
        ("hikvision", tr("Caméra", "Camera"), 5), ("dahua", tr("Caméra", "Camera"), 5), ("reolink", tr("Caméra", "Camera"), 5), ("ezviz", tr("Caméra", "Camera"), 5), ("imou", tr("Caméra", "Camera"), 5), ("ipcam", tr("Caméra", "Camera"), 5), ("ip camera", tr("Caméra", "Camera"), 5), ("webcam", tr("Caméra", "Camera"), 3),
        ("printer", tr("Imprimante", "Printer"), 4), ("epson", tr("Imprimante", "Printer"), 4), ("brother industries", tr("Imprimante", "Printer"), 4), ("canon inc", tr("Imprimante", "Printer"), 3), ("hewlett", tr("Imprimante", "Printer"), 1), ("laserjet", tr("Imprimante", "Printer"), 5),
        ("espressif", tr("Objet connecté", "Smart device"), 4), ("tuya", tr("Objet connecté", "Smart device"), 5), ("shelly", tr("Objet connecté", "Smart device"), 5), ("sonoff", tr("Objet connecté", "Smart device"), 5), ("tasmota", tr("Objet connecté", "Smart device"), 6),
        ("proxmox virtual environment", tr("Serveur Proxmox", "Proxmox server"), 6), ("proxmox server", tr("Machine virtuelle ou conteneur Proxmox", "Proxmox virtual machine or container"), 6), ("home assistant", tr("Serveur Home Assistant", "Home Assistant server"), 6),
        ("nintendo", tr("Console de jeux", "Game console"), 6), ("sony interactive", tr("Console de jeux", "Game console"), 6), ("raspberry pi", "Raspberry Pi", 6), ("openwrt", tr("Routeur ou borne Wi-Fi", "Router or access point"), 6), ("luci", tr("Routeur ou borne Wi-Fi", "Router or access point"), 4),
        ("dropbear", tr("Routeur ou borne Wi-Fi", "Router or access point"), 2), ("miwifi", tr("Routeur ou borne Wi-Fi", "Router or access point"), 6), ("tp-link", tr("Équipement réseau TP-Link", "TP-Link network equipment"), 2), ("microsoft windows", tr("PC Windows", "Windows PC"), 3), ("sonos", tr("Enceinte Sonos", "Sonos speaker"), 6),
        ("android tv", tr("Télé ou boîtier TV", "TV or TV box"), 5), ("roku", tr("Télé ou boîtier TV", "TV or TV box"), 5),
    ];
    let mut sources = vec![(r.fabricant.clone(), tr("fabricant de la carte réseau", "network card maker"))];
    for p in &r.ports { sources.push((p.produit.clone(), tr("logiciel détecté", "detected software"))); sources.extend(p.infos.iter().map(|i| (i.clone(), tr("page web", "web page")))); }
    for (mot, t, n) in mots {
        if let Some((texte, quoi)) = sources.iter().find(|(s, _)| contient_mot(&s.to_lowercase(), mot)) { votes.push((t, n, f!("{quoi} : {texte}" => "{quoi}: {texte}"))); }
    }
    if r.fabricant.starts_with(tr("adresse MAC privée", "private MAC address")) && r.ports.is_empty() { votes.push((tr("Téléphone", "Phone"), 1, tr("adresse MAC privée et aucun port ouvert, comme les téléphones récents", "private MAC address and no open port, like recent phones").into())); }

    let total = |t: &str| votes.iter().filter(|v| v.0 == t).map(|v| v.1).sum::<u32>();
    // Le premier indice gagne en cas d'égalité.
    let Some(meilleur) = votes.iter().rev().map(|v| v.0).max_by_key(|t| total(t)) else { r.genre = tr("Appareil non identifié", "Unidentified device").into(); return };
    let n = total(meilleur);
    r.genre = meilleur.into();
    r.certitude = if n >= 6 { tr("très probable", "very likely") } else if n >= 3 { tr("probable", "likely") } else { "possible" }.into();
    let mut l: Vec<String> = votes.iter().filter(|v| v.0 == meilleur).map(|v| v.2.clone()).collect();
    l.append(&mut r.indices);
    r.indices = l;
}

/// Mot entier : « luci » ne doit pas se trouver dans « Lucile ».
fn contient_mot(texte: &str, mot: &str) -> bool {
    texte.match_indices(mot).any(|(i, _)| !texte[..i].ends_with(char::is_alphanumeric) && !texte[i + mot.len()..].starts_with(char::is_alphanumeric))
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<?xml version="1.0"?><!DOCTYPE nmaprun><nmaprun><host><status state="up"/><ports><extraports state="closed" count="60"/>
<port protocol="tcp" portid="80"><state state="open"/><service name="http" product="nginx"/><script id="http-title" output="openmediavault control panel - maison"/></port>
<port protocol="tcp" portid="22"><state state="open"/><service name="ssh" product="OpenSSH" version="10.0" ostype="Linux"/></port>
<port protocol="tcp" portid="81"><state state="filtered"/></port></ports></host></nmaprun>"#;

    #[test]
    fn lit_les_ports_et_reconnait_un_nas() {
        let mut r = lire_xml(XML).unwrap();
        deviner(&mut r, "", false);
        assert_eq!(r.ports.iter().map(|p| p.num).collect::<Vec<_>>(), [22, 80]);
        assert_eq!((r.genre.as_str(), r.systeme.as_str(), r.repond), ("NAS / serveur de fichiers", "Linux", true));
    }

    #[test]
    fn refuse_internet_et_les_options() {
        for ip in ["8.8.8.8", "-iL", "192.168.1.0/24", "fe80::1", "2a01::1"] { assert!(verifier_ip(ip, false).is_err(), "{ip}"); }
        assert!(verifier_ip("192.168.1.21", false).is_ok() && verifier_ip("2a01::1", true).is_ok());
    }

    #[test]
    fn menage_la_livebox() {
        let c = |ip: &str| Cible { ip: ip.into(), mac: String::new(), nom: String::new(), genre: String::new(), livebox: false, complet: true };
        let a = arguments(&c("192.168.1.1"), "192.168.1.1".parse().unwrap());
        assert!(a.iter().any(|x| x == "5060,5061") && !a.iter().any(|x| x == "-sV" || x == "--script"));
        assert!(arguments(&c("192.168.1.21"), "192.168.1.21".parse().unwrap()).iter().any(|x| x == "-sV"));
    }

    #[test]
    fn trouve_le_fabricant() {
        let p = "# note\nBC2411 Proxmox Server Solutions GmbH\n8C1F64 IEEE\n8C1F64123 Petit fabricant\n";
        assert_eq!(fabricant("bc:24:11:aa:bb:cc", p), "Proxmox Server Solutions GmbH");
        assert_eq!(fabricant("8C:1F:64:12:3A:BC", p), "Petit fabricant");
        assert!(fabricant("DA:A1:19:00:00:01", p).starts_with("adresse MAC privée"));
        assert!(!contient_mot("lucile", "luci"));
    }
}
