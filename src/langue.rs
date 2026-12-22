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
    let mots = [("Modèle", "Model"), ("Logiciel", "Software"), ("Nom", "Name"), ("Allumée depuis", "Up for"), ("Allumé depuis", "Up for"), ("Mémoire libre", "Free memory"), ("Mémoire utilisée", "Used memory"), ("Mémoire disponible", "Available memory"),
        ("Fibre", "Fibre"), ("Adresse IPv4", "IPv4 address"), ("Adresse IPv6", "IPv6 address"), ("Connectée depuis", "Connected for"), ("Connecté depuis", "Connected for"), ("Connecté", "Connected"), ("Coupé", "Down"), ("Rôle", "Role"),
        ("Routeur principal", "Main router"), ("Réplique : la box principale gère Internet et les adresses", "Access point: the main router handles Internet and addresses"),
        ("Débit descendant max", "Max download speed"), ("Débit montant max", "Max upload speed"), ("Débit descendant", "Download speed"), ("Débit montant", "Upload speed"),
        ("Fabricant", "Manufacturer"), ("Toutes les IPv4", "All IPv4"), ("Adresses IPv6", "IPv6 addresses"), ("Première connexion", "First seen"), ("Dernière connexion", "Last seen"),
        ("Bail DHCP", "DHCP lease"), ("Liaison inconnue", "Unknown link"), ("Câble", "Cable")];
    if let Some(m) = mots.iter().find(|m| m.0 == x) { return m.1.into(); }
    if let Some(n) = x.strip_prefix("Câble ") { return format!("Cable {n}"); }
    if let Some(n) = x.strip_prefix("Coupé (") { return format!("Down ({n}"); }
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
