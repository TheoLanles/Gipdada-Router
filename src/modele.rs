//! Types communs à tous les routeurs.
use crate::langue::{f, tr};
use serde_json::Value;

pub type Res<T> = Result<T, String>;

/// Ce qu'est un appareil pour le réseau.
#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Role { #[default] Appareil, Decodeur, Repeteur }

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
    /// Adresse MAC du répéteur par lequel il passe. Vide : relié à la box, ou inconnu.
    pub borne: String,
    /// Dit par le routeur ; sinon `role()` le devine.
    pub role: Role,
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
    /// Réglages actuels et valeurs possibles, dans le vocabulaire du routeur. Vides : pas réglable.
    pub puissance: String,
    pub puissances: Vec<String>,
    pub reglage_largeur: String,
    pub largeurs: Vec<String>,
    /// Normes acceptées, en lettres : « b/g/n/ax ». Vide : le routeur ne le dit pas.
    pub normes: String,
    /// Débit théorique le plus haut, en Mb/s. 0 : inconnu.
    pub debit: u32,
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

/// Wi-Fi éteint de `debut` à `fin`, en minutes. `jour` : 1 = lundi. Une fin avant le début tombe le lendemain.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Coupure { pub jour: u8, pub debut: u16, pub fin: u16 }

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Horaires { pub actif: bool, pub coupures: Vec<Coupure> }

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct HoteDns { pub service: String, pub nom: String, pub utilisateur: String, pub etat: String, pub date: String }

/// Nom Internet qui suit l'adresse de la box (No-IP, DynDNS…).
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DynDns { pub actif: bool, pub services: Vec<String>, pub hotes: Vec<HoteDns> }

/// Copie des réglages de la box chez l'opérateur.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Sauvegarde { pub auto: bool, pub date: String }

/// Prise réseau du routeur, avec ce qui y est passé depuis son démarrage.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Prise { pub nom: String, pub branchee: bool, pub vitesse: String, /** Le plus que sache faire la prise, en Mb/s. 0 : inconnu. */ pub max: u32, pub recu: u64, pub envoye: u64, /** Réglages du port, si l'app peut les changer. */ pub reglage: Option<ReglagePort> }

/// Réglages d'un port de switch.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ReglagePort { /** Nom donné par le switch, « Ethernet1/0/3 ». */ pub itf: String, pub nom: String, pub allume: bool, pub vitesse: String, pub duplex: String, pub vlan: u16, /** access, trunk, hybrid ou route. */ pub mode: String, /** Ce PC passe par ce port. */ pub ce_pc: bool }

/// Appel du journal de la box, déjà passé.
#[derive(Clone, Debug, Default)]
pub struct Appel { pub entrant: bool, pub manque: bool, pub nom: String, pub numero: String, pub date: String, /** En secondes. */ pub duree: i64 }

#[derive(Clone, Debug, Default)]
pub struct Ligne { pub nom: String, pub numero: String, pub marche: bool }

/// Appels du plus récent au plus ancien.
#[derive(Clone, Debug, Default)]
pub struct Telephone { pub lignes: Vec<Ligne>, pub appels: Vec<Appel> }

/// Secondes depuis 1970 → « 2013-01-30T11:46:03Z ».
pub fn iso(t: i64) -> String {
    let (j, s) = (t.div_euclid(86400) + 719468, t.rem_euclid(86400));
    let (ere, je) = (j.div_euclid(146097), j.rem_euclid(146097));
    let an = (je - je / 1460 + je / 36524 - je / 146096) / 365;
    let ja = je - (365 * an + an / 4 - an / 100);
    let m = (5 * ja + 2) / 153;
    let mois = if m < 10 { m + 3 } else { m - 9 };
    format!("{:04}-{mois:02}-{:02}T{:02}:{:02}:{:02}Z", an + ere * 400 + (mois <= 2) as i64, ja - (153 * m + 2) / 5 + 1, s / 3600, s % 3600 / 60, s % 60)
}

/// « 1000 » → « 1 Gb/s ».
pub fn debit(n: u32) -> String {
    let t = match n { 0 => return String::new(), n if n >= 1000 => format!("{} Gb/s", (n / 10) as f32 / 100.0), n => return format!("{n} Mb/s") };
    if crate::langue::anglais() { t } else { t.replace('.', ",") }
}

/// Lettres des normes, de la plus ancienne à la plus récente : « bgn », « 5ghz-ax » sans son préfixe, « n,ac »…
pub fn normes(t: &str) -> Vec<&'static str> {
    const L: [&str; 7] = ["a", "b", "g", "n", "ac", "ax", "be"];
    let (mut t, mut l) = (t.to_lowercase(), vec![]);
    while !t.is_empty() {
        let n = L.iter().rev().find(|n| t.starts_with(**n));
        if let Some(n) = n { l.push(*n); }
        t = t.chars().skip(n.map_or(1, |n| n.len())).collect();
    }
    L.into_iter().filter(|n| l.contains(n)).collect()
}

/// Nom commercial de la norme la plus récente. Avant le Wi-Fi 4, il n'y en a pas.
pub fn generation(l: &[&str], bande: &str) -> &'static str {
    match l.last() { Some(&"be") => "Wi-Fi 7", Some(&"ax") if bande.starts_with('6') => "Wi-Fi 6E", Some(&"ax") => "Wi-Fi 6", Some(&"ac") => "Wi-Fi 5", Some(&"n") => "Wi-Fi 4", _ => "" }
}

/// Programme qui tourne sur le routeur. `auto` : lancé à chaque démarrage.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Service { pub nom: String, pub marche: bool, pub auto: bool }

/// Réseau Wi-Fi d'un voisin. `bande` : 2, 5 ou 6.
#[derive(Clone, Debug, Default)]
pub struct Voisin { pub nom: String, pub canal: u32, pub signal: i64, pub bande: u8, pub protege: bool }

#[derive(Clone, Debug, Default)]
pub struct NouveauDns { pub service: String, pub nom: String, pub utilisateur: String, pub mdp: Secret }

/// Logiciel du routeur. Les dates sont déjà écrites pour l'affichage ; vides : inconnues.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct MajRouteur {
    pub version: String,
    /// Version plus récente trouvée. Vide : rien de trouvé, ou pas encore cherché.
    pub nouvelle: String,
    pub notes: String,
    /// Version d'une autre famille, que l'app n'installe pas elle-même.
    pub autre: String,
    /// Date de la dernière mise à jour.
    pub derniere: String,
    /// Le routeur n'a qu'un bouton : il cherche, et installe tout de suite ce qu'il trouve.
    pub directe: bool,
}

/// Réglage simple, dessiné tout seul par l'interface. Ses textes sont dans `reglages.rs`, rangés par identifiant.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Valeur { Oui(bool), Choix(String, Vec<String>), Texte(String), Bouton }

/// `id` : « nom » ou « nom:cible ». `sur` : bande ou réseau concerné, ajouté au nom affiché.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Reglage { pub id: String, pub sur: String, pub valeur: Valeur }

impl Reglage {
    pub fn new(id: impl Into<String>, valeur: Valeur) -> Self { Self { id: id.into(), sur: String::new(), valeur } }
    pub fn sur(self, sur: impl Into<String>) -> Self { Self { sur: sur.into(), ..self } }
}

/// Port d'un appareil ouvert à Internet en IPv6 : rien à rediriger, le pare-feu laisse passer.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Ouverture { pub id: String, pub origine: String, pub nom: String, pub proto: String, pub port: String, pub ip: String, pub active: bool }

/// Règle du pare-feu écrite à la main : laisse passer ou bloque ce qui correspond. Vide : peu importe.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Filtre {
    pub id: String,
    pub nom: String,
    pub active: bool,
    pub autorise: bool,
    /// 4, 6, ou 0 pour les deux.
    pub ip: u8,
    /// « TCP », « UDP », « TCP,UDP », « ICMP »… Vide : tout.
    pub proto: String,
    /// « sortie » (de la maison vers Internet), « entree », « routeur » (d'Internet vers le routeur). Vide : seules les adresses comptent.
    pub sens: String,
    pub source: String,
    pub port_source: String,
    pub dest: String,
    pub port_dest: String,
}

/// Adresse seule ou suivie de « /longueur ». Rend la version d'IP.
fn prefixe(s: &str) -> Option<u8> {
    let (a, n) = s.split_once('/').map_or((s, None), |(a, n)| (a, Some(n)));
    let v6 = a.parse::<std::net::IpAddr>().ok()?.is_ipv6();
    n.is_none_or(|n| n.parse::<u8>().is_ok_and(|n| n <= if v6 { 128 } else { 32 })).then_some(if v6 { 6 } else { 4 })
}

impl Filtre {
    pub fn a_des_ports(&self) -> bool { matches!(self.proto.as_str(), "TCP" | "UDP" | "TCP,UDP") }

    /// Sans espaces autour, et sans port quand le protocole n'en a pas.
    pub fn propre(&self) -> Filtre {
        let p = |s: &str| if self.a_des_ports() { s.trim().to_string() } else { String::new() };
        Filtre { nom: self.nom.trim().into(), source: self.source.trim().into(), dest: self.dest.trim().into(), port_source: p(&self.port_source), port_dest: p(&self.port_dest), ..self.clone() }
    }

    /// Message d'erreur si la règle ne peut pas être créée.
    pub fn verifier(&self, l: &[Filtre]) -> Option<&'static str> {
        let f = self.propre();
        if f.nom.is_empty() { return Some(tr("Donne un nom à la règle", "Give the rule a name")); }
        if f.nom.len() > 40 || !f.nom.chars().all(|c| c.is_ascii_alphanumeric() || " -_".contains(c)) { return Some(tr("Nom : lettres sans accent, chiffres, espaces et tirets, 40 au plus", "Name: unaccented letters, digits, spaces and hyphens, 40 at most")); }
        // Noms que la box ou l'app gardent pour elles.
        if ["ICMP", "ICMPv6", "ESP", "AH", "GRE", "DMZ"].iter().any(|n| n.eq_ignore_ascii_case(&f.nom)) || ["IPV6_", "Blocage ", "Gipdada-Router", "defconf", "Allow-"].iter().any(|d| f.nom.to_lowercase().starts_with(&d.to_lowercase())) { return Some(tr("Ce nom est réservé", "This name is reserved")); }
        if l.iter().any(|x| x.nom.eq_ignore_ascii_case(&f.nom)) { return Some(tr("Ce nom est déjà pris", "This name is already taken")); }
        let versions: Vec<_> = [&f.source, &f.dest].into_iter().filter(|a| !a.is_empty()).map(|a| prefixe(a)).collect();
        if versions.contains(&None) { return Some(tr("Adresse invalide (ex. 192.168.1.20 ou 192.168.1.0/24)", "Invalid address (e.g. 192.168.1.20 or 192.168.1.0/24)")); }
        if versions.iter().any(|v| f.ip != 0 && *v != Some(f.ip)) || versions.windows(2).any(|v| v[0] != v[1]) { return Some(tr("Les adresses ne sont pas de la version d'IP choisie", "The addresses do not match the chosen IP version")); }
        [&f.port_source, &f.port_dest].iter().any(|p| !p.is_empty() && ports(p).is_none()).then_some(tr("Port invalide (ex. 8080 ou 5000-5010)", "Invalid port (e.g. 8080 or 5000-5010)"))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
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
    /// Nom et clé du Wi-Fi invité, quand ils se règlent d'ici. Son identifiant est « invite ».
    pub reseau_invite: Option<Radio>,
    /// Heure à laquelle le Wi-Fi invité s'éteindra tout seul.
    pub invite_fin: String,
    pub horaires: Option<Horaires>,
    pub dyndns: Option<DynDns>,
    pub sauvegarde: Option<Sauvegarde>,
    /// (date, raison), le plus récent d'abord.
    pub redemarrages: Vec<(String, String)>,
    pub voyants: Option<bool>,
    pub maj: Option<MajRouteur>,
    pub reglages: Vec<Reglage>,
    /// None : ce routeur ne gère pas les ouvertures IPv6.
    pub ouvertures: Option<Vec<Ouverture>>,
    /// Règles personnalisées du pare-feu. None : ce routeur n'en a pas, ou l'app ne sait pas les régler.
    pub filtres: Option<Vec<Filtre>>,
    /// Le reste de ce que dit le routeur, montré sur demande.
    pub plus: Vec<(String, String)>,
    /// Avance de l'horloge du routeur sur celle de ce PC, en minutes.
    pub decalage: Option<i64>,
    pub prises: Vec<Prise>,
    pub services: Vec<Service>,
    #[serde(skip)]
    pub voisins: Vec<Voisin>,
    /// Journal du routeur, le plus récent d'abord. Jamais écrit sur le disque.
    #[serde(skip)]
    pub journal: Vec<String>,
    /// Jamais écrit sur le disque : ce sont les appels de la famille.
    #[serde(skip)]
    pub telephone: Option<Telephone>,
    /// Adresses des switchs et des bornes que cette console règle déjà.
    pub geres: Vec<String>,
    pub avertissements: Vec<String>,
}

impl Etat {
    /// Valeur d'une ligne du résumé, vide si le routeur ne la donne pas.
    pub fn info(&self, k: &str) -> &str { self.infos.iter().find(|i| i.0 == k).map_or("", |i| i.1.as_str()) }
}

#[derive(Clone, Debug)]
pub enum Action {
    Wifi(bool),
    Invite(bool),
    /// Allume le Wi-Fi invité pour ce nombre d'heures.
    InviteDuree(u32),
    /// (radios, nouveau nom, nouvelle clé ou None pour garder l'actuelle)
    Reseau(Vec<String>, String, Option<Secret>),
    Cacher(String, bool),
    Horaires(Horaires),
    /// Première et dernière adresse distribuées.
    Plage(String, String),
    DynDns(bool),
    AjouterDns(NouveauDns),
    SupprimerDns(String),
    Sauvegarder,
    /// Efface un appareil hors ligne de la mémoire du routeur.
    Oublier(String),
    /// None = canal automatique.
    Canal(String, Option<u32>),
    Radio(String, bool),
    RegleActive(String, bool),
    SupprimerRegle(String),
    AjouterRegle(NouvelleRegle),
    /// (règle d'avant, ce qu'elle devient)
    ModifierRegle(Regle, NouvelleRegle),
    /// Port IPv6 : (nom, protocole, port, adresse IPv6)
    AjouterOuverture(Ouverture),
    SupprimerOuverture(Ouverture),
    /// Demande s'il existe un logiciel plus récent, sans l'installer.
    ChercherMaj,
    /// Installe cette version. Vide : le routeur cherche lui-même et installe ce qu'il trouve.
    MettreAJour(String),
    /// Change un réglage simple, ou lance un bouton.
    Regler(String, Valeur),
    /// (IPv6 ?, niveau)
    Parefeu(bool, String),
    AjouterFiltre(Filtre),
    SupprimerFiltre(Filtre),
    FiltreActif(Filtre, bool),
    /// (IPv4, IPv6)
    Ping(bool, bool),
    Upnp(bool),
    Dmz(Option<String>),
    Reserver(String, String),
    Liberer(String),
    Reveiller(String),
    Renommer(String, String),
    Bloquer(String, bool),
    /// Coupe un appareil du Wi-Fi ; il peut revenir au bout d'une minute.
    Ejecter(String),
    Puissance(String, String),
    Largeur(String, String),
    Voyants(bool),
    NommerRouteur(String),
    /// (nom, règle POSIX)
    Fuseau(String, String),
    /// (nom, start | stop | restart)
    Service(String, String),
    /// Cherche les réseaux Wi-Fi des voisins.
    Voisins,
    /// Lit le journal du routeur.
    Journal,
    /// Coupe et relance la connexion Internet.
    Reconnecter,
    Redemarrer,
    /// Réglages d'un port de switch : avant, après.
    Port(ReglagePort, ReglagePort),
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
    /// Adresses réservées.
    pub dhcp: bool,
    /// Couper Internet à un appareil.
    pub blocage: bool,
    /// Changer le nom et la clé du Wi-Fi.
    pub reseau: bool,
    pub cacher: bool,
    /// Changer la plage d'adresses distribuées.
    pub plage: bool,
    pub oublier: bool,
    /// Une règle de port peut être coupée sans être supprimée.
    pub couper: bool,
    pub upnp: bool,
    pub dmz: bool,
    pub ping: bool,
    /// Refuser un appareil sur le Wi-Fi de cette borne.
    pub filtre: bool,
    pub ejecter: bool,
    pub voisins: bool,
    pub journal: bool,
    /// Changer le nom du routeur.
    pub nommer: bool,
    pub reconnecter: bool,
    /// Rien à régler ni à redémarrer : l'app regarde seulement.
    pub lecture: bool,
}

pub trait Routeur: Send {
    /// Change une règle de port. Par défaut : l'ancienne est supprimée et la nouvelle créée. Si la nouvelle est refusée, l'ancienne est remise.
    fn modifier_regle(&mut self, avant: &Regle, n: &NouvelleRegle) -> Res<String> {
        self.agir(&Action::SupprimerRegle(avant.id.clone()))?;
        let mut pose = n.clone();
        let mut r = self.agir(&Action::AjouterRegle(n.clone()));
        if let Err(x) = &r {
            pose = NouvelleRegle::de(avant);
            r = Err(match self.agir(&Action::AjouterRegle(pose.clone())) {
                Ok(_) => f!("{x}. L'ancienne règle a été remise" => "{x}. The old rule was put back"),
                Err(y) => return Err(f!("{x}. L'ancienne règle n'a pas pu être remise non plus ({y}) : recrée-la à la main" => "{x}. The old rule could not be put back either ({y}): create it again by hand")),
            });
        }
        // Une règle coupée ne doit pas ouvrir le port parce qu'on l'a modifiée.
        if !avant.active {
            let l = self.lire()?.regles;
            for x in l.iter().filter(|x| x.active && x.port_ext == pose.ext.trim() && x.dest == format!("{}:{}", pose.ip.trim(), pose.int.trim())) { self.agir(&Action::RegleActive(x.id.clone(), false))?; }
        }
        r.map(|_| tr("Règle modifiée", "Rule changed").into())
    }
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
    /// Prises réseau seules, pour suivre leur débit en direct. Vide : le routeur ne les donne pas.
    fn lire_prises(&mut self) -> Res<Vec<Prise>> { Ok(vec![]) }
    fn agir(&mut self, a: &Action) -> Res<String>;
    /// Après une commande : ne relit que ce qu'elle a pu changer (tout, par défaut).
    fn relire(&mut self, _: &Action, e: &mut Etat) -> Res<()> {
        *e = self.lire()?;
        Ok(())
    }
}

impl Action {
    /// La réponse du routeur dit quelque chose d'utile : elle s'affiche à la place de « fait ».
    pub fn bavarde(&self) -> bool { matches!(self, Action::ChercherMaj | Action::MettreAJour(_) | Action::Port(..) | Action::Regler(_, Valeur::Bouton)) }

    /// Mot à taper pour confirmer ce qui coupe Internet et le téléphone un bon moment.
    pub fn mot(&self) -> Option<&'static str> {
        match self {
            Action::Redemarrer => Some(tr("REDEMARRER", "RESTART")),
            Action::MettreAJour(_) => Some(tr("INSTALLER", "INSTALL")),
            Action::Regler(id, _) if id == "restaurer" => Some(tr("RESTAURER", "RESTORE")),
            _ => None,
        }
    }

    /// Montre tout de suite le résultat attendu ; la relecture de l'appareil a toujours le dernier mot.
    pub fn anticiper(&self, e: &mut Etat) {
        let clients = |e: &mut Etat, mac: &str, f: &dyn Fn(&mut Client)| e.clients.iter_mut().filter(|c| c.mac == mac).for_each(f);
        match self {
            Action::Wifi(on) => e.wifi = Some(*on),
            Action::Invite(on) => { e.invite = Some(*on); e.invite_fin.clear(); }
            Action::InviteDuree(_) => e.invite = Some(true),
            Action::Reseau(ids, nom, cle) => for r in e.radios.iter_mut().chain(&mut e.reseau_invite).filter(|r| ids.contains(&r.id)) { r.ssid = nom.clone(); if cle.is_some() { r.cle = cle.clone(); } },
            Action::Cacher(id, oui) => for r in e.radios.iter_mut().filter(|r| r.id == *id) { r.cachee = *oui; },
            Action::Horaires(h) => e.horaires = Some(h.clone()),
            Action::Plage(a, b) => e.plage_dhcp = format!("{a} à {b}"),
            Action::DynDns(on) => if let Some(d) = &mut e.dyndns { d.actif = *on; },
            Action::AjouterDns(n) => if let Some(d) = &mut e.dyndns { d.hotes.push(HoteDns { service: n.service.clone(), nom: n.nom.clone(), utilisateur: n.utilisateur.clone(), ..Default::default() }); },
            Action::SupprimerDns(n) => if let Some(d) = &mut e.dyndns { d.hotes.retain(|h| h.nom != *n); },
            Action::Oublier(mac) => e.clients.retain(|c| c.mac != *mac),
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
            Action::ModifierRegle(avant, n) => for r in e.regles.iter_mut().filter(|r| r.id == avant.id) {
                (r.description, r.protocole, r.port_ext, r.dest) = (n.nom.trim().into(), n.proto.clone(), n.ext.trim().into(), format!("{}:{}", n.ip.trim(), n.int.trim()));
            },
            Action::SupprimerOuverture(o) => if let Some(l) = &mut e.ouvertures { l.retain(|x| x.id != o.id); },
            Action::SupprimerFiltre(f) => if let Some(l) = &mut e.filtres { l.retain(|x| x != f); },
            Action::FiltreActif(f, on) => for x in e.filtres.iter_mut().flatten().filter(|x| *x == f) { x.active = *on; },
            Action::Regler(id, v) if *v != Valeur::Bouton => for r in e.reglages.iter_mut().filter(|r| r.id == *id) { r.valeur = v.clone(); },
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
            Action::Ejecter(mac) => clients(e, mac, &|c| c.actif = false),
            Action::Puissance(id, v) => for r in e.radios.iter_mut().filter(|r| r.id == *id) { r.puissance = v.clone(); },
            Action::Largeur(id, v) => for r in e.radios.iter_mut().filter(|r| r.id == *id) { r.reglage_largeur = v.clone(); },
            Action::Voyants(on) => e.voyants = Some(*on),
            Action::Port(a, n) => for p in e.prises.iter_mut().filter(|p| p.reglage.as_ref().is_some_and(|r| r.itf == a.itf)) { p.reglage = Some(n.clone()); },
            Action::Service(n, quoi) => for s in e.services.iter_mut().filter(|s| s.nom == *n) { s.marche = quoi != "stop"; },
            Action::Reveiller(_) | Action::Redemarrer | Action::Sauvegarder | Action::NommerRouteur(_) | Action::Fuseau(..) | Action::Voisins | Action::Journal | Action::Reconnecter | Action::ChercherMaj | Action::MettreAJour(_) | Action::Regler(..) | Action::AjouterOuverture(_) | Action::AjouterFiltre(_) => {}
        }
    }

    pub fn titre(&self) -> String {
        match self {
            Action::Wifi(on) => format!("Wi-Fi {}", if *on { tr("allumé", "on") } else { tr("éteint", "off") }),
            Action::Invite(on) => f!("Wi-Fi invité {}" => "Guest Wi-Fi {}", if *on { tr("allumé", "on") } else { tr("éteint", "off") }),
            Action::InviteDuree(h) => f!("Wi-Fi invité pendant {h} h" => "Guest Wi-Fi for {h} h"),
            Action::Reseau(_, nom, _) => f!("Réseau Wi-Fi « {nom} »" => "Wi-Fi network \"{nom}\""),
            Action::Cacher(_, oui) => if *oui { tr("Nom du Wi-Fi caché", "Wi-Fi name hidden") } else { tr("Nom du Wi-Fi visible", "Wi-Fi name visible") }.into(),
            Action::Horaires(_) => tr("Horaires du Wi-Fi", "Wi-Fi schedule").into(),
            Action::Plage(a, b) => f!("Adresses distribuées {a} à {b}" => "Addresses handed out {a} to {b}"),
            Action::DynDns(_) => tr("Nom Internet (DynDNS)", "Internet name (DynDNS)").into(),
            Action::AjouterDns(n) => f!("Ajout de {}" => "Adding {}", n.nom),
            Action::SupprimerDns(n) => f!("Suppression de {n}" => "Deleting {n}"),
            Action::Sauvegarder => tr("Sauvegarde des réglages", "Settings backup").into(),
            Action::Oublier(mac) => f!("Oubli de {mac}" => "Forgetting {mac}"),
            Action::Canal(_, Some(c)) => f!("Canal {c}" => "Channel {c}"),
            Action::Canal(_, None) => tr("Canal automatique", "Automatic channel").into(),
            Action::Radio(..) => tr("Bande Wi-Fi", "Wi-Fi band").into(),
            Action::RegleActive(id, _) => f!("Règle {id}" => "Rule {id}"),
            Action::SupprimerRegle(id) => f!("Suppression de {id}" => "Deleting {id}"),
            Action::AjouterRegle(n) => f!("Ajout de {}" => "Adding {}", n.nom.trim()),
            Action::ModifierRegle(r, _) => f!("Modification de « {} »" => "Changing \"{}\"", r.description),
            Action::AjouterOuverture(o) => f!("Ouverture IPv6 de {}" => "IPv6 opening for {}", o.nom.trim()),
            Action::SupprimerOuverture(o) => f!("Fermeture IPv6 de {}" => "Closing IPv6 {}", o.nom),
            Action::ChercherMaj => tr("Recherche de mise à jour", "Looking for an update").into(),
            Action::MettreAJour(v) => if v.is_empty() { tr("Mise à jour du routeur", "Router update").into() } else { f!("Mise à jour vers {v}" => "Update to {v}") },
            Action::Regler(id, _) => crate::reglages::fiche(id).nom.into(),
            Action::Parefeu(v6, _) => f!("Pare-feu {}" => "Firewall {}", if *v6 { "IPv6" } else { "IPv4" }),
            Action::AjouterFiltre(x) => f!("Règle de pare-feu « {} »" => "Firewall rule \"{}\"", x.nom.trim()),
            Action::SupprimerFiltre(x) => f!("Suppression de la règle « {} »" => "Deleting the rule \"{}\"", x.nom),
            Action::FiltreActif(x, on) => f!("Règle « {} » {}" => "Rule \"{}\" {}", x.nom, if *on { tr("activée", "enabled") } else { tr("désactivée", "disabled") }),
            Action::Ping(..) => tr("Réponse au ping", "Ping answer").into(),
            Action::Upnp(_) => "UPnP".into(),
            Action::Dmz(_) => "DMZ".into(),
            Action::Reserver(_, ip) => f!("Réservation de {ip}" => "Reserving {ip}"),
            Action::Liberer(mac) => f!("Réservation supprimée ({mac})" => "Reservation deleted ({mac})"),
            Action::Renommer(_, nom) => f!("Renommage en « {nom} »" => "Renaming to \"{nom}\""),
            Action::Bloquer(mac, b) => f!("{} de {mac}" => "{} {mac}", if *b { tr("Blocage", "Blocking") } else { tr("Déblocage", "Unblocking") }),
            Action::Reveiller(mac) => f!("Réveil de {mac}" => "Waking {mac}"),
            Action::Ejecter(mac) => f!("Coupure du Wi-Fi de {mac}" => "Disconnecting {mac} from the Wi-Fi"),
            Action::Puissance(..) => tr("Puissance du Wi-Fi", "Wi-Fi power").into(),
            Action::Largeur(..) => tr("Largeur du canal", "Channel width").into(),
            Action::Voyants(on) => if *on { tr("Voyants allumés", "Lights on") } else { tr("Voyants éteints", "Lights off") }.into(),
            Action::NommerRouteur(n) => f!("Nom du routeur : {n}" => "Router name: {n}"),
            Action::Fuseau(z, _) => f!("Fuseau horaire {z}" => "Time zone {z}"),
            Action::Service(n, quoi) => f!("{} de {n}" => "{} {n}", match quoi.as_str() { "stop" => tr("Arrêt", "Stopping"), "start" => tr("Démarrage", "Starting"), _ => tr("Relance", "Restarting") }),
            Action::Voisins => tr("Recherche des réseaux voisins", "Looking for nearby networks").into(),
            Action::Journal => tr("Lecture du journal du routeur", "Reading the router's log").into(),
            Action::Reconnecter => tr("Nouvelle connexion à Internet", "Internet reconnection").into(),
            Action::Redemarrer => tr("Redémarrage", "Restart").into(),
            Action::Port(a, _) => f!("Réglage du port {}" => "Settings of port {}", a.itf),
        }
    }
}

#[link(name = "kernel32")]
extern "system" { fn GetSystemTimeAsFileTime(t: *mut u64); fn FileTimeToLocalFileTime(t: *const u64, l: *mut u64) -> i32; fn GetDynamicTimeZoneInformation(z: *mut [u16; 216]) -> u32; }

/// Heure affichée par ce PC, en secondes depuis 1970.
pub fn heure_locale() -> i64 {
    let (mut t, mut l) = (0u64, 0u64);
    unsafe { GetSystemTimeAsFileTime(&mut t); FileTimeToLocalFileTime(&t, &mut l); }
    (l / 10_000_000) as i64 - 11_644_473_600
}

/// Fuseau de ce PC sous le nom et la règle qu'attend un routeur sous Linux, pour les plus courants.
pub fn fuseau() -> Option<(&'static str, &'static str)> {
    let mut z = [0u16; 216];
    unsafe { GetDynamicTimeZoneInformation(&mut z) };
    // Le nom Windows du fuseau suit deux noms de 32 lettres, deux dates et trois décalages.
    let nom: Vec<u16> = z[86..214].iter().copied().take_while(|c| *c != 0).collect();
    const EUROPE: &str = "CET-1CEST,M3.5.0,M10.5.0/3";
    Some(match String::from_utf16_lossy(&nom).as_str() {
        "Romance Standard Time" => ("Europe/Paris", EUROPE), "W. Europe Standard Time" => ("Europe/Berlin", EUROPE), "Central Europe Standard Time" => ("Europe/Budapest", EUROPE), "Central European Standard Time" => ("Europe/Warsaw", EUROPE),
        "GMT Standard Time" => ("Europe/London", "GMT0BST,M3.5.0/1,M10.5.0"), "Eastern Standard Time" => ("America/New York", "EST5EDT,M3.2.0,M11.1.0"), "Central Standard Time" => ("America/Chicago", "CST6CDT,M3.2.0,M11.1.0"),
        "Mountain Standard Time" => ("America/Denver", "MST7MDT,M3.2.0,M11.1.0"), "Pacific Standard Time" => ("America/Los Angeles", "PST8PDT,M3.2.0,M11.1.0"), "UTC" => ("UTC", "UTC0"),
        _ => return None,
    })
}

/// Parmi 1, 6 et 11 (les seuls canaux 2,4 GHz qui ne se recouvrent pas), celui où les voisins gênent le moins.
pub fn canal_calme(l: &[Voisin]) -> u32 {
    let gene = |c: u32| l.iter().filter(|v| v.bande == 2 && v.canal.abs_diff(c) < 5).map(|v| (v.signal + 95).max(0)).sum::<i64>();
    [1, 6, 11].into_iter().min_by_key(|c| gene(*c)).unwrap_or(1)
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
    /// Les mêmes champs qu'une règle déjà là.
    pub fn de(r: &Regle) -> Self {
        let (ip, int) = r.dest.rsplit_once(':').unwrap_or((&r.dest, &r.port_ext));
        let proto = if r.protocole.contains("TCP") && r.protocole.contains("UDP") { "TCP,UDP" } else { &r.protocole };
        Self { nom: r.description.clone(), proto: proto.into(), ext: r.port_ext.clone(), int: int.into(), ip: ip.into() }
    }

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

/// Date et heure de ce PC, écrites comme les autres dates de l'app.
pub fn maintenant() -> String { crate::livebox::date(&Value::String(iso(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)))) }

/// Secondes depuis 1970 → date affichée, à l'heure de ce PC.
pub fn jour(t: i64) -> String { crate::livebox::date(&Value::String(iso(t))) }

/// Enregistre un fichier venu du routeur dans Téléchargements, sans jamais en écraser un autre. Renvoie son chemin.
pub fn telecharger(nom: &str, contenu: &[u8]) -> Res<String> {
    let d = std::env::var_os("RESEAU_TELECHARGEMENTS").map(std::path::PathBuf::from).or_else(|| Some(std::path::PathBuf::from(std::env::var_os("USERPROFILE")?).join("Downloads"))).ok_or(tr("Dossier Téléchargements introuvable", "Downloads folder not found"))?;
    let (base, fin) = nom.split_once('.').unwrap_or((nom, "bin"));
    let base: String = base.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let jour = maintenant().chars().map(|c| match c { '/' | ':' => '-', ' ' => '_', c => c }).collect::<String>();
    for n in 0..50 {
        let f = d.join(if n == 0 { format!("{base}-{jour}.{fin}") } else { format!("{base}-{jour}-{n}.{fin}") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&f) {
            Ok(mut s) => { std::io::Write::write_all(&mut s, contenu).map_err(|e| e.to_string())?; return Ok(f.display().to_string()); }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(f!("Fichier non enregistré : {e}" => "File not saved: {e}")),
        }
    }
    Err(tr("Fichier non enregistré", "File not saved").into())
}

/// Bornes d'une plage écrite « a à b ».
pub fn bornes(plage: &str) -> Option<(String, String)> { plage.split_once(" à ").filter(|(a, b)| !a.is_empty() && !b.is_empty()).map(|(a, b)| (a.into(), b.into())) }

/// Message d'erreur si la plage d'adresses ne va pas avec la box.
pub fn verifier_plage(a: &str, b: &str, boite: &str) -> Option<&'static str> {
    if !ip_voisine(a, boite) || !ip_voisine(b, boite) { return Some(tr("Les deux adresses doivent être sur le même réseau que la box", "Both addresses must be on the same network as the router")); }
    let n = |s: &str| s.parse::<std::net::Ipv4Addr>().map_or(0, u32::from);
    if n(a) >= n(b) { return Some(tr("La première adresse doit être avant la dernière", "The first address must come before the last one")); }
    (n(a)..=n(b)).contains(&n(boite)).then_some(tr("La plage ne doit pas contenir l'adresse de la box", "The range must not contain the router's address"))
}

/// Message d'erreur si le nom ou la clé n'est pas permis par le Wi-Fi.
pub fn verifier_reseau(nom: &str, cle: Option<&str>) -> Option<&'static str> {
    if nom.trim().is_empty() || nom.len() > 32 { return Some(tr("Le nom doit faire de 1 à 32 caractères (un accent compte double)", "The name must have 1 to 32 characters (an accent counts twice)")); }
    if nom != nom.trim() || nom.chars().any(char::is_control) { return Some(tr("Le nom ne doit pas commencer ni finir par une espace", "The name must not start or end with a space")); }
    cle.is_some_and(|c| !(8..=63).contains(&c.len()) || !c.bytes().all(|b| (32..127).contains(&b))).then_some(tr("Le mot de passe doit faire de 8 à 63 caractères, sans accent", "The password must have 8 to 63 characters, without accents"))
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
    fn canal_le_plus_calme() {
        let v = |canal, signal| Voisin { canal, signal, bande: 2, ..Default::default() };
        assert_eq!(canal_calme(&[v(1, -40), v(6, -80), v(11, -50)]), 6);
        assert_eq!(canal_calme(&[v(3, -40), v(11, -70), Voisin { canal: 100, bande: 5, signal: -20, ..Default::default() }]), 11);
        assert_eq!(canal_calme(&[]), 1);
    }
    #[test]
    fn heure_du_pc() {
        let utc = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        assert!((heure_locale() - utc).abs() <= 14 * 3600 + 5);
    }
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
    fn plages_et_reseaux() {
        assert_eq!(bornes("192.168.1.10 à 192.168.1.200"), Some(("192.168.1.10".into(), "192.168.1.200".into())));
        assert_eq!(bornes(""), None);
        let p = |a: &str, b: &str| verifier_plage(a, b, "192.168.1.1").is_none();
        assert!(p("192.168.1.10", "192.168.1.200") && !p("192.168.1.200", "192.168.1.10") && !p("192.168.2.10", "192.168.2.20") && !p("192.168.1.0", "192.168.1.9"));
        assert!(verifier_plage("192.168.1.10", "192.168.1.200", "192.168.1.50").is_some());
        assert!(verifier_reseau("Maison", Some("12345678")).is_none() && verifier_reseau("Maison", None).is_none());
        assert!(verifier_reseau("Maison", Some("court")).is_some() && verifier_reseau("Maison", Some("motdepassé")).is_some() && verifier_reseau(" a", None).is_some() && verifier_reseau(&"é".repeat(17), None).is_some());
        let a = Action::Reseau(vec![], "x".into(), Some(Secret("tresor".into())));
        assert!(!format!("{a:?}{}", a.titre()).contains("tresor"));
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

    #[test]
    fn normes_et_dates() {
        assert_eq!(["bgn", "ac", "a/n/ac/ax", "b/g/n/ax/be"].map(|t| generation(&normes(t), "5GHz")), ["Wi-Fi 4", "Wi-Fi 5", "Wi-Fi 6", "Wi-Fi 7"]);
        assert_eq!((normes("ax/b/g/n"), generation(&normes("ax"), "6GHz"), generation(&normes("bg"), "2.4GHz")), (vec!["b", "g", "n", "ax"], "Wi-Fi 6E", ""));
        assert_eq!([0, 1359546363, 1709164800].map(iso), ["1970-01-01T00:00:00Z", "2013-01-30T11:46:03Z", "2024-02-29T00:00:00Z"]);
        assert_eq!([100, 1000, 2500, 0].map(debit), ["100 Mb/s", "1 Gb/s", "2,5 Gb/s", ""]);
    }
}
