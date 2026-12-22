//! Ordre et durée des informations de la barre du bas : la plus récente d'abord, sur une seule ligne.
use crate::theme::vert;
use eframe::egui::Color32;
use std::time::{Duration, Instant};

/// Durée d'affichage de « lecture complète », puis du résultat d'une modification.
const FIN: Duration = Duration::from_secs(2);
const RESULTAT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    /// Ce qui l'identifie d'une image à l'autre.
    pub cle: String,
    pub nom: String,
    pub tourne: bool,
    pub grave: bool,
    /// Disparaît d'elle-même.
    pub breve: bool,
    /// Remarque de fond : toujours après le reste.
    pub fond: bool,
    pub parties: Vec<(Color32, String)>,
    /// Texte affiché quand elle se termine.
    pub fin: &'static str,
}

struct Vue { info: Info, depuis: Instant, finie: bool }

#[derive(Default)]
pub struct Barre { vues: Vec<Vue> }

impl Barre {
    /// Reçoit ce qui se passe maintenant, rend ce qu'il faut afficher, dans l'ordre.
    pub fn suivre(&mut self, t: Instant, infos: Vec<Info>) -> Vec<Info> {
        for v in &mut self.vues {
            // Travail fini sans rien d'autre à dire : « complète » passe devant pour un court moment.
            if !v.finie && !infos.iter().any(|i| i.cle == v.info.cle) {
                if v.info.tourne { v.depuis = t; v.info.parties = vec![(vert(), v.info.fin.into())]; v.info.tourne = false; } else { v.depuis = t - FIN; }
                v.finie = true;
            }
        }
        for i in infos {
            match self.vues.iter_mut().find(|v| v.info.cle == i.cle) {
                Some(v) => {
                    // Une progression qui avance garde sa place ; un début, une fin ou un nouveau message la reprend.
                    if v.finie || v.info.tourne != i.tourne || (!i.tourne && v.info.parties != i.parties) { v.depuis = t; }
                    v.finie = false;
                    v.info = i;
                }
                None => self.vues.push(Vue { info: i, depuis: t, finie: false }),
            }
        }
        self.vues.retain(|v| !v.finie || t - v.depuis < FIN);
        let mut l: Vec<&Vue> = self.vues.iter().filter(|v| !v.info.breve || v.info.tourne || v.finie || t - v.depuis < RESULTAT).collect();
        l.sort_by_key(|v| (v.info.fond, std::cmp::Reverse(v.depuis)));
        l.into_iter().map(|v| v.info.clone()).collect()
    }

    pub fn oublier(&mut self, cle: &str) { self.vues.retain(|v| v.info.cle != cle); }
}

/// Nombre d'informations qui tiennent dans `place`. La première est toujours montrée, quitte à être coupée.
pub fn combien(largeurs: &[f32], place: f32, ecart: f32, reste: f32) -> usize {
    let mut x = 0.0;
    for (n, l) in largeurs.iter().enumerate() {
        x += l + if n > 0 { ecart } else { 0.0 };
        let marge = if n + 1 < largeurs.len() { reste } else { 0.0 };
        if n > 0 && x + marge > place { return n; }
    }
    largeurs.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(cle: &str, tourne: bool, texte: &str) -> Info {
        Info { cle: cle.into(), nom: cle.into(), tourne, grave: false, breve: !tourne, fond: false, parties: vec![(vert(), texte.into())], fin: "lecture complète" }
    }
    fn vu(l: &[Info]) -> String { l.iter().map(|i| format!("{} {}", i.nom, i.parties[0].1)).collect::<Vec<_>>().join(" | ") }

    #[test]
    fn la_box_1_revient_apres_la_2() {
        let (mut b, t) = (Barre::default(), Instant::now());
        let s = |n: u64| t + Duration::from_millis(n);
        let (un, deux) = (info("1", true, "lit"), info("2", true, "lit"));
        assert_eq!(vu(&b.suivre(s(0), vec![un.clone()])), "1 lit");
        assert_eq!(vu(&b.suivre(s(1000), vec![un.clone(), deux])), "2 lit | 1 lit");
        assert_eq!(vu(&b.suivre(s(3000), vec![un.clone()])), "2 lecture complète | 1 lit");
        assert_eq!(vu(&b.suivre(s(4900), vec![un.clone()])), "2 lecture complète | 1 lit");
        assert_eq!(vu(&b.suivre(s(5000), vec![un])), "1 lit");
        assert_eq!(vu(&b.suivre(s(6000), vec![])), "1 lecture complète");
        assert_eq!(vu(&b.suivre(s(8000), vec![])), "");
    }

    #[test]
    fn un_resultat_disparait_une_erreur_reste() {
        let (mut b, t) = (Barre::default(), Instant::now());
        let erreur = Info { breve: false, grave: true, ..info("2", false, "échec") };
        let l = vec![info("1", false, "fait"), erreur];
        b.suivre(t, l.clone());
        assert_eq!(vu(&b.suivre(t + Duration::from_secs(6), l)), "2 échec");
    }

    #[test]
    fn place_disponible() {
        assert_eq!(combien(&[100.0, 100.0], 230.0, 30.0, 40.0), 2);
        assert_eq!(combien(&[100.0, 100.0, 100.0], 260.0, 30.0, 40.0), 1);
        assert_eq!(combien(&[900.0, 10.0], 300.0, 30.0, 40.0), 1);
        assert_eq!(combien(&[], 300.0, 30.0, 40.0), 0);
    }
}
