//! Carte du réseau : qui est relié à quel routeur, et par où.
use crate::langue::{f, tr};
use crate::{modele::*, theme::*};
use eframe::egui::*;
use std::collections::{HashMap, HashSet};

/// Ce que l'app sait du réseau en plus de ce que disent les routeurs.
#[derive(Default)]
pub struct Contexte { /** Adresse MAC de la box. */ pub mac_box: Option<String>, /** IP → MAC, d'après ce PC. */ pub adresses: HashMap<String, String> }

/// Un routeur tel que la carte le voit.
pub struct Source<'a> { pub id: &'a str, pub genre: &'a str, pub nom: &'a str, pub ip: &'a str, pub couleur: Color32, pub clients: Vec<Client> }

#[derive(Debug)]
/// Ce qui arrive par une même prise ou un même Wi-Fi : des appareils, et les routeurs secondaires avec les leurs.
pub struct Groupe { pub lien: String, pub clients: Vec<Client>, pub noeuds: Vec<Noeud> }

#[derive(Debug)]
pub struct Noeud { pub id: String, pub genre: String, pub nom: String, pub ip: String, pub note: String, pub couleur: Color32, pub groupes: Vec<Groupe>,
    /// Routeur montré sans ses appareils : seulement leur nombre.
    pub replie: Option<usize> }

impl Noeud {
    fn actifs(&self) -> usize { self.replie.unwrap_or_else(|| self.groupes.iter().map(|g| g.clients.iter().filter(|c| c.actif).count()).sum()) }
}

/// Genre d'un répéteur que l'app ne pilote pas : la box le voit, avec les appareils qui passent par lui.
pub const REPETEUR: &str = "repeteur";

/// (répéteur, ses appareils), d'après ce que dit la box.
pub fn repeteurs(clients: &[Client]) -> Vec<(Client, Vec<Client>)> {
    clients.iter().filter(|r| r.actif && !r.mac.is_empty() && !r.ip.is_empty()).map(|r| (r.clone(), clients.iter().filter(|c| c.borne == r.mac).cloned().collect::<Vec<_>>())).filter(|r| !r.1.is_empty()).collect()
}

/// Carte d'un seul routeur : les routeurs secondaires reliés à lui restent, sans le détail de leurs appareils.
pub fn replier(mut l: Vec<Noeud>) -> Vec<Noeud> {
    l.truncate(1);
    for n in l.iter_mut().flat_map(|n| &mut n.groupes).flat_map(|g| &mut g.noeuds).filter(|n| n.genre != REPETEUR) { n.replie = Some(n.actifs()); n.groupes.clear(); }
    l
}

/// « Wi-Fi 2.4 » et « Wi-Fi 2,4 » selon le routeur : une seule écriture à l'écran.
pub fn joli(lien: &str) -> String {
    match lien { "" => "Liaison inconnue".into(), "Wi-Fi 2.4" | "Wi-Fi 2,4" => "Wi-Fi 2,4 GHz".into(), "Wi-Fi 5" => "Wi-Fi 5 GHz".into(), "Wi-Fi 6" => "Wi-Fi 6 GHz".into(), l => l.into() }
}

fn grouper(l: Vec<Client>, bornes: Vec<(String, Noeud)>) -> Vec<Groupe> {
    let mut g: Vec<Groupe> = vec![];
    for c in l {
        let lien = joli(&c.lien);
        match g.iter_mut().find(|g| g.lien == lien) { Some(g) => g.clients.push(c), None => g.push(Groupe { lien, clients: vec![c], noeuds: vec![] }) }
    }
    for (lien, n) in bornes {
        match g.iter_mut().find(|g| g.lien == lien) { Some(g) => g.noeuds.push(n), None => g.push(Groupe { lien, clients: vec![], noeuds: vec![n] }) }
    }
    // Les câbles, puis le Wi-Fi, puis le reste.
    g.sort_by_key(|g| (if g.lien.starts_with("Câble") { 0 } else if g.lien.starts_with("Wi-Fi") { 1 } else if g.lien == "Liaison inconnue" { 3 } else { 2 }, g.lien.clone()));
    for g in &mut g { g.clients.sort_by_key(|c| (!c.actif, c.ip.parse::<std::net::Ipv4Addr>().map_or(u32::MAX, u32::from))); }
    g
}

/// Retire la box de la carte. Ce qui était relié à elle reste, chacun de son côté.
pub fn sans_racine(mut l: Vec<Noeud>) -> Vec<Noeud> {
    if l.is_empty() { return l; }
    let r = l.remove(0);
    let mut seuls = vec![];
    for g in r.groupes { for mut n in g.noeuds {
        if n.note.is_empty() && !r.nom.is_empty() { n.note = if g.lien == "Liaison inconnue" { f!("relié à {}" => "connected to {}", r.nom) } else { f!("relié à {} ({})" => "connected to {} ({})", r.nom, crate::langue::champ(&g.lien)) }; }
        seuls.push(n);
    } }
    seuls.append(&mut l);
    seuls
}

/// La première source est la box, même si elle n'est pas dans l'app : elle est alors sans appareils. Les autres sont accrochées à la prise ou au Wi-Fi par où elle les voit.
/// Un routeur d'un autre réseau, que la box ne voit pas, reste à part.
/// La box voit tout le monde sur ses propres prises : la borne qui voit vraiment un appareil a raison contre elle.
pub fn organiser(sources: &[Source], ctx: &Contexte, hors_ligne: bool) -> Vec<Noeud> {
    let Some((racine, bornes)) = sources.split_first() else { return vec![] };
    let macs: HashSet<&String> = sources.iter().filter_map(|s| ctx.adresses.get(s.ip)).chain(&ctx.mac_box).collect();
    let routeur = |c: &Client| macs.contains(&c.mac) || sources.iter().any(|s| !c.ip.is_empty() && s.ip == c.ip);
    let mut pris: HashSet<String> = HashSet::new();
    let mut chez: Vec<Vec<Client>> = bornes.iter().map(|_| vec![]).collect();
    let switchs: Vec<Option<Derriere>> = bornes.iter().map(|b| (b.genre == "switch").then(|| derriere(b, racine, ctx.mac_box.as_deref()))).collect();
    // Deux switchs à la suite voient les mêmes appareils : le plus proche est celui dont le port en porte le moins.
    let mieux = |i: usize, mac: &str| { let n = |s: &Option<Derriere>| s.as_ref().and_then(|s| s.macs.get(mac)).map_or(usize::MAX, |x| x.1); switchs.iter().enumerate().any(|(j, s)| j != i && n(s) < n(&switchs[i])) };
    // Le Wi-Fi d'abord : un appareil vu en câble par une borne peut être en Wi-Fi sur une autre.
    for sans_fil in [true, false] {
        // Un switch voit aussi les appareils des bornes branchées dessus : il passe après elles.
        let ordre = bornes.iter().enumerate();
        for (i, b) in ordre.clone().filter(|x| switchs[x.0].is_none()).chain(ordre.filter(|x| switchs[x.0].is_some())) {
            for c in b.clients.iter().filter(|c| c.actif && c.lien.starts_with("Wi-Fi") == sans_fil) {
                let connu = racine.clients.iter().find(|x| x.mac == c.mac);
                // En Wi-Fi sur la box : la borne l'aperçoit seulement par le câble qui les relie.
                if !sans_fil && connu.is_some_and(|x| x.actif && x.lien.starts_with("Wi-Fi") && x.lien != c.lien && x.borne.is_empty()) { continue; }
                if switchs[i].as_ref().is_some_and(|s| !s.macs.contains_key(&c.mac)) || switchs[i].is_some() && mieux(i, &c.mac) { continue; }
                if c.mac.is_empty() || routeur(c) || connu.is_some_and(routeur) || !pris.insert(c.mac.clone()) { continue; }
                let mut n = c.clone();
                if let Some(x) = connu {
                    // Un seul nom par appareil sur la carte : celui de la box.
                    if !x.nom.is_empty() { n.nom = x.nom.clone(); }
                    if n.ip.is_empty() { n.ip = x.ip.clone(); }
                    n.details = x.details.clone();
                    n.bloque = x.bloque;
                }
                chez[i].push(n);
            }
        }
    }
    let noeud = |s: &Source, note: &str, l, b| Noeud { id: s.id.into(), genre: s.genre.into(), nom: s.nom.into(), ip: s.ip.into(), note: note.into(), couleur: s.couleur, groupes: grouper(l, b), replie: None };
    let (mut dedans, mut dehors) = (vec![], vec![]);
    // Une borne, ou un switch, s'accroche au port du switch où elle est branchée : le plus proche est celui dont le port porte le moins d'appareils.
    let mac_de = |b: &Source| racine.clients.iter().find(|x| x.ip == b.ip && !x.mac.is_empty()).map(|x| &x.mac).or_else(|| ctx.adresses.get(b.ip));
    let port_de = |i: usize, mac: &str| switchs.iter().enumerate().filter(|x| x.0 != i).filter_map(|(j, s)| { let x = s.as_ref()?.macs.get(mac)?; Some((x.1, j, x.0.clone())) }).min();
    let mut parents: Vec<Option<(usize, String)>> = bornes.iter().enumerate().map(|(i, b)| {
        let mac = mac_de(b);
        if let Some((_, j, p)) = mac.and_then(|m| port_de(i, m)) { return Some((j, p)); }
        // Vue ailleurs par un switch : elle n'est pas derrière lui. Jamais vue : ses appareils en Wi-Fi disent par où elle passe.
        if switchs[i].is_some() || mac.is_some_and(|m| bornes.iter().any(|s| s.genre == "switch" && s.clients.iter().any(|c| &c.mac == m))) { return None; }
        let mut n: std::collections::BTreeMap<(usize, String), usize> = Default::default();
        let sans_fil: Vec<&Client> = b.clients.iter().filter(|c| c.actif && c.lien.starts_with("Wi-Fi")).collect();
        for c in &sans_fil { if let Some((_, j, p)) = port_de(i, &c.mac) { *n.entry((j, p)).or_default() += 1; } }
        n.into_iter().max_by_key(|x| x.1).filter(|x| x.1 * 2 > sans_fil.len()).map(|x| x.0)
    }).collect();
    let mut rang = vec![0usize; bornes.len()];
    for i in 0..bornes.len() {
        let mut j = i;
        while let Some((k, _)) = parents[j] {
            rang[i] += 1;
            // Deux switchs qui se croient chacun derrière l'autre.
            if rang[i] > bornes.len() { parents[i] = None; rang[i] = 0; break; }
            j = k;
        }
    }
    let mut sur_switch: Vec<Vec<(String, Noeud)>> = bornes.iter().map(|_| vec![]).collect();
    let mut l: Vec<_> = bornes.iter().zip(chez).enumerate().collect();
    // Les plus éloignés de la box d'abord : chacun est complet quand on l'accroche au suivant.
    l.sort_by_key(|x| std::cmp::Reverse(rang[x.0]));
    for (i, (b, c)) in l {
        let dessous = std::mem::take(&mut sur_switch[i]);
        if let Some((j, p)) = &parents[i] { sur_switch[*j].push((joli(p), noeud(b, "", c, dessous))); continue; }
        if let (Some(s), true) = (&switchs[i], ip_voisine(b.ip, racine.ip)) {
            let lien = s.prise.clone().or_else(|| racine.clients.iter().find(|x| x.ip == b.ip).map(|x| x.lien.clone())).unwrap_or_default();
            dedans.push((joli(&lien), noeud(b, "", c, dessous)));
            continue;
        }
        // La box connaît parfois une borne par son adresse MAC seulement.
        let vu = racine.clients.iter().find(|x| x.ip == b.ip).or_else(|| mac_de(b).and_then(|m| racine.clients.iter().find(|x| &x.mac == m)));
        if let Some(x) = vu.filter(|x| !x.lien.is_empty()) { dedans.push((joli(&x.lien), noeud(b, "", c, dessous))); }
        else if vu.is_none() && !ip_voisine(b.ip, racine.ip) { dehors.push(noeud(b, tr("autre réseau, pas vu par la box", "other network, not seen by the router"), c, dessous)); }
        else if let Some(p) = prise_deduite(b, racine) { dedans.push((p, noeud(b, tr("prise déduite de ses appareils", "port deduced from its devices"), c, dessous))); }
        else { dedans.push((joli(""), noeud(b, "", c, dessous))); }
    }
    // Box muette ou absente de l'app : ce que les autres voient passer vers elle, sans savoir par où c'est relié.
    let reste = if racine.clients.is_empty() { bornes.iter().flat_map(|b| &b.clients).filter(|c| c.actif && !c.mac.is_empty() && !routeur(c) && pris.insert(c.mac.clone())).map(|c| Client { lien: String::new(), signal: None, ..c.clone() }).collect() } else { racine.clients.iter().filter(|c| (c.actif || hors_ligne) && !pris.contains(&c.mac) && !routeur(c)).cloned().collect() };
    let mut l = vec![noeud(racine, "", reste, dedans)];
    l.append(&mut dehors);
    l
}

/// Ce qui est vraiment branché derrière un switch : adresse → (port, nombre d'appareils sur ce port). Et la prise de la box où il est.
struct Derriere { macs: std::collections::HashMap<String, (String, usize)>, prise: Option<String> }

/// Un switch voit tout le réseau : par le port qui remonte à la box lui arrivent aussi les appareils des autres prises et du Wi-Fi.
fn derriere(b: &Source, box_: &Source, mac_box: Option<&str>) -> Derriere {
    use std::collections::BTreeMap;
    let chez_box = |c: &Client| box_.clients.iter().find(|x| x.mac == c.mac && x.actif && !x.lien.is_empty() && x.borne.is_empty()).map(|x| x.lien.as_str());
    let l: Vec<&Client> = b.clients.iter().filter(|c| c.actif && !c.mac.is_empty()).collect();
    // Sa prise sur la box : celle que dit la box, sinon celle qui revient sur le plus de ports du switch.
    let mut ports: BTreeMap<&str, HashSet<&str>> = BTreeMap::new();
    for c in &l { if let Some(p) = chez_box(c).filter(|p| p.starts_with("Câble")) { ports.entry(p).or_default().insert(&c.lien); } }
    let max = ports.values().map(|p| p.len()).max().unwrap_or(0);
    let mut premiers = ports.iter().filter(|p| p.1.len() == max).map(|p| *p.0);
    let prise = box_.clients.iter().find(|x| x.ip == b.ip && x.actif && x.lien.starts_with("Câble")).map(|x| x.lien.as_str()).or(match (premiers.next(), premiers.next()) { (Some(p), None) => Some(p), _ => None });
    let ailleurs = |c: &Client| chez_box(c).is_some_and(|p| p.starts_with("Wi-Fi") || prise.is_some_and(|x| x != p));
    let mut n: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for c in &l { let x = n.entry(&c.lien).or_default(); x.0 += ailleurs(c) as usize; x.1 += 1; }
    // Le port qui remonte : celui où il voit la box elle-même, sinon celui où passent les appareils d'ailleurs.
    let montant = l.iter().find(|c| Some(c.mac.as_str()) == mac_box).map(|c| c.lien.as_str()).or_else(|| n.iter().filter(|x| x.1 .0 > 0).max_by_key(|x| *x.1).map(|x| *x.0));
    Derriere { macs: l.iter().filter(|c| Some(c.lien.as_str()) != montant && !ailleurs(c)).map(|c| (c.mac.clone(), (c.lien.clone(), n[c.lien.as_str()].1))).collect(), prise: prise.map(String::from) }
}

/// La box ne dit pas toujours où est branché un routeur, mais elle voit ses appareils en Wi-Fi arriver par une prise : c'est la sienne.
fn prise_deduite(b: &Source, box_: &Source) -> Option<String> {
    let mut n: std::collections::BTreeMap<&str, usize> = Default::default();
    for c in b.clients.iter().filter(|c| c.actif && c.lien.starts_with("Wi-Fi")) {
        if let Some(x) = box_.clients.iter().find(|x| x.mac == c.mac && x.actif && x.lien.starts_with("Câble")) { *n.entry(&x.lien).or_default() += 1; }
    }
    n.into_iter().max_by_key(|x| x.1).map(|x| joli(x.0))
}

/// Dessin de l'appareil, d'après son type donné par la box, sinon son nom.
fn dessin(c: &Client) -> &'static str {
    let t = c.details.iter().find(|d| d.0 == "Type").map_or("", |d| d.1.as_str()).to_lowercase();
    let n = c.nom.to_lowercase();
    let a = |l: &[&str]| l.iter().any(|m| t.contains(m) || n.contains(m));
    if a(&["camera", "caméra", "ipcam", "-cam-"]) { "\u{E722}" }
    else if a(&["printer", "imprimante"]) { "\u{E749}" }
    else if a(&["game console", "xbox", "playstation", "switch"]) { "\u{E7FC}" }
    else if a(&["tv", "set-top", "décodeur", "mediarenderer"]) { "\u{E7F4}" }
    else if a(&["mobile", "phone", "galaxy", "pixel"]) { "\u{E8EA}" }
    else if a(&["tablet"]) { "\u{E70A}" }
    else if a(&["homeplug", "cpl", "sah ap"]) { "\u{E839}" }
    else if a(&["nas", "mediaserver", "server"]) { "\u{EDA2}" }
    else if a(&["notebook", "portable", "laptop"]) { "\u{E7F8}" }
    else if a(&["volet", "clim", "led", "prise", "esp_", "light"]) { "\u{E80F}" }
    else { "\u{E977}" }
}

pub enum Clic { Appareil(Box<Client>), Routeur(String) }

const RETRAIT: f32 = 44.0;
const TETE: f32 = 50.0;
const PUCE: Vec2 = vec2(214.0, 42.0);
const ECART: f32 = 6.0;
const TITRE: f32 = 32.0;

/// Texte sur une ligne, coupé s'il dépasse, centré en hauteur sur `p.y`.
fn ecrire(ui: &Ui, p: Pos2, t: &str, police: FontId, c: Color32, max: f32) -> f32 {
    let mut j = text::LayoutJob::simple_singleline(t.into(), police, c);
    j.wrap = text::TextWrapping::truncate_at_width(max.max(0.0));
    j.sections[0].format.valign = Align::Center;
    let g = ui.fonts_mut(|f| f.layout_job(j));
    let l = g.size().x;
    ui.painter().galley(pos2(p.x, (p.y - g.size().y / 2.0).round()), g, c);
    l
}

/// Dessine la carte. `filtre` (en minuscules) estompe ce qui ne correspond pas.
pub fn dessiner(ui: &mut Ui, noeuds: &[Noeud], filtre: &str) -> Option<Clic> {
    let mut clic = None;
    let coin = ui.cursor().min;
    let droite = coin.x + ui.available_width();
    let mut y = coin.y;
    for (k, n) in noeuds.iter().enumerate() {
        if k > 0 { y += 14.0; }
        y = dessiner_noeud(ui, n, pos2(coin.x, y), droite, filtre, &mut clic);
    }
    ui.allocate_rect(Rect::from_min_max(coin, pos2(droite, y + 8.0)), Sense::hover());
    clic
}

fn branche() -> Stroke { Stroke::new(1.5_f32, voile(48)) }

/// Un routeur et tout ce qui passe par lui, à partir de `coin`. Rend le bas du dessin.
fn dessiner_noeud(ui: &mut Ui, n: &Noeud, coin: Pos2, droite: f32, filtre: &str, clic: &mut Option<Clic>) -> f32 {
    let tete = Rect::from_min_max(coin, pos2(droite, coin.y + TETE));
    let r = ui.interact(tete, ui.scope_id().with(("routeur", &n.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    ui.painter().rect(tete, 6, voile(if r.hovered() { 26 } else { 18 }), Stroke::new(1.0_f32, voile(28)), StrokeKind::Inside);
    let m = tete.center().y;
    crate::logos::dans(ui, Rect::from_center_size(pos2(coin.x + 22.0, m), eframe::egui::vec2(30.0, 20.0)), &n.genre, &n.nom);
    let mut tx = coin.x + 44.0;
    tx += ecrire(ui, pos2(tx, m), &n.nom, FontId::new(15.0, gras()), encre(255), 300.0) + 10.0;
    tx += ecrire(ui, pos2(tx, m), &n.ip, FontId::proportional(14.0), encre(165), 200.0) + 14.0;
    ui.painter().circle_filled(pos2(tx, m), 5.0, n.couleur);
    let total = n.actifs();
    let mut suite = f!("{total} appareil{}" => "{total} device{}", if total > 1 { "s" } else { "" });
    let secondaires: usize = n.groupes.iter().map(|g| g.noeuds.len()).sum();
    if secondaires > 0 { suite += &f!(" et {secondaires} routeur{}" => " and {secondaires} router{}", if secondaires > 1 { "s" } else { "" }); }
    if !n.note.is_empty() { suite += &format!("  ·  {}", n.note); }
    ecrire(ui, pos2(tx + 14.0, m), &suite, FontId::proportional(14.0), encre(200), tete.right() - tx - 24.0);
    if r.clicked() { *clic = Some(Clic::Routeur(n.id.clone())); }

    let mut y = tete.bottom();
    let (tronc, mut dernier) = (coin.x + 22.0, y);
    for g in &n.groupes {
        y += 8.0;
        dernier = y + TITRE / 2.0;
        ui.painter().line_segment([pos2(tronc, dernier), pos2(coin.x + RETRAIT, dernier)], branche());
        y = dessiner_groupe(ui, g, &n.id, pos2(coin.x + RETRAIT, y), droite, filtre, clic);
    }
    if n.groupes.is_empty() && n.replie.is_none() {
        ecrire(ui, pos2(coin.x + RETRAIT, y + 18.0), tr("Aucun appareil vu en ce moment.", "No device seen right now."), FontId::proportional(14.0), encre(150), droite - coin.x);
        y += 32.0;
    }
    if dernier > tete.bottom() { ui.painter().line_segment([pos2(tronc, tete.bottom()), pos2(tronc, dernier)], branche()); }
    y
}

/// Une prise ou un Wi-Fi : ses appareils, puis les routeurs secondaires branchés dessus.
fn dessiner_groupe(ui: &mut Ui, g: &Groupe, routeur: &str, coin: Pos2, droite: f32, filtre: &str, clic: &mut Option<Clic>) -> f32 {
    // Le cadre passe dessous, mais sa hauteur n'est connue qu'à la fin.
    let cadre = ui.painter().add(Shape::Noop);
    let milieu = coin.y + TITRE / 2.0;
    let tronc = coin.x + 20.0;
    ui.painter().text(pos2(tronc, milieu), Align2::CENTER_CENTER, if g.lien.starts_with("Wi-Fi") { "\u{E701}" } else if g.lien.starts_with("Câble") { "\u{E839}" } else { "\u{E9CE}" }, FontId::new(14.0, icones()), accent());
    let l = ecrire(ui, pos2(coin.x + 36.0, milieu), &crate::langue::champ(&g.lien), FontId::new(14.0, gras()), encre(235), 300.0);
    ecrire(ui, pos2(coin.x + 46.0 + l, milieu), &(g.clients.len() + g.noeuds.len()).to_string(), FontId::proportional(14.0), encre(165), 60.0);
    // Une branche descend vers les routeurs secondaires : les appareils lui laissent la place.
    let gauche = coin.x + if g.noeuds.is_empty() { 10.0 } else { RETRAIT };
    let place = droite - 10.0 - gauche;
    let colonnes = (((place + ECART) / (PUCE.x + ECART)).floor() as usize).max(1);
    // Les puces remplissent la largeur : pas de trou à droite.
    let puce = vec2(((place + ECART) / colonnes as f32 - ECART).floor(), PUCE.y);
    for (i, c) in g.clients.iter().enumerate() {
        let r = Rect::from_min_size(pos2(gauche + (i % colonnes) as f32 * (puce.x + ECART), coin.y + TITRE + (i / colonnes) as f32 * (PUCE.y + ECART)), puce);
        if ui.is_rect_visible(r) { dessiner_puce(ui, c, (routeur, i), r, filtre, clic); }
    }
    let mut y = coin.y + TITRE + g.clients.len().div_ceil(colonnes) as f32 * (PUCE.y + ECART);
    let mut dernier = 0.0;
    for (k, n) in g.noeuds.iter().enumerate() {
        if k > 0 || !g.clients.is_empty() { y += 4.0; }
        dernier = y + TETE / 2.0;
        ui.painter().line_segment([pos2(tronc, dernier), pos2(gauche, dernier)], branche());
        y = dessiner_noeud(ui, n, pos2(gauche, y), droite - 10.0, filtre, clic) + 6.0;
    }
    if dernier > 0.0 { ui.painter().line_segment([pos2(tronc, coin.y + TITRE - 5.0), pos2(tronc, dernier)], branche()); }
    let zone = Rect::from_min_max(coin, pos2(droite, y + 4.0));
    ui.painter().set(cadre, epaint::RectShape::new(zone, 6, fond_carte(), bord_carte(), StrokeKind::Inside));
    zone.bottom()
}

fn dessiner_puce(ui: &mut Ui, c: &Client, (routeur, i): (&str, usize), r: Rect, filtre: &str, clic: &mut Option<Clic>) {
    let trouve = filtre.is_empty() || format!("{} {} {}", c.nom, c.ip, c.mac).to_lowercase().contains(filtre);
    let force = if !trouve { 0.25 } else if c.actif { 1.0 } else { 0.55 };
    let rep = ui.interact(r, ui.scope_id().with(("appareil", routeur, &c.mac, i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    ui.painter().rect_filled(r, 5, voile(if rep.hovered() { 28 } else if !filtre.is_empty() && trouve { 24 } else { 12 }));
    ui.painter().text(pos2(r.left() + 20.0, r.center().y), Align2::CENTER_CENTER, dessin(c), FontId::new(16.0, icones()), encre(220).gamma_multiply(force));
    let nom = if c.nom.is_empty() { &c.mac } else { &c.nom };
    ecrire(ui, pos2(r.left() + 38.0, r.top() + 13.0), nom, FontId::proportional(14.0), encre(245).gamma_multiply(force), r.width() - 58.0);
    let detail = match c.signal { Some(s) if c.actif => format!("{}   {s} dBm", c.ip), _ if !c.actif => f!("{}   hors ligne" => "{}   offline", c.ip).trim_start().into(), _ if c.ip.is_empty() => c.mac.clone(), _ => c.ip.clone() };
    ecrire(ui, pos2(r.left() + 38.0, r.top() + 30.0), &detail, FontId::proportional(12.0), encre(165).gamma_multiply(force), r.width() - 58.0);
    let etat = if c.bloque { rouge() } else if !c.actif { encre(160) } else { match c.signal { Some(s) if s <= -76 => rouge(), Some(s) if s <= -65 => orange(), _ => vert() } };
    ui.painter().circle_filled(pos2(r.right() - 12.0, r.center().y), 4.0, etat.gamma_multiply(force));
    if rep.clicked() { *clic = Some(Clic::Appareil(Box::new(c.clone()))); }
    rep.on_hover_text(format!("{nom}\n{}\n{}{}", c.ip, c.mac, if c.bloque { tr("\nInternet bloqué", "\nInternet blocked") } else { "" }));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn c(nom: &str, ip: &str, mac: &str, lien: &str, actif: bool) -> Client { Client { nom: nom.into(), ip: ip.into(), mac: mac.into(), lien: lien.into(), actif, ..Default::default() } }

    #[test]
    fn chaque_appareil_une_seule_fois_et_au_bon_endroit() {
        let s = |id, ip, clients| Source { id, genre: "", nom: id, ip, couleur: vert(), clients };
        let l = [
            s("box", "10.0.0.1", vec![c("borne", "10.0.0.2", "B", "Câble 4", true), c("pc", "10.0.0.5", "P", "Câble 1", true), c("tel", "10.0.0.6", "T", "Câble 4", true),
                c("cam", "10.0.0.7", "K", "Câble 4", false), c("eteint", "10.0.0.8", "E", "", false)]),
            // La borne voit le téléphone en Wi-Fi, la caméra que la box croit éteinte, et la box elle-même.
            s("borne", "10.0.0.2", vec![c("", "", "T", "Wi-Fi 5", true), c("K", "10.0.0.7", "K", "Câble", true), c("", "10.0.0.1", "X", "Câble", true)]),
        ];
        let n = organiser(&l, &Contexte::default(), false);
        let vus = |n: &Noeud| n.groupes.iter().map(|g| (g.lien.clone(), g.clients.iter().map(|c| c.nom.clone()).collect::<Vec<_>>())).collect::<Vec<_>>();
        assert_eq!(vus(&n[0]), [("Câble 1".to_string(), vec!["pc".to_string()]), ("Câble 4".to_string(), vec![])]);
        // La borne est accrochée à la prise de la box où elle est branchée.
        assert_eq!((n.len(), n[0].groupes[1].lien.as_str(), n[0].groupes[1].noeuds.len()), (1, "Câble 4", 1));
        assert_eq!(vus(&n[0].groupes[1].noeuds[0]), [("Câble".into(), vec!["cam".to_string()]), ("Wi-Fi 5 GHz".into(), vec!["tel".to_string()])]);
        // Carte de la box seule : la borne reste, le téléphone et la caméra ne sont plus qu'un nombre.
        let seule = replier(organiser(&l, &Contexte::default(), false));
        let b = &seule[0].groupes[1].noeuds[0];
        assert_eq!((vus(&seule[0]), b.id.as_str(), b.groupes.len(), b.replie), (vus(&n[0]), "borne", 0, Some(2)));
        assert_eq!(vus(&organiser(&l, &Contexte::default(), true)[0]).last().unwrap(), &("Liaison inconnue".to_string(), vec!["eteint".to_string()]));
    }

    #[test]
    fn repeteur_avec_ses_appareils() {
        let box_ = vec![c("rep", "10.0.0.2", "R", "Wi-Fi 6", true), Client { borne: "R".into(), ..c("tel", "10.0.0.6", "T", "Wi-Fi 5", true) }, c("pc", "10.0.0.5", "P", "Câble", true)];
        let r = repeteurs(&box_);
        assert_eq!((r.len(), r[0].0.nom.as_str(), r[0].1.len()), (1, "rep", 1));
        let l = [Source { id: "box", genre: "bbox", nom: "box", ip: "10.0.0.1", couleur: Color32::GREEN, clients: box_.clone() }, Source { id: "R", genre: REPETEUR, nom: "rep", ip: "10.0.0.2", couleur: Color32::GREEN, clients: r[0].1.clone() }];
        // Même sur la carte de la box seule, ses appareils restent visibles.
        let n = replier(organiser(&l, &Contexte::default(), false));
        let g = n[0].groupes.iter().find(|g| g.lien == "Wi-Fi 6 GHz").unwrap();
        assert_eq!((n[0].groupes.len(), g.clients.len(), g.noeuds[0].id.as_str(), g.noeuds[0].groupes[0].clients[0].nom.as_str()), (2, 0, "R", "tel"));
    }

    #[test]
    fn switch_sans_les_appareils_de_la_box() {
        let box_ = vec![c("tel", "10.0.0.5", "T", "Wi-Fi 5", true), c("tab", "10.0.0.6", "A", "Wi-Fi 2,4", true), c("tv", "10.0.0.7", "V", "Câble 1", true), c("nas", "10.0.0.8", "N", "Câble 4", true), c("pc", "10.0.0.9", "P", "Câble 4", true), c("borne", "10.0.0.3", "B", "Câble 4", true)];
        let vu = |mac: &str, port: &str| c("", "", mac, port, true);
        // Port 26 : vers la box. « T » traîne aussi sur le port 5, « X » n'est connu que du switch.
        let sw = vec![vu("T", "Câble 5"), vu("A", "Câble 26"), vu("V", "Câble 26"), vu("Z", "Câble 26"), vu("N", "Câble 1"), vu("P", "Câble 2"), vu("X", "Câble 3"), vu("B", "Câble 5"), vu("W", "Câble 5")];
        let s = |id, genre, ip, clients| Source { id, genre, nom: id, ip, couleur: vert(), clients };
        let l = [s("box", "livebox", "10.0.0.1", box_), s("sw", "switch", "10.0.0.2", sw), s("borne", "openwrt", "10.0.0.3", vec![vu("W", "Wi-Fi 5")])];
        let macs = |n: &Noeud| n.groupes.iter().flat_map(|g| g.clients.iter().map(|c| (g.lien.clone(), c.mac.clone()))).collect::<Vec<_>>();
        let n = organiser(&l, &Contexte::default(), false);
        let t = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!((n.len(), macs(&n[0])), (1, vec![t("Câble 1", "V"), t("Wi-Fi 2,4 GHz", "A"), t("Wi-Fi 5 GHz", "T")]));
        let g = n[0].groupes.iter().find(|g| g.lien == "Câble 4").unwrap();
        assert_eq!((g.noeuds.len(), macs(&g.noeuds[0])), (1, vec![t("Câble 1", "N"), t("Câble 2", "P"), t("Câble 3", "X")]));
        let b = &g.noeuds[0].groupes[3];
        assert_eq!((b.lien.as_str(), b.noeuds[0].id.as_str(), macs(&b.noeuds[0])), ("Câble 5", "borne", vec![t("Wi-Fi 5 GHz", "W")]));
        // Switch retiré de la carte : ses appareils reviennent sur la prise de la box.
        let n = organiser(&[l.into_iter().next().unwrap()], &Contexte::default(), false);
        assert_eq!(n[0].groupes.iter().find(|g| g.lien == "Câble 4").unwrap().clients.len(), 3);
    }

    /// Box retirée de l'app ou de la carte : rien ne prend sa place, et chacun reste sur sa branche.
    #[test]
    fn sans_la_box() {
        let vu = |mac: &str, port: &str| c("", "", mac, port, true);
        let s = |id, genre, ip, clients| Source { id, genre, nom: id, ip, couleur: vert(), clients };
        let bornes = || vec![
            // Port 26 : vers la box. « B » est derrière le port 5, « O » est ailleurs.
            s("sw", "switch", "10.0.0.2", vec![vu("X", "Câble 26"), vu("O", "Câble 26"), vu("T", "Câble 26"), vu("V", "Câble 26"), vu("B", "Câble 5"), vu("W", "Câble 5"), vu("N", "Câble 1")]),
            s("mi", "miwifi", "10.0.0.3", vec![vu("W", "Wi-Fi 5")]), s("wrt", "openwrt", "10.0.0.4", vec![vu("T", "Wi-Fi 5")])];
        let ctx = Contexte { mac_box: Some("X".into()), adresses: [("10.0.0.1", "X"), ("10.0.0.2", "S"), ("10.0.0.3", "B"), ("10.0.0.4", "O")].map(|(a, b)| (a.to_string(), b.to_string())).into() };
        let macs = |n: &Noeud| n.groupes.iter().flat_map(|g| g.clients.iter().map(|c| c.mac.clone())).collect::<Vec<_>>();
        let ids = |l: &[Noeud]| l.iter().map(|n| n.id.clone()).collect::<Vec<_>>();
        // Jamais ajoutée : une box sans détail, avec ses deux branches et ce qui est relié ailleurs.
        let l: Vec<Source> = std::iter::once(s("", "", "10.0.0.1", vec![])).chain(bornes()).collect();
        let n = organiser(&l, &ctx, false);
        assert_eq!((n.len(), n[0].groupes.len(), macs(&n[0])), (1, 1, vec!["V".to_string()]));
        let mut d = ids(&n[0].groupes[0].noeuds); d.sort();
        assert_eq!(d, ["sw", "wrt"]);
        let sw = n[0].groupes[0].noeuds.iter().find(|n| n.id == "sw").unwrap();
        assert_eq!((macs(sw), sw.groupes[1].lien.as_str(), ids(&sw.groupes[1].noeuds)), (vec!["N".to_string()], "Câble 5", vec!["mi".to_string()]));
        // Dans l'app mais retirée de la carte : ce qu'elle sait sert encore, elle n'est plus dessinée. Elle ne connaît « wrt » que par sa MAC.
        let box_ = vec![c("", "10.0.0.2", "S", "Câble 4", true), c("mi", "10.0.0.3", "B", "Câble 4", true), c("", "fe80::1", "O", "Câble 1", true), c("tv", "10.0.0.9", "V", "Câble 2", true)];
        let l: Vec<Source> = std::iter::once(s("box", "livebox", "10.0.0.1", box_)).chain(bornes()).collect();
        let n = sans_racine(organiser(&l, &ctx, false));
        let mut d: Vec<_> = n.iter().map(|n| (n.id.as_str(), n.note.as_str())).collect(); d.sort();
        assert_eq!(d, [("sw", "relié à box (Câble 4)"), ("wrt", "relié à box (Câble 1)")]);
        // Deux switchs à la suite.
        let l = [s("", "", "10.0.0.1", vec![]), s("a", "switch", "10.0.0.2", vec![vu("X", "Câble 1"), vu("B", "Câble 2"), vu("N", "Câble 2")]), s("b", "switch", "10.0.0.3", vec![vu("X", "Câble 8"), vu("S", "Câble 8"), vu("N", "Câble 3")])];
        let n = organiser(&l, &ctx, false);
        let a = &n[0].groupes[0].noeuds;
        assert_eq!((ids(a), ids(&a[0].groupes[0].noeuds), macs(&a[0].groupes[0].noeuds[0])), (vec!["a".to_string()], vec!["b".to_string()], vec!["N".to_string()]));
    }

    #[test]
    fn prise_retrouvee_par_les_appareils() {
        let l = [Source { id: "box", genre: "", nom: "box", ip: "10.0.0.1", couleur: Color32::GREEN, clients: vec![c("borne", "10.0.0.2", "B", "", true), c("tel", "10.0.0.6", "T", "Câble 3", true)] },
            Source { id: "borne", genre: "", nom: "borne", ip: "10.0.0.2", couleur: Color32::GREEN, clients: vec![c("", "", "T", "Wi-Fi 5", true)] }];
        let n = organiser(&l, &Contexte::default(), false);
        assert_eq!((n[0].groupes.len(), n[0].groupes[0].lien.as_str(), n[0].groupes[0].noeuds.len()), (1, "Câble 3", 1));
    }

    #[test]
    fn meme_reseau_ou_non() {
        let s = |id, ip| Source { id, genre: "", nom: id, ip, couleur: Color32::GREEN, clients: vec![] };
        // Pas vue par la box mais même réseau : liaison inconnue. Autre réseau : à part.
        let n = organiser(&[s("box", "10.0.0.1"), s("borne", "10.0.0.2"), s("ailleurs", "10.9.9.1")], &Contexte::default(), false);
        assert_eq!((n.len(), n[0].groupes[0].lien.as_str(), n[0].groupes[0].noeuds[0].id.as_str(), n[1].id.as_str()), (2, "Liaison inconnue", "borne", "ailleurs"));
    }
}
