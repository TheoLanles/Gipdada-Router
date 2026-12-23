//! Français ou anglais. Chaque texte est écrit dans les deux langues là où il sert : `tr("fr", "en")` ou `f!("fr {x}" => "en {x}")`.
//! Les pilotes gardent les noms de champs en français (cache, comparaisons) : `champ` les traduit à l'affichage.
use std::sync::atomic::{AtomicBool, Ordering};

static ANGLAIS: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Langue { #[default] Systeme, Francais, Anglais }

#[link(name = "kernel32")]
extern "system" { fn GetUserDefaultUILanguage() -> u16; }

/// Sur un Windows ni français ni anglais, l'anglais.
pub fn choisir(l: Langue) {
    let en = match l { Langue::Francais => false, Langue::Anglais => true, Langue::Systeme => (unsafe { GetUserDefaultUILanguage() } & 0x3ff) != 0x0c };
    ANGLAIS.store(en, Ordering::Relaxed);
}

pub fn anglais() -> bool { ANGLAIS.load(Ordering::Relaxed) }

pub fn tr(fr: &'static str, en: &'static str) -> &'static str { if anglais() { en } else { fr } }

macro_rules! f {
    ($fr:literal => $en:literal $($a:tt)*) => { if $crate::langue::anglais() { format!($en $($a)*) } else { format!($fr $($a)*) } };
}
pub(crate) use f;

/// Nom ou valeur d'un champ lu sur un routeur, liaison d'un appareil.
pub fn champ(x: &str) -> String {
    if !anglais() { return x.into(); }
    let mots = [("Modèle", "Model"), ("Logiciel", "Software"), ("Nom", "Name"), ("Allumée depuis", "Up for"), ("Allumé depuis", "Up for"), ("Mémoire libre", "Free memory"), ("Mémoire utilisée", "Used memory"), ("Mémoire disponible", "Available memory"), ("Charge du processeur", "CPU load"), ("Stockage libre", "Free storage"), ("Mise à jour", "Update"), ("À jour", "Up to date"),
        ("Fibre", "Fibre"), ("Signal fibre reçu", "Fibre signal received"), ("Température du module fibre", "Fibre module temperature"), ("Température", "Temperature"), ("Processeur", "CPU"), ("Adresse IPv4", "IPv4 address"), ("Adresse IPv6", "IPv6 address"), ("Connectée depuis", "Connected for"), ("Connecté depuis", "Connected for"), ("Connecté", "Connected"), ("Coupé", "Down"), ("Rôle", "Role"),
        ("Routeur principal", "Main router"), ("Réplique : la box principale gère Internet et les adresses", "Access point: the main router handles Internet and addresses"),
        ("Débit descendant max", "Max download speed"), ("Débit montant max", "Max upload speed"), ("Débit descendant", "Download speed"), ("Débit montant", "Upload speed"),
        ("Fabricant", "Manufacturer"), ("Réglages par", "Settings through"), ("Telnet (non chiffré)", "Telnet (not encrypted)"), ("Toutes les IPv4", "All IPv4"), ("Adresses IPv6", "IPv6 addresses"), ("Première connexion", "First seen"), ("Dernière connexion", "Last seen"),
        ("Préfixe IPv6", "IPv6 prefix"), ("Passerelle Internet", "Internet gateway"), ("Serveurs DNS", "DNS servers"), ("Télévision", "Television"), ("Disponible", "Available"), ("Indisponible", "Unavailable"), ("Ligne", "Line"), ("Borne Wi-Fi", "Access point"), ("Réseau", "Network"), ("Appareils connectés", "Connected devices"),
        ("Bail DHCP", "DHCP lease"), ("Norme Wi-Fi", "Wi-Fi standard"), ("Débit de la liaison", "Link speed"), ("Liaison inconnue", "Unknown link"), ("État", "Status"), ("Utilisation", "In use for"), ("En marche", "On"), ("En veille", "On standby"), ("Ne répond pas, sans doute en veille", "Not answering, probably on standby"), ("Télévision en direct", "Live television"), ("Vidéo à la demande", "Video on demand"), ("Câble", "Cable"),
        ("Matériel", "Hardware"), ("Version du micrologiciel", "Firmware version"), ("Logiciel de secours", "Rescue software"), ("Démarrages au total", "Total starts"), ("Démarrages depuis la mise à jour", "Starts since the update"), ("Redémarrages de sécurité", "Safety restarts"), ("Pays", "Country"), ("Première mise en service", "First used"), ("Signal fibre émis", "Fibre signal sent"), ("Débit de la fibre", "Fibre speed"), ("Tension du module fibre", "Fibre module voltage"), ("Module fibre", "Fibre module"), ("Logiciel du module fibre", "Fibre module software"), ("Type de liaison", "Link type"), ("Protocole", "Protocol"), ("Reçu d'Internet", "Received from the Internet"), ("Envoyé à Internet", "Sent to the Internet"), ("Activé", "On"), ("Désactivé", "Off"), ("Bail Internet", "Internet lease"), ("Bail Internet restant", "Internet lease left"), ("Connexion Internet depuis", "Internet connected for"), ("Durée des adresses de la maison", "Home address lease"), ("Heure de la box", "Time on the box"), ("Appareils connus", "Known devices"), ("Test de débit", "Speed test"), ("Noyau", "Kernel"), ("Plateforme", "Platform"), ("Logiciel construit le", "Software built on"), ("Charge sur 1, 5 et 15 min", "Load over 1, 5 and 15 min"), ("Mémoire temporaire libre", "Free temporary storage"), ("Mémoire d'échange libre", "Free swap memory"), ("Connexions en cours", "Current connections"), ("Mémoire", "Memory"), ("Canal des mises à jour", "Update channel"), ("Passerelle", "Gateway"), ("Deuxième serveur DNS", "Second DNS server"), ("Réseau relié depuis", "Network linked for"), ("Reçu", "Received"), ("Envoyé", "Sent"), ("Alimentation PoE", "PoE power"), ("Appareils sur ce port", "Devices on this port"), ("occupation du canal", "channel use"), ("interférences", "interference"), ("bruit", "noise"), ("appareils", "devices"), ("largeur max", "max width"), ("pays", "country"), ("adresse", "address"), ("passerelle", "gateway"), ("protocole", "protocol"), ("depuis", "up for"), ("descendant", "download"), ("montant", "upload"), ("DNS", "DNS")];
    if let Some(m) = mots.iter().find(|m| m.0 == x) { return m.1.into(); }
    // « Wi-Fi 5 GHz, bruit », « lan, passerelle » : chaque moitié se traduit, si la deuxième est connue.
    if let Some((a, b)) = x.split_once(", ") { if let Some(m) = mots.iter().find(|m| m.0 == b) { return format!("{}, {}", champ(a), m.1); } }
    if let Some(n) = x.strip_prefix("Erreurs ") { return format!("Errors {}", champ(n)); }
    if let Some(n) = x.strip_prefix("Câble ") { return format!("Cable {n}"); }
    if let Some(n) = x.strip_prefix("Prise ") { return format!("Socket {n}"); }
    if let Some(n) = x.strip_prefix("Version ").and_then(|n| n.strip_suffix(" disponible")) { return format!("Version {n} available"); }
    if let Some(n) = x.strip_prefix("Coupé (") { return format!("Down ({n}"); }
    if let Some((n, avis)) = x.split_once(" dBm (") { return format!("{n} dBm ({})", match avis { "bon)" => "good", "faible)" => "weak", _ => "out of range" }); }
    if x.starts_with("Wi-Fi 2,4") { return x.replace(',', "."); }
    if let Some(n) = x.strip_suffix(" Mo") { return format!("{n} MB"); }
    x.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Un seul essai change la langue, sur des textes que les autres essais ne regardent pas : tous partagent le même processus.
    #[test]
    fn anglais_par_defaut_ailleurs() {
        assert_eq!((tr("oui", "yes"), champ("Câble 4")), ("oui", "Câble 4".to_string()));
        assert_eq!(serde_json::from_str::<Langue>("\"Anglais\"").unwrap(), Langue::Anglais);
    }
}
