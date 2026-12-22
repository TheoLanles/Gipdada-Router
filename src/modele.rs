//! Types communs à tous les routeurs.
use crate::langue::{f, tr};
use serde_json::Value;

pub type Res<T> = Result<T, String>;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Client {
    pub nom: String,
    pub ip: String,
    pub mac: String,
    pub lien: String,
    pub signal: Option<i64>,
    pub bloque: bool,
    pub actif: bool,
    /// Lignes supplémentaires pour la fiche de l'appareil.
    pub details: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Radio {
    pub id: String,
    pub bande: String,
    pub ssid: String,
    pub canal: u32,
    pub auto: bool,
    pub largeur: String,
    pub canaux: Vec<u32>,
    pub active: bool,
    /// Le nom du réseau n'est pas diffusé.
    pub cachee: bool,
    /// Clé Wi-Fi, None si elle n'a pas été lue. Jamais écrite sur le disque.
    #[serde(skip)]
    pub cle: Option<Secret>,
}

/// Texte qu'aucun affichage de débogage ne montre.
#[derive(Clone, Default, PartialEq)]
pub struct Secret(pub String);
impl std::fmt::Debug for Secret { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("•••") } }

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Regle {
    pub id: String,
    pub description: String,
    pub origine: String,
    pub protocole: String,
    pub port_ext: String,
    pub dest: String,
    pub active: bool,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Parefeu {
    pub niveau4: String,
    pub niveau6: String,
    pub ping4: bool,
    pub ping6: bool,
    pub upnp: bool,
    pub dmz: Option<String>,
    /// L'UPnP n'existe pas sur cet appareil.
    pub sans_upnp: bool,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Reservation { pub mac: String, pub ip: String }

#[derive(Clone, Debug, Default)]
pub struct NouvelleRegle { pub nom: String, pub proto: String, pub ext: String, pub int: String, pub ip: String }

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Etat {
    /// C'est ce routeur qui gère Internet et les adresses de la maison (OpenWrt : faux en réplique).
    pub principal: bool,
    pub parefeu: Option<Parefeu>,
    pub reservations: Vec<Reservation>,
    pub plage_dhcp: String,
    pub infos: Vec<(String, String)>,
    pub clients: Vec<Client>,
    pub radios: Vec<Radio>,
    pub regles: Vec<Regle>,
    /// None = réglage non disponible sur cet appareil.
    pub wifi: Option<bool>,
    pub invite: Option<bool>,
    pub avertissements: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum Action {
    Wifi(bool),
    Invite(bool),
    /// None = canal automatique.
    Canal(String, Option<u32>),
    Radio(String, bool),
    RegleActive(String, bool),
    SupprimerRegle(String),
    AjouterRegle(NouvelleRegle),
    /// (IPv6 ?, niveau)
    Parefeu(bool, String),
    /// (IPv4, IPv6)
    Ping(bool, bool),
    Upnp(bool),
    Dmz(Option<String>),
    Reserver(String, String),
    Liberer(String),
    Reveiller(String),
    Renommer(String, String),
    Bloquer(String, bool),
    Redemarrer,
}

/// Ce que l'interface a le droit de proposer pour un appareil.
#[derive(Clone, Copy, Default)]
pub struct Capacites {
    pub canal: bool,
    pub radio: bool,
    /// Gère les appareils de la maison : noms, blocage, adresses réservées, réveil.
    pub clients: bool,
    pub ports: bool,
    pub parefeu: bool,
    /// Niveaux de protection et ping IPv6, propres à la Livebox.
    pub niveaux: bool,
    /// Pages Appareils et Wi-Fi, redémarrage.
    pub local: bool,
    /// Sait enregistrer le nom d'un appareil. Sinon, l'app garde le nom elle-même.
    pub renommer: bool,
}

pub trait Routeur: Send {
    /// Nom d'utilisateur à employer à la prochaine connexion.
    fn utilisateur(&mut self, _: &str) {}
    fn sans_mdp(&self) -> bool { false }
    /// Ce qu'il faut retenir à la place du mot de passe tapé.
    fn jeton(&self) -> Option<String> { None }
    fn connecter(&mut self, mdp: &str) -> Res<()>;
    /// La lecture est découpée : une commande en attente peut passer entre deux étapes.
    fn etapes(&self) -> usize { 1 }
    fn lire_etape(&mut self, n: usize, e: &mut Etat) -> Res<()>;
    fn lire(&mut self) -> Res<Etat> {
        let mut e = Etat::default();
        for n in 0..self.etapes() { self.lire_etape(n, &mut e)?; }
        Ok(e)
    }
    fn agir(&mut self, a: &Action) -> Res<String>;
    /// Après une commande : ne relit que ce qu'elle a pu changer (tout, par défaut).
    fn relire(&mut self, _: &Action, e: &mut Etat) -> Res<()> {
        *e = self.lire()?;
        Ok(())
    }
}

impl Action {
    /// Montre tout de suite le résultat attendu ; la relecture de l'appareil a toujours le dernier mot.
    pub fn anticiper(&self, e: &mut Etat) {
        let clients = |e: &mut Etat, mac: &str, f: &dyn Fn(&mut Client)| e.clients.iter_mut().filter(|c| c.mac == mac).for_each(f);
        match self {
            Action::Wifi(on) => e.wifi = Some(*on),
            Action::Invite(on) => e.invite = Some(*on),
            Action::Canal(id, c) => for r in e.radios.iter_mut().filter(|r| r.id == *id) { r.auto = c.is_none(); r.canal = c.unwrap_or(r.canal); },
            Action::Radio(id, on) => for r in e.radios.iter_mut().filter(|r| r.id == *id) { r.active = *on; },
            Action::RegleActive(id, on) => for r in e.regles.iter_mut().filter(|r| r.id == *id) { r.active = *on; },
            Action::SupprimerRegle(id) => e.regles.retain(|r| r.id != *id),
            Action::AjouterRegle(n) => {
                let id = format!("webui_{}", n.nom.trim());
                if !e.regles.iter().any(|r| r.id == id) {
                    e.regles.push(Regle { id, description: n.nom.trim().into(), origine: "webui".into(), protocole: n.proto.clone(),
                        port_ext: n.ext.trim().into(), dest: format!("{}:{}", n.ip.trim(), n.int.trim()), active: true });
                }
            }
            Action::Parefeu(v6, n) => if let Some(p) = &mut e.parefeu { if *v6 { p.niveau6 = n.clone() } else { p.niveau4 = n.clone() } },
            Action::Ping(a, b) => if let Some(p) = &mut e.parefeu { (p.ping4, p.ping6) = (*a, *b); },
            Action::Upnp(on) => if let Some(p) = &mut e.parefeu { p.upnp = *on; },
            Action::Dmz(ip) => if let Some(p) = &mut e.parefeu { p.dmz = ip.clone(); },
            Action::Reserver(mac, ip) => {
                e.reservations.retain(|r| r.mac != *mac);
                e.reservations.push(Reservation { mac: mac.clone(), ip: ip.clone() });
            }
            Action::Liberer(mac) => e.reservations.retain(|r| r.mac != *mac),
            Action::Renommer(mac, nom) => clients(e, mac, &|c| c.nom = nom.clone()),
            Action::Bloquer(mac, b) => clients(e, mac, &|c| c.bloque = *b),
            Action::Reveiller(_) | Action::Redemarrer => {}
        }
    }

    pub fn titre(&self) -> String {
        match self {
            Action::Wifi(on) => format!("Wi-Fi {}", if *on { tr("allumé", "on") } else { tr("éteint", "off") }),
            Action::Invite(on) => f!("Wi-Fi invité {}" => "Guest Wi-Fi {}", if *on { tr("allumé", "on") } else { tr("éteint", "off") }),
            Action::Canal(_, Some(c)) => f!("Canal {c}" => "Channel {c}"),
            Action::Canal(_, None) => tr("Canal automatique", "Automatic channel").into(),
            Action::Radio(..) => tr("Bande Wi-Fi", "Wi-Fi band").into(),
            Action::RegleActive(id, _) => f!("Règle {id}" => "Rule {id}"),
            Action::SupprimerRegle(id) => f!("Suppression de {id}" => "Deleting {id}"),
            Action::AjouterRegle(n) => f!("Ajout de {}" => "Adding {}", n.nom.trim()),
            Action::Parefeu(v6, _) => f!("Pare-feu {}" => "Firewall {}", if *v6 { "IPv6" } else { "IPv4" }),
            Action::Ping(..) => tr("Réponse au ping", "Ping answer").into(),
            Action::Upnp(_) => "UPnP".into(),
            Action::Dmz(_) => "DMZ".into(),
            Action::Reserver(_, ip) => f!("Réservation de {ip}" => "Reserving {ip}"),
            Action::Liberer(mac) => f!("Réservation supprimée ({mac})" => "Reservation deleted ({mac})"),
            Action::Renommer(_, nom) => f!("Renommage en « {nom} »" => "Renaming to \"{nom}\""),
            Action::Bloquer(mac, b) => f!("{} de {mac}" => "{} {mac}", if *b { tr("Blocage", "Blocking") } else { tr("Déblocage", "Unblocking") }),
            Action::Reveiller(mac) => f!("Réveil de {mac}" => "Waking {mac}"),
            Action::Redemarrer => tr("Redémarrage", "Restart").into(),
        }
    }
}

pub fn txt(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        autre => autre.to_string(),
    }
}

/// Nombre reçu sous forme de nombre ou de texte.
pub fn nombre(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_f64().map(|f| f as i64))
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()).map(|f| f as i64))
}

/// « 80 » ou « 50000-50050 » → bornes.
pub fn ports(s: &str) -> Option<(u16, u16)> {
    let (a, b) = s.trim().split_once('-').unwrap_or((s.trim(), s.trim()));
    let (a, b) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (a > 0 && a <= b).then_some((a, b))
}

/// Adresse d'un appareil du même réseau que la box, et qui n'est pas la box.
pub fn ip_voisine(s: &str, boite: &str) -> bool {
    let (Ok(i), Ok(b)) = (s.parse::<std::net::Ipv4Addr>(), boite.parse::<std::net::Ipv4Addr>()) else { return false };
    let m = crate::reseau::masque(b);
    let reste = u32::from(i) & !u32::from(m);
    // Ni l'adresse du réseau, ni celle de diffusion.
    crate::reseau::meme(i, b, m) && i != b && reste != 0 && reste != !u32::from(m)
}

impl NouvelleRegle {
    /// Message d'erreur si la règle est invalide ou entre en conflit avec une autre.
    pub fn verifier(&self, regles: &[Regle], boite: &str) -> Option<String> {
        if self.nom.trim().is_empty() { return Some(tr("Donne un nom à la règle", "Give the rule a name").into()); }
        if regles.iter().any(|r| r.origine == "webui" && r.description.eq_ignore_ascii_case(self.nom.trim())) { return Some(tr("Ce nom est déjà pris", "This name is already taken").into()); }
        let Some(e) = ports(&self.ext) else { return Some(tr("Port externe invalide (ex. 8080 ou 5000-5010)", "Invalid external port (e.g. 8080 or 5000-5010)").into()) };
        let Some(i) = ports(&self.int) else { return Some(tr("Port interne invalide", "Invalid internal port").into()) };
        if e.1 - e.0 != i.1 - i.0 { return Some(tr("Les deux plages de ports doivent avoir la même taille", "Both port ranges must have the same size").into()); }
        if !ip_voisine(self.ip.trim(), boite) { return Some(tr("Adresse de destination invalide : elle doit être sur le même réseau que la box", "Invalid destination address: it must be on the same network as the router").into()); }
        regles.iter().find(|r| ports(&r.port_ext).is_some_and(|p| p.0 <= e.1 && e.0 <= p.1)
            && r.protocole.split(',').any(|p| self.proto.contains(p)))
            .map(|r| f!("Port déjà utilisé par « {} »" => "Port already used by \"{}\"", r.description))
    }
}

/// Lettre sans accent, None si elle n'en a pas d'équivalent.
fn sans_accent(c: char) -> Option<char> {
    Some(match c.to_lowercase().next()? {
        'à' | 'â' | 'ä' | 'á' | 'ã' => 'a', 'ç' => 'c', 'é' | 'è' | 'ê' | 'ë' => 'e', 'î' | 'ï' | 'í' => 'i', 'ô' | 'ö' | 'ó' | 'õ' => 'o', 'ù' | 'û' | 'ü' | 'ú' => 'u', 'ÿ' => 'y', 'ñ' => 'n',
        _ => return None,
    }).map(|a| if c.is_uppercase() { a.to_ascii_uppercase() } else { a })
}

/// « Caméra Jardin d'été » → « Camera-Jardin-d-ete » : OpenWrt n'accepte que des noms de machine.
pub fn nom_machine(n: &str) -> String {
    let s: String = n.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { sans_accent(c).unwrap_or('-') }).collect();
    let mut s = s.split('-').filter(|m| !m.is_empty()).collect::<Vec<_>>().join("-");
    s.truncate(63);
    s.trim_end_matches('-').into()
}

pub fn hex(b: &[u8]) -> String { b.iter().map(|o| format!("{o:02x}")).collect() }

/// HMAC (RFC 2104) pour SHA-1 et SHA-256, dont les blocs font 64 octets.
pub fn hmac<D: sha2::Digest>(cle: &[u8], texte: &[u8]) -> Vec<u8> {
    let mut k = if cle.len() > 64 { D::digest(cle).to_vec() } else { cle.to_vec() };
    k.resize(64, 0);
    let masque = |m: u8| k.iter().map(|o| o ^ m).collect::<Vec<u8>>();
    let dedans = D::new().chain_update(masque(0x36)).chain_update(texte).finalize();
    D::new().chain_update(masque(0x5c)).chain_update(dedans).finalize().to_vec()
}

/// Réveil par le réseau, envoyé par ce PC : pour les routeurs qui ne savent pas le faire.
pub fn reveiller(mac: &str) -> Res<()> {
    let m: Vec<u8> = mac.split(':').filter_map(|o| u8::from_str_radix(o, 16).ok()).collect();
    if m.len() != 6 { return Err(tr("Adresse MAC invalide", "Invalid MAC address").into()); }
    let mut p = vec![0xff; 6];
    for _ in 0..16 { p.extend(&m); }
    let s = std::net::UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    s.set_broadcast(true).and_then(|_| s.send_to(&p, "255.255.255.255:9")).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn duree(s: i64) -> String {
    let (j, h, m) = (s / 86400, s % 86400 / 3600, s % 3600 / 60);
    if j > 0 { f!("{j} j {h} h" => "{j} d {h} h") } else { format!("{h} h {m:02} min") }
}

pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(5))
        .timeout(std::time::Duration::from_secs(40))
        .redirects(0)
        .build()
}

/// Faux routeur pour les essais : (verbe, chemin, corps) → (code, réponse).
#[cfg(test)]
pub mod essais {
    use std::io::{BufRead, BufReader, Read, Write};
    pub fn serveur(mut f: impl FnMut(&str, &str, &str) -> (u16, String) + Send + 'static) -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || for s in l.incoming() {
            let mut s = s.unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut ligne = String::new();
            r.read_line(&mut ligne).unwrap();
            let mut n = 0;
            loop {
                let mut h = String::new();
                r.read_line(&mut h).unwrap();
                if h.trim().is_empty() { break; }
                if let Some(v) = h.to_lowercase().strip_prefix("content-length:") { n = v.trim().parse().unwrap(); }
            }
            let mut b = vec![0; n];
            r.read_exact(&mut b).unwrap();
            let mut m = ligne.split(' ');
            let (code, x) = f(m.next().unwrap(), m.next().unwrap(), &String::from_utf8(b).unwrap());
            let _ = write!(s, "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{x}", x.len());
        });
        port
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hmac_de_la_norme() {
        // Exemples 2 des RFC 2202 et 4231.
        assert_eq!(hex(&hmac::<sha1::Sha1>(b"Jefe", b"what do ya want for nothing?")), "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79");
        assert_eq!(hex(&hmac::<sha2::Sha256>(b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }
    #[test]
    fn noms_de_machine() {
        assert_eq!(nom_machine("Caméra Jardin d'été"), "Camera-Jardin-d-ete");
        assert_eq!(nom_machine("  Télé (Salon) !"), "Tele-Salon");
        assert_eq!(nom_machine("Écran-1"), "Ecran-1");
        assert_eq!(nom_machine("日本"), "");
    }
    #[test]
    fn la_cle_wifi_ne_sort_pas() {
        let r = Radio { cle: Some(Secret("tresor".into())), ..Default::default() };
        assert!(!serde_json::to_string(&r).unwrap().contains("tresor") && !format!("{r:?}").contains("tresor"));
    }
    #[test]
    fn validation_des_regles() {
        let existante = Regle { description: "web".into(), origine: "webui".into(), protocole: "TCP".into(), port_ext: "80-90".into(), ..Default::default() };
        let r = |ext: &str, int: &str, proto: &str, ip: &str| NouvelleRegle { nom: "x".into(), proto: proto.into(), ext: ext.into(), int: int.into(), ip: ip.into() }
            .verifier(std::slice::from_ref(&existante), "192.168.1.1");
        assert_eq!(r("8080", "80", "TCP", "192.168.1.9"), None);
        assert_eq!(r("85", "85", "UDP", "192.168.1.9"), None);
        assert!(r("85", "85", "TCP,UDP", "192.168.1.9").is_some());
        assert!(r("0", "80", "TCP", "192.168.1.9").is_some());
        assert!(r("70000", "80", "TCP", "192.168.1.9").is_some());
        assert!(r("100-110", "80", "TCP", "192.168.1.9").is_some());
        assert!(r("8080", "80", "TCP", "192.168.1.1").is_some());
        assert!(r("8080", "80", "TCP", "10.0.0.2").is_some());
    }
}
