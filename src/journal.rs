//! Journal de l'app : connexions, lectures, modifications, erreurs. Jamais de mot de passe dedans.
use crate::langue::{f, tr};
use std::{io::Write, path::PathBuf, sync::{atomic::{AtomicBool, Ordering}, Mutex, MutexGuard}};

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Niveau { Info, Ok, Attention, Erreur }

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Ligne {
    /// Secondes depuis 1970, pour « les 5 dernières minutes » (0 dans les lignes de la version 0.3.0).
    #[serde(default)]
    pub t: u64,
    pub date: String, pub niveau: Niveau, pub source: String, pub texte: String,
}

/// Au-delà, les plus anciennes lignes partent.
const MAX: usize = 2000;
static LIGNES: Mutex<Vec<Ligne>> = Mutex::new(vec![]);
static GARDER: AtomicBool = AtomicBool::new(false);

fn fichier() -> Option<PathBuf> { Some(crate::dossier()?.join("journal.jsonl")) }

/// De la plus ancienne à la plus récente.
pub fn lignes() -> MutexGuard<'static, Vec<Ligne>> { LIGNES.lock().unwrap_or_else(|e| e.into_inner()) }

/// Une ligne abîmée (PC éteint en pleine écriture) est ignorée, les autres restent.
fn decoder(t: &str) -> Vec<Ligne> {
    let mut l: Vec<Ligne> = t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    l.drain(..l.len().saturating_sub(MAX));
    l
}

fn encoder(l: &[Ligne]) -> String { l.iter().filter_map(|l| serde_json::to_string(l).ok()).map(|l| l + "\n").collect() }

fn reecrire(l: &[Ligne]) {
    if let Some(f) = fichier() { let _ = std::fs::create_dir_all(f.parent().unwrap_or(&f)); let _ = std::fs::write(f, encoder(l)); }
}

/// Rien à couper ni à réparer : le fichier peut rester tel quel. Sans retour à la ligne à la fin, la prochaine ligne se collerait à la dernière.
fn intact(t: &str, lues: usize) -> bool { t.lines().count() == lues && (t.is_empty() || t.ends_with('\n')) }

/// Au lancement : reprend le journal gardé sur le PC.
pub fn ouvrir(garder: bool) {
    GARDER.store(garder, Ordering::Relaxed);
    if !garder { return; }
    let t = fichier().and_then(|f| std::fs::read(f).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let l = decoder(&t);
    if !intact(&t, l.len()) { reecrire(&l); }
    *lignes() = l;
}

/// Non : le fichier est effacé, le journal ne vit plus que le temps de la fenêtre.
pub fn garder(oui: bool) {
    // Personne ne note pendant ce temps, et ce qui attendait est déjà écrit : rien n'arrive après.
    let l = lignes();
    crate::disque::finir();
    GARDER.store(oui, Ordering::Relaxed);
    if oui { reecrire(&l); } else if let Some(f) = fichier() { let _ = std::fs::remove_file(f); }
}

pub fn vider() {
    let mut l = lignes();
    crate::disque::finir();
    l.clear();
    if let Some(f) = fichier() { let _ = std::fs::remove_file(f); }
}

pub fn noter(niveau: Niveau, source: &str, texte: impl Into<String>) {
    let n = Ligne { t: secondes(), date: maintenant(), niveau, source: source.into(), texte: texte.into().split_whitespace().collect::<Vec<_>>().join(" ") };
    let mut l = lignes();
    if GARDER.load(Ordering::Relaxed) {
        let t = encoder(std::slice::from_ref(&n));
        crate::disque::plus_tard(move || if let Some(mut f) = fichier().and_then(|f| std::fs::OpenOptions::new().create(true).append(true).open(f).ok()) { let _ = f.write_all(t.as_bytes()); });
    }
    l.push(n);
    let trop = l.len().saturating_sub(MAX);
    l.drain(..trop);
}

#[link(name = "kernel32")]
extern "system" { fn GetLocalTime(t: *mut [u16; 8]); }

fn secondes() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

/// Texte lisible des lignes notées depuis `depuis` (en secondes), de la plus ancienne à la plus récente.
fn en_txt(l: &[Ligne], depuis: u64) -> String {
    l.iter().filter(|l| l.t >= depuis).map(|l| {
        let n = match l.niveau { Niveau::Info => "INFO", Niveau::Ok => "OK", Niveau::Attention => "ATTENTION", Niveau::Erreur => "ERREUR" };
        format!("{}  {n:<9}  {}  {}\r\n", l.date, l.source, l.texte)
    }).collect()
}

/// Enregistre un .txt : les `minutes` dernières, ou tout. Rend le chemin du fichier.
pub fn telecharger(minutes: Option<u64>, nom: &str) -> crate::Res<PathBuf> {
    // En essai, rien ne va dans les vrais Téléchargements.
    let d = std::env::var_os("RESEAU_DOSSIER").map(PathBuf::from).or_else(crate::theme::telechargements).ok_or(tr("dossier Téléchargements introuvable", "Downloads folder not found"))?;
    let t = en_txt(&lignes(), minutes.map_or(0, |m| secondes().saturating_sub(m * 60)));
    if t.is_empty() { return Err(f!("rien dans le journal pour « {nom} »" => "nothing in the log for \"{nom}\"")); }
    let f = d.join(f!("Journal Gipdada-Router, {} ({}).txt" => "Gipdada-Router log, {} ({}).txt", nom.to_lowercase(), maintenant().replace('/', "-").replace(':', "h")));
    std::fs::write(&f, f!("Gipdada-Router, journal : {}\r\n\r\n{t}" => "Gipdada-Router, log: {}\r\n\r\n{t}", nom.to_lowercase())).map_err(|e| e.to_string())?;
    Ok(f)
}

/// Heure du PC.
fn maintenant() -> String {
    let mut t = [0u16; 8];
    // Structure SYSTEMTIME : année, mois, jour de semaine, jour, heure, minute, seconde, millisecondes.
    unsafe { GetLocalTime(&mut t) };
    format!("{:02}/{:02}/{} {:02}:{:02}:{:02}", t[3], t[1], t[0], t[4], t[5], t[6])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn txt_des_dernieres_minutes() {
        let l = |t, texte: &str| Ligne { t, date: "22/12/2026 12:00:00".into(), niveau: Niveau::Erreur, source: "Box".into(), texte: texte.into() };
        let l = [l(0, "ancienne"), l(100, "vieille"), l(700, "récente")];
        assert_eq!(en_txt(&l, 400), "22/12/2026 12:00:00  ERREUR     Box  récente\r\n");
        assert_eq!(en_txt(&l, 0).lines().count(), 3);
        let vieux: Ligne = serde_json::from_str(r#"{"date":"d","niveau":"Info","source":"s","texte":"x"}"#).unwrap();
        assert_eq!(vieux.t, 0);
    }

    #[test]
    fn aller_retour_et_ligne_abimee() {
        let l: Vec<Ligne> = (0..MAX + 5).map(|i| Ligne { t: i as u64, date: maintenant(), niveau: Niveau::Info, source: "Box".into(), texte: format!("n° {i} \"é\"") }).collect();
        let r = decoder(&(encoder(&l) + "{\"date\":\"coup"));
        assert_eq!((r.len(), r[0].texte.as_str(), r[MAX - 1].texte.as_str()), (MAX, "n° 5 \"é\"", "n° 2004 \"é\""));
        assert_eq!(maintenant().len(), 19);
        // Réécrit au lancement seulement s'il est abîmé ou trop long.
        let propre = encoder(&l[..3]);
        assert!(intact(&propre, 3) && intact("", 0));
        assert!(!intact(&encoder(&l), MAX) && !intact(propre.trim_end(), 3) && !intact(&(propre + "{\"date\":\"coup\n"), 3));
    }
}
