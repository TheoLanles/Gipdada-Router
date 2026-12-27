//! Calculs d'une page gardés d'une image à l'autre, et refaits seulement quand ce qui y entre a changé.
use super::*;

/// État d'un routeur, comparé par son adresse. Le gardien en tient une copie : une modification donne donc toujours une autre adresse.
struct Meme(Option<Arc<Etat>>);
impl PartialEq for Meme {
    fn eq(&self, x: &Self) -> bool { match (&self.0, &x.0) { (Some(a), Some(b)) => Arc::ptr_eq(a, b), (None, None) => true, _ => false } }
}

#[derive(PartialEq)]
struct CleRouteur { id: String, genre: String, nom: String, ip: String, couleur: Color32, etat: Meme }

/// Ce que les deux pages regardent.
#[derive(PartialEq)]
pub struct Cle { fiches: Vec<CleRouteur>, choisi: Option<usize>, passerelle: Option<String>, adresses: HashMap<String, String>, noms: Noms, hors_ligne: bool, clair: bool, anglais: bool }

#[derive(PartialEq)]
pub struct CleListe { pub commun: Cle, pub montres: Vec<String>, pub filtre: String, /** Taille des textes à l'écran. */ pub echelle: u32 }

/// Largeurs du plus long nom, de la plus longue adresse (avec les IPv6, sans elles) et de la plus longue liaison.
pub struct Liste { pub clients: Vec<Client>, pub nom: f32, pub ip: f32, pub ip4: f32, pub lien: f32, pub bloque: bool }

#[derive(PartialEq)]
pub struct CleCarte { pub commun: Cle, pub seul: Option<usize>, pub sans: Vec<String> }
pub struct Carte { pub noeuds: Vec<carte::Noeud>, pub repeteurs: Vec<Client> }

/// Dernier calcul, avec ce qui a servi à le faire.
pub struct Garde<C, V>(Option<(C, Arc<V>)>);
impl<C, V> Default for Garde<C, V> { fn default() -> Self { Self(None) } }
impl<C: PartialEq, V> Garde<C, V> {
    pub fn lire(&self, c: &C) -> Option<Arc<V>> { self.0.as_ref().filter(|x| x.0 == *c).map(|x| x.1.clone()) }
    pub fn garder(&mut self, c: C, v: V) -> Arc<V> { let v = Arc::new(v); self.0 = Some((c, v.clone())); v }
}

impl App {
    pub fn cle(&self) -> Cle {
        Cle { fiches: self.fiches.iter().map(|f| CleRouteur { id: f.c.id.clone(), genre: f.c.genre.clone(), nom: f.c.nom.clone(), ip: f.c.ip.clone(), couleur: f.situation().0, etat: Meme(f.etat.clone()) }).collect(),
            choisi: self.choisi(), passerelle: self.sortie.1.clone(), adresses: self.sortie.2.clone(), noms: self.noms.clone(), hors_ligne: self.hors_ligne, clair: clair(), anglais: langue::anglais() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refait_seulement_si_l_etat_change() {
        let mut e = Some(Arc::new(Etat::default()));
        let mut g = Garde::default();
        g.garder(Meme(e.clone()), 1);
        assert_eq!(g.lire(&Meme(e.clone())).as_deref(), Some(&1));
        // Modifié sur place : l'app et le gardien ne partagent plus le même état.
        Arc::make_mut(e.as_mut().unwrap()).wifi = Some(true);
        assert!(g.lire(&Meme(e)).is_none() && g.lire(&Meme(None)).is_none());
    }
}
