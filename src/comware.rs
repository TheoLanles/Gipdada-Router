//! Ligne de commande des switchs 3Com et H3C (Comware) : SSH d'abord, Telnet sinon. C'est l'accès commun à ces modèles, avec tous les droits du compte.
use super::*;
use std::{io::{Read, Write}, net::{TcpStream, ToSocketAddrs, UdpSocket}, process::{Child, Command, Stdio}, sync::mpsc};

/// Mot de passe passé à notre propre programme quand ssh le lui demande.
pub const ASKPASS: &str = "GIPDADA_ROUTER_ASKPASS";
const SILENCE: Duration = Duration::from_secs(12);

pub struct Cli { rx: Receiver<Vec<u8>>, sortie: Box<dyn Write + Send>, fin: &'static str, nom: String, pub proto: &'static str, enfant: Option<Child>, prise: Option<TcpStream> }

impl Drop for Cli {
    fn drop(&mut self) {
        if let Some(p) = &self.prise { let _ = p.shutdown(std::net::Shutdown::Both); }
        if let Some(e) = &mut self.enfant { let _ = e.kill(); let _ = e.wait(); }
    }
}

enum Echec { /** Compte refusé. */ Refuse, /** Cet accès ne marche pas ici : on peut essayer l'autre. */ Impossible(String), /** Il ne faut surtout pas essayer l'autre. */ Grave(String) }

/// Adresse de ce PC vue du switch.
pub fn mon_ip(ip: &str) -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect((ip, 9)).ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

fn joindre(ip: &str, port: u16) -> Result<TcpStream, Echec> {
    let rate = || Echec::Impossible(tr("fermé", "closed").into());
    let a = (ip, port).to_socket_addrs().ok().and_then(|mut l| l.next()).ok_or_else(rate)?;
    TcpStream::connect_timeout(&a, Duration::from_millis(2500)).map_err(|_| rate())
}

/// Ouvre la ligne de commande. `connu` : l'accès qui a déjà marché, pour ne pas retenter l'autre à chaque fois.
pub fn ouvrir(ip: &str, (ssh, telnet): (u16, u16), nom: &str, mdp: &str, connu: Option<&'static str>) -> Res<Cli> {
    // Un retour à la ligne caché dans le nom ou le mot de passe deviendrait une commande.
    if nom.chars().chain(mdp.chars()).any(char::is_control) { return Err(tr("Nom ou mot de passe invalide", "Invalid user name or password").into()); }
    let mut refuse = false;
    let mut raisons = vec![];
    for proto in ["SSH", "Telnet"] {
        if connu.is_some_and(|c| c != proto) { continue; }
        match if proto == "SSH" { par_ssh(ip, ssh, nom, mdp) } else { par_telnet(ip, telnet, nom, mdp) } {
            Ok(c) => return Ok(c),
            Err(Echec::Refuse) => refuse = true,
            Err(Echec::Impossible(x)) => raisons.push(format!("{proto} : {x}")),
            Err(Echec::Grave(x)) => return Err(x),
        }
    }
    // Ce début de phrase fait oublier le mot de passe à l'app : il n'est jamais renvoyé tout seul.
    if refuse { return Err(tr("Mot de passe ou utilisateur refusé par le switch", "Password rejected by the switch, or wrong user").into()); }
    Err(f!("Le switch n'ouvre pas sa ligne de commande ({})" => "The switch does not open its command line ({})", raisons.join(", ")))
}

/// Retire les négociations Telnet d'un flux, et y répond : seuls l'écho et le mode continu sont acceptés.
#[derive(Default)]
struct Negociation { etat: u8, verbe: u8 }

impl Negociation {
    fn lire(&mut self, brut: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let (mut texte, mut reponse) = (vec![], vec![]);
        for &b in brut {
            match (self.etat, b) {
                (0, 255) => self.etat = 1,
                (0, _) => texte.push(b),
                (1, 251..=254) => (self.etat, self.verbe) = (2, b),
                (1, 250) => self.etat = 3,
                (1, 255) => { texte.push(255); self.etat = 0; }
                (1, _) => self.etat = 0,
                (2, option) => {
                    match self.verbe { 251 => reponse.extend([255, if matches!(option, 1 | 3) { 253 } else { 254 }, option]), 253 => reponse.extend([255, if option == 3 { 251 } else { 252 }, option]), _ => {} }
                    self.etat = 0;
                }
                (3, 255) => self.etat = 4,
                (4, 240) => self.etat = 0,
                (4, _) => self.etat = 3,
                _ => {}
            }
        }
        (texte, reponse)
    }
}

fn par_telnet(ip: &str, port: u16, nom: &str, mdp: &str) -> Result<Cli, Echec> {
    let s = joindre(ip, port)?;
    let rate = |e: std::io::Error| Echec::Impossible(e.to_string());
    let (mut lecture, mut retour, sortie) = (s.try_clone().map_err(rate)?, s.try_clone().map_err(rate)?, s.try_clone().map_err(rate)?);
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let (mut n, mut t) = (Negociation::default(), [0u8; 4096]);
        while let Ok(l) = lecture.read(&mut t) {
            if l == 0 { break; }
            let (texte, reponse) = n.lire(&t[..l]);
            if !reponse.is_empty() && retour.write_all(&reponse).is_err() || tx.send(texte).is_err() { break; }
        }
    });
    let mut c = Cli { rx, sortie: Box::new(sortie), fin: "\r\n", nom: String::new(), proto: "Telnet", enfant: None, prise: Some(s) };
    let demande = |t: &str| { let t = t.trim_end().to_lowercase(); t.ends_with("username:") || t.ends_with("login:") || t.ends_with("password:") };
    let perdu = |_| Echec::Impossible(tr("pas de réponse", "no answer").into());
    let t = c.attendre(SILENCE, |t| demande(t) || invite(t).is_some()).map_err(perdu)?;
    if invite(&t).is_none() {
        if !t.trim_end().to_lowercase().ends_with("password:") {
            c.envoyer(nom).map_err(perdu)?;
            // Certains comptes n'ont pas de mot de passe : l'invite arrive tout de suite.
            c.attendre(SILENCE, |t| t.trim_end().to_lowercase().ends_with("password:")).map_err(perdu)?;
        }
        c.envoyer(mdp).map_err(perdu)?;
    }
    c.entrer(t, demande)?;
    Ok(c)
}

fn par_ssh(ip: &str, port: u16, nom: &str, mdp: &str) -> Result<Cli, Echec> {
    drop(joindre(ip, port)?);
    let rate = |e: std::io::Error| Echec::Impossible(e.to_string());
    let ssh = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\OpenSSH\\ssh.exe");
    if !ssh.exists() { return Err(Echec::Impossible(tr("client SSH de Windows absent", "Windows SSH client missing").into())); }
    let connus = dossier().ok_or(Echec::Impossible(tr("dossier des réglages introuvable", "settings folder not found").into()))?;
    let _ = std::fs::create_dir_all(&connus);
    let mut c = Command::new(ssh);
    // Un vieux switch ne connaît que d'anciens chiffrements, que Windows n'accepte plus sans le demander.
    c.args(["-tt", "-F", "none", "-p", &port.to_string(), "-l", nom]);
    for o in ["StrictHostKeyChecking=accept-new", "PreferredAuthentications=password,keyboard-interactive", "PubkeyAuthentication=no", "NumberOfPasswordPrompts=1", "ConnectTimeout=6", "LogLevel=ERROR",
        "KexAlgorithms=+diffie-hellman-group-exchange-sha1,diffie-hellman-group14-sha1,diffie-hellman-group1-sha1", "HostKeyAlgorithms=+ssh-rsa", "Ciphers=+aes128-cbc,3des-cbc", "MACs=+hmac-sha1"] { c.args(["-o", o]); }
    c.arg("-o").arg(format!("UserKnownHostsFile=\"{}\"", connus.join("ssh_connus").display().to_string().replace('\\', "/")));
    c.arg(ip).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    c.env("SSH_ASKPASS", std::env::current_exe().map_err(rate)?).env("SSH_ASKPASS_REQUIRE", "force").env("DISPLAY", "app").env(ASKPASS, mdp);
    // Sans fenêtre noire.
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    let mut enfant = c.spawn().map_err(rate)?;
    let (mut lecture, mut plaintes, sortie) = (enfant.stdout.take().unwrap(), enfant.stderr.take().unwrap(), enfant.stdin.take().unwrap());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || { let mut t = [0u8; 4096]; while let Ok(l) = lecture.read(&mut t) { if l == 0 || tx.send(t[..l].to_vec()).is_err() { break; } } });
    let plainte = thread::spawn(move || { let mut t = vec![]; let _ = plaintes.read_to_end(&mut t); String::from_utf8_lossy(&t).into_owned() });
    let mut c = Cli { rx, sortie: Box::new(sortie), fin: "\r", nom: String::new(), proto: "SSH", enfant: Some(enfant), prise: None };
    let Err(x) = c.entrer(String::new(), |_| false) else { return Ok(c) };
    drop(c);
    let p = plainte.join().unwrap_or_default();
    // Clé changée : peut-être un autre appareil qui se fait passer pour le switch. Surtout ne pas lui envoyer le mot de passe en clair.
    if p.contains("IDENTIFICATION HAS CHANGED") || p.contains("Host key verification failed") {
        return Err(Echec::Grave(tr("La clé SSH du switch a changé : par prudence, rien ne lui est envoyé. Si c'est normal (switch remis à zéro ou remplacé), efface le fichier ssh_connus du dossier de l'app", "The switch's SSH key has changed: to be safe, nothing is sent to it. If this is expected (switch reset or replaced), delete the ssh_connus file in the app's folder").into()));
    }
    Err(if p.contains("Permission denied") { Echec::Refuse } else if p.trim().is_empty() { x } else { Echec::Impossible(tr("refusé par le switch", "refused by the switch").into()) })
}

/// Nom du switch si le texte finit par son invite, « <nom> ».
fn invite(t: &str) -> Option<String> {
    let l = t.rsplit(['\n', '\r']).next()?.trim();
    Some(l.strip_prefix('<')?.strip_suffix('>')?.to_string()).filter(|n| !n.is_empty() && !n.contains(['<', '>']))
}

impl Cli {
    fn envoyer(&mut self, t: &str) -> Res<()> { self.sortie.write_all(format!("{t}{}", self.fin).as_bytes()).and_then(|_| self.sortie.flush()).map_err(|_| perdue()) }

    /// Lit jusqu'à ce que `assez` soit vrai.
    fn attendre(&mut self, max: Duration, assez: impl Fn(&str) -> bool) -> Res<String> {
        let (mut t, mut fin) = (String::new(), Instant::now() + max);
        while !assez(&t) {
            match self.rx.recv_timeout(fin.saturating_duration_since(Instant::now())) { Ok(b) => { t += &String::from_utf8_lossy(&b); fin = Instant::now() + max; } Err(_) => return Err(perdue()) }
        }
        Ok(t)
    }

    /// Après le mot de passe : attend l'invite, ou un refus.
    fn entrer(&mut self, deja: String, demande: impl Fn(&str) -> bool) -> Result<(), Echec> {
        let mut t = if invite(&deja).is_some() { deja } else { String::new() };
        let debut = Instant::now();
        let mut relance = false;
        loop {
            if let Some(n) = invite(&t) { self.nom = n; return Ok(()); }
            let b = t.to_lowercase();
            if demande(&t) || ["login failed", "authentication fail", "access denied", "incorrect", "invalid"].iter().any(|m| b.contains(m)) { return Err(Echec::Refuse); }
            match self.rx.recv_timeout(Duration::from_millis(1500)) {
                Ok(l) => t += &String::from_utf8_lossy(&l),
                Err(RecvTimeoutError::Disconnected) => return Err(Echec::Impossible(tr("connexion coupée", "connection closed").into())),
                // Une ligne de journal peut s'écrire juste après l'invite : une ligne vide la fait revenir.
                Err(_) if !relance && !t.trim().is_empty() => { relance = true; self.envoyer("").map_err(Echec::Impossible)?; }
                Err(_) if debut.elapsed() > SILENCE * 2 => return Err(Echec::Impossible(tr("pas de réponse", "no answer").into())),
                Err(_) => {}
            }
        }
    }

    fn est_invite(&self, l: &str) -> bool { let l = l.trim(); l == format!("<{}>", self.nom) || l.starts_with(&format!("[{}", self.nom)) && l.ends_with(']') }

    /// Envoie une commande et rend sa réponse, sans l'écho ni l'invite. `oui` répond aux questions [Y/N].
    fn dialogue(&mut self, commande: &str, max: Duration, oui: impl Fn(&str) -> bool) -> Res<String> {
        while self.rx.try_recv().is_ok() {}
        self.envoyer(commande)?;
        let echo: String = commande.chars().take(8).collect();
        let (mut t, mut vu, mut questions, mut dernier) = (String::new(), 0, 0, Instant::now());
        loop {
            match self.rx.recv_timeout(Duration::from_millis(300)) {
                Ok(b) => { t += &String::from_utf8_lossy(&b); dernier = Instant::now(); }
                Err(RecvTimeoutError::Disconnected) => return if questions > 0 { Ok(t) } else { Err(perdue()) },
                // Un switch qui redémarre ne dit pas toujours au revoir.
                Err(_) if dernier.elapsed() > max => return if questions > 0 && commande == "reboot" { Ok(t) } else { Err(tr("Le switch ne répond plus à la commande", "The switch no longer answers the command").into()) },
                Err(_) => {}
            }
            // Page suivante : la ligne « ---- More ---- » est ensuite effacée par le switch.
            if let Some(p) = t[vu..].find("---- More ----").map(|p| p + vu) { t.replace_range(p..p + 14, ""); vu = p; self.sortie.write_all(b" ").and_then(|_| self.sortie.flush()).map_err(|_| perdue())?; continue; }
            let Some(debut) = t.find(&echo) else { continue };
            let derniere = t.rsplit('\n').next().unwrap_or("");
            let calme = dernier.elapsed() > Duration::from_millis(1200);
            if derniere.len() < t.len() && self.est_invite(derniere) || calme && t[vu.max(debut)..].lines().skip(1).any(|l| self.est_invite(l)) {
                return Ok(sans_echappements(&t[debut..]).lines().skip(1).filter(|l| !self.est_invite(l)).map(|l| l.trim_end()).collect::<Vec<_>>().join("\n"));
            }
            let suite = t[vu..].to_lowercase();
            let bout = suite.trim_end().trim_end_matches(':').trim_end();
            let reponse = if bout.ends_with("[y/n]") { Some(if oui(&suite) { "y" } else { "n" }) } else if suite.trim_end().ends_with(':') && (suite.contains("file name") || suite.contains("filename")) { Some("") } else { None };
            if let Some(r) = reponse {
                questions += 1;
                if questions > 6 { return Err(tr("Le switch pose trop de questions", "The switch asks too many questions").into()); }
                vu = t.len();
                self.envoyer(r)?;
            }
        }
    }

    /// Une commande simple, dont le refus est une erreur.
    pub fn commande(&mut self, c: &str) -> Res<String> {
        let r = self.dialogue(c, SILENCE, |_| false)?;
        match plainte(&r) { Some(x) => Err(f!("Le switch a refusé « {c} » : {x}" => "The switch refused \"{c}\": {x}")), None => Ok(r) }
    }

    /// Écrit les réglages en mémoire permanente, sous le nom de fichier actuel.
    pub fn enregistrer(&mut self) -> Res<()> {
        let r = self.dialogue("save", Duration::from_secs(60), |_| true)?;
        if plainte(&r).is_none() && r.to_lowercase().contains("success") { Ok(()) } else { Err(tr("le switch n'a pas confirmé l'enregistrement", "the switch did not confirm the save").into()) }
    }

    pub fn redemarrer(&mut self) -> Res<()> {
        // « Enregistrer d'abord ? » : non, l'app a déjà enregistré ses propres réglages.
        let r = self.dialogue("reboot", Duration::from_secs(15), |q| !q.contains("save current"));
        match r { Ok(t) => plainte(&t).map_or(Ok(()), Err), Err(x) => Err(x) }
    }

    pub fn ports(&mut self) -> Res<Vec<ReglagePort>> { Ok(lire_ports(&self.commande("display current-configuration interface")?)) }

    /// Port par lequel passe ce PC, d'après la table d'adresses du switch.
    pub fn port_de(&mut self, ip: &str) -> Option<String> {
        self.commande("display arp").ok()?.lines().find_map(|l| { let m: Vec<&str> = l.split_whitespace().collect(); (m.first() == Some(&ip)).then(|| m.get(3).map(|p| court(p)))? })
    }

    /// N'envoie que ce qui a changé.
    pub fn regler(&mut self, avant: &ReglagePort, apres: &ReglagePort) -> Res<()> {
        let l = commandes(avant, apres)?;
        self.commande("system-view")?;
        let r = l.iter().try_for_each(|c| self.commande(c).map(|_| ()));
        let sortie = self.commande("return").map(|_| ());
        r.and(sortie)
    }
}

fn perdue() -> String { tr("La connexion avec le switch a été coupée", "The connection to the switch was lost").into() }

fn sans_echappements(t: &str) -> String {
    let (mut r, mut l) = (String::new(), t.chars().peekable());
    while let Some(c) = l.next() {
        if c == '\u{1b}' { if l.next_if_eq(&'[').is_some() { for c in l.by_ref() { if c.is_ascii_alphabetic() { break; } } } } else if c != '\r' && c != '\0' && c != '\u{8}' { r.push(c); }
    }
    r
}

/// Message d'erreur dans une réponse. Les lignes de journal commencent aussi par « % », mais collé au mois.
fn plainte(t: &str) -> Option<String> {
    t.lines().map(str::trim).find(|l| l.starts_with("% ") || l.to_lowercase().starts_with("error")).map(|l| l.trim_start_matches('%').trim().to_string())
}

/// « GigabitEthernet1/0/2 » et « GE1/0/2 » désignent le même port : la première lettre et les numéros suffisent.
pub fn court(nom: &str) -> String {
    let n = nom.split(' ').next().unwrap_or("");
    let i = n.find(|c: char| c.is_ascii_digit()).unwrap_or(n.len());
    let lettre = match n[..i].to_lowercase().as_str() { x if x.starts_with("ten") || x.starts_with("xge") => 'X', x => x.chars().next().unwrap_or('?').to_ascii_uppercase() };
    format!("{lettre}{}", &n[i..])
}

fn lire_ports(t: &str) -> Vec<ReglagePort> {
    let mut l: Vec<ReglagePort> = vec![];
    let mut dedans = false;
    for x in t.lines().map(str::trim) {
        if let Some(n) = x.strip_prefix("interface ") {
            dedans = n.contains("Ethernet") && n.contains('/') && !n.contains('.') && !n.starts_with("M-");
            if dedans { l.push(ReglagePort { itf: n.into(), allume: true, vitesse: "auto".into(), duplex: "auto".into(), vlan: 1, mode: "access".into(), ..Default::default() }); }
            continue;
        }
        if x == "#" { dedans = false; }
        let Some(p) = l.last_mut().filter(|_| dedans) else { continue };
        let fin = |d: &str| x.strip_prefix(d).map(|s| s.trim().to_string());
        if x == "shutdown" { p.allume = false; }
        else if let Some(v) = fin("description ") { p.nom = v; }
        else if let Some(v) = fin("speed ") { p.vitesse = v; }
        else if let Some(v) = fin("duplex ") { p.duplex = v; }
        else if let Some(v) = fin("port link-type ") { p.mode = v; }
        else if x == "port link-mode route" { p.mode = "route".into(); }
        else if let Some(v) = fin("port access vlan ").or_else(|| fin("port trunk pvid vlan ")).or_else(|| fin("port hybrid pvid vlan ")) { p.vlan = v.parse().unwrap_or(1); }
    }
    l
}

/// Commandes pour passer d'un réglage à l'autre. Tout est vérifié ici : rien d'autre ne doit pouvoir partir au switch.
fn commandes(a: &ReglagePort, n: &ReglagePort) -> Res<Vec<String>> {
    if a.itf != n.itf || a.itf.is_empty() || !a.itf.chars().all(|c| c.is_ascii_alphanumeric() || "/-".contains(c)) { return Err(tr("Port inconnu", "Unknown port").into()); }
    let nom = n.nom.trim();
    // « ? » ouvre l'aide du switch au milieu de la ligne.
    if nom.len() > 80 || !nom.chars().all(|c| (' '..='~').contains(&c) && c != '?') { return Err(tr("Nom du port : 80 caractères au plus, sans accent ni « ? »", "Port name: at most 80 characters, no accents or \"?\"").into()); }
    if !(1..=4094).contains(&n.vlan) { return Err(tr("Le VLAN va de 1 à 4094", "The VLAN goes from 1 to 4094").into()); }
    if !matches!(n.vitesse.as_str(), "auto" | "10" | "100" | "1000") && n.vitesse != a.vitesse || !matches!(n.duplex.as_str(), "auto" | "full" | "half") && n.duplex != a.duplex { return Err(tr("Vitesse inconnue", "Unknown speed").into()); }
    let mut l = vec![];
    // Entrer dans un VLAN qui n'existe pas le crée.
    if n.vlan != a.vlan {
        if a.mode != "access" { return Err(tr("Ce port porte plusieurs VLAN : l'app ne le change pas", "This port carries several VLANs: the app does not change it").into()); }
        if n.vlan > 1 { l.extend([format!("vlan {}", n.vlan), "quit".into()]); }
    }
    l.push(format!("interface {}", a.itf));
    if nom != a.nom { l.push(if nom.is_empty() { "undo description".into() } else { format!("description {nom}") }); }
    if n.duplex != a.duplex { l.push(format!("duplex {}", n.duplex)); }
    if n.vitesse != a.vitesse { l.push(format!("speed {}", n.vitesse)); }
    if n.vlan != a.vlan { l.push(if n.vlan == 1 { "undo port access vlan".into() } else { format!("port access vlan {}", n.vlan) }); }
    if n.allume != a.allume { l.push(if n.allume { "undo shutdown" } else { "shutdown" }.into()); }
    Ok(l)
}

#[cfg(test)]
pub mod essais {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Faux switch 3Com en Telnet : compte « gerant » / « essai », pages, journal et questions comme le vrai. Rend son port et les commandes reçues.
    pub fn faux() -> (u16, Arc<Mutex<Vec<String>>>) {
        let e = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (port, recu) = (e.local_addr().unwrap().port(), Arc::new(Mutex::new(vec![])));
        let r = recu.clone();
        thread::spawn(move || for s in e.incoming() { let (Ok(s), r) = (s, r.clone()) else { continue }; thread::spawn(move || servir(s, r)); });
        (port, recu)
    }

    fn ligne(s: &mut TcpStream, n: &mut Negociation) -> Option<String> {
        let (mut l, mut o) = (vec![], [0u8]);
        loop {
            if s.read(&mut o).ok()? == 0 { return None; }
            for b in n.lire(&o).0 { match b { b'\n' => return Some(String::from_utf8_lossy(&l).into()), b'\r' => {} b => l.push(b) } }
        }
    }

    fn servir(mut s: TcpStream, recu: Arc<Mutex<Vec<String>>>) -> Option<()> {
        let mut n = Negociation::default();
        let mut dire = { let mut s = s.try_clone().ok()?; move |t: &str| s.write_all(t.replace('\n', "\r\n").as_bytes()).ok() };
        s.write_all(&[255, 251, 1, 255, 251, 3, 255, 253, 24]).ok()?;
        dire("\nLogin authentication\n\nUsername:")?;
        let u = ligne(&mut s, &mut n)?;
        dire(&format!("{u}\nPassword:"))?;
        if (u.as_str(), ligne(&mut s, &mut n)?.as_str()) != ("gerant", "essai") { dire("\nLogin failed!\n\nUsername:")?; ligne(&mut s, &mut n)?; return None; }
        dire("\n<Baie>\n%Apr 13 06:20:39:123 2000 Baie SHELL/5/LOGIN:- 1 - gerant(127.0.0.1) in unit1 login")?;
        let mut vue = "<Baie>".to_string();
        loop {
            let c = ligne(&mut s, &mut n)?;
            if !c.is_empty() { recu.lock().unwrap().push(c.clone()); }
            dire(&format!("{c}\n"))?;
            match c.as_str() {
                "" => {}
                "system-view" => { vue = "[Baie]".into(); dire("System View: return to User View with Ctrl+Z.\n")?; }
                "return" => vue = "<Baie>".into(),
                "quit" => vue = "[Baie]".into(),
                "display current-configuration interface" => {
                    let deja = recu.lock().unwrap().iter().any(|c| c == "shutdown");
                    dire("#\ninterface Vlan-interface1\n ip address 10.0.0.2 255.255.255.0\n#\ninterface Ethernet1/0/1\n description Salon\n speed 100\n duplex full\n port access vlan 20\n#\n  ---- More ----")?;
                    let mut o = [0u8]; s.read_exact(&mut o).ok()?; assert_eq!(o[0], b' ');
                    dire(&format!("\u{1b}[42D                                          \u{1b}[42Dinterface Ethernet1/0/2\n stp edged-port enable\n{}#\ninterface GigabitEthernet1/0/25\n port link-type trunk\n port trunk pvid vlan 5\n#\ninterface NULL0\n#\nreturn\n", if deja { " shutdown\n" } else { "" }))?;
                }
                "display arp" => dire("IP Address       MAC Address     VLAN ID  Port Name / AL ID      Aging     Type\n127.0.0.1        0200-0000-0001  1        Ethernet1/0/1  20        D\n\n---   1 entries found   ---\n")?,
                "speed 1000" => dire("       ^\n % Wrong parameter found at '^' position.\n")?,
                "save" => {
                    dire("The configuration will be written to the device.\nAre you sure?[Y/N]")?;
                    if ligne(&mut s, &mut n)? != "y" { return None; }
                    dire("y\nPlease input the file name(*.cfg)(To leave the existing filename\nunchanged press the enter key):")?;
                    if !ligne(&mut s, &mut n)?.is_empty() { return None; }
                    dire("\nNow saving current configuration to the device.\nSaving configuration. Please wait...\n............\nUnit1 save configuration flash:/3com.cfg successfully\n")?;
                }
                "reboot" => {
                    dire("Start to check configuration with next startup configuration file, please\nwait......\nThis command will reboot the device. Current configuration may be lost in next startup if you continue. Continue? [Y/N]")?;
                    let r = ligne(&mut s, &mut n)?;
                    recu.lock().unwrap().push(r);
                    return None;
                }
                c if c.starts_with("interface ") => vue = format!("[Baie-{}]", &c[10..]),
                c if c.starts_with("vlan ") => vue = format!("[Baie-vlan{}]", &c[5..]),
                _ => {}
            }
            dire(&vue)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Port fermé : SSH échoue tout de suite, comme sur un switch sans clé.
    const FERME: u16 = 1;

    #[test]
    fn telnet_apres_ssh() {
        let (port, recu) = essais::faux();
        let x = ouvrir("127.0.0.1", (FERME, port), "gerant", "faux", None).err().unwrap();
        assert!(mdp_refuse(&x), "{x}");
        let x = ouvrir("127.0.0.1", (FERME, FERME), "gerant", "essai", None).err().unwrap();
        assert!(!mdp_refuse(&x) && x.contains("SSH") && x.contains("Telnet"), "{x}");
        assert!(ouvrir("127.0.0.1", (FERME, port), "gerant\nreboot", "essai", None).is_err());
        let mut c = ouvrir("127.0.0.1", (FERME, port), "gerant", "essai", None).unwrap();
        assert_eq!((c.proto, c.nom.as_str()), ("Telnet", "Baie"));
        let l = c.ports().unwrap();
        assert_eq!(l.iter().map(|p| (p.itf.as_str(), p.nom.as_str(), p.allume, p.vitesse.as_str(), p.duplex.as_str(), p.vlan, p.mode.as_str())).collect::<Vec<_>>(),
            [("Ethernet1/0/1", "Salon", true, "100", "full", 20, "access"), ("Ethernet1/0/2", "", true, "auto", "auto", 1, "access"), ("GigabitEthernet1/0/25", "", true, "auto", "auto", 5, "trunk")]);
        assert_eq!(c.port_de("127.0.0.1").as_deref(), Some("E1/0/1"));
        recu.lock().unwrap().clear();
        c.regler(&l[1], &ReglagePort { nom: "Bureau <2>".into(), vlan: 30, allume: false, ..l[1].clone() }).unwrap();
        c.enregistrer().unwrap();
        assert_eq!(*recu.lock().unwrap(), ["system-view", "vlan 30", "quit", "interface Ethernet1/0/2", "description Bureau <2>", "port access vlan 30", "shutdown", "return", "save"]);
        let x = c.regler(&l[1], &ReglagePort { vitesse: "1000".into(), ..l[1].clone() }).unwrap_err();
        assert!(x.contains("speed 1000") && x.contains("Wrong parameter"), "{x}");
        // Après un refus, la ligne de commande est revenue à son point de départ.
        assert_eq!(recu.lock().unwrap().last().unwrap(), "return");
        c.redemarrer().unwrap();
        assert_eq!(recu.lock().unwrap().last().unwrap(), "y");
    }

    #[test]
    fn rien_de_dangereux() {
        let a = ReglagePort { itf: "Ethernet1/0/2".into(), allume: true, vitesse: "auto".into(), duplex: "auto".into(), vlan: 1, mode: "access".into(), ..Default::default() };
        assert_eq!(commandes(&a, &a).unwrap(), ["interface Ethernet1/0/2"]);
        for n in [ReglagePort { nom: "a\nreboot".into(), ..a.clone() }, ReglagePort { nom: "quoi ?".into(), ..a.clone() }, ReglagePort { nom: "été".into(), ..a.clone() }, ReglagePort { vlan: 0, ..a.clone() }, ReglagePort { vlan: 4095, ..a.clone() }, ReglagePort { vitesse: "100\nreboot".into(), ..a.clone() }, ReglagePort { itf: "Ethernet1/0/3".into(), ..a.clone() }] { assert!(commandes(&a, &n).is_err(), "{n:?}"); }
        let t = ReglagePort { mode: "trunk".into(), ..a.clone() };
        assert!(commandes(&t, &ReglagePort { vlan: 2, ..t.clone() }).is_err());
        assert_eq!(commandes(&ReglagePort { vlan: 9, nom: "x".into(), ..a.clone() }, &a).unwrap(), ["interface Ethernet1/0/2", "undo description", "undo port access vlan"]);
        assert_eq!((court("GigabitEthernet1/0/26 (Box)"), court("GE1/0/26"), court("Ten-GigabitEthernet1/1/1")), ("G1/0/26".into(), "G1/0/26".into(), "X1/1/1".into()));
        assert_eq!(plainte("%Apr 13 06:20:39:123 2000 3COM L2INF/5/PORT LINK STATUS CHANGE"), None);
    }
}
