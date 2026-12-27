#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Gipdada-Router : les box et bornes Wi-Fi de la maison dans une seule fenêtre.
mod accueil;
mod asus;
mod avance;
mod comware;
mod outils;
mod barre;
mod bbox;
mod cadence;
mod carte;
mod decouverte;
mod disque;
mod equipements;
mod freebox;
mod fritz;
mod journal;
mod langue;
mod livebox;
mod logos;
mod maj;
mod mikrotik;
mod miwifi;
mod modele;
mod nmap;
mod openwrt;
mod partage;
mod raccourcis;
mod reglages;
mod reseau;
mod pages;
mod sfr;
mod snmp;
mod switch;
mod telephone;
mod theme;
mod unifi;
mod upnp;
mod vues;

use crate::langue::{champ, f, tr};
use eframe::egui::{self, Color32, RichText};
use egui_extras::{Column, TableBuilder};
use barre::Info;
use journal::{noter, Niveau};
use modele::*;
use std::{collections::{HashMap, VecDeque}, path::PathBuf, sync::{mpsc::*, Arc}, thread, time::{Duration, Instant, SystemTime}};
use theme::*;

const NOM: &str = "Gipdada-Router";
/// Nom gardé des premières versions : les mots de passe et réglages déjà enregistrés restent valables.
const SERVICE: &str = "ControleReseau";
/// D'un début de lecture au suivant ; avec la lecture elle-même, l'écran a moins de 5 minutes de retard.
const INTERVALLE: u64 = 270;

/// Réglages de l'app, dans reglages.json.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Reglages {
    /// Secondes entre deux lectures automatiques, 0 = jamais.
    actualisation: u64,
    fond: Fond,
    apparence: Apparence,
    langue: langue::Langue,
    hors_ligne: bool,
    /// Routeurs retirés de la cartographie générale.
    carte_sans: Vec<String>,
    garder_journal: bool,
    garder_analyses: bool,
    /// Chercher et préparer les mises à jour au lancement.
    maj: bool,
}

impl Default for Reglages { fn default() -> Self { Self { actualisation: INTERVALLE, fond: Fond::default(), apparence: Apparence::default(), langue: Default::default(), maj: true, carte_sans: vec![], hors_ligne: false, garder_journal: true, garder_analyses: true } } }

impl Reglages {
    fn lire() -> Self { dossier().and_then(|d| std::fs::read(d.join("reglages.json")).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }

    /// « Jamais » devient dix ans. Une valeur trop courte écrite à la main ne doit pas noyer la box.
    fn intervalle(&self) -> Duration { Duration::from_secs(if self.actualisation == 0 { 315_360_000 } else { self.actualisation.clamp(120, 86_400) }) }
}

/// Connecter : utilisateur, mot de passe.
enum Cmd { Connecter(String, String), Lire, Prises, Agir(Action), Intervalle(Duration) }
/// Debut : le fil a commencé quelque chose de lui-même (actualisation automatique).
enum Evt { Debut, Prises(Option<Vec<Prise>>, Instant), Jeton(String), Connecte(Res<()>), Partiel(Etat), Etat(Res<Etat>), Fait(Res<String>), Relu(Option<Etat>) }

/// Routeur ajouté par l'utilisateur, tel qu'il est enregistré.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Config {
    id: String,
    genre: String,
    nom: String,
    ip: String,
    /// Vide : celui d'usine.
    #[serde(default)]
    utilisateur: String,
}

struct Fiche {
    c: Config,
    tx: Sender<Cmd>,
    rx: Receiver<Evt>,
    connecte: bool,
    occupe: bool,
    mdp: String,
    retenir: bool,
    /// Partagé avec la page affichée et ses calculs gardés : le lire à chaque image ne copie rien.
    etat: Option<Arc<Etat>>,
    lu: Option<Instant>,
    /// L'état affiché vient du cache, pas encore de l'appareil.
    ancien: bool,
    message: Option<(bool, String)>,
    /// Quand le dernier « fait » est arrivé : il ne reste pas à l'écran jusqu'à la lecture suivante.
    fait_le: Instant,
    /// Actualisation automatique d'un routeur déjà connecté : rien à montrer, sauf si elle échoue.
    discret: bool,
    /// Commandes envoyées et pas encore terminées, dans l'ordre.
    attente: VecDeque<Action>,
    debits: Debits,
}

/// Débit des prises en direct : la différence entre deux relevés.
struct Debits { releve: Option<(Instant, Vec<Prise>)>, /** (nom, reçu, envoyé), en octets par seconde. */ vus: Vec<(String, f64, f64)>, en_cours: bool, prochain: Instant }

impl Debits {
    fn noter(&mut self, l: Vec<Prise>, t: Instant) {
        self.vus.clear();
        if let Some((avant, a)) = &self.releve {
            let s = t.duration_since(*avant).as_secs_f64();
            // Un compteur reparti de zéro ne dit rien : on attend le relevé suivant.
            if s > 0.5 { self.vus = l.iter().filter_map(|p| { let v = a.iter().find(|v| v.nom == p.nom)?; Some((p.nom.clone(), p.recu.checked_sub(v.recu)? as f64 / s, p.envoye.checked_sub(v.envoye)? as f64 / s)) }).collect(); }
        }
        self.releve = Some((t, l));
    }
}

fn fabriquer(genre: &str, ip: &str) -> Box<dyn Routeur> {
    match genre {
        "livebox" => Box::new(livebox::Livebox::new(ip)),
        "openwrt" => Box::new(openwrt::OpenWrt::new(ip)),
        "freebox" => Box::new(freebox::Freebox::new(ip)),
        "sfr" => Box::new(sfr::Sfr::new(ip)),
        "upnp" => Box::new(upnp::Upnp::new(ip)),
        "switch" => Box::new(switch::Switch::new(ip)),
        "asus" => Box::new(asus::Asus::new(ip)),
        "bbox" => Box::new(bbox::Bbox::new(ip)),
        "fritz" => Box::new(fritz::Fritz::new(ip)),
        "mikrotik" => Box::new(mikrotik::MikroTik::new(ip)),
        "unifi" => Box::new(unifi::UniFi::new(ip)),
        _ => Box::new(miwifi::MiWifi::new(ip)),
    }
}

/// Les box portent souvent le téléphone : prudence avant de les redémarrer ou de les analyser.
fn est_box(genre: &str) -> bool { matches!(genre, "livebox" | "freebox" | "sfr" | "bbox" | "fritz") }

/// Routeur qui mène à Internet, d'après la route de ce PC et ce que disent les routeurs ajoutés.
fn sortie(pc: Option<&str>, l: &[(&Config, Option<&Etat>)]) -> Option<String> {
    let prive = |v: &str| v.split([' ', '/', '\n']).next().and_then(|v| v.parse::<std::net::Ipv4Addr>().ok()).filter(|a| a.is_private()).map(|a| a.to_string());
    let mut ip = pc.filter(|ip| l.is_empty() || l.iter().any(|(c, _)| c.ip == *ip || ip_voisine(&c.ip, ip))).map(String::from).or_else(|| {
        // VPN : la route du PC ne dit rien de la maison. Les bornes, elles, connaissent leur passerelle.
        let mut n: std::collections::BTreeMap<String, usize> = Default::default();
        for v in l.iter().filter_map(|x| x.1).flat_map(|e| &e.plus).filter(|x| x.0.to_lowercase().ends_with("passerelle")).filter_map(|x| prive(&x.1)) { *n.entry(v).or_default() += 1; }
        n.into_iter().max_by_key(|x| x.1).map(|x| x.0)
    })?;
    // Un routeur derrière un autre a une adresse « Internet » privée : la vraie box est au-dessus.
    for _ in 0..3 {
        let Some(e) = l.iter().find(|x| x.0.ip == ip).and_then(|x| x.1) else { break };
        let info = |k: &str| e.infos.iter().find(|i| i.0 == k).and_then(|i| prive(&i.1));
        let (Some(wan), haut) = (info("Adresse IPv4"), info("Passerelle Internet")) else { break };
        let Some((c, _)) = l.iter().find(|(c, _)| c.ip != ip && (Some(&c.ip) == haut.as_ref() || est_box(&c.genre) && ip_voisine(&c.ip, &wan))) else { break };
        ip = c.ip.clone();
    }
    Some(ip)
}

/// Nom d'utilisateur d'usine ; None si ce routeur n'en demande pas.
fn utilisateur_usine(genre: &str) -> Option<&'static str> { match genre { "openwrt" => Some("root"), "freebox" | "upnp" | "bbox" | "switch" => None, /* Nom fixe d'une box protégée par un simple mot de passe. */ "fritz" => Some("dslf-config"), _ => Some("admin") } }

/// `principal` ne compte que pour OpenWrt : en réplique, il n'a que son Wi-Fi à régler.
fn capacites(genre: &str, principal: bool) -> Capacites {
    let tout = Capacites { canal: true, clients: true, ports: true, parefeu: true, local: true, renommer: true, dhcp: true, blocage: true, reseau: true, cacher: true, plage: true, couper: true, upnp: true, dmz: true, ping: true, ..Default::default() };
    match genre {
        "livebox" => Capacites { niveaux: true, radio: true, oublier: true, ..tout },
        "freebox" => tout,
        "openwrt" if principal => Capacites { radio: true, ejecter: true, voisins: true, journal: true, nommer: true, reconnecter: true, ..tout },
        "openwrt" => Capacites { canal: true, radio: true, local: true, renommer: true, reseau: true, cacher: true, filtre: true, ejecter: true, voisins: true, journal: true, nommer: true, ..Default::default() },
        "mikrotik" if principal => Capacites { canal: false, renommer: false, radio: true, reseau: false, cacher: false, plage: false, ..tout },
        "mikrotik" => Capacites { radio: true, local: true, ..Default::default() },
        "unifi" if principal => Capacites { canal: false, radio: true, parefeu: false, plage: false, upnp: false, dmz: false, ping: false, ejecter: true, ..tout },
        "unifi" => Capacites { radio: true, local: true, renommer: true, blocage: true, reseau: true, cacher: true, ejecter: true, ..Default::default() },
        "asus" if principal => Capacites { canal: false, radio: true, renommer: false, reseau: false, cacher: false, plage: false, couper: false, ..tout },
        "asus" => Capacites { radio: true, local: true, ..Default::default() },
        "fritz" => Capacites { radio: true, clients: true, ports: true, local: true, renommer: true, blocage: true, couper: true, ..Default::default() },
        // Renommer y fixerait aussi l'adresse IP, et son blocage passe par un planning commun à plusieurs appareils.
        "bbox" => Capacites { voisins: true, oublier: true, renommer: false, blocage: false, ..tout },
        "miwifi" => Capacites { filtre: true, plage: principal, canal: true, radio: true, local: true, reseau: true, cacher: true, nommer: true, clients: principal, ports: principal, parefeu: principal, dhcp: principal, upnp: principal, dmz: principal, ..Default::default() },
        "upnp" => Capacites { ports: true, ..Default::default() },
        // Lu seulement : l'app ne change rien sur un switch.
        "switch" => Capacites { local: true, lecture: true, ..Default::default() },
        _ => Capacites { local: true, ..Default::default() },
    }
}

/// Dossier des réglages. RESEAU_DOSSIER sert aux essais, pour ne pas toucher aux vrais.
fn dossier() -> Option<PathBuf> {
    std::env::var_os("RESEAU_DOSSIER").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("ControleReseau")))
}

fn ecrire(nom: &str, v: &impl serde::Serialize) -> Res<()> {
    let d = dossier().ok_or(tr("dossier des réglages introuvable", "settings folder not found"))?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    std::fs::write(d.join(nom), serde_json::to_vec(v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn lire_config() -> Vec<Config> {
    dossier().and_then(|d| std::fs::read(d.join("routeurs.json")).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn lire_noms() -> Noms { dossier().and_then(|d| std::fs::read(d.join("noms.json")).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }

impl Config {
    fn de(t: &decouverte::Trouve) -> Option<Self> {
        let genre = t.genre?;
        Some(Self { id: format!("{genre}-{}", t.ip), genre: genre.into(), nom: t.nom.clone(), ip: t.ip.clone(), utilisateur: String::new() })
    }

    fn utilisateur(&self) -> String { if self.utilisateur.trim().is_empty() { utilisateur_usine(&self.genre).unwrap_or("").into() } else { self.utilisateur.trim().into() } }

    /// Noms d'enregistrement à effacer : l'actuel, et celui de la première version de l'app.
    fn cles(&self) -> Vec<&str> {
        let ancienne = match self.genre.as_str() { "livebox" => "livebox", "openwrt" => "ax3000t", "miwifi" => "mi4a", _ => return vec![&self.id] };
        vec![&self.id, ancienne]
    }

    fn mdp(&self) -> Option<String> { coffre(&self.id)?.get_password().ok() }
    fn oublier_mdp(&self) { for c in self.cles() { if let Some(c) = coffre(c) { let _ = c.delete_credential(); } } }
    fn oublier_cache(&self) { disque::finir(); for c in self.cles() { if let Some(f) = chemin_cache(c) { let _ = std::fs::remove_file(f); } } }
}

/// Nouvelle place de l'élément `i` : il passe devant un voisin quand la souris dépasse le milieu de ce voisin.
fn place_voulue(milieux: &[f32], i: usize, y: f32) -> usize {
    let avant = milieux[..i].iter().filter(|m| y < **m).count();
    let apres = milieux[i + 1..].iter().filter(|m| y > **m).count();
    i - avant + apres
}

/// Pastille dessinée : le caractère « ● » manque dans la police d'egui.
fn point(ui: &mut egui::Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 5.0, c);
}

/// Bouton qui modifie quelque chose : grisé pendant que l'appareil travaille.
fn action(ui: &mut egui::Ui, libre: bool, t: impl Into<egui::WidgetText>) -> egui::Response {
    ui.add_enabled(libre, egui::Button::new(t)).on_disabled_hover_text(tr("Disponible une fois l'appareil connecté", "Available once the device is connected"))
}

/// Largeur du texte le plus long d'une colonne, pour ne jamais couper une adresse.
fn largeur<'a>(ui: &egui::Ui, style: egui::TextStyle, textes: impl Iterator<Item = &'a str>) -> f32 {
    let police = style.resolve(ui.style());
    ui.fonts_mut(|f| textes.map(|t| f.layout_no_wrap(t.to_owned(), police.clone(), Color32::WHITE).size().x).fold(0.0, f32::max)).ceil() + 8.0
}

/// Ce qu'on a besoin de recopier ailleurs : une adresse IP ou MAC, un modèle, un numéro de série. Pas une durée ni une température.
fn a_copier(nom: &str, valeur: &str) -> bool {
    let mac = |m: &str| m.len() == 17 && m.split([':', '-']).filter(|x| x.len() == 2 && u8::from_str_radix(x, 16).is_ok()).count() == 6;
    nom == "Modèle" || nom.to_lowercase().contains("série") || valeur.split([' ', ',', '\n', '/']).any(|m| m.parse::<std::net::IpAddr>().is_ok() || mac(m))
}

/// Texte sélectionnable, à la ligne au-delà de `max`. Mis en forme d'avance : un tableau le centre dans sa ligne comme les autres cases.
fn texte_long(ui: &mut egui::Ui, t: &str, max: f32) -> egui::Response {
    let (police, c) = (egui::TextStyle::Body.resolve(ui.style()), ui.visuals().text_color());
    let mut mise = egui::text::LayoutJob::simple(t.to_owned(), police, c, max);
    // Même calage que les textes ordinaires, sinon 1 pixel d'écart avec la case voisine.
    mise.sections[0].format.valign = ui.layout().vertical_align();
    let g = ui.fonts_mut(|f| f.layout_job(mise));
    ui.add(egui::Label::new(g).selectable(true))
}

/// Copie dans le presse-papiers, confirmée par « Copié » en bas à droite de la fenêtre.
fn copier(ui: &egui::Ui, valeur: &str) {
    ui.ctx().copy_text(valeur.into());
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("copie"), Instant::now()));
}

const DUREE_COPIE: Duration = Duration::from_secs(2);
const FONDU_COPIE: Duration = Duration::from_millis(150);

/// Opacité du « Copié » selon le temps passé : un fondu au début et à la fin. Rien une fois la durée écoulée.
fn force_copie(passe: Duration) -> Option<f32> {
    let reste = DUREE_COPIE.checked_sub(passe).filter(|r| !r.is_zero())?;
    Some((passe.min(reste).as_secs_f32() / FONDU_COPIE.as_secs_f32()).min(1.0))
}

fn montrer_copie(ctx: &egui::Context) {
    let Some(quand) = ctx.data(|d| d.get_temp::<Instant>(egui::Id::unique("copie"))) else { return };
    let passe = quand.elapsed();
    let Some(force) = force_copie(passe) else { return };
    // Une image à la fois pendant un fondu, sinon rien avant le suivant.
    if force < 1.0 { ctx.request_repaint(); } else { ctx.request_repaint_after((DUREE_COPIE - FONDU_COPIE).saturating_sub(passe)); }
    let mut p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("copie")));
    p.set_opacity(force);
    let coche = p.layout_no_wrap(ic::BIEN.into(), egui::FontId::new(16.0, icones()), vert());
    let mot = p.layout_no_wrap(tr("Copié", "Copied").into(), egui::FontId::new(14.0, gras()), encre(255));
    const ECART: f32 = 10.0;
    let taille = egui::vec2(16.0 + coche.size().x + ECART + mot.size().x + 16.0, 40.0);
    // Au-dessus de la barre de messages.
    let r = egui::Rect::from_min_size(ctx.content_rect().right_bottom() - egui::vec2(24.0, PIED + 16.0) - taille, taille);
    p.add(ctx.global_style().visuals.popup_shadow.as_shape(r, 8));
    p.rect(r, 8, fond_bulle(), egui::Stroke::new(1.0_f32, voile(40)), egui::StrokeKind::Inside);
    let x = r.left() + 16.0;
    let suite = x + coche.size().x + ECART;
    p.galley(egui::pos2(x, r.center().y - coche.size().y / 2.0), coche, vert());
    p.galley(egui::pos2(suite, r.center().y - mot.size().y / 2.0), mot, encre(255));
}

/// Texte entier au survol, copié d'un clic.
fn copiable(ui: &mut egui::Ui, t: impl Into<RichText>, valeur: &str) {
    if valeur.is_empty() { return; }
    copiable_etiquette(ui, egui::Label::new(t.into()), valeur, egui::Sense::click());
}

/// Comme `copiable`. Avec `click_and_drag`, un clic lent ou un glissé pour sélectionner copie aussi ; pas dans une carte qu'on déplace.
fn copiable_etiquette(ui: &mut egui::Ui, l: egui::Label, valeur: &str, sens: egui::Sense) {
    if valeur.is_empty() { return; }
    let l = ui.add(l.selectable(false).sense(sens)).on_hover_cursor(egui::CursorIcon::PointingHand);
    if l.clicked() || l.drag_stopped() { copier(ui, valeur); }
    l.on_hover_text(f!("{valeur}\nCliquer pour copier" => "{valeur}\nClick to copy"));
}

/// Dernière lecture gardée sur le PC (aucun mot de passe dedans), pour un affichage immédiat.
fn chemin_cache(cle: &str) -> Option<PathBuf> { Some(dossier()?.join(format!("{cle}.json"))) }

fn lire_cache(c: &Config) -> Option<Etat> { serde_json::from_slice(&std::fs::read(chemin_cache(&c.id)?).ok()?).ok() }

/// Un cache raté n'empêche rien : l'app relit simplement la box.
fn ecrire_cache(cle: &str, e: Etat) { let nom = format!("{cle}.json"); disque::plus_tard(move || { let _ = ecrire(&nom, &e); }); }

/// Le routeur a rejeté le mot de passe. À ne pas confondre avec une « connexion refusée » : routeur éteint ou qui redémarre.
fn mdp_refuse(x: &str) -> bool { (x.starts_with("Mot de passe") && x.contains("refusé")) || x.starts_with("Password rejected") }

fn coffre(cle: &str) -> Option<keyring::Entry> { keyring::Entry::new(&std::env::var("RESEAU_COFFRE").unwrap_or(SERVICE.into()), cle).ok() }

/// Page web d'un appareil : la première adresse qui répond, parmi les ports habituels.
fn page_web(ip: std::net::Ipv4Addr) -> Option<String> {
    let essais: Vec<_> = [80, 443, 11443, 8080, 8443, 8123, 8006, 8081, 8090, 5000, 9090].into_iter()
        .map(|p| (p, thread::spawn(move || std::net::TcpStream::connect_timeout(&(ip, p).into(), Duration::from_millis(2500)).is_ok()))).collect();
    let ouverts: Vec<u16> = essais.into_iter().filter_map(|(p, t)| t.join().unwrap_or(false).then_some(p)).collect();
    ouverts.first().map(|p| match p { 80 => format!("http://{ip}/"), 443 => format!("https://{ip}/"), 11443 | 8443 | 8006 => format!("https://{ip}:{p}/"), _ => format!("http://{ip}:{p}/") })
}

fn il_y_a(s: u64) -> String {
    match s { 0..=59 => f!("il y a {s} s" => "{s} s ago"), 60..=3599 => f!("il y a {} min" => "{} min ago", s / 60), 3600..=86399 => f!("il y a {} h" => "{} h ago", s / 3600), _ => f!("il y a {} j" => "{} d ago", s / 86400) }
}

/// Lecture coupée en route : la liste d'appareils vide ne veut rien dire, on garde la précédente.
fn garder_appareils(e: &mut Etat, avant: Option<&Etat>) {
    if let Some(a) = avant.filter(|a| e.clients.is_empty() && !e.avertissements.is_empty() && !a.clients.is_empty()) { e.clients = a.clients.clone(); }
}

/// Fil d'un appareil : une commande passe toujours avant l'étape de lecture suivante.
/// Sans rien à faire, il relit l'appareil tout seul, ou retente une connexion ratée.
fn travailler(mut r: Box<dyn Routeur>, rx: Receiver<Cmd>, tx: Sender<Evt>, mut courant: Option<Etat>, mut intervalle: Duration, reveiller: impl Fn(), horloge: impl Fn() -> SystemTime) {
    let mut lecture: Option<(usize, Etat)> = None;
    let mut connecte = false;
    let mut reessai: Option<(String, String)> = None;
    let mut prochaine = Instant::now() + intervalle;
    // Sortie de veille : essais ratés à passer sous silence, le temps que le réseau du PC revienne.
    let mut patience = 0;
    loop {
        let cmd = if lecture.is_some() {
            match rx.try_recv() { Ok(c) => Some(c), Err(TryRecvError::Empty) => None, Err(_) => return }
        } else {
            let avant = horloge();
            let recu = rx.recv_timeout(prochaine.saturating_duration_since(Instant::now()).min(PAS));
            // Une attente de quelques secondes qui en a duré bien plus : le PC dormait.
            if horloge().duration_since(avant).is_ok_and(|d| d > PAS + Duration::from_secs(20)) {
                patience = ESSAIS;
                prochaine = Instant::now() + REPRISE;
            }
            match recu {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) if Instant::now() < prochaine => continue,
                Err(RecvTimeoutError::Timeout) => {
                    prochaine = Instant::now() + intervalle;
                    let c = if connecte { Some(Cmd::Lire) } else { reessai.take().map(|(u, m)| Cmd::Connecter(u, m)) };
                    if c.is_none() { continue; }
                    if tx.send(Evt::Debut).is_err() { return; }
                    reveiller();
                    c
                }
            }
        };
        let e = match cmd {
            Some(Cmd::Connecter(u, m)) => {
                prochaine = Instant::now() + intervalle;
                r.utilisateur(&u);
                let x = r.connecter(&m);
                if let (Ok(()), Some(j)) = (&x, r.jeton()) { let _ = tx.send(Evt::Jeton(j)); }
                connecte = x.is_ok();
                // Appareil injoignable : on réessaiera. Un mot de passe refusé, jamais.
                reessai = x.as_ref().is_err_and(|x| !mdp_refuse(x) && (r.sans_mdp() || !m.is_empty())).then_some((u, m));
                Evt::Connecte(x)
            }
            Some(Cmd::Intervalle(d)) => { intervalle = d; prochaine = Instant::now() + d; continue }
            Some(Cmd::Lire) => { prochaine = Instant::now() + intervalle; lecture = Some((0, Etat::default())); continue }
            Some(Cmd::Prises) => { let l = if connecte { r.lire_prises().ok() } else { None }; Evt::Prises(l, Instant::now()) }
            Some(Cmd::Agir(a)) => {
                let resultat = match &a { Action::ModifierRegle(avant, n) => r.modifier_regle(avant, n), a => r.agir(a) };
                // Un renommage refusé ne doit pas être affiché ; le reste est relu même après une erreur.
                let relire = resultat.is_ok() || !matches!(a, Action::Renommer(..));
                let _ = tx.send(Evt::Fait(resultat));
                reveiller();
                if relire {
                    if let Some(e) = &mut courant { let _ = r.relire(&a, e); }
                    // La lecture en cours a pu passer avant la commande : on la corrige aussi.
                    if let Some((n, e)) = lecture.as_mut().filter(|(n, _)| *n > 0) {
                        let deja = std::mem::take(&mut e.avertissements);
                        if *n < r.etapes() { let _ = r.relire(&a, e); }
                        e.avertissements.splice(0..0, deja);
                    }
                }
                Evt::Relu(courant.clone())
            }
            None => {
                let Some((mut n, mut e)) = lecture.take() else { continue };
                let avant = horloge();
                match r.lire_etape(n, &mut e) {
                    Err(x) => {
                        // Le PC s'est endormi pendant la lecture.
                        if horloge().duration_since(avant).is_ok_and(|d| d > Duration::from_secs(180)) { patience = ESSAIS; }
                        Evt::Etat(Err(x))
                    }
                    Ok(()) => {
                        n += 1;
                        if n == r.etapes() { garder_appareils(&mut e, courant.as_ref()); courant = Some(e.clone()); Evt::Etat(Ok(e)) }
                        else { lecture = Some((n, e.clone())); Evt::Partiel(e) }
                    }
                }
            }
        };
        match &e {
            // Un mot de passe refusé se dit tout de suite.
            Evt::Connecte(Err(x)) | Evt::Etat(Err(x)) if patience > 0 && !mdp_refuse(x) => { patience -= 1; prochaine = Instant::now() + REPRISE; continue }
            Evt::Connecte(_) | Evt::Etat(_) => patience = 0,
            _ => {}
        }
        if tx.send(e).is_err() { return }
        reveiller();
    }
}

/// Plus longue attente d'un coup : c'est aussi le délai pour remarquer une sortie de veille.
const PAS: Duration = Duration::from_secs(5);
const ESSAIS: u32 = 8;
#[cfg(not(test))]
const REPRISE: Duration = Duration::from_secs(5);
#[cfg(test)]
const REPRISE: Duration = Duration::from_millis(30);

impl Fiche {
    fn new(c: Config, intervalle: Duration, ctx: &egui::Context) -> Self {
        let (tx, rx_cmd) = channel::<Cmd>();
        let (tx_evt, rx) = channel();
        let ctx = ctx.clone();
        #[cfg_attr(not(debug_assertions), allow(unused_mut))]
        let mut cache = lire_cache(&c);
        // Essais : fausse clé Wi-Fi, pour voir le QR code sans routeur.
        #[cfg(debug_assertions)]
        if let (Ok(k), Some(e)) = (std::env::var("RESEAU_CLE"), &mut cache) { for r in &mut e.radios { r.cle = Some(Secret(k.clone())); } }
        let depart = cache.clone();
        let routeur = fabriquer(&c.genre, &c.ip);
        // Un fil par routeur : une box lente ne bloque ni la fenêtre ni les autres.
        thread::spawn(move || travailler(routeur, rx_cmd, tx_evt, depart, intervalle, || ctx.request_repaint(), SystemTime::now));
        let mut f = Self { c, tx, rx, connecte: false, occupe: false, mdp: String::new(),
            retenir: true, ancien: cache.is_some(), etat: cache.map(Arc::new), lu: None, message: None, fait_le: Instant::now(), discret: false, attente: VecDeque::new(), debits: Debits { releve: None, vus: vec![], en_cours: false, prochain: Instant::now() } };
        // Essais : RESEAU_FAUX montre chaque routeur enregistré comme connecté, avec un trafic et des appels inventés. Rien n'est envoyé.
        #[cfg(debug_assertions)]
        if std::env::var_os("RESEAU_FAUX").is_some() { f.simuler(); return f; }
        // Essais : RESEAU_MDP connecte la Livebox, ou un faux routeur de ce PC, sans rien enregistrer.
        let essai = std::env::var("RESEAU_MDP").ok().filter(|_| f.c.genre == "livebox" || f.c.ip.starts_with("127."));
        f.retenir = essai.is_none();
        if let Some(m) = essai.or_else(|| f.c.mdp()).or_else(|| matches!(f.c.genre.as_str(), "upnp" | "switch").then(String::new)) { f.mdp = m; f.connecter(); }
        f
    }

    #[cfg(debug_assertions)]
    fn simuler(&mut self) {
        (self.connecte, self.ancien, self.lu, self.retenir) = (true, false, Some(Instant::now()), false);
        let Some(e) = self.etat.as_mut().map(Arc::make_mut) else { return };
        self.debits.en_cours = true;
        self.debits.releve = Some((Instant::now() + Duration::from_secs(3600), vec![]));
        self.debits.vus = e.prises.iter().enumerate().filter(|p| p.1.branchee).map(|(i, p)| (p.nom.clone(), 380e3 * (i % 3 + 1) as f64, 1.9e6 * (i % 4 + 1) as f64)).collect();
        if self.c.genre != "livebox" || std::env::var("RESEAU_FAUX").is_ok_and(|v| v == "sans") { return; }
        let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let a = |h: i64, nom: &str, numero: &str, entrant, manque, duree| Appel { entrant, manque, nom: nom.into(), numero: numero.into(), date: livebox::date(&serde_json::Value::from(iso(t - h * 3600))), duree };
        e.telephone = Some(Telephone { lignes: vec![Ligne { nom: "Ligne".into(), numero: "+33199000012".into(), marche: true }, Ligne { nom: "Prise 1".into(), numero: String::new(), marche: true }],
            appels: vec![a(1, "Camille", "0199001234", true, true, 0), a(3, "Atelier", "0199005678", true, false, 312), a(5, "", "0639980042", false, false, 74), a(30, "Mairie", "0199007700", true, false, 128), a(52, "", "", true, true, 0)] });
    }

    fn connecter(&mut self) { self.envoyer(Cmd::Connecter(self.c.utilisateur(), self.mdp.clone())); }

    /// Relit tout, et le montre dans la barre du bas. Une lecture automatique déjà en route devient visible, sans repartir de zéro.
    fn actualiser(&mut self) {
        if !self.connecte { return; }
        if self.occupe { self.discret = false; } else { self.envoyer(Cmd::Lire); }
    }

    fn capacites(&self) -> Capacites { capacites(&self.c.genre, self.etat.as_deref().is_some_and(|e| e.principal)) }

    fn envoyer(&mut self, c: Cmd) {
        if let Cmd::Agir(a) = &c {
            noter(Niveau::Info, &self.c.nom, f!("Demande : {}" => "Request: {}", a.titre()));
            if let Some(e) = &mut self.etat { a.anticiper(Arc::make_mut(e)); }
            self.attente.push_back(a.clone());
        } else {
            self.occupe = true;
            self.discret = false;
            if self.message.as_ref().is_some_and(|m| m.0) { self.message = None; }
        }
        let _ = self.tx.send(c);
    }

    /// Entre deux relevés du débit : une box répond lentement, on la laisse souffler.
    fn rythme(&self) -> Duration { Duration::from_secs(match self.c.genre.as_str() { "livebox" => 15, "openwrt" => 3, _ => 5 }) }

    /// Demande un relevé si c'est l'heure. Il passe entre deux étapes d'une lecture et ne s'affiche pas dans la file d'attente.
    fn suivre_debit(&mut self) {
        if !self.connecte || self.debits.en_cours || Instant::now() < self.debits.prochain { return; }
        self.debits.en_cours = self.tx.send(Cmd::Prises).is_ok();
    }

    /// Vrai si une modification peut être envoyée ou mise en file d'attente.
    fn libre(&self) -> bool { self.etat.is_some() && (self.connecte || (self.occupe && self.ancien)) }

    /// Occupé, et l'utilisateur doit le savoir.
    fn travaille(&self) -> bool { self.occupe && !self.discret }

    /// Couleur et mot pour dire où en est l'appareil.
    fn situation(&self) -> (Color32, &'static str) {
        if self.travaille() { (orange(), if self.connecte { tr("lecture en cours", "reading") } else { tr("connexion…", "signing in…") }) }
        else if self.connecte { (vert(), tr("connecté", "connected")) }
        else { (encre(160), tr("non connecté", "not connected")) }
    }

    /// Vrai si rien n'est en cours : exigé pour redémarrer.
    fn repos(&self) -> bool { self.connecte && !self.occupe && self.attente.is_empty() }

    /// Affiche l'état lu, avec par-dessus les modifications encore en attente.
    fn afficher(&mut self, mut e: Etat) {
        self.garder_maj(&mut e);
        for a in &self.attente { a.anticiper(&mut e); }
        // Le relevé en direct est plus récent que la dernière lecture complète.
        if let Some((_, l)) = self.debits.releve.as_ref().filter(|(t, _)| t.elapsed() < Duration::from_secs(60)) { e.prises = l.clone(); }
        self.etat = Some(Arc::new(e));
    }

    /// Le routeur ne retient pas ce que l'app a trouvé en cherchant une mise à jour : on garde ce qu'on savait, tant que la version est la même.
    fn garder_maj(&self, e: &mut Etat) {
        let (Some(n), Some(v)) = (&mut e.maj, self.etat.as_deref().and_then(|e| e.maj.as_ref())) else { return };
        if n.version == v.version && n.nouvelle.is_empty() { (n.nouvelle, n.notes, n.autre) = (v.nouvelle.clone(), v.notes.clone(), v.autre.clone()); }
    }

    fn recevoir(&mut self) {
        if self.message.as_ref().is_some_and(|m| m.0) && self.fait_le.elapsed() > Duration::from_secs(if self.message.as_ref().is_some_and(|m| m.1.len() > 60) { 20 } else { 6 }) { self.message = None; }
        while let Ok(e) = self.rx.try_recv() {
            if matches!(e, Evt::Connecte(_) | Evt::Etat(_)) { (self.occupe, self.discret) = (false, false); }
            match e {
                Evt::Debut => if !self.occupe { (self.occupe, self.discret) = (true, self.connecte); },
                Evt::Jeton(j) => self.mdp = j,
                Evt::Prises(l, t) => {
                    self.debits.en_cours = false;
                    self.debits.prochain = Instant::now() + if l.is_some() { self.rythme() } else { Duration::from_secs(60) };
                    if let Some(l) = l { if let Some(e) = &mut self.etat { Arc::make_mut(e).prises = l.clone(); } self.debits.noter(l, t); } else { self.debits.vus.clear(); }
                }
                // Seulement au premier chargement : ensuite on garde l'ancien état complet à l'écran.
                Evt::Partiel(s) => if self.lu.is_none() && !self.ancien { self.afficher(s); },
                Evt::Connecte(Ok(())) => {
                    self.connecte = true;
                    self.message = None;
                    noter(Niveau::Ok, &self.c.nom, tr("Connecté", "Connected"));
                    // Déjà dans le coffre : pas de nouvelle écriture à chaque lancement.
                    if self.retenir && !self.mdp.is_empty() && self.c.mdp().as_ref() != Some(&self.mdp) {
                        if let Some(Err(x)) = coffre(&self.c.id).map(|c| c.set_password(&self.mdp)) {
                            noter(Niveau::Erreur, &self.c.nom, f!("Mot de passe non enregistré : {x}" => "Password not saved: {x}"));
                        }
                    }
                    self.mdp.clear();
                    self.envoyer(Cmd::Lire);
                }
                Evt::Connecte(Err(x)) => {
                    self.connecte = false;
                    noter(Niveau::Erreur, &self.c.nom, &x);
                    // Un mot de passe refusé est oublié, pour ne pas le renvoyer au prochain lancement.
                    if mdp_refuse(&x) { self.c.oublier_mdp(); self.mdp.clear(); }
                    self.message = Some((false, x));
                }
                Evt::Etat(Ok(mut s)) => {
                    self.garder_maj(&mut s);
                    noter(Niveau::Info, &self.c.nom, f!("Lecture terminée, {} appareil(s) connecté(s)" => "Read finished, {} device(s) connected", s.clients.iter().filter(|c| c.actif).count()));
                    for a in &s.avertissements { noter(Niveau::Attention, &self.c.nom, f!("Lecture partielle : {a}" => "Partial read: {a}")); }
                    ecrire_cache(&self.c.id, s.clone()); self.ancien = false; self.afficher(s); self.lu = Some(Instant::now());
                    // Tout va bien de nouveau : ni l'erreur d'avant ni le dernier « fait » n'ont de raison de rester.
                    self.message = None;
                }
                Evt::Etat(Err(x)) => { noter(Niveau::Erreur, &self.c.nom, &x); self.message = Some((false, x)); }
                Evt::Fait(r) => {
                    let a = self.attente.pop_front();
                    // Le dernier relevé montre encore l'ancien réglage.
                    if matches!(a, Some(Action::Port(..))) { self.debits.releve = None; }
                    let titre = a.as_ref().map(|a| a.titre()).unwrap_or_default();
                    let (ok, m) = match r { Ok(m) if a.is_some_and(|a| a.bavarde()) => (true, m), Ok(_) => (true, f!("{titre} : fait" => "{titre}: done")), Err(x) => (false, f!("{titre} : {x}" => "{titre}: {x}")) };
                    noter(if ok { Niveau::Ok } else { Niveau::Erreur }, &self.c.nom, &m);
                    self.message = Some((ok, m));
                    self.fait_le = Instant::now();
                }
                Evt::Relu(s) => if let Some(mut s) = s { self.garder_maj(&mut s); ecrire_cache(&self.c.id, s.clone()); self.afficher(s); },
            }
        }
    }
}

#[derive(PartialEq, Clone, Debug)]
enum Page { Accueil, Decouverte, Carte, Journal, Analyse, Reglages, Routeur(String, Onglet) }

#[derive(PartialEq, Clone, Copy, Debug)]
enum Onglet { Resume, Appareils, Wifi, Ports, Parefeu, Dhcp, Telephone, Systeme }

struct Demande { fiche: usize, action: Action, texte: String, mot: Option<&'static str>, saisie: String }

/// Renommage en cours, et sur quels routeurs l'enregistrer.
struct Renommage { mac: String, ancien: String, nom: String, cibles: Vec<(usize, bool)> }

/// Noms gardés par l'app, pour les routeurs qui ne savent pas en enregistrer : routeur, puis adresse MAC.
type Noms = HashMap<String, HashMap<String, String>>;

struct App {
    fiches: Vec<Fiche>,
    page: Page,
    /// Pages d'avant et d'après, comme dans un navigateur.
    avant: Vec<Page>,
    apres: Vec<Page>,
    recherche: decouverte::Recherche,
    /// Adresse tapée dans Découverte, et réponse attendue.
    ajout: String,
    ajout_rx: Option<Receiver<Res<decouverte::Trouve>>>,
    ajout_erreur: Option<String>,
    /// Routeur à retirer, en attente de confirmation.
    retrait: Option<usize>,
    /// Routeur tenu à la souris : la liste où il a été pris (menu ou accueil), et son identifiant.
    tenu: Option<(&'static str, String)>,
    reglages: Reglages,
    barre: barre::Barre,
    /// Journal : seulement les problèmes.
    problemes: bool,
    /// Dernier journal téléchargé, ou l'erreur.
    telecharge: Option<Res<PathBuf>>,
    fenetre: isize,
    cadence: cadence::Cadence,
    /// Dernière lecture des couleurs et de la transparence de Windows.
    apparence_lue: Option<Instant>,
    liste_gardee: vues::Garde<vues::CleListe, vues::Liste>,
    carte_gardee: vues::Garde<vues::CleCarte, vues::Carte>,
    /// Fond à poser dès que la fenêtre est visible.
    fond_attendu: bool,
    /// Fond de Windows réellement affiché.
    mica: bool,
    /// Effets de transparence allumés dans Windows. Sans eux, le fond est toujours simple.
    transparent: bool,
    /// Thème clair posé, None avant la première image.
    theme: Option<bool>,
    /// Recherche de la page web d'un appareil : son IP, et la réponse (None = aucune page).
    page_rx: Option<(String, Receiver<Option<String>>)>,
    sans_page: Option<String>,
    #[cfg(debug_assertions)]
    gestes: usize,
    filtre: String,
    tri_appels: telephone::Tri,
    demande: Option<Demande>,
    /// Fiche ouverte : appareil, IP à réserver.
    detail: Option<(Client, String)>,
    renommer: Option<Renommage>,
    /// Fenêtres des réglages avancés (nom du Wi-Fi, horaires).
    avance: avance::Avance,
    noms: Noms,
    maj: maj::Maj,
    /// Réseau Wi-Fi dont le QR code est affiché.
    qr: Option<String>,
    /// Onglet Appareils : carte au lieu de la liste.
    en_carte: bool,
    /// Appareils (MAC) que « Voir » vient de montrer : dans la liste même hors ligne, jusqu'au changement de page.
    montres: Vec<String>,
    /// Contour autour d'eux, jusqu'au prochain clic ; et liste à faire défiler jusqu'à eux.
    contour: bool,
    viser: bool,
    /// Image du QR code enregistrée, ou l'erreur.
    qr_image: Option<Res<PathBuf>>,
    hors_ligne: bool,
    regle: NouvelleRegle,
    /// Règle en cours de modification dans le formulaire des ports, et son routeur.
    modifiee: Option<(String, Regle, NouvelleRegle)>,
    ouverture: Ouverture,
    /// Règle de pare-feu en cours d'écriture.
    filtre_neuf: Filtre,
    /// Textes tapés dans les réglages simples : (routeur, réglage).
    saisies: HashMap<(String, String), String>,
    /// Port de switch en cours de modification : routeur, avant, après, VLAN tapé.
    /// Ce que Windows sait du réseau : routeur de sortie, IP → MAC. Relu toutes les 10 s.
    sortie: (Option<Instant>, Option<String>, HashMap<String, String>),
    port_modifie: Option<(String, ReglagePort, ReglagePort, String)>,
    dmz: String,
    reserve: (String, String),
    analyses: nmap::Analyses,
    /// nmap trouvé sur le PC.
    nmap: bool,
    /// IP ou nom tapé dans la page Analyse.
    cible: String,
    complet: bool,
    /// IP du résultat affiché.
    vue: String,
}

impl App {
    /// `avance` : réglages et journal, lus pendant que le pilote graphique se charge.
    fn new(cc: &eframe::CreationContext<'_>, avance: thread::JoinHandle<Reglages>) -> Self {
        let ctx = &cc.egui_ctx;
        installer(ctx);
        let reglages = avance.join().unwrap_or_else(|_| Reglages::lire());
        langue::choisir(reglages.langue);
        raccourcis::suivre_logo();
        noter(Niveau::Info, "App", f!("Démarrage, version {}" => "Starting, version {}", env!("CARGO_PKG_VERSION")));
        let args: Vec<String> = std::env::args().collect();
        if let [_, a, bilan] = &args[..] { if a == "--apres-maj" {
            if bilan == "ok" { noter(Niveau::Ok, "App", tr("Mise à jour installée", "Update installed")); } else { noter(Niveau::Erreur, "App", f!("Mise à jour non installée ({bilan}) : l'ancienne version reste en place" => "Update not installed ({bilan}): the old version stays in place")); }
        } }
        let fenetre = fenetre(cc);
        let fiches = lire_config().into_iter().map(|c| Fiche::new(c, reglages.intervalle(), ctx)).collect();
        let analyses = nmap::Analyses::new(reglages.garder_analyses);
        let mut a = Self { fiches, page: Page::Accueil, avant: vec![], apres: vec![], recherche: Default::default(), ajout: String::new(), ajout_rx: None, ajout_erreur: None, retrait: None, tenu: None, mica: false, transparent: transparence(), theme: None, fond_attendu: false, fenetre, cadence: cadence::Cadence::new(fenetre), apparence_lue: None, liste_gardee: Default::default(), carte_gardee: Default::default(), barre: Default::default(), problemes: false, telecharge: None, page_rx: None, sans_page: None,
            #[cfg(debug_assertions)]
            gestes: 0,
            filtre: String::new(), tri_appels: Default::default(), montres: vec![], contour: false, viser: false, demande: None, detail: None, renommer: None, avance: Default::default(), noms: lire_noms(), maj: maj::Maj::new(), qr: None, en_carte: false, qr_image: None, hors_ligne: reglages.hors_ligne, reglages, dmz: String::new(), reserve: Default::default(),
            regle: NouvelleRegle { proto: "TCP".into(), ..Default::default() },
            modifiee: None,
            ouverture: Ouverture::default(),
            filtre_neuf: Filtre::default(),
            saisies: HashMap::new(),
            port_modifie: None,
            sortie: Default::default(),
            analyses, nmap: nmap::trouver().is_some(), cible: String::new(), complet: false, vue: String::new() };
        maj::ranger();
        // Version de test : ouvre la page Analyse et lance une analyse.
        #[cfg(debug_assertions)]
        if let Ok(ip) = std::env::var("RESEAU_ANALYSE") { a.analyser_ip(&ip, false); }
        a.page_ouverte();
        a
    }

    fn aller(&mut self, p: Page) {
        if p == self.page { return; }
        self.apres.clear();
        self.avant.push(std::mem::replace(&mut self.page, p));
        self.page_ouverte();
    }

    fn reculer(&mut self) { if let Some(p) = self.avant.pop() { self.apres.push(std::mem::replace(&mut self.page, p)); self.page_ouverte(); } }
    fn avancer(&mut self) { if let Some(p) = self.apres.pop() { self.avant.push(std::mem::replace(&mut self.page, p)); self.page_ouverte(); } }

    fn page_ouverte(&mut self) { self.filtre.clear(); self.telecharge = None; self.qr = None; self.qr_image = None; self.montres.clear(); self.contour = false; }

    /// F5 relit tous les routeurs connectés. La touche gardée enfoncée ne compte qu'une fois.
    fn touche_actualiser(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::F5, pressed: true, repeat: false, .. }))) { for f in &mut self.fiches { f.actualiser(); } }
    }

    /// Boutons latéraux de la souris, ou Alt + flèches. Une fenêtre ouverte se ferme d'abord.
    fn historique(&mut self, ctx: &egui::Context) {
        let (recule, avance) = ctx.input(|i| (i.pointer.button_pressed(egui::PointerButton::Extra1) || (i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft)),
            i.pointer.button_pressed(egui::PointerButton::Extra2) || (i.modifiers.alt && i.key_pressed(egui::Key::ArrowRight))));
        if self.demande.is_some() || self.detail.is_some() || self.renommer.is_some() || self.retrait.is_some() || self.avance.ouverte() {
            if recule { self.avance.fermer(); if self.demande.is_some() { self.demande = None; } else { self.detail = None; self.renommer = None; self.retrait = None; } }
            return;
        }
        if recule { self.reculer(); } else if avance { self.avancer(); }
    }

    /// Routeur de la page affichée.
    fn choisi(&self) -> Option<usize> { let Page::Routeur(id, _) = &self.page else { return None }; self.fiches.iter().position(|f| f.c.id == *id) }
    /// Routeur à qui vont les commandes : celui de la page, sinon la box.
    fn courant(&self) -> usize { self.choisi().or_else(|| self.boite_n()).unwrap_or(0) }

    /// La box qui connaît les noms et les adresses : celle affichée, sinon une box, sinon un routeur principal, sinon celui qui en sait le plus. Aucune marque n'est obligatoire.
    fn boite_n(&self) -> Option<usize> {
        let gere = |f: &Fiche| f.capacites().clients;
        self.choisi().filter(|i| gere(&self.fiches[*i])).or_else(|| self.sortie_n().filter(|i| gere(&self.fiches[*i]))).or_else(|| self.fiches.iter().position(|f| gere(f) && est_box(&f.c.genre))).or_else(|| self.fiches.iter().position(gere))
            .or_else(|| self.fiches.iter().position(|f| est_box(&f.c.genre))).or_else(|| self.fiches.iter().position(|f| f.capacites().local)).or_else(|| (!self.fiches.is_empty()).then_some(0))
    }
    /// Adresse du routeur qui mène vraiment à Internet : celui par où sort ce PC, sinon (VPN) celui que désignent les routeurs ajoutés.
    fn sortie_ip(&self) -> Option<String> { sortie(self.sortie.1.as_deref(), &self.fiches.iter().map(|f| (&f.c, f.etat.as_deref())).collect::<Vec<_>>()) }
    fn sortie_n(&self) -> Option<usize> { let ip = self.sortie_ip()?; self.fiches.iter().position(|f| f.c.ip == ip) }

    /// La vraie box Internet, si elle est dans l'app. Un PC qui sort par un autre appareil n'empêche pas de reconnaître une box du même réseau.
    fn internet_n(&self) -> Option<usize> {
        let ip = self.sortie_ip();
        self.sortie_n().or_else(|| (0..self.fiches.len()).filter(|i| { let f = &self.fiches[*i]; (est_box(&f.c.genre) || f.capacites().clients) && ip.as_ref().is_none_or(|ip| ip_voisine(&f.c.ip, ip)) }).min_by_key(|i| !est_box(&self.fiches[*i].c.genre)))
    }
    fn boite(&self) -> Option<&Fiche> { self.boite_n().map(|i| &self.fiches[i]) }
    fn boite_ip(&self) -> String { self.boite().map(|f| f.c.ip.clone()).unwrap_or_default() }
    fn boite_libre(&self) -> bool { self.boite().is_some_and(Fiche::libre) }
    fn sur_principal(&self) -> bool { self.fiches.get(self.courant()).is_some_and(|f| f.capacites().clients) }
    fn clients(&self) -> impl Iterator<Item = &Client> { self.boite().and_then(|f| f.etat.as_deref()).into_iter().flat_map(|e| &e.clients) }

    /// (en Wi-Fi, total) des appareils actifs vus par au moins un routeur.
    fn vus_partout(&self) -> (usize, usize) {
        let mut l: HashMap<&str, bool> = HashMap::new();
        for c in self.fiches.iter().filter_map(|f| f.etat.as_deref()).flat_map(|e| &e.clients).filter(|c| c.actif && !c.mac.is_empty()) { *l.entry(&c.mac).or_default() |= c.lien.starts_with("Wi-Fi"); }
        // Les routeurs eux-mêmes ne comptent pas.
        for m in self.fiches.iter().map(|f| &f.c.ip).chain(&self.sortie_ip()).filter_map(|ip| self.sortie.2.get(ip)) { l.remove(m.as_str()); }
        (l.values().filter(|x| **x).count(), l.len())
    }

    /// Appareils vus par ce routeur. Un nom ou une adresse qu'il ne connaît pas vient de la box.
    fn clients_de(&self, i: usize) -> Vec<Client> {
        let f = &self.fiches[i];
        let Some(e) = &f.etat else { return vec![] };
        let connus: HashMap<&str, &Client> = self.clients().map(|c| (c.mac.as_str(), c)).collect();
        let noms = self.noms.get(&f.c.id);
        e.clients.iter().cloned().map(|mut c| {
            if let Some(b) = connus.get(c.mac.as_str()) {
                // Certains routeurs donnent l'adresse MAC à la place du nom.
                if c.nom.is_empty() || c.nom.eq_ignore_ascii_case(&c.mac) { c.nom = b.nom.clone(); }
                if c.ip.is_empty() { c.ip = b.ip.clone(); }
                if c.details.is_empty() { c.details = b.details.clone(); }
            }
            if let Some(n) = noms.and_then(|n| n.get(&c.mac)) { c.nom = n.clone(); }
            c
        }).collect()
    }

    /// Fenêtre de renommage : le routeur affiché est coché, les autres qui connaissent l'appareil sont proposés.
    fn ouvrir_renommer(&mut self, c: &Client) {
        let ici = self.courant();
        let mut cibles = vec![(ici, true)];
        cibles.extend((0..self.fiches.len()).filter(|i| *i != ici && self.fiches[*i].etat.as_deref().is_some_and(|e| e.clients.iter().any(|x| x.mac == c.mac))).map(|i| (i, false)));
        self.renommer = Some(Renommage { mac: c.mac.clone(), ancien: c.nom.clone(), nom: c.nom.clone(), cibles });
    }

    fn enregistrer(&mut self) {
        let l: Vec<&Config> = self.fiches.iter().map(|f| &f.c).collect();
        if let Err(x) = ecrire("routeurs.json", &l) { self.ajout_erreur = Some(f!("Liste des routeurs non enregistrée : {x}" => "Router list not saved: {x}")); }
    }

    /// Déplace le routeur tenu à la souris. Menu et accueil montrent la même liste : l'ordre change des deux côtés à la fois.
    fn deplacer(&mut self, ctx: &egui::Context, liste: &'static str, places: &[egui::Response]) {
        if let Some(i) = places.iter().position(|r| r.drag_started_by(egui::PointerButton::Primary)) { self.tenu = Some((liste, self.fiches[i].c.id.clone())); }
        let Some((_, id)) = self.tenu.as_ref().filter(|t| t.0 == liste) else { return };
        let (souris, appuye) = ctx.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down()));
        if let (Some(p), Some(i)) = (souris, self.fiches.iter().position(|f| f.c.id == *id)) {
            let milieux: Vec<f32> = places.iter().map(|r| r.rect.center().y).collect();
            let vers = place_voulue(&milieux, i, p.y);
            if vers != i { let f = self.fiches.remove(i); self.fiches.insert(vers, f); ctx.request_repaint(); }
        }
        if appuye { ctx.set_cursor_icon(egui::CursorIcon::Grabbing); } else { self.tenu = None; self.enregistrer(); }
    }
    fn est_tenu(&self, id: &str) -> bool { self.tenu.as_ref().is_some_and(|t| t.1 == id) }

    fn ajouter(&mut self, t: &decouverte::Trouve, ctx: &egui::Context) {
        let Some(c) = Config::de(t) else { return };
        let id = c.id.clone();
        if !self.fiches.iter().any(|f| f.c.id == id) {
            // Un routeur qu'on ajoute demande toujours ses identifiants : rien n'est repris d'avant.
            if let Some(x) = coffre(&id) { let _ = x.delete_credential(); }
            disque::finir();
            if let Some(x) = chemin_cache(&id) { let _ = std::fs::remove_file(x); }
            noter(Niveau::Info, &c.nom, f!("Routeur ajouté ({})" => "Router added ({})", c.ip));
            self.fiches.push(Fiche::new(c, self.reglages.intervalle(), ctx));
            self.enregistrer();
        }
        self.aller(Page::Routeur(id, Onglet::Resume));
    }

    fn retirer(&mut self, i: usize) {
        let f = self.fiches.remove(i);
        f.c.oublier_mdp();
        f.c.oublier_cache();
        if self.noms.remove(&f.c.id).is_some() { let _ = ecrire("noms.json", &self.noms); }
        self.barre.oublier(&f.c.id);
        noter(Niveau::Info, &f.c.nom, tr("Routeur retiré, identifiants effacés", "Router removed, credentials erased"));
        let garder = |p: &Page| !matches!(p, Page::Routeur(id, _) if *id == f.c.id);
        self.avant.retain(garder);
        self.apres.retain(garder);
        if matches!(self.page, Page::Routeur(..)) && self.choisi().is_none() { self.page = Page::Accueil; }
        self.enregistrer();
    }

    fn confirmer_retrait(&mut self, ctx: &egui::Context) {
        let Some(f) = self.retrait.and_then(|i| self.fiches.get(i)) else { return };
        let (mut oui, mut non) = (false, false);
        let m = dialogue("retrait", ctx).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.heading(f!("Retirer « {} » ?" => "Remove \"{}\"?", f.c.nom));
            ui.label(tr("L'app oublie ce routeur et ses identifiants. Le routeur n'est pas modifié.", "The app forgets this router and its credentials. The router is not changed."));
            ui.horizontal(|ui| { oui = ui.add(principal(tr("Retirer", "Remove"))).clicked(); non = ui.button(tr("Annuler", "Cancel")).clicked(); });
        });
        if oui { if let Some(i) = self.retrait.take() { self.retirer(i); } } else if non || m.should_close() { self.retrait = None; }
    }

    fn decouverte(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.recherche.faite { let c = ctx.clone(); self.recherche.lancer(move || c.request_repaint()); }
        ui.horizontal(|ui| {
            ui.heading(tr("Découverte", "Discovery"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if ui.add_enabled(!self.recherche.encours(), egui::Button::new(tr("Chercher à nouveau", "Search again"))).clicked() {
                let c = ctx.clone();
                self.recherche.lancer(move || c.request_repaint());
            });
        });
        ui.label(RichText::new(tr("Box et routeurs de ton réseau. La recherche n'envoie aucun mot de passe.", "Routers on your network. The search sends no password.")).weak());
        if self.recherche.encours() {
            ui.add(egui::ProgressBar::new(self.recherche.faits as f32 / self.recherche.total.max(1) as f32).desired_height(4.0).fill(accent()));
        }
        ui.add_space(2.0);
        let mut ajouter = None;
        let (mut vers, mut retirer) = (None, None);
        let bouton_retirer = |ui: &mut egui::Ui| ui.button(tr("Retirer", "Remove")).on_hover_text(tr("Oublie ce routeur et ses identifiants, sans le modifier", "Forgets this router and its credentials, without changing it")).clicked();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if let Some(x) = &self.recherche.erreur { ui.colored_label(rouge(), x); }
            // Un switch ou une borne se règle depuis sa console, déjà ajoutée : inutile de le proposer à part.
            let geres: Vec<&String> = self.fiches.iter().filter_map(|f| f.etat.as_deref()).flat_map(|e| &e.geres).collect();
            for t in self.recherche.trouves.iter().filter(|t| !geres.contains(&&t.ip) || self.fiches.iter().any(|f| f.c.ip == t.ip)) {
                carte(ui, |ui| ui.horizontal(|ui| {
                    logos::logo(ui, t.genre.unwrap_or(""), &format!("{} {}", t.nom, t.detail));
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| { ui.label(titre(&t.nom)); copiable(ui, RichText::new(&t.ip).weak(), &t.ip); });
                        if !t.detail.is_empty() { ui.label(RichText::new(&t.detail).weak()); }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let deja = self.fiches.iter().enumerate().find(|(_, f)| f.c.ip == t.ip);
                        match (deja, t.genre) {
                            (Some((i, f)), _) => { if ui.button(tr("Ouvrir", "Open")).clicked() { vers = Some(Page::Routeur(f.c.id.clone(), Onglet::Resume)); } if bouton_retirer(ui) { retirer = Some(i); } ui.label(RichText::new(tr("Déjà ajouté", "Already added")).weak()); }
                            (None, Some(_)) => if ui.add(principal(tr("Ajouter", "Add"))).clicked() { ajouter = Some(t.clone()); },
                            (None, None) => { ui.hyperlink_to(tr("Ouvrir sa page", "Open its page"), format!("http://{}/", t.ip)); }
                        }
                    });
                }));
            }
            // Ajoutés mais éteints ou pas encore vus : on doit pouvoir les retirer aussi.
            for (i, f) in self.fiches.iter().enumerate().filter(|(_, f)| !self.recherche.trouves.iter().any(|t| t.ip == f.c.ip)) {
                carte(ui, |ui| ui.horizontal(|ui| {
                    logos::logo(ui, &f.c.genre, &f.c.nom);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| { ui.label(titre(&f.c.nom)); copiable(ui, RichText::new(&f.c.ip).weak(), &f.c.ip); });
                        ui.label(RichText::new(if self.recherche.encours() { tr("Pas encore vu par la recherche", "Not seen by the search yet") } else { tr("Pas trouvé sur le réseau en ce moment", "Not found on the network right now") }).weak());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(tr("Ouvrir", "Open")).clicked() { vers = Some(Page::Routeur(f.c.id.clone(), Onglet::Resume)); }
                        if bouton_retirer(ui) { retirer = Some(i); }
                        ui.label(RichText::new(tr("Déjà ajouté", "Already added")).weak());
                    });
                }));
            }
            if self.recherche.trouves.is_empty() && self.recherche.erreur.is_none() {
                ui.label(if self.recherche.encours() { tr("Recherche en cours…", "Searching…") } else { tr("Aucun routeur trouvé. Vérifie que ce PC est bien relié à ta box.", "No router found. Check that this PC is connected to your router.") });
            }
            ui.add_space(8.0);
            ui.label(titre(tr("Ajouter avec son adresse", "Add by address")));
            carte(ui, |ui| {
                ui.horizontal(|ui| {
                    let champ = ui.add(champ_texte(&mut self.ajout).hint_text("192.168.1.1").desired_width(180.0));
                    let entree = champ.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let pret = self.ajout_rx.is_none() && !self.ajout.trim().is_empty();
                    if (ui.add_enabled(pret, egui::Button::new(tr("Vérifier et ajouter", "Check and add"))).clicked() || entree) && pret {
                        let (tx, rx) = channel();
                        let (ip, c) = (self.ajout.trim().to_string(), ctx.clone());
                        self.ajout_rx = Some(rx);
                        self.ajout_erreur = None;
                        thread::spawn(move || { let _ = tx.send(decouverte::verifier(&ip)); c.request_repaint(); });
                    }
                    if self.ajout_rx.is_some() { ui.spinner(); }
                });
                if let Some(x) = &self.ajout_erreur { ui.colored_label(rouge(), x); }
                ui.label(RichText::new(tr("Compatibles : Livebox, Freebox, box SFR, Bbox, FRITZ!Box, OpenWrt, Xiaomi, ASUS, MikroTik, UniFi, et les switchs gérés (HP, Dell, 3Com, Cisco…) avec le SNMP. Autres marques : ports seulement, avec l'UPnP activé.", "Supported: Livebox, Freebox, SFR Box, Bbox, FRITZ!Box, OpenWrt, Xiaomi, ASUS, MikroTik, UniFi, and managed switches (HP, Dell, 3Com, Cisco…) with SNMP. Other brands: ports only, with UPnP enabled.")).weak());
            });
            // Prises CPL, répéteurs… : vus par la box, mais sans page de réglage à piloter.
            let l: Vec<&Client> = self.clients().filter(|c| { let d = |k: &str| c.details.iter().find(|x| x.0 == k).map_or("", |x| x.1.as_str());
                !self.fiches.iter().any(|f| f.c.ip == c.ip) && (c.role() != Role::Appareil || ["HomePlug", "SAH AP"].contains(&d("Type")) || d("Fabricant").to_lowercase().contains("tp-link")) }).collect();
            if !l.is_empty() {
                ui.add_space(8.0);
                ui.label(titre(tr("Autres équipements réseau vus par la box", "Other network equipment seen by the router")));
                carte(ui, |ui| egui::Grid::new("equipements").num_columns(4).spacing([22.0, 8.0]).show(ui, |ui| for c in l {
                    ui.horizontal(|ui| { point(ui, if c.actif { vert() } else { encre(160) }); ui.label(&c.nom); });
                    copiable(ui, &c.ip, &c.ip);
                    copiable(ui, RichText::new(&c.mac).monospace(), &c.mac);
                    ui.label(RichText::new(champ(&c.lien)).weak());
                    ui.end_row();
                }));
            }
        });
        if let Some(r) = self.ajout_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.ajout_rx = None;
            match r { Ok(t) => { self.ajout.clear(); ajouter = Some(t); } Err(x) => self.ajout_erreur = Some(x) }
        }
        if retirer.is_some() { self.retrait = retirer; }
        if let Some(t) = ajouter { self.ajouter(&t, &ctx); } else if let Some(p) = vers { self.aller(p); }
    }


    fn page_journal(&mut self, ui: &mut egui::Ui) {
        let (mut copie, mut vider) = (false, false);
        ui.horizontal(|ui| {
            ui.heading(tr("Journal", "Log"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                vider = ui.button(tr("Vider", "Clear")).clicked();
                copie = ui.button(tr("Copier", "Copy")).on_hover_text(tr("Copie les lignes affichées", "Copies the lines shown")).clicked();
                menu(ui, tr("Télécharger (.txt)", "Download (.txt)"), |ui| {
                    for (m, t) in [(Some(5), tr("5 dernières minutes", "Last 5 minutes")), (Some(10), tr("10 dernières minutes", "Last 10 minutes")), (Some(30), tr("30 dernières minutes", "Last 30 minutes")), (Some(60), tr("Dernière heure", "Last hour")), (Some(1440), tr("Dernières 24 heures", "Last 24 hours")), (None, tr("Tout le journal", "Whole log"))] {
                        if ui.button(t).clicked() { self.telecharge = Some(journal::telecharger(m, t)); ui.close(); }
                    }
                });
            });
        });
        ui.label(RichText::new(tr("Connexions, lectures, modifications et erreurs, sans aucun mot de passe.", "Connections, reads, changes and errors, without any password.")).weak());
        ui.horizontal(|ui| {
            ui.add(champ_texte(&mut self.filtre).hint_text(tr("Rechercher", "Search")).desired_width(240.0));
            if choix(ui, !self.problemes, true, tr("Tout", "All")).clicked() { self.problemes = false; }
            if choix(ui, self.problemes, true, tr("Problèmes", "Problems")).clicked() { self.problemes = true; }
        });
        match &self.telecharge {
            Some(Ok(f)) => { ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Enregistré :", "Saved:")).color(vert()));
                if ui.button(tr("Ouvrir", "Open")).clicked() { let _ = std::process::Command::new("explorer").arg(f).spawn(); }
                if ui.button(tr("Voir dans le dossier", "Show in folder")).clicked() {
                    use std::os::windows::process::CommandExt;
                    let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", f.display())).spawn();
                }
                ui.add(egui::Label::new(f.display().to_string()).truncate());
            }); }
            Some(Err(x)) => { ui.label(RichText::new(f!("Pas de fichier : {x}" => "No file: {x}")).color(orange())); }
            None => {}
        }
        if vider { journal::vider(); }
        let q = self.filtre.to_lowercase();
        let tout = journal::lignes();
        let l: Vec<&journal::Ligne> = tout.iter().rev().filter(|l| !self.problemes || matches!(l.niveau, Niveau::Erreur | Niveau::Attention))
            .filter(|l| q.is_empty() || format!("{} {} {}", l.date, l.source, l.texte).to_lowercase().contains(&q)).collect();
        if copie && !l.is_empty() { copier(ui, &l.iter().map(|l| format!("{}  {}  {}\n", l.date, l.source, l.texte)).collect::<String>()); }
        if l.is_empty() { ui.add_space(8.0); ui.label(RichText::new(tr("Rien à afficher.", "Nothing to show.")).weak()); return; }
        let sources = largeur(ui, egui::TextStyle::Body, l.iter().map(|l| l.source.as_str()));
        TableBuilder::new(ui).id_salt("journal").striped(true).cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .column(Column::exact(180.0)).column(Column::exact(sources.clamp(80.0, 220.0)).clip(true)).column(Column::remainder().clip(true))
            .body(|b| b.rows(29.0, l.len(), |mut row| {
                let l = l[row.index()];
                let c = match l.niveau { Niveau::Info => encre(160), Niveau::Ok => vert(), Niveau::Attention => orange(), Niveau::Erreur => rouge() };
                row.col(|ui| { point(ui, c); ui.label(RichText::new(&l.date).weak()); });
                row.col(|ui| { ui.label(&l.source); });
                row.col(|ui| copiable(ui, if matches!(l.niveau, Niveau::Erreur | Niveau::Attention) { RichText::new(&l.texte).color(c) } else { RichText::new(&l.texte) }, &l.texte));
            }));
    }

    fn page_reglages(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr("Paramètres", "Settings"));
        ui.add_space(4.0);
        let avant = self.reglages.clone();
        let etat_maj = match &self.maj.etat {
            maj::Suivi::Coupe => tr("Version compilée à la main : pas de mise à jour automatique.", "Built by hand: no automatic updates.").into(),
            maj::Suivi::Rien => format!("App {}.", self.maj.pose.nom()),
            maj::Suivi::Cherche => tr("Recherche d'une mise à jour…", "Checking for updates…").into(),
            maj::Suivi::AJour => f!("À jour, {}." => "Up to date, {}.", self.maj.pose.nom()),
            maj::Suivi::Telecharge(v, p) => f!("Téléchargement de la version {v} : {:.0} %" => "Downloading version {v}: {:.0}%", p * 100.0),
            maj::Suivi::Prete(p) => if self.maj.pose.sans_accord() && self.reglages.maj { f!("Version {} prête. Installation à la fermeture, ou maintenant avec le bouton à gauche." => "Version {} ready. Installs on close, or now with the button on the left.", p.version) } else { f!("Version {} prête. Bouton d'installation à gauche, au-dessus de Journal." => "Version {} ready. Install button on the left, above Log.", p.version) },
            maj::Suivi::Echec(x) => f!("Mise à jour impossible : {x}." => "Update failed: {x}."),
        };
        let (encours, prete, mut chercher) = (self.maj.encours(), matches!(self.maj.etat, maj::Suivi::Prete(_)), false);
        let r = &mut self.reglages;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(titre(tr("Routeurs", "Routers")));
            rangee(ui, ic::ACTUALISER, tr("Actualisation automatique", "Automatic refresh"), tr("« Jamais » : l'app relit un routeur quand tu cliques sur Actualiser ou appuies sur F5.", "\"Never\": the app reads a router again when you click Refresh or press F5."), |ui| {
                for (s, t) in [(0, tr("Jamais", "Never")), (900, "15 min"), (INTERVALLE, "5 min"), (180, "3 min")] {
                    if choix(ui, r.actualisation == s, true, t).clicked() { r.actualisation = s; }
                }
            });
            rangee(ui, ic::APPAREILS, tr("Appareils hors ligne", "Offline devices"), tr("Les afficher d'office dans la liste des appareils de la box.", "Always show them in the router's device list."), |ui| if bascule(ui, r.hors_ligne, true) { r.hors_ligne = !r.hors_ligne; });
            ui.add_space(6.0);
            ui.label(titre(tr("Apparence", "Appearance")));
            rangee(ui, ic::LANGUE, tr("Langue", "Language"), tr("« Système » suit la langue de Windows.", "\"System\" follows the Windows language."), |ui| {
                for (l, t) in [(langue::Langue::Anglais, "English"), (langue::Langue::Francais, "Français"), (langue::Langue::Systeme, tr("Système", "System"))] {
                    if choix(ui, r.langue == l, true, t).clicked() { r.langue = l; }
                }
            });
            rangee(ui, ic::LUMIERE, tr("Thème", "Theme"), tr("« Système » suit le mode clair ou sombre de Windows.", "\"System\" follows the Windows light or dark mode."), |ui| {
                for (a, t) in [(Apparence::Sombre, tr("Sombre", "Dark")), (Apparence::Clair, tr("Clair", "Light")), (Apparence::Systeme, tr("Système", "System"))] {
                    if choix(ui, r.apparence == a, true, t).clicked() { r.apparence = a; }
                }
            });
            let transparent = self.transparent;
            rangee(ui, ic::COULEUR, tr("Fond de la fenêtre", "Window background"), if transparent { tr("Mica : teinte du fond d'écran (Windows 11). Simple : couleur unie.", "Mica: wallpaper tint (Windows 11). Plain: solid colour.") } else { tr("Les effets de transparence sont désactivés dans Windows : le fond reste simple.", "Transparency effects are turned off in Windows: the background stays plain.") }, |ui| {
                if !transparent { ui.disable(); }
                for (f, t) in [(Fond::Simple, tr("Simple", "Plain")), (Fond::MicaAlt, "Mica Alt"), (Fond::Mica, "Mica")] {
                    if choix(ui, if transparent { r.fond == f } else { f == Fond::Simple }, true, t).clicked() { r.fond = f; }
                }
            });
            ui.add_space(6.0);
            ui.label(titre(tr("Journal et données", "Log and data")));
            rangee(ui, ic::JOURNAL, tr("Garder le journal", "Keep the log"), tr("Gardé au prochain lancement. Désactiver efface le journal enregistré.", "Kept for next time. Turning this off erases the saved log."), |ui| if bascule(ui, r.garder_journal, true) { r.garder_journal = !r.garder_journal; });
            rangee(ui, ic::ANALYSE, tr("Garder les analyses", "Keep scans"), tr("Gardées au prochain lancement. Désactiver efface les analyses enregistrées.", "Kept for next time. Turning this off erases the saved scans."), |ui| if bascule(ui, r.garder_analyses, true) { r.garder_analyses = !r.garder_analyses; });
            rangee(ui, ic::DOSSIER, tr("Dossier de l'app", "App folder"), tr("Routeurs, dernières lectures, analyses et journal. Les mots de passe restent dans Windows.", "Routers, last reads, scans and log. Passwords stay in Windows."), |ui| if ui.button(tr("Ouvrir", "Open")).clicked() {
                if let Some(d) = dossier() { let _ = std::fs::create_dir_all(&d); let _ = std::process::Command::new("explorer").arg(d).spawn(); }
            });
            ui.add_space(6.0);
            ui.label(titre(tr("À propos", "About")));
            rangee(ui, ic::INFO, &format!("{NOM} {}", env!("CARGO_PKG_VERSION")), &etat_maj, |ui| {
                if ui.add_enabled(maj::possible() && !encours && !prete, egui::Button::new(tr("Chercher une mise à jour", "Check for updates"))).clicked() { chercher = true; }
            });
            if maj::possible() { rangee(ui, ic::MAJ, tr("Mises à jour automatiques", "Automatic updates"), if self.maj.pose.sans_accord() { tr("Téléchargement en arrière-plan, installation à la fermeture.", "Downloads in the background, installs on close.") } else { tr("Téléchargement en arrière-plan. L'installation demande l'accord de Windows.", "Downloads in the background. Installing needs Windows approval.") }, |ui| if bascule(ui, r.maj, true) { r.maj = !r.maj; }); }
            rangee(ui, ic::DECOUVERTE, "nmap", tr("Pour la page Analyser seulement, à installer à part. Nmap est une marque de Nmap Software LLC, sans lien avec l'app.", "For the Scan page only, installed separately. Nmap is a trademark of Nmap Software LLC, not affiliated with this app."), |ui| {
                ui.hyperlink_to("nmap.org", "https://nmap.org");
                ui.label(RichText::new(if self.nmap { tr("installé", "installed") } else { tr("absent", "not found") }).weak());
            });
        });
        if chercher { let c = ui.ctx().clone(); self.maj.chercher(move || c.request_repaint()); }
        if self.reglages == avant { return; }
        let r = self.reglages.clone();
        if r.actualisation != avant.actualisation { for f in &self.fiches { let _ = f.tx.send(Cmd::Intervalle(r.intervalle())); } }
        if r.hors_ligne != avant.hors_ligne { self.hors_ligne = r.hors_ligne; }
        if r.fond != avant.fond { self.mica = poser_fond(self.fenetre, self.fond()); }
        if r.langue != avant.langue { langue::choisir(r.langue); }
        if r.garder_journal != avant.garder_journal { journal::garder(r.garder_journal); }
        if r.garder_analyses != avant.garder_analyses { self.analyses.garder(r.garder_analyses); }
        if let Err(x) = ecrire("reglages.json", &r) { noter(Niveau::Erreur, "App", f!("Paramètres non enregistrés : {x}" => "Settings not saved: {x}")); }
    }

    /// Appareil connu de la Livebox à cette adresse, pour son nom et sa MAC.
    fn connu(&self, ip: &str) -> Option<&Client> { self.clients().filter(|c| c.ip == ip).max_by_key(|c| c.actif) }

    fn analyser(&mut self, c: &Client, complet: bool) {
        // Les bornes ne connaissent pas le type : la Livebox oui.
        let mut c = c.clone();
        if let Some(l) = self.connu(&c.ip) { c.details = l.details.clone(); }
        self.vue = c.ip.clone();
        self.aller(Page::Analyse);
        // Une box porte souvent le téléphone : analyse calme. Par prudence aussi pour .1 et .254, même pas encore ajoutées.
        let livebox = self.fiches.iter().any(|f| est_box(&f.c.genre) && f.c.ip == c.ip);
        self.analyses.ajouter(nmap::Cible::de(&c, complet, livebox));
    }

    fn analyser_ip(&mut self, ip: &str, complet: bool) {
        let c = self.connu(ip).cloned().unwrap_or_else(|| Client {
            ip: ip.into(), nom: self.fiches.iter().find(|f| f.c.ip == ip).map_or(String::new(), |f| f.c.nom.clone()), ..Default::default() });
        self.analyser(&c, complet);
    }

    fn page_nmap(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading(tr("Analyser un appareil", "Scan a device"));
            let n = self.analyses.resultats.len();
            if n > 0 { ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { menu(ui, tr("Tout vider", "Clear all"), |ui| {
                if ui.button(RichText::new(f!("Effacer {}" => "Erase {}", if n == 1 { tr("le résultat", "the result").into() } else { f!("les {n} résultats" => "the {n} results") })).color(rouge())).clicked() { self.analyses.vider(); self.vue.clear(); ui.close(); }
            }); }); }
        });
        if !self.nmap {
            ui.label(tr("Il manque nmap sur ce PC.", "nmap is missing on this PC."));
            ui.hyperlink_to(tr("Télécharger nmap", "Download nmap"), "https://nmap.org/download.html#windows");
            if ui.button(tr("C'est installé", "It's installed")).clicked() { self.nmap = nmap::trouver().is_some(); }
            return;
        }
        ui.label(RichText::new(tr("Trouve les ports ouverts et le type d'appareil, sans rien modifier.", "Finds open ports and the device type, without changing anything.")).weak());
        let mut lancer = None;
        ui.horizontal(|ui| {
            let champ = ui.add(champ_texte(&mut self.cible).hint_text(tr("Adresse IP ou nom", "IP address or name")).desired_width(240.0));
            let entree = champ.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let ip = self.cible.trim().to_string();
            let valide = nmap::verifier_ip(&ip, self.connu(&ip).is_some());
            let b = ui.add_enabled(valide.is_ok(), egui::Button::new(tr("Analyser", "Scan")));
            if b.clicked() || (entree && valide.is_ok()) { lancer = Some(ip); }
            if let Err(x) = valide { b.on_disabled_hover_text(x); }
            ui.checkbox(&mut self.complet, tr("Analyse complète", "Full scan")).on_hover_text(tr("1 200 ports au lieu de 70, plus de détails. 40 s ou plus.", "1,200 ports instead of 70, more details. 40 s or more."));
        });
        let q = self.cible.trim().to_lowercase();
        if !q.is_empty() && q.parse::<std::net::IpAddr>().is_err() {
            let l: Vec<(String, String)> = self.clients()
                .filter(|c| c.actif && nmap::verifier_ip(&c.ip, true).is_ok() && format!("{} {}", c.nom, c.ip).to_lowercase().contains(&q)).take(8).map(|c| (c.nom.clone(), c.ip.clone())).collect();
            ui.horizontal_wrapped(|ui| {
                if l.is_empty() { ui.label(RichText::new(tr("Aucun appareil connecté à ce nom.", "No connected device with this name.")).weak()); }
                for (nom, ip) in l { if ui.button(format!("{nom}  ({ip})")).clicked() { lancer = Some(ip); } }
            });
        }
        if let Some(ip) = lancer { let c = self.complet; self.analyser_ip(&ip, c); self.cible.clear(); }

        if let Some(c) = &self.analyses.encours {
            let (phase, f) = self.analyses.phase.clone();
            let titre = f!("{} : {phase}" => "{}: {phase}", if c.nom.is_empty() { &c.ip } else { &c.nom });
            let mut stop = false;
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(titre);
                ui.add(egui::ProgressBar::new(f).desired_width(180.0).desired_height(6.0).fill(accent()));
                if !self.analyses.attente.is_empty() { ui.label(f!("+ {} en attente" => "+ {} waiting", self.analyses.attente.len())); }
                stop = ui.button(tr("Annuler", "Cancel")).clicked();
            });
            if stop { self.analyses.annuler(); }
        }
        ui.separator();
        if self.vue.is_empty() || (!self.analyses.prevue(&self.vue) && !self.analyses.resultats.iter().any(|r| r.ip == self.vue)) {
            if let Some(r) = self.analyses.resultats.first() { self.vue = r.ip.clone(); }
        }
        if self.analyses.resultats.is_empty() && self.analyses.encours.is_none() {
            ui.label(tr("Aucune analyse. Le bouton « Analyser » est aussi dans la liste des appareils.", "No scan yet. The \"Scan\" button is also in the device list."));
        }
        let nom = |s: &Self, r: &nmap::Resultat| s.connu(&r.ip).filter(|c| c.mac == r.mac).map_or(if r.nom.is_empty() { r.ip.clone() } else { r.nom.clone() }, |c| c.nom.clone());
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if self.analyses.resultats.len() > 1 {
                let l: Vec<(String, String)> = self.analyses.resultats.iter().map(|r| (r.ip.clone(), nom(self, r))).collect();
                ui.horizontal_wrapped(|ui| for (ip, n) in l { if choix(ui, self.vue == ip, true, n).on_hover_text(&ip).clicked() { self.vue = ip; } });
                ui.add_space(6.0);
            }
            let Some(r) = self.analyses.resultats.iter().find(|r| r.ip == self.vue).cloned() else { return };
            let n = nom(self, &r);
            self.resultat(ui, &r, &n);
        });
    }

    fn resultat(&mut self, ui: &mut egui::Ui, r: &nmap::Resultat, nom: &str) {
        ui.horizontal(|ui| {
            ui.heading(nom);
            copiable(ui, &r.ip, &r.ip);
            let il_y_a = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()).saturating_sub(r.quand);
            let t = self::il_y_a(il_y_a);
            ui.label(RichText::new(f!("analyse {} en {} s, {t}" => "{} scan in {} s, {t}", if r.complet { tr("complète", "full") } else { tr("rapide", "quick") }, r.duree)).weak());
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new(&r.genre).size(20.0).color(if r.certitude.is_empty() { encre(160) } else { vert() }));
            if !r.certitude.is_empty() { ui.label(RichText::new(&r.certitude).weak()); }
        });
        for i in &r.indices { ui.label(RichText::new(format!("- {i}")).weak()); }
        if r.repond && std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs()).saturating_sub(r.quand) < 900 && self.connu(&r.ip).is_some_and(|c| !c.actif && c.mac == r.mac) {
            ui.colored_label(orange(), tr("Hors ligne d'après la box, mais il répond : il est allumé.", "Offline according to the router, but it answers: it is on."));
        }
        egui::Grid::new("identite").num_columns(2).spacing([20.0, 7.0]).show(ui, |ui| {
            for (k, v) in [(tr("Fabricant", "Manufacturer"), &r.fabricant), (tr("Système", "System"), &r.systeme), (tr("Adresse MAC", "MAC address"), &r.mac)] {
                if v.is_empty() { continue; }
                ui.label(RichText::new(k).weak());
                copiable(ui, v, v);
                ui.end_row();
            }
        });
        ui.add_space(6.0);
        if r.ports.is_empty() {
            ui.label(if r.repond { tr("L'appareil répond, mais aucun des ports testés n'est ouvert.", "The device answers, but none of the tested ports is open.") } else { tr("Aucune réponse : appareil éteint, en veille ou protégé par un pare-feu.", "No answer: the device is off, asleep or behind a firewall.") });
        } else {
            ui.strong(f!("Ports ouverts ({})" => "Open ports ({})", r.ports.len()));
            let max = (ui.available_width() - 420.0).max(250.0);
            egui::Grid::new("ports_ouverts").num_columns(4).striped(true).spacing([18.0, 8.0]).show(ui, |ui| {
                for p in &r.ports {
                    ui.monospace(p.num.to_string());
                    let role = nmap::role(p);
                    ui.label(if !role.is_empty() { role } else if p.service.is_empty() { "inconnu" } else { &p.service });
                    let l: Vec<&str> = std::iter::once(p.produit.as_str()).chain(p.infos.iter().map(String::as_str)).filter(|x| !x.is_empty()).collect();
                    texte_long(ui, &l.join(", "), max);
                    let hote = if r.ip.contains(':') { format!("[{}]", r.ip) } else { r.ip.clone() };
                    if p.service.starts_with("http") {
                        let s = if p.service.starts_with("https") || matches!(p.num, 443 | 8443 | 9443 | 8006) { "https" } else { "http" };
                        ui.hyperlink_to(tr("Ouvrir", "Open"), format!("{s}://{hote}:{}/", p.num));
                    } else { ui.label(""); }
                    ui.end_row();
                }
            });
        }
        for t in r.ports.iter().filter_map(nmap::a_surveiller) { ui.colored_label(orange(), t); }
        if r.calme { ui.label(RichText::new(tr("Analyse allégée sur une box : les ports du téléphone ne sont pas touchés.", "Light scan on an ISP router: the telephone ports are left alone.")).weak()); }
        ui.add_space(8.0);
        let libre = !self.analyses.prevue(&r.ip);
        ui.horizontal(|ui| {
            if ui.add_enabled(libre, egui::Button::new(tr("Refaire", "Run again"))).clicked() { self.analyser_ip(&r.ip, r.complet); }
            if !r.complet && ui.add_enabled(libre, egui::Button::new(tr("Analyse complète", "Full scan"))).clicked() { self.analyser_ip(&r.ip, true); }
            if ui.button(tr("Effacer ce résultat", "Erase this result")).clicked() { self.analyses.resultats.retain(|x| x.ip != r.ip); self.analyses.enregistrer(); }
        });
    }

    fn demander(&mut self, action: Action, texte: impl Into<String>) {
        let mot = action.mot();
        self.demande = Some(Demande { fiche: self.courant(), action, texte: texte.into(), mot, saisie: String::new() });
    }

    fn confirmation(&mut self, ctx: &egui::Context) {
        let Some(d) = &mut self.demande else { return };
        let (mut oui, mut non) = (false, false);
        let m = dialogue("confirmation", ctx).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.heading(&self.fiches[d.fiche].c.nom);
            ui.label(&d.texte);
            let pret = match d.mot {
                Some(mot) => {
                    ui.label(f!("Tape {mot} pour confirmer :" => "Type {mot} to confirm:"));
                    ui.add(champ_texte(&mut d.saisie).desired_width(280.0));
                    d.saisie.trim() == mot
                }
                None => true,
            };
            ui.horizontal(|ui| {
                oui = ui.add_enabled(pret && if d.mot.is_some() { self.fiches[d.fiche].repos() } else { self.fiches[d.fiche].libre() }, principal(tr("Confirmer", "Confirm"))).clicked();
                non = ui.button(tr("Annuler", "Cancel")).clicked();
            });
        });
        if oui {
            if let Some(d) = self.demande.take() { self.fiches[d.fiche].envoyer(Cmd::Agir(d.action)); }
        } else if non || m.should_close() { self.demande = None; }
    }

    fn fiche_appareil(&mut self, ctx: &egui::Context) {
        // La confirmation passe devant : une seule fenêtre à la fois.
        if self.demande.is_some() { return; }
        if self.renommer.is_some() { return; }
        let Some((c, mut ip)) = self.detail.clone() else { return };
        let gerer = self.sur_principal();
        let k = self.boite().map(Fiche::capacites).unwrap_or_default();
        let libre = self.boite_libre();
        let boite_ip = self.boite_ip();
        let reservations = self.boite().and_then(|f| f.etat.as_deref()).map(|e| e.reservations.clone()).unwrap_or_default();
        let reservee = reservations.iter().find(|r| r.mac == c.mac).map(|r| r.ip.clone());
        let mut fermer = false;
        let m = dialogue("appareil", ctx).show(ctx, |ui| {
            ui.set_width(640.0);
            ui.heading(if c.nom.is_empty() { tr("(sans nom)", "(no name)") } else { &c.nom });
            let noms = largeur(ui, egui::TextStyle::Body, c.details.iter().map(|(k, _)| k.as_str()).chain([tr("Adresse MAC", "MAC address")]));
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                let mut ligne = |k: &str, v: &str, copiable: bool| if !v.is_empty() {
                    // Hauteur connue d'avance : nom, bouton et valeur sont centrés sur la même ligne, même quand la valeur en prend deux.
                    let police = egui::TextStyle::Body.resolve(ui.style());
                    let haut = ui.fonts_mut(|f| f.layout(v.into(), police, Color32::WHITE, 400.0).size().y).max(29.0);
                    let centre = egui::Layout::left_to_right(egui::Align::Center);
                    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), haut), centre, |ui| {
                        ui.set_min_height(haut);
                        for (l, n) in [(noms, 0), (72.0, 1), (400.0, 2)] {
                            ui.allocate_ui_with_layout(egui::vec2(l, haut), centre, |ui| {
                                ui.set_min_size(egui::vec2(l, haut));
                                match n {
                                    0 => { ui.label(RichText::new(k).weak()); }
                                    1 => if copiable {
                                        let b = ui.small_button(tr("Copier", "Copy"));
                                        if b.clicked() { copier(ui, v); }
                                    },
                                    _ => { ui.add(egui::Label::new(v).selectable(true).wrap()); }
                                }
                            });
                        }
                    });
                };
                ligne(tr("État", "State"), if c.actif { tr("Connecté", "Connected") } else { tr("Hors ligne", "Offline") }, false);
                ligne(tr("Adresse IP", "IP address"), &c.ip, true);
                ligne(tr("Adresse MAC", "MAC address"), &c.mac, true);
                if k.dhcp { ligne(tr("IP réservée", "Reserved IP"), reservee.as_deref().unwrap_or(tr("aucune", "none")), false); }
                ligne(tr("Liaison", "Link"), &champ(&c.lien), false);
                if let Some(s) = c.signal { ligne("Signal", &format!("{s} dBm"), false); }
                for (k, v) in &c.details { ligne(&champ(k), v, true); }
            });
            if gerer && k.dhcp {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(tr("Réserver l'IP", "Reserve IP"));
                    ui.add(champ_texte(&mut ip).desired_width(130.0));
                    let prise = reservations.iter().any(|r| r.ip == ip.trim() && r.mac != c.mac);
                    let ok = ip_voisine(ip.trim(), &boite_ip) && !prise && reservee.as_deref() != Some(ip.trim());
                    if ui.add_enabled(libre && ok, egui::Button::new(tr("Réserver", "Reserve"))).clicked() {
                        self.demander(Action::Reserver(c.mac.clone(), ip.trim().into()), f!("Donner toujours l'adresse {} à « {} » ? Effectif à sa prochaine connexion." => "Always give address {} to \"{}\"? Takes effect at its next connection.", ip.trim(), c.nom));
                    }
                    if prise { ui.colored_label(rouge(), tr("déjà réservée", "already reserved")); }
                    if reservee.is_some() && action(ui, libre, tr("Supprimer la réservation", "Delete the reservation")).clicked() {
                        self.demander(Action::Liberer(c.mac.clone()), f!("Supprimer l'adresse réservée de « {} » ?" => "Delete the reserved address of \"{}\"?", c.nom));
                    }
                });
            }
            ui.horizontal(|ui| {
                if ui.button(tr("Renommer…", "Rename…")).clicked() { self.ouvrir_renommer(&c); }
                if gerer {
                    if k.oublier && !c.actif && reservee.is_none() && action(ui, libre, tr("Oublier", "Forget")).on_hover_text(tr("Retire cet appareil hors ligne de la liste de la box", "Removes this offline device from the router's list")).clicked() {
                        self.demander(Action::Oublier(c.mac.clone()), f!("Faire oublier « {} » à la box ? Son nom sera perdu. Il reviendra s'il se reconnecte." => "Make the router forget \"{}\"? Its name will be lost. It comes back if it reconnects.", c.nom));
                    }
                    if k.blocage && action(ui, libre, if c.bloque { tr("Débloquer Internet", "Unblock Internet") } else { tr("Bloquer Internet", "Block Internet") }).clicked() { self.demander_blocage(&c); }
                    if action(ui, libre, tr("Réveiller (Wake-on-LAN)", "Wake up (Wake-on-LAN)")).clicked() { self.demander(Action::Reveiller(c.mac.clone()), f!("Envoyer un signal de réveil à « {} » ?" => "Send a wake-up signal to \"{}\"?", c.nom)); }
                }
                if let Ok(ip) = c.ip.parse::<std::net::Ipv4Addr>() {
                    if ui.add_enabled(self.page_rx.is_none(), egui::Button::new(tr("Ouvrir sa page web", "Open its web page"))).clicked() {
                        let ((tx, rx), ctx) = (channel(), ui.ctx().clone());
                        self.page_rx = Some((c.ip.clone(), rx));
                        self.sans_page = None;
                        thread::spawn(move || { let _ = tx.send(page_web(ip)); ctx.request_repaint(); });
                    }
                }
                let ok = nmap::verifier_ip(&c.ip, true);
                let b = ui.add_enabled(ok.is_ok(), egui::Button::new(tr("Analyser", "Scan")));
                if b.clicked() { self.analyser(&c, false); fermer = true; }
                if let Err(x) = ok { b.on_disabled_hover_text(x); }
                fermer |= ui.button(tr("Fermer", "Close")).clicked();
            });
            if self.page_rx.as_ref().is_some_and(|p| p.0 == c.ip) { ui.horizontal(|ui| { ui.spinner(); ui.label(tr("Recherche de sa page web…", "Looking for its web page…")); }); }
            if self.sans_page.as_ref() == Some(&c.ip) { ui.colored_label(orange(), tr("Aucune page web trouvée : cet appareil n'en a pas, ou il est éteint.", "No web page found: this device has none, or it is off.")); }
        });
        self.detail = if fermer || (self.demande.is_none() && m.should_close()) || self.demande.is_some() || self.renommer.is_some() { None } else { Some((c, ip)) };
    }

    /// Chaque routeur a ses propres noms : on choisit lesquels changer.
    fn boite_renommer(&mut self, ctx: &egui::Context) {
        let Some(r) = &mut self.renommer else { return };
        let (mut ok, mut fin) = (false, false);
        let m = dialogue("renommer", ctx).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.heading(f!("Renommer « {} »" => "Rename \"{}\"", if r.ancien.is_empty() { tr("sans nom", "no name") } else { &r.ancien }));
            ui.label(RichText::new(&r.mac).weak());
            let champ = ui.add(champ_texte(&mut r.nom).desired_width(430.0));
            let entree = champ.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if !entree && !champ.has_focus() && ui.memory(|m| m.focused().is_none()) { champ.request_focus(); }
            ui.add_space(4.0);
            ui.label(tr("Changer le nom sur :", "Change the name on:"));
            let mut pret = !r.nom.trim().is_empty();
            for (i, oui) in &mut r.cibles {
                let f = &self.fiches[*i];
                let ecrit = f.capacites().renommer;
                ui.horizontal(|ui| {
                    ui.add_enabled(!ecrit || f.libre(), egui::Checkbox::new(oui, &f.c.nom)).on_disabled_hover_text(tr("Connecte d'abord ce routeur", "Connect this router first"));
                    if !ecrit { ui.label(RichText::new(tr("ne sait pas le garder : nom visible dans l'app seulement", "cannot store it: name visible in the app only")).small().weak()); }
                    else if f.c.genre == "openwrt" && !r.nom.trim().is_empty() {
                        let n = nom_machine(&r.nom);
                        if n != r.nom.trim() { ui.label(RichText::new(if n.is_empty() { tr("n'accepte que lettres, chiffres et tirets", "only accepts letters, digits and hyphens").into() } else { f!("sera écrit : {n}" => "will be written: {n}") }).small().weak()); }
                    }
                });
                if *oui && ((ecrit && !f.libre()) || (f.c.genre == "openwrt" && nom_machine(&r.nom).is_empty())) { pret = false; }
            }
            pret &= r.cibles.iter().any(|c| c.1);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ok = ui.add_enabled(pret, principal(tr("Enregistrer", "Save"))).clicked() || (entree && pret);
                fin = ui.button(tr("Annuler", "Cancel")).clicked();
            });
        });
        if ok {
            let Some(r) = self.renommer.take() else { return };
            for (i, _) in r.cibles.into_iter().filter(|c| c.1) {
                let (f, nom) = (&mut self.fiches[i], r.nom.trim().to_string());
                if f.capacites().renommer {
                    let nom = if f.c.genre == "openwrt" { nom_machine(&nom) } else { nom };
                    f.envoyer(Cmd::Agir(Action::Renommer(r.mac.clone(), nom)));
                } else {
                    noter(Niveau::Ok, &f.c.nom, f!("Nom gardé dans l'app : {nom}" => "Name kept in the app: {nom}"));
                    self.noms.entry(f.c.id.clone()).or_default().insert(r.mac.clone(), nom);
                    if let Err(x) = ecrire("noms.json", &self.noms) { noter(Niveau::Erreur, "App", f!("Nom non enregistré : {x}" => "Name not saved: {x}")); }
                }
            }
        } else if fin || m.should_close() { self.renommer = None; }
    }

    fn demander_blocage(&mut self, c: &Client) {
        // Sur une borne, le blocage coupe son Wi-Fi, pas Internet.
        if self.capacites().filtre {
            let t = if c.bloque { f!("Laisser « {} » revenir sur ce Wi-Fi ? Il sera coupé quelques secondes pour tous." => "Let \"{}\" back on this Wi-Fi? It will drop for everyone for a few seconds.", c.nom) }
                else { f!("Interdire ce Wi-Fi à « {} » ({}) ? Il pourra utiliser un autre Wi-Fi, ou revenir si son adresse MAC change. Ce Wi-Fi sera coupé quelques secondes pour tous." => "Ban \"{}\" ({}) from this Wi-Fi? It can use another Wi-Fi, or come back if its MAC address changes. This Wi-Fi will drop for everyone for a few seconds.", c.nom, c.mac) };
            self.demander(Action::Bloquer(c.mac.clone(), !c.bloque), t);
        }
        else if c.bloque { self.demander(Action::Bloquer(c.mac.clone(), false), f!("Rendre l'accès Internet à « {} » ?" => "Give Internet access back to \"{}\"?", c.nom)); }
        else { self.demander(Action::Bloquer(c.mac.clone(), true), f!("Couper l'accès Internet de « {} » ({}) ? Il restera joignable dans la maison." => "Cut Internet access for \"{}\" ({})? It will still be reachable at home.", c.nom, c.ip)); }
    }

    fn connexion(&mut self, ui: &mut egui::Ui) {
        let i = self.courant();
        let f = &mut self.fiches[i];
        ui.add_space(10.0);
        let mut garder = false;
        carte(ui, |ui| {
            ui.label(titre(tr("Connexion", "Sign in")));
            match f.c.genre.as_str() {
                "upnp" => {
                    ui.label(tr("Sans mot de passe, par l'UPnP. Active-le sur le routeur.", "No password, through UPnP. Enable it on the router."));
                    ui.horizontal(|ui| { if ui.add_enabled(!f.occupe, principal(tr("Réessayer", "Try again"))).clicked() { f.connecter(); } if f.occupe { ui.spinner(); } });
                    return;
                }
                "freebox" => {
                    ui.label(tr("Sans mot de passe : accepte la demande sur l'écran de la Freebox dans les 2 minutes.", "No password: accept the request on the Freebox screen within 2 minutes."));
                    ui.checkbox(&mut f.retenir, tr("Retenir l'autorisation (Gestionnaire d'identification Windows)", "Remember the authorisation (Windows Credential Manager)"));
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!f.occupe, principal(if f.mdp.is_empty() { tr("Demander l'accès", "Request access") } else { tr("Réessayer", "Try again") })).clicked() { f.connecter(); }
                        if f.occupe { ui.spinner(); ui.label(tr("En attente de la Freebox…", "Waiting for the Freebox…")); }
                    });
                    return;
                }
                "switch" => { garder = App::connexion_switch(ui, f); return; }
                _ => {}
            }
            if let Some(usine) = utilisateur_usine(&f.c.genre) {
                ui.label(RichText::new(tr("Utilisateur", "User")).weak());
                let champ = ui.add_enabled(!f.occupe, champ_texte(&mut f.c.utilisateur).desired_width(280.0));
                // Prérempli, mais modifiable ; laissé vide, il revient au nom d'usine.
                if f.c.utilisateur.trim().is_empty() && !champ.has_focus() { f.c.utilisateur = usine.into(); }
                if f.c.genre == "fritz" { ui.label(RichText::new(tr("Le nom choisi dans fritz.box, Système, Utilisateurs. Sans compte, laisse celui-ci.", "The name set in fritz.box, System, Users. Without an account, keep this one.")).weak().small()); }
            }
            ui.label(RichText::new(match f.c.genre.as_str() { "livebox" => tr("Mot de passe administrateur de la Livebox", "Livebox administrator password"), "openwrt" => tr("Mot de passe OpenWrt (celui de LuCI)", "OpenWrt password (the LuCI one)"), _ => tr("Mot de passe d'administration du routeur", "Router administration password") }).weak());
            let champ = ui.add_enabled(!f.occupe, champ_secret(&mut f.mdp).desired_width(280.0));
            ui.checkbox(&mut f.retenir, tr("Retenir (Gestionnaire d'identification Windows)", "Remember (Windows Credential Manager)"));
            let entree = champ.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let pret = !f.occupe && !f.mdp.is_empty();
            ui.horizontal(|ui| {
                if (ui.add_enabled(pret, principal(tr("Se connecter", "Sign in"))).clicked() || entree) && pret { f.connecter(); garder = true; }
                if f.occupe { ui.spinner(); }
            });
        });
        if garder { self.enregistrer(); }
    }

    fn recherche_appareil(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| { ui.label(tr("Rechercher", "Search")); ui.add(champ_texte(&mut self.filtre).desired_width(if ui.available_width() < 800.0 { 150.0 } else { 260.0 }));
            if self.sur_principal() { ui.checkbox(&mut self.hors_ligne, tr("Afficher aussi les appareils hors ligne", "Also show offline devices")); }
            // La carte générale n'a pas de liste.
            if self.page != Page::Carte { ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (carte, i, t) in [(true, ic::CARTE, tr("Carte", "Map")), (false, ic::LISTE, tr("Liste", "List"))] {
                    if choix_icone(ui, self.en_carte == carte, i, t).clicked() { self.en_carte = carte; }
                }
            }); } else { ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.routeurs_de_la_carte(ui)); }
        });
    }

    /// Choix des routeurs et switchs dessinés sur la carte générale.
    fn routeurs_de_la_carte(&mut self, ui: &mut egui::Ui) {
        let l: Vec<(String, String)> = self.fiches.iter().filter(|f| f.capacites().local).map(|f| (f.c.id.clone(), f.c.nom.clone())).collect();
        let vus = l.iter().filter(|x| !self.reglages.carte_sans.contains(&x.0)).count();
        let mut change = false;
        menu(ui, f!("Routeurs et switchs ({vus} / {})" => "Routers and switches ({vus} / {})", l.len()), |ui| for (id, nom) in &l {
            let mut vu = !self.reglages.carte_sans.contains(id);
            if ui.checkbox(&mut vu, nom).changed() {
                if vu { self.reglages.carte_sans.retain(|x| x != id); } else { self.reglages.carte_sans.push(id.clone()); }
                change = true;
            }
        });
        if change { if let Err(x) = ecrire("reglages.json", &self.reglages) { noter(Niveau::Erreur, "App", f!("Paramètres non enregistrés : {x}" => "Settings not saved: {x}")); } }
    }

    /// Carte d'un seul routeur (ce qu'il voit lui-même), ou de toute la maison.
    fn cartographie(&mut self, ui: &mut egui::Ui, seul: Option<usize>) {
        if seul.is_none() {
            ui.heading(tr("Cartographie", "Network map"));
            ui.label(RichText::new(tr("Qui est relié à quel routeur. Clique sur un appareil pour ses détails.", "Who is connected to which router. Click a device for its details.")).weak());
        }
        if self.fiches.is_empty() {
            ui.add_space(8.0);
            ui.label(tr("Ajoute d'abord un routeur pour voir la carte.", "Add a router first to see the map."));
            if ui.add(principal(tr("Chercher mes routeurs", "Find my routers"))).clicked() { self.aller(Page::Decouverte); }
            return;
        }
        self.recherche_appareil(ui);
        ui.add_space(4.0);
        let ordre: Vec<usize> = match seul {
            // Un routeur principal montre aussi les routeurs reliés à lui. Une box est au-dessus d'un autre routeur, jamais en dessous.
            Some(i) if self.fiches[i].capacites().clients => {
                let boite = est_box(&self.fiches[i].c.genre);
                std::iter::once(i).chain((0..self.fiches.len()).filter(|j| *j != i && self.fiches[*j].capacites().local && (boite || !est_box(&self.fiches[*j].c.genre)))).collect()
            }
            Some(i) => vec![i],
            // La vraie box d'abord, même masquée : ce qu'elle sait place les autres. Un accès UPnP ne voit aucun appareil.
            None => { let b = self.internet_n(); b.into_iter().chain((0..self.fiches.len()).filter(|i| Some(*i) != b && self.fiches[*i].capacites().local && !self.reglages.carte_sans.contains(&self.fiches[*i].c.id))).collect() }
        };
        let masquee = seul.is_none() && ordre.first().is_some_and(|i| self.reglages.carte_sans.contains(&self.fiches[*i].c.id));
        if ordre.len() <= masquee as usize { ui.label(tr("Aucun routeur affiché : coche-en un dans le menu à droite.", "No router shown: tick one in the menu on the right.")); return; }
        let cle = vues::CleCarte { commun: self.cle(), seul, sans: self.reglages.carte_sans.clone() };
        let vue = self.carte_gardee.lire(&cle).unwrap_or_else(|| { let v = self.calculer_carte(seul, &ordre, masquee); self.carte_gardee.garder(cle, v) });
        let repeteurs = &vue.repeteurs;
        let q = self.filtre.trim().to_lowercase();
        let clic = egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| carte::dessiner(ui, &vue.noeuds, &q)).inner;
        match clic {
            Some(carte::Clic::Appareil(c)) => { let ip = c.ip.clone(); self.detail = Some((*c, ip)); }
            // Un répéteur n'a pas de page à lui : sa fiche d'appareil.
            Some(carte::Clic::Routeur(id)) if repeteurs.iter().any(|r| r.mac == id) => if let Some(c) = repeteurs.iter().find(|r| r.mac == id).cloned() { let ip = c.ip.clone(); self.detail = Some((c, ip)); },
            Some(carte::Clic::Routeur(id)) if id.is_empty() => self.aller(Page::Decouverte),
            // Depuis la carte d'un routeur, on passe à la carte de l'autre.
            Some(carte::Clic::Routeur(id)) => if seul.is_none() { self.aller(Page::Routeur(id, Onglet::Resume)) } else if self.choisi().is_some_and(|i| self.fiches[i].c.id != id) { self.aller(Page::Routeur(id, Onglet::Appareils)) },
            _ => {}
        }
    }

    /// Place chaque appareil chez son routeur. `ordre` : la box d'abord ; `masquee` : elle sert au calcul, sans être montrée.
    /// Tout ce qui est lu ici doit être dans `vues::CleCarte`.
    fn calculer_carte(&self, seul: Option<usize>, ordre: &[usize], masquee: bool) -> vues::Carte {
        // Box pas ajoutée : elle est quand même dessinée, d'après son adresse. Personne ne prend sa place.
        let absente = seul.is_none() && self.internet_n().is_none();
        let sortie = self.sortie_ip().filter(|ip| ordre.iter().any(|i| ip_voisine(&self.fiches[*i].c.ip, ip)));
        let ip_absente = sortie.clone().unwrap_or_else(|| self.fiches[ordre[0]].c.ip.clone());
        let noms: HashMap<&String, &String> = self.sortie.2.iter().map(|(ip, mac)| (mac, ip)).collect();
        let listes: Vec<carte::Source> = absente.then(|| carte::Source { id: "", genre: "", nom: if sortie.is_some() { tr("Box Internet", "Main router") } else { "" }, ip: &ip_absente, couleur: encre(160), clients: vec![] }).into_iter().chain(ordre.iter().map(|i| {
            let f = &self.fiches[*i];
            carte::Source { id: &f.c.id, genre: &f.c.genre, nom: &f.c.nom, ip: &f.c.ip, couleur: f.situation().0, clients: self.clients_de(*i).into_iter().map(|mut c| { if c.ip.is_empty() { if let Some(ip) = noms.get(&c.mac) { c.ip = ip.to_string(); } } c }).collect() }
        })).collect();
        // Un répéteur vu par la box, sauf s'il a déjà été ajouté comme routeur.
        let repeteurs: Vec<(Client, Vec<Client>)> = listes.iter().skip(masquee as usize).flat_map(|s| carte::repeteurs(&s.clients)).filter(|r| !self.fiches.iter().any(|f| f.c.ip == r.0.ip)).collect();
        let listes: Vec<carte::Source> = listes.into_iter().chain(repeteurs.iter().map(|(r, l)| carte::Source { id: &r.mac, genre: carte::REPETEUR, nom: &r.nom, ip: &r.ip, couleur: vert(), clients: l.clone() })).collect();
        let vrai = seul.is_none_or(|i| self.internet_n() == Some(i));
        let savoir = carte::Contexte { mac_box: self.sortie.2.get(listes[0].ip).filter(|_| vrai).cloned(), adresses: self.sortie.2.clone() };
        let mut noeuds = carte::organiser(&listes, &savoir, self.hors_ligne);
        if masquee || absente && sortie.is_none() { noeuds = carte::sans_racine(noeuds); }
        else if absente { noeuds[0].note = tr("pas ajoutée dans l'app", "not added to the app").into(); }
        if seul.is_some() { noeuds = carte::replier(noeuds); }
        vues::Carte { noeuds, repeteurs: repeteurs.into_iter().map(|r| r.0).collect() }
    }

    fn appareils(&mut self, ui: &mut egui::Ui) {
        self.recherche_appareil(ui);
        let q = self.filtre.to_lowercase();
        let cle = vues::CleListe { commun: self.cle(), montres: self.montres.clone(), filtre: q.clone(), echelle: ui.ctx().pixels_per_point().to_bits() };
        let liste = self.liste_gardee.lire(&cle).unwrap_or_else(|| {
            let mut l: Vec<Client> = self.clients_de(self.courant()).into_iter().filter(|c| (c.actif || self.hors_ligne || self.montres.contains(&c.mac) || (c.bloque && self.capacites().filtre)) && (q.is_empty() || format!("{} {} {}", c.nom, c.ip, c.mac).to_lowercase().contains(&q))).collect();
            l.sort_by_key(|c| c.ip.parse::<std::net::Ipv4Addr>().map_or(u32::MAX, u32::from));
            let mesurer = |ui: &egui::Ui, v6: bool| largeur(ui, egui::TextStyle::Body, l.iter().map(|c| c.ip.as_str()).filter(|x| v6 || !x.contains(':'))).max(90.0);
            let v = vues::Liste { nom: largeur(ui, egui::TextStyle::Body, l.iter().map(|c| c.nom.as_str())) + 24.0, ip: mesurer(ui, true), ip4: mesurer(ui, false),
                lien: largeur(ui, egui::TextStyle::Body, l.iter().map(|c| c.lien.as_str()).chain([tr("Liaison", "Link")])), bloque: l.iter().any(|c| c.bloque), clients: l };
            self.liste_gardee.garder(cle, v)
        });
        let l = &liste.clients;
        let k = self.capacites();
        let gerer = (k.clients && k.blocage) || k.filtre;
        let libre = self.fiches[self.courant()].libre();
        let boutons = if liste.bloque { 136.0 } else { 116.0 };
        let mut mini = [liste.nom.clamp(110.0, 280.0), liste.ip, 145.0, liste.lien, 60.0, boutons];
        // Pas assez de place : une IPv6 est coupée d'abord (entière au survol), puis les noms.
        outils::serrer(ui, &mut mini, 1, liste.ip4);
        outils::serrer(ui, &mut mini, 0, 110.0);
        let l_col = outils::repartir(ui, &mini);
        let vise = l.iter().position(|c| self.montres.contains(&c.mac)).filter(|_| std::mem::take(&mut self.viser));
        let force = ui.ctx().animate_bool(egui::Id::unique("contour des appareils"), self.contour);
        let mut cadres = vec![];
        ui.push_id("appareils", |ui| outils::defilement(ui, &mini).show(ui, |ui| {
            // Sur une borne, c'est son Wi-Fi qui est refusé ; ailleurs, c'est Internet qui est coupé.
            let bloque_ = if self.capacites().filtre { tr("Bloqué : ce routeur lui refuse son Wi-Fi. Menu « … » pour le débloquer.", "Blocked: this router refuses it on its Wi-Fi. Use the \"…\" menu to unblock it.") } else { tr("Bloqué : ce routeur lui coupe Internet, mais il reste joignable dans la maison. Menu « … » pour le débloquer.", "Blocked: this router cuts off its Internet, but it can still be reached at home. Use the \"…\" menu to unblock it.") };
            let mut table = TableBuilder::new(ui).striped(true).cell_layout(egui::Layout::left_to_right(egui::Align::Center));
            if let Some(n) = vise { table = table.scroll_to_row(n, Some(egui::Align::Center)); }
            let vue = table
            .column(Column::exact(l_col[0]).clip(true)).column(Column::exact(l_col[1])).column(Column::exact(l_col[2]))
            .column(Column::exact(l_col[3])).column(Column::exact(l_col[4])).column(Column::exact(l_col[5]))
            .header(25.0, |mut h| for t in [tr("Nom", "Name"), tr("Adresse IP", "IP address"), tr("Adresse MAC", "MAC address"), tr("Liaison", "Link"), "Signal", ""] { h.col(|ui| { ui.strong(t); }); })
            .body(|b| b.rows(33.0, l.len(), |mut r| {
                let c = &l[r.index()];
                r.col(|ui| { point(ui, if c.actif { vert() } else { encre(160) }); ui.add(egui::Label::new(if c.nom.is_empty() { tr("(sans nom)", "(no name)") } else { &c.nom }).truncate()).on_hover_text(&c.nom); });
                r.col(|ui| { ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate); copiable(ui, &c.ip, &c.ip); });
                r.col(|ui| copiable(ui, RichText::new(&c.mac).monospace(), &c.mac));
                r.col(|ui| { ui.label(champ(&c.lien)); });
                r.col(|ui| if let Some(s) = c.signal {
                    ui.colored_label(if s > -65 { vert() } else if s > -76 { orange() } else { rouge() }, format!("{s} dBm"));
                });
                r.col(|ui| {
                    if ui.small_button(tr("Détails", "Details")).clicked() { self.detail = Some((c.clone(), c.ip.clone())); }
                    // Même hauteur que « Détails ».
                    ui.spacing_mut().interact_size.y = 19.0;
                    ui.spacing_mut().button_padding.y = 2.0;
                    ui.push_id(&c.mac, |ui| menu(ui, icone(ic::PLUS, 12.0), |ui| {
                        ui.set_min_width(190.0);
                        if ui.button(tr("Renommer…", "Rename…")).clicked() { self.ouvrir_renommer(c); ui.close(); }
                        let ok = nmap::verifier_ip(&c.ip, true);
                        let b = ui.add_enabled(ok.is_ok(), egui::Button::new(tr("Analyser ses ports", "Scan its ports")));
                        if b.clicked() { self.analyser(c, false); ui.close(); }
                        if let Err(x) = ok { b.on_disabled_hover_text(x); }
                        if k.ejecter && c.actif && c.lien.starts_with("Wi-Fi") && ui.add_enabled(libre, egui::Button::new(tr("Éjecter du Wi-Fi…", "Kick off the Wi-Fi…"))).on_hover_text(tr("Le coupe du Wi-Fi ; il peut revenir au bout d'une minute", "Cuts it off the Wi-Fi; it can come back after a minute")).clicked() {
                            self.demander(Action::Ejecter(c.mac.clone()), f!("Couper « {} » de ce Wi-Fi ? Il pourra revenir au bout d'une minute." => "Cut \"{}\" off this Wi-Fi? It can come back after a minute.", c.nom));
                            ui.close();
                        }
                        if gerer && ui.add_enabled(libre, egui::Button::new(if c.bloque { RichText::new(tr("Débloquer…", "Unblock…")).color(vert()) } else { RichText::new(tr("Bloquer…", "Block…")).color(rouge()) })).clicked() { self.demander_blocage(c); ui.close(); }
                    }));
                    if c.bloque { ui.label(icone(ic::CADENAS, 12.0).color(rouge())).on_hover_text(bloque_); }
                });
                if force > 0.0 && self.montres.contains(&c.mac) { cadres.push(r.response().rect); }
            })).inner_rect;
            let vue = vue.intersect(ui.clip_rect());
            let p = ui.painter().with_clip_rect(vue);
            for r in cadres { p.rect_stroke(egui::Rect::from_x_y_ranges(vue.x_range(), r.y_range()), 5, egui::Stroke::new(2.0_f32, accent().gamma_multiply(force)), egui::StrokeKind::Inside); }
        }));
        // Après le dessin : ce clic a quand même servi au bouton qui était dessous.
        if ui.input(|i| i.pointer.any_click()) { self.contour = false; }
    }

    fn capacites(&self) -> Capacites { self.fiches[self.courant()].capacites() }

    fn ports(&mut self, ui: &mut egui::Ui, e: &Etat) {
        let f = &self.fiches[self.courant()];
        let libre = f.libre();
        // Règles pas encore lues : on ne pourrait pas détecter un conflit de port.
        let boite_ip = f.c.ip.clone();
        let lues = f.lu.is_some() || !e.regles.is_empty();
        // Changé de routeur, ou règle disparue ou déjà changée : on n'est plus en train de la modifier.
        let ici = f.c.id.clone();
        let mut edition = self.modifiee.take().filter(|(id, r, _)| *id == ici && e.regles.iter().any(|x| x.id == r.id && NouvelleRegle::de(x) == NouvelleRegle::de(r)));
        let (mut fini, mut suivante) = (false, None);
        let formulaire = |ui: &mut egui::Ui| ui.horizontal(|ui| {
            let n = &mut self.regle;
            ui.add(champ_texte(&mut n.nom).hint_text(tr("Nom", "Name")).desired_width(130.0));
            egui::ComboBox::from_id_salt("proto").width(85.0).selected_text(&n.proto).show_ui(ui, |ui| for p in ["TCP", "UDP", "TCP,UDP"] { option(ui, &mut n.proto, p.into(), p); });
            ui.add(champ_texte(&mut n.ext).hint_text(tr("Port externe", "External port")).desired_width(105.0));
            ui.label(tr("vers", "to"));
            ui.add(champ_texte(&mut n.ip).hint_text("192.168.1.x").desired_width(115.0));
            ui.add(champ_texte(&mut n.int).hint_text(tr("Port interne", "Internal port")).desired_width(105.0));
            let erreur = n.verifier(&e.regles, &boite_ip);
            let n = n.clone();
            let b = ui.add_enabled(libre && lues && erreur.is_none(), egui::Button::new(tr("Ajouter…", "Add…")));
            if b.clicked() { self.demander(Action::AjouterRegle(n.clone()), f!("Ouvrir le port {} ({}) à tout Internet, vers {}:{} ?" => "Open port {} ({}) to the whole Internet, towards {}:{}?", n.ext, n.proto, n.ip, n.int)); }
            if let Some(x) = erreur { b.on_disabled_hover_text(x); }
        });
        groupe(ui, tr("Ouvrir un port", "Open a port"), |ui| carte(ui, formulaire));
        self.ouvertures(ui, e, libre);
        let couper = self.capacites().couper;
        let mut l: Vec<&Regle> = e.regles.iter().collect();
        l.sort_by(|a, b| b.origine.cmp(&a.origine).then(a.description.cmp(&b.description)));
        let noms_l = largeur(ui, egui::TextStyle::Body, l.iter().map(|r| r.description.as_str())) + 24.0;
        let ext_l = largeur(ui, egui::TextStyle::Body, l.iter().map(|r| r.port_ext.as_str()));
        let dest_l = largeur(ui, egui::TextStyle::Body, l.iter().map(|r| r.dest.as_str()));
        // Les mêmes largeurs en modification : rien ne bouge quand une ligne devient des champs.
        let mut mini = [noms_l.clamp(110.0, 240.0), 60.0, 88.0, ext_l.max(90.0), dest_l.max(170.0), 270.0];
        outils::serrer(ui, &mut mini, 0, 110.0);
        let c = outils::repartir(ui, &mini);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(titre(tr("Ports ouverts depuis Internet", "Ports open from the Internet")));
            ui.label(RichText::new(tr("« upnp » : ouvert par un appareil, qui peut le rouvrir.", "\"upnp\": opened by a device, which may open it again.")).small().weak());
        });
        if l.is_empty() { ui.label(RichText::new(tr("Aucun port ouvert.", "No open port.")).weak()); return; }
        ui.push_id("ports", |ui| outils::defilement(ui, &mini).show(ui, |ui| TableBuilder::new(ui).striped(true).cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .column(Column::exact(c[0]).clip(true)).column(Column::exact(c[1])).column(Column::exact(c[2])).column(Column::exact(c[3]))
            .column(Column::exact(c[4])).column(Column::exact(c[5]))
            .header(25.0, |mut h| for t in ["Description", tr("Origine", "Origin"), "Proto", tr("Port externe", "External port"), tr("Vers", "To"), ""] { h.col(|ui| { ui.strong(t); }); })
            .body(|b| b.rows(33.0, l.len(), |mut row| {
                let r = l[row.index()];
                if let Some((_, m, n)) = edition.as_mut().filter(|x| x.1.id == r.id) {
                    row.col(|ui| { point(ui, if r.active { vert() } else { encre(160) }); ui.add(champ_texte(&mut n.nom).hint_text(tr("Nom", "Name")).desired_width(ui.available_width() - 14.0)); });
                    row.col(|ui| { ui.label(tr("manuel", "manual")); });
                    row.col(|ui| { egui::ComboBox::from_id_salt("proto de la ligne").width(ui.available_width().min(88.0)).selected_text(&n.proto).show_ui(ui, |ui| for p in ["TCP", "UDP", "TCP,UDP"] { option(ui, &mut n.proto, p.into(), p); }); });
                    row.col(|ui| { ui.add(champ_texte(&mut n.ext).hint_text(tr("Port externe", "External port")).desired_width((ui.available_width() - 14.0).min(100.0))); });
                    row.col(|ui| {
                        ui.add(champ_texte(&mut n.ip).hint_text("192.168.1.x").desired_width(100.0));
                        ui.label(":");
                        ui.add(champ_texte(&mut n.int).hint_text(tr("Port", "Port")).desired_width(55.0));
                    });
                    row.col(|ui| {
                        let autres: Vec<Regle> = e.regles.iter().filter(|x| x.id != m.id).cloned().collect();
                        let erreur = n.verifier(&autres, &boite_ip).or_else(|| (*n == NouvelleRegle::de(m)).then(|| tr("Rien n'a changé", "Nothing has changed").into()));
                        let b = ui.add_enabled(libre && lues && erreur.is_none(), principal(tr("Enregistrer…", "Save…")));
                        if b.clicked() {
                            self.demander(Action::ModifierRegle(m.clone(), n.clone()), f!("Remplacer « {} » (port {} vers {}) par « {} » (port {} {} vers {}:{}) ?" => "Replace \"{}\" (port {} to {}) with \"{}\" (port {} {} to {}:{})?", m.description, m.port_ext, m.dest, n.nom, n.ext, n.proto, n.ip, n.int));
                        }
                        if let Some(x) = erreur { b.on_disabled_hover_text(x); }
                        fini = ui.button(tr("Annuler", "Cancel")).clicked();
                    });
                    return;
                }
                row.col(|ui| { point(ui, if r.active { vert() } else { encre(160) }); ui.label(&r.description).on_hover_text(&r.description); });
                row.col(|ui| { ui.label(if r.origine == "webui" { tr("manuel", "manual") } else { &r.origine }); });
                row.col(|ui| { ui.label(&r.protocole); });
                row.col(|ui| { ui.label(&r.port_ext); });
                row.col(|ui| copiable(ui, &r.dest, &r.dest));
                row.col(|ui| if r.origine == "webui" {
                    if couper && ui.add_enabled(libre, egui::Button::new(if r.active { tr("Désactiver", "Disable") } else { tr("Activer", "Enable") }).small().min_size(egui::vec2(88.0, 0.0))).clicked() {
                        self.demander(Action::RegleActive(r.id.clone(), !r.active), f!("{} la règle « {} » (port {}) ?" => "{} the rule \"{}\" (port {})?", if r.active { tr("Désactiver", "Disable") } else { tr("Activer", "Enable") }, r.description, r.port_ext));
                    }
                    if ui.add_enabled(libre, egui::Button::new(tr("Modifier", "Edit")).small()).clicked() { suivante = Some((ici.clone(), r.clone(), NouvelleRegle::de(r))); }
                    if ui.add_enabled(libre, egui::Button::new(tr("Supprimer", "Delete")).small()).clicked() { self.demander(Action::SupprimerRegle(r.id.clone()), f!("Supprimer la règle « {} » (port {} vers {}) ?" => "Delete the rule \"{}\" (port {} to {})?", r.description, r.port_ext, r.dest)); }
                } else if ui.add_enabled(libre, egui::Button::new(tr("Fermer", "Close")).small()).clicked() {
                    self.demander(Action::SupprimerRegle(r.id.clone()), f!("Fermer le port {} ouvert par « {} » ?" => "Close port {} opened by \"{}\"?", r.port_ext, r.description));
                });
            }))));
        self.modifiee = suivante.or(if fini { None } else { edition });
    }

    /// Tout ce qui pourrait s'afficher dans la barre du bas en ce moment.
    fn infos(&self) -> Vec<Info> {
        let mut l = vec![];
        for f in &self.fiches {
            let tourne = f.travaille() || !f.attente.is_empty();
            if !tourne && f.message.is_none() { continue; }
            let mut p = vec![];
            if f.travaille() { p.push((orange(), f.situation().1.to_string())); }
            if !f.attente.is_empty() { p.push((orange(), f!("File d'attente ({}) : {}" => "Queue ({}): {}", f.attente.len(), f.attente.iter().map(|a| a.titre()).collect::<Vec<_>>().join("  >  ")))); }
            if let Some((ok, m)) = &f.message { p.push((if *ok { vert() } else { rouge() }, m.clone())); }
            let grave = f.message.as_ref().is_some_and(|m| !m.0);
            l.push(Info { cle: f.c.id.clone(), nom: f.c.nom.clone(), tourne, grave, breve: !grave, fond: false, parties: p, fin: tr("lecture complète", "read complete") });
        }
        let a = &self.analyses;
        if a.encours.is_some() || a.erreur.is_some() {
            let p = match (&a.encours, &a.erreur) {
                (Some(c), _) => (orange(), format!("{} : {}", if c.nom.is_empty() { &c.ip } else { &c.nom }, a.phase.0)),
                (_, x) => (rouge(), x.clone().unwrap_or_default()),
            };
            l.push(Info { cle: "analyse".into(), nom: tr("Analyse", "Scan").into(), tourne: a.encours.is_some(), grave: a.encours.is_none(), breve: false, fond: false, parties: vec![p], fin: tr("terminée", "finished") });
        }
        if let Some(e) = self.choisi().and_then(|i| self.fiches[i].etat.as_deref()) {
            for a in &e.avertissements { l.push(Info { cle: format!("partielle {a}"), nom: tr("Lecture partielle", "Partial read").into(), tourne: false, grave: false, breve: false, fond: true, parties: vec![(orange(), a.clone())], fin: "" }); }
        }
        l
    }

    /// Barre du bas : une seule ligne, de hauteur fixe. Ce qui ne tient pas est caché derrière « +2 ».
    fn barre_messages(&mut self, ui: &mut egui::Ui) {
        let infos = self.infos();
        let l = self.barre.suivre(Instant::now(), infos);
        if !l.is_empty() { ui.ctx().request_repaint_after(Duration::from_millis(200)); }
        const ECART: f32 = 28.0;
        let bord = ui.spacing().item_spacing.x;
        let largeurs: Vec<f32> = l.iter().map(|i| {
            let textes = std::iter::once(&i.nom).chain(i.parties.iter().map(|p| &p.1));
            textes.map(|t| largeur(ui, egui::TextStyle::Body, std::iter::once(t.as_str())) - 8.0 + bord).sum::<f32>() - bord + if i.tourne { 14.0 + bord } else { 0.0 }
        }).collect();
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), LIGNE), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            // Même hauteur que les entrées de gauche : le texte tombe au niveau de « Paramètres ».
            ui.set_min_height(LIGNE);
            if l.is_empty() { ui.label(tr("Prêt", "Ready")); return; }
            let n = barre::combien(&largeurs, ui.available_width(), ECART, 50.0);
            let fin = ui.max_rect().right() - if n < l.len() { 50.0 } else { 0.0 };
            for (k, i) in l[..n].iter().enumerate() {
                if k > 0 {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(ECART - bord * 2.0, 16.0), egui::Sense::hover());
                    ui.painter().vline(r.center().x, r.y_range(), egui::Stroke::new(1.0_f32, encre(110)));
                }
                ui.label(&i.nom);
                if i.tourne { ui.add(egui::Spinner::new().size(14.0)); }
                for (c, t) in &i.parties {
                    let place = (fin - ui.cursor().left()).max(0.0);
                    if place < 20.0 { break; }
                    ui.scope(|ui| { ui.set_max_width(place); ui.add(egui::Label::new(RichText::new(t).color(*c)).truncate()).on_hover_text(t); });
                }
            }
            if n < l.len() {
                let caches = &l[n..];
                let c = if caches.iter().any(|i| i.grave) { rouge() } else { encre(170) };
                let texte = caches.iter().map(|i| format!("{} : {}", i.nom, i.parties.iter().map(|p| p.1.as_str()).collect::<Vec<_>>().join(", "))).collect::<Vec<_>>().join("\n");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(RichText::new(format!("+{}", caches.len())).color(c)).on_hover_text(texte); });
            }
        });
    }
}

impl App {
    /// Fond à montrer : celui choisi, ou une couleur unie si Windows n'a pas de transparence.
    fn fond(&self) -> Fond { if self.transparent { self.reglages.fond } else { Fond::Simple } }
}

impl eframe::App for App {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { if self.reglages.maj { self.maj.installer_en_partant(); } disque::finir(); }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        if self.mica { [0.0; 4] } else if clair() { [0.953, 0.953, 0.953, 1.0] } else { [0.125, 0.125, 0.125, 1.0] }
    }

    /// Version de test : rejoue des gestes de souris. RESEAU_GESTES="2:c:90:97,5:r" (seconde, clic / retour / suivant / m = déplacer, position).
    #[cfg(debug_assertions)]
    fn raw_input_hook(&mut self, _: &egui::Context, i: &mut egui::RawInput) {
        let (Ok(g), Some(t)) = (std::env::var("RESEAU_GESTES"), i.time) else { return };
        for (n, g) in g.split(',').enumerate().skip(self.gestes) {
            let x: Vec<&str> = g.split(':').collect();
            if t < x[0].parse::<f64>().unwrap_or(0.0) { break; }
            let v = |n: usize| x.get(n).and_then(|v| v.parse().ok()).unwrap_or(600.0);
            let pos = egui::pos2(v(2), v(3));
            let button = match x[1] { "r" => egui::PointerButton::Extra1, "s" => egui::PointerButton::Extra2, "d" => egui::PointerButton::Secondary, _ => egui::PointerButton::Primary };
            i.events.push(egui::Event::PointerMoved(pos));
            if x[1] == "m" { self.gestes = n + 1; continue; }
            if x[1] == "w" { i.events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -v(4)), phase: egui::TouchPhase::Move, modifiers: Default::default(), source: egui::MouseWheelSource::Wheel }); self.gestes = n + 1; continue; }
            for pressed in [true, false].into_iter().filter(|p| match x[1] { "p" => *p, "l" => !*p, _ => true }) { i.events.push(egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() }); }
            self.gestes = n + 1;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.cadence.attendre();
        let ctx = &ui.ctx().clone();
        let en_clair = match self.reglages.apparence { Apparence::Clair => true, Apparence::Sombre => false, Apparence::Systeme => ctx.input(|i| i.raw.system_theme) == Some(egui::Theme::Light) };
        // Demandé sur une fenêtre encore cachée, Mica reste parfois une couleur unie : la première image se fait sans, et il est posé à la suivante.
        // Le réglage de Windows peut changer pendant que l'app est ouverte ; le choix de l'utilisateur reste gardé pour son retour.
        // Lire le registre à chaque image coûtait autant que dessiner une petite page : une fois par seconde suffit.
        let relire = self.apparence_lue.is_none_or(|t| t.elapsed() > Duration::from_millis(900));
        if relire {
            self.apparence_lue = Some(Instant::now());
            let transparent = transparence();
            if std::mem::replace(&mut self.transparent, transparent) != transparent { self.fond_attendu = true; }
        }
        if std::mem::take(&mut self.fond_attendu) { self.mica = poser_fond(self.fenetre, self.fond()); ctx.request_repaint(); }
        if relire && suivre_accent() && self.theme == Some(en_clair) { appliquer(ctx, en_clair); ctx.request_repaint(); }
        if self.theme != Some(en_clair) {
            self.fond_attendu = self.theme.is_none();
            self.theme = Some(en_clair);
            appliquer(ctx, en_clair);
            self.mica = poser_fond(self.fenetre, if self.fond_attendu { Fond::Simple } else { self.fond() });
            ctx.request_repaint();
        }
        for f in &mut self.fiches { f.recevoir(); }
        let c = ctx.clone();
        self.analyses.suivre(move || c.request_repaint());
        self.maj.suivre();
        if self.reglages.maj && self.maj.a_chercher() { let c = ctx.clone(); self.maj.chercher(move || c.request_repaint()); }
        self.recherche.suivre();
        if let Some((ip, r)) = self.page_rx.as_ref().and_then(|(ip, rx)| rx.try_recv().ok().map(|r| (ip.clone(), r))) {
            self.page_rx = None;
            match r { Some(url) => ctx.open_url(egui::OpenUrl::new_tab(url)), None => self.sans_page = Some(ip) }
        }
        self.historique(ctx);
        self.touche_actualiser(ctx);
        if self.sortie.0.is_none_or(|t| t.elapsed() > Duration::from_secs(10)) {
            self.cadence.suivre(self.fenetre);
            self.sortie = (Some(Instant::now()), reseau::passerelle().map(|a| a.to_string()), reseau::voisins().into_iter().map(|(a, m)| (a.to_string(), m)).collect());
        }

        // Version de test : fait défiler les pages pour les captures d'écran.
        #[cfg(debug_assertions)]
        if let Ok(filtre) = std::env::var("RESEAU_DEMO") {
            let n = ctx.input(|i| i.time) as usize / 2;
            let id = self.fiches.first().map_or(String::new(), |f| f.c.id.clone());
            let mut pages = vec![Page::Accueil, Page::Decouverte, Page::Carte, Page::Journal, Page::Reglages];
            pages.extend([Onglet::Resume, Onglet::Appareils, Onglet::Wifi, Onglet::Ports, Onglet::Parefeu, Onglet::Dhcp, Onglet::Systeme].map(|o| Page::Routeur(id.clone(), o)));
            if let Some(p) = pages.get(n) { self.aller(p.clone()); }
            if filtre != "1" { self.filtre = filtre; }
        }

        let prete = match &self.maj.etat { maj::Suivi::Prete(p) => Some(p.version.clone()), _ => None };
        egui::Panel::left("liste").exact_size(224.0).resizable(false).show_separator_line(false).frame(egui::Frame::new().inner_margin(egui::Margin { left: 8, right: 8, top: 6, bottom: 0 })).show(ui, |ui| {
            egui::Panel::bottom("pied").exact_size(PIED + 2.0 * (LIGNE + 3.0) + if prete.is_some() { LIGNE + 17.0 } else { 0.0 }).show_separator_line(false).frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 6))).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                if let Some(v) = &prete {
                    // Une modification en attente d'envoi serait perdue.
                    let libre = self.fiches.iter().all(|f| f.attente.is_empty());
                    let t = if self.maj.pose == maj::Pose::Portable { tr("Lancer l'installation", "Start the installation") } else { tr("Redémarrer l'application", "Restart the application") };
                    if bouton_maj(ui, &f!("Mise à jour {v}" => "Update {v}"), t, maj::grosse(v), libre).on_hover_text(f!("Installe la version {v} : l'app se ferme puis se rouvre. Tes routeurs, réglages et mots de passe sont gardés." => "Installs version {v}: the app closes, then reopens. Your routers, settings and passwords are kept.")).on_disabled_hover_text(tr("Une modification est en cours d'envoi", "A change is being sent")).clicked() {
                        match self.maj.installer(false) {
                            Ok(()) => { noter(Niveau::Info, "App", f!("Installation de la version {v}" => "Installing version {v}")); ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close); }
                            Err(x) => { noter(Niveau::Erreur, "App", f!("Mise à jour : {x}" => "Update: {x}")); self.aller(Page::Journal); }
                        }
                    }
                    ui.add_space(1.0);
                }
                if navigation(ui, self.page == Page::Journal, ic::JOURNAL, tr("Journal", "Log"), None).on_hover_text(tr("Ce que l'app a fait, et les erreurs", "What the app did, and the errors")).clicked() { self.aller(Page::Journal); }
                let etat = self.analyses.encours.is_some().then_some(orange());
                if navigation(ui, self.page == Page::Analyse, ic::ANALYSE, tr("Analyser", "Scan"), etat).on_hover_text(tr("Ports ouverts et type d'un appareil (nmap)", "Open ports and type of a device (nmap)")).clicked() { self.aller(Page::Analyse); }
                if navigation(ui, self.page == Page::Reglages, ic::REGLAGES, tr("Paramètres", "Settings"), None).clicked() { self.aller(Page::Reglages); }
            });
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.horizontal(|ui| {
                let b = |i: &str| egui::Button::new(icone(i, 13.0)).frame(false).min_size(egui::vec2(34.0, 30.0));
                if ui.add_enabled(!self.avant.is_empty(), b(ic::RETOUR)).on_hover_text(tr("Page précédente", "Previous page")).clicked() { self.reculer(); }
                if ui.add_enabled(!self.apres.is_empty(), b(ic::SUIVANT)).on_hover_text(tr("Page suivante", "Next page")).clicked() { self.avancer(); }
            });
            if navigation(ui, self.page == Page::Accueil, ic::ACCUEIL, tr("Accueil", "Home"), None).clicked() { self.aller(Page::Accueil); }
            if navigation(ui, self.page == Page::Decouverte, ic::DECOUVERTE, tr("Découverte", "Discovery"), self.recherche.encours().then_some(orange())).clicked() { self.aller(Page::Decouverte); }
            if navigation(ui, self.page == Page::Carte, ic::CARTE, tr("Cartographie", "Network map"), None).on_hover_text(tr("Qui est relié à quel routeur", "Who is connected to which router")).clicked() { self.aller(Page::Carte); }
            if !self.fiches.is_empty() {
                ui.add_space(10.0);
                ui.horizontal(|ui| { ui.add_space(8.0); ui.label(RichText::new(tr("Mes routeurs", "My routers")).small().weak()); });
            }
            let (mut vers, mut retirer) = (None, None);
            let mut places = vec![];
            egui::ScrollArea::vertical().show(ui, |ui| for (i, f) in self.fiches.iter().enumerate() {
                let r = navigation(ui, self.choisi() == Some(i), "", &f.c.nom, Some(f.situation().0)).on_hover_text(&f.c.ip);
                logos::dans(ui, egui::Rect::from_center_size(egui::pos2(r.rect.left() + 22.0, r.rect.center().y), egui::vec2(28.0, 18.0)), &f.c.genre, &f.c.nom);
                let r = r.interact(egui::Sense::click_and_drag());
                if self.est_tenu(&f.c.id) { ui.painter().rect_stroke(r.rect, 5, egui::Stroke::new(1.5_f32, accent()), egui::StrokeKind::Inside); }
                if r.clicked() { vers = Some(f.c.id.clone()); }
                r.context_menu(|ui| {
                    style_menu(ui);
                    if ui.button(tr("Ouvrir", "Open")).clicked() { vers = Some(f.c.id.clone()); ui.close(); }
                    if ui.button(RichText::new(tr("Retirer ce routeur…", "Remove this router…")).color(rouge())).clicked() { retirer = Some(i); ui.close(); }
                });
                places.push(r);
            });
            self.deplacer(ctx, "menu", &places);
            if retirer.is_some() { self.retrait = retirer; }
            if let Some(id) = vers { if self.choisi().is_none_or(|i| self.fiches[i].c.id != id) { self.aller(Page::Routeur(id, Onglet::Resume)); } }
            barre_navigation(ui);
        });

        egui::Panel::bottom("messages").exact_size(PIED).show_separator_line(false).frame(egui::Frame::new().inner_margin(egui::Margin { left: 16, right: 16, top: 6, bottom: 6 })).show(ui, |ui| self.barre_messages(ui));

        let fond = egui::Frame::new().fill(fond_page()).stroke(bord_carte())
            .corner_radius(egui::CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }).inner_margin(egui::Margin { left: 20, right: 20, top: 14, bottom: 8 });
        // Changer d'onglet dans un routeur n'est pas changer de page.
        let cle = match &self.page { Page::Routeur(id, _) => id.clone(), p => format!("{p:?}") };
        // Sa place dans le menu, de haut en bas : la page arrive du côté où on va.
        let rang = match &self.page { Page::Accueil => 0, Page::Decouverte => 1, Page::Carte => 2, Page::Routeur(..) => 3 + self.choisi().unwrap_or(0), Page::Journal => usize::MAX - 2, Page::Analyse => usize::MAX - 1, Page::Reglages => usize::MAX };
        egui::CentralPanel::default().frame(fond).show(ui, |ui| entree(ui, "page", cle, rang, false, |ui| match self.page.clone() {
            Page::Accueil => self.accueil(ui),
            Page::Decouverte => self.decouverte(ui),
            Page::Carte => self.cartographie(ui, None),
            Page::Journal => self.page_journal(ui),
            Page::Analyse => self.page_nmap(ui),
            Page::Reglages => self.page_reglages(ui),
            Page::Routeur(id, o) => if self.choisi().is_some() { self.routeur(ui, id, o) },
        }));
        self.confirmation(ctx);
        self.fenetres_avancees(ctx);
        self.fiche_appareil(ctx);
        self.boite_renommer(ctx);
        self.confirmer_retrait(ctx);
        montrer_copie(ctx);
        ctx.request_repaint_after(Duration::from_secs(1));
    }
}

impl App {
    fn routeur(&mut self, ui: &mut egui::Ui, id: String, o: Onglet) {
        let i = self.courant();
        let mut nom = None;
        let f = &mut self.fiches[i];
        ui.horizontal(|ui| {
            logos::logo(ui, &f.c.genre, &f.c.nom);
            ui.heading(&f.c.nom);
            copiable(ui, RichText::new(&f.c.ip).weak(), &f.c.ip);
            ui.add_space(4.0);
            let (c, mot) = f.situation();
            point(ui, c);
            ui.label(RichText::new(mot).weak());
            if let Some(t) = f.lu { ui.label(RichText::new(f!("lu {}" => "read {}", il_y_a(t.elapsed().as_secs()))).weak()).on_hover_text(tr("Actualisé tout seul toutes les 5 minutes", "Refreshed by itself every 5 minutes")); }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                menu(ui, icone(ic::PLUS, 14.0), |ui| {
                    ui.set_min_width(230.0);
                    ui.horizontal(|ui| { ui.add_space(10.0); ui.label(RichText::new(tr("Nom dans l'app", "Name in the app")).weak()); });
                    let champ = ui.add(champ_texte(&mut f.c.nom).desired_width(230.0));
                    if champ.lost_focus() || (champ.changed() && !f.c.nom.trim().is_empty()) { nom = Some(()); }
                    if ui.button(tr("Ouvrir sa page web", "Open its web page")).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(format!("http://{}/", f.c.ip))); ui.close(); }
                    ui.separator();
                    if ui.add_enabled(f.connecte && f.repos(), egui::Button::new(tr("Oublier le mot de passe", "Forget the password"))).clicked() {
                        f.c.oublier_mdp();
                        f.c.oublier_cache();
                        // Un nouveau fil : l'ancien garde le mot de passe en mémoire et relirait tout seul.
                        noter(Niveau::Info, &f.c.nom, tr("Mot de passe oublié", "Password forgotten"));
                        *f = Fiche::new(f.c.clone(), self.reglages.intervalle(), ui.ctx());
                        ui.close();
                    }
                    if ui.button(RichText::new(tr("Retirer ce routeur…", "Remove this router…")).color(rouge())).clicked() { self.retrait = Some(i); ui.close(); }
                });
                if f.connecte && ui.add_enabled(!f.travaille(), egui::Button::new(icone(ic::ACTUALISER, 14.0))).on_hover_text(tr("Actualiser (F5 : tous les routeurs)", "Refresh (F5: all routers)")).clicked() { f.actualiser(); }
            });
        });
        if nom.is_some() {
            if f.c.nom.trim().is_empty() { f.c.nom = f.c.ip.clone(); }
            self.enregistrer();
        }
        let f = &self.fiches[i];
        // Connexion en cours ou ratée pour cause de réseau : on montre déjà la dernière lecture.
        let montrer = f.connecte || (f.ancien && (f.occupe || !f.mdp.is_empty() && f.message.as_ref().is_some_and(|m| !mdp_refuse(&m.1))));
        if !montrer { self.connexion(ui); return; }
        let Some(e) = f.etat.clone() else { ui.horizontal(|ui| { ui.spinner(); ui.label(tr("Lecture en cours… (certains routeurs peuvent prendre 20 à 30 s)", "Reading… (some routers can take 20 to 30 s)")); }); return };
        let complet = f.lu.is_some() || f.ancien;
        let k = f.capacites();
        let mut l = vec![(Onglet::Resume, tr("Résumé", "Summary").to_string())];
        if k.local { l.extend([(Onglet::Appareils, if complet { f!("Appareils ({})" => "Devices ({})", e.clients.iter().filter(|c| c.actif).count()) } else { tr("Appareils (lecture…)", "Devices (reading…)").into() })]);
            if !k.lecture { l.push((Onglet::Wifi, "Wi-Fi".into())); } }
        if k.ports { l.push((Onglet::Ports, f!("Ports ouverts ({})" => "Open ports ({})", e.regles.iter().filter(|r| r.active).count()))); }
        if k.parefeu { l.push((Onglet::Parefeu, tr("Pare-feu", "Firewall").into())); }
        if k.dhcp { l.push((Onglet::Dhcp, tr("Adresses IP", "IP addresses").into())); }
        if e.telephone.is_some() { l.push((Onglet::Telephone, tr("Téléphone", "Telephone").into())); }
        if self.a_des_outils(&e) || e.maj.is_some() || e.reglages.iter().any(|r| reglages::fiche(&r.id).page == Onglet::Systeme) || e.dyndns.is_some() || e.sauvegarde.is_some() || !e.redemarrages.is_empty() { l.push((Onglet::Systeme, tr("Système", "System").into())); }
        // Un OpenWrt passé en réplique n'a plus l'onglet demandé.
        let o = if l.iter().any(|x| x.0 == o) { o } else { Onglet::Resume };
        let dessin = |o: &Onglet| match o {
            Onglet::Resume => ic::INFO, Onglet::Appareils => ic::APPAREILS, Onglet::Wifi => ic::WIFI, Onglet::Ports => ic::MONDE,
            Onglet::Parefeu => ic::BOUCLIER, Onglet::Dhcp => ic::ETIQUETTE, Onglet::Telephone => ic::TELEPHONE, Onglet::Systeme => ic::REGLAGES,
        };
        let (cles, noms): (Vec<Onglet>, Vec<(&str, String)>) = l.into_iter().map(|(o, t)| (o.clone(), (dessin(&o), t))).unzip();
        if let Some(n) = onglets(ui, &id, &noms, cles.iter().position(|x| *x == o).unwrap_or(0)) { self.aller(Page::Routeur(id.clone(), cles[n].clone())); }
        ui.add_space(4.0);
        let rang = cles.iter().position(|x| *x == o).unwrap_or(0);
        entree(ui, id, format!("{o:?}"), rang, true, |ui| match o {
            Onglet::Resume => { egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.resume(ui, &e)); }
            Onglet::Appareils => if self.en_carte { self.cartographie(ui, Some(i)) } else { self.appareils(ui) },
            Onglet::Wifi => { egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.wifi(ui, &e)); }
            Onglet::Ports => self.ports(ui, &e),
            Onglet::Parefeu => { egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.page_parefeu(ui, &e)); }
            Onglet::Dhcp => self.page_dhcp(ui, &e),
            Onglet::Telephone => if let Some(t) = &e.telephone { self.page_telephone(ui, t) },
            Onglet::Systeme => { egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.page_systeme(ui, &e)); }
        });
    }
}

/// `gipdada-router --lire livebox 192.168.1.1` : lecture seule dans la console, mot de passe dans RESEAU_MDP.
fn lire_console(genre: &str, ip: &str) -> Res<()> {
    if !["livebox", "openwrt", "miwifi", "freebox", "sfr", "bbox", "asus", "fritz", "mikrotik", "unifi", "upnp", "switch"].contains(&genre) || ip.is_empty() { return Err(tr("Usage : --lire <livebox|openwrt|miwifi|freebox|sfr|bbox|asus|fritz|mikrotik|unifi|upnp> <adresse IP>", "Usage: --lire <livebox|openwrt|miwifi|freebox|sfr|bbox|asus|fritz|mikrotik|unifi|upnp> <IP address>").into()); }
    let mut r = fabriquer(genre, ip);
    if let Ok(u) = std::env::var("RESEAU_UTILISATEUR") { r.utilisateur(&u); }
    r.connecter(&if r.sans_mdp() { String::new() } else { std::env::var("RESEAU_MDP").ok().or_else(|| lire_config().into_iter().find(|c| c.genre == genre && c.ip == ip)?.mdp()).ok_or(tr("Variable RESEAU_MDP absente", "RESEAU_MDP variable missing"))? })?;
    if let (Some(mac), Some(nom)) = (std::env::args().nth(4), std::env::args().nth(5)) {
        let a = Action::Renommer(mac.clone(), nom);
        let mut e = r.lire()?;
        let t = Instant::now();
        println!("{}", r.agir(&a)?);
        r.relire(&a, &mut e)?;
        println!("commande et relecture : {:?}", t.elapsed());
        println!("{mac} s'appelle maintenant : {:?}", e.clients.iter().find(|c| c.mac == mac).map(|c| &c.nom));
        return Ok(());
    }
    let t = Instant::now();
    println!("{:#?}\nlu en {:?}", r.lire()?, t.elapsed());
    Ok(())
}

fn main() -> eframe::Result {
    // Lancé par ssh, qui demande le mot de passe du switch : rien d'autre à faire.
    if let Ok(m) = std::env::var(comware::ASKPASS) { println!("{m}"); return Ok(()); }
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|a| a == "--lire") {
        if let Err(e) = lire_console(args.get(2).map_or("", |s| s), args.get(3).map_or("", |s| s)) { eprintln!("Erreur : {e}"); std::process::exit(1); }
        return Ok(());
    }
    // Version de test : une seule lecture brute de la Livebox (« get… » uniquement), avec le mot de passe déjà enregistré par l'app.
    #[cfg(debug_assertions)]
    if args.get(1).is_some_and(|a| a == "--brut") {
        let ip = args.get(2).cloned().unwrap_or_default();
        let c = lire_config().into_iter().find(|c| c.ip == ip);
        let genre = c.as_ref().map(|c| c.genre.clone()).unwrap_or_default();
        // « tout » : la lecture de l'app, sans rien de privé à l'écran.
        if let (Some("tout"), Some(c)) = (args.get(3).map(|s| s.as_str()), &c) {
            let mut r = fabriquer(&c.genre, &c.ip);
            r.utilisateur(&c.utilisateur());
            let t = Instant::now();
            match r.connecter(&c.mdp().unwrap_or_default()).and_then(|_| r.lire()) {
                Ok(e) => { let cache = |v: &str| v.split(' ').map(|m| if m.chars().any(|c| c.is_ascii_digit()) && m.len() > 6 { "#" } else { m }).collect::<Vec<_>>().join(" ");
                    for (n, v) in e.infos.iter().chain(&e.plus) { println!("INFO {n} | {} | {}", langue::champ(n), cache(&langue::champ(v)).replace('\n', " / ")); }
                    let mut n: Vec<_> = e.clients.iter().flat_map(|c| c.details.iter().map(|d| d.0.clone())).collect(); n.sort(); n.dedup(); println!("DETAILS {n:?}");
                    println!("MAJ {:?}\nREGLAGES {:?}\nOUVERTURES {:?} CLE INVITE {} DECALAGE {:?}", e.maj, e.reglages.iter().map(|r| (&r.id, match &r.valeur { Valeur::Oui(o) => o.to_string(), Valeur::Choix(c, l) => format!("{c} parmi {}", l.len()), Valeur::Texte(_) => "texte".into(), Valeur::Bouton => "bouton".into() })).collect::<Vec<_>>(), e.ouvertures.as_ref().map(|o| o.len()), e.reseau_invite.as_ref().is_some_and(|r| r.cle.as_ref().is_some_and(|c| !c.0.is_empty())), e.decalage);
                    println!("{:?}\n{:#?}\n{:?}\n{:?}\n{:?}", t.elapsed(), e.prises, e.radios.iter().map(|r| (&r.bande, normes(&r.normes), r.debit)).collect::<Vec<_>>(), e.avertissements,
                    e.telephone.map(|t| (t.appels.len(), t.appels.iter().filter(|a| a.manque).count(), t.appels.iter().filter(|a| !a.nom.is_empty()).count(), t.lignes.iter().map(|l| (l.nom.clone(), l.marche)).collect::<Vec<_>>()))) }
                Err(x) => println!("ERREUR {x}"),
            }
            let t = Instant::now();
            println!("prises seules : {:?} en {:?}", r.lire_prises().map(|l| l.len()), t.elapsed());
            return Ok(());
        }
        // Réglages lus par la ligne de commande : RESEAU_UTILISATEUR, RESEAU_MDP, et RESEAU_ACCES pour d'autres ports que « 22,23 ».
        if args.get(3).is_some_and(|a| a == "cli") {
            let v = |n: &str| std::env::var(n).unwrap_or_default();
            let acces = v("RESEAU_ACCES").split_once(',').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).unwrap_or((22, 23));
            let t = Instant::now();
            match comware::ouvrir(&ip, acces, &v("RESEAU_UTILISATEUR"), &v("RESEAU_MDP"), None) {
                Ok(mut c) => { println!("{} en {:?}", c.proto, t.elapsed()); for p in c.ports().unwrap_or_default() { println!("{p:?}"); } println!("ce PC : {:?}, en {:?}", comware::mon_ip(&ip).and_then(|i| c.port_de(&i)), t.elapsed()); }
                Err(x) => println!("ERREUR {x} en {:?}", t.elapsed()),
            }
            return Ok(());
        }
        if genre == "switch" {
            let mut s = snmp::Snmp::new(&ip, 161, &c.and_then(|c| c.mdp()).filter(|m| !m.is_empty()).unwrap_or_else(|| "public".into()), Duration::from_millis(1500)).unwrap();
            if !s.repond() { println!("pas de réponse"); }
            for a in &args[3..] { let l = s.colonne(a); println!("### {a} : {}", l.len()); for (o, v) in l.iter().take(40) { println!("{} = {}", o.iter().map(|n| n.to_string()).collect::<Vec<_>>().join("."), match v { snmp::Val::Octets(o) if o.iter().any(|b| *b < 32 || *b > 126) => format!("0x{}", hex(o)), snmp::Val::Octets(_) => v.texte(), v => format!("{v:?}") }); } }
            return Ok(());
        }
        if genre == "openwrt" || genre == "miwifi" {
            let (mdp, nom) = c.map(|c| (c.mdp().unwrap_or_default(), c.utilisateur())).unwrap_or_default();
            let (mut o, mut m) = (openwrt::OpenWrt::new(&ip), miwifi::MiWifi::new(&ip));
            if !nom.is_empty() { o.utilisateur(&nom); }
            if let Err(x) = if genre == "openwrt" { o.connecter(&mdp) } else { m.connecter(&mdp) } { eprintln!("{x}"); std::process::exit(1); }
            for a in &args[3..] {
                let p: Vec<&str> = a.splitn(3, ' ').collect();
                println!("### {a}\n{}", if genre == "openwrt" { o.brut(p[0], p.get(1).unwrap_or(&""), p.get(2).unwrap_or(&"{}")) } else { m.brut(p[0]) }.unwrap_or_else(|x| format!("ERREUR {x}")));
            }
            return Ok(());
        }
        let mut l = livebox::Livebox::new(&ip);
        let m = std::env::var("RESEAU_MDP").ok().or_else(|| c.and_then(|c| c.mdp())).unwrap_or_default();
        if let Err(x) = l.connecter(&m) { eprintln!("{x}"); std::process::exit(1); }
        for a in &args[3..] {
            let p: Vec<&str> = a.splitn(3, ' ').collect();
            println!("### {a}\n{}", l.brut(p[0], p.get(1).unwrap_or(&"get"), p.get(2).unwrap_or(&"{}")).unwrap_or_else(|x| format!("ERREUR {x}")));
        }
        return Ok(());
    }
    if args.get(1).is_some_and(|a| a == "--installer") {
        if maj::relancer(&args[2..]).is_err() { std::process::exit(1); }
        return Ok(());
    }
    if args.get(1).is_some_and(|a| a == "--analyser") {
        let c = nmap::Cible { ip: args.get(2).cloned().unwrap_or_default(), mac: String::new(), nom: String::new(), genre: String::new(), livebox: false, complet: args.get(3).is_some_and(|a| a == "complet") };
        match nmap::scanner(&c, &Default::default(), |p, f| eprintln!("{p} {:.0} %", f * 100.0)) { Ok(r) => println!("{r:#?}"), Err(e) => { eprintln!("Erreur : {e}"); std::process::exit(1); } }
        return Ok(());
    }
    // La carte graphique prend plus de 300 ms à s'ouvrir : le journal se lit pendant ce temps.
    let avance = thread::spawn(|| { let r = Reglages::lire(); journal::ouvrir(r.garder_journal); r });
    let options = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([1380.0, 820.0]).with_min_inner_size([980.0, 520.0])
        .with_transparent(true).with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../ressources/icone.png")).unwrap_or_default()),
        // Voir cadence.rs.
        glow_options: eframe::egui_glow::GlowConfiguration { vsync: false, ..Default::default() }, ..Default::default() };
    let r = eframe::run_native(NOM, options, Box::new(|cc| Ok(Box::new(App::new(cc, avance)))));
    // Sans console, une erreur au lancement passerait inaperçue.
    if let Err(x) = &r { message(&f!("La fenêtre n'a pas pu s'ouvrir : {x}\n\nMets à jour le pilote de ta carte graphique (OpenGL 2 ou plus récent est nécessaire)." => "The window could not open: {x}\n\nUpdate your graphics driver (OpenGL 2 or later is required).")); }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appareils_gardes_si_la_lecture_rate() {
        let avant = Etat { clients: vec![Client { mac: "A".into(), ..Default::default() }], ..Default::default() };
        let (mut rate, mut vide) = (Etat { avertissements: vec!["injoignable".into()], ..Default::default() }, Etat::default());
        garder_appareils(&mut rate, Some(&avant));
        garder_appareils(&mut vide, Some(&avant));
        assert_eq!((rate.clients.len(), vide.clients.len()), (1, 0));
    }

    #[test]
    fn la_vraie_box() {
        let c = |genre: &str, ip: &str| Config { id: ip.into(), genre: genre.into(), nom: ip.into(), ip: ip.into(), utilisateur: String::new() };
        let e = |infos: &[(&str, &str)], plus: &[(&str, &str)]| { let l = |x: &[(&str, &str)]| x.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(); Etat { infos: l(infos), plus: l(plus), ..Default::default() } };
        let (borne, sw) = (c("openwrt", "192.168.1.2"), c("switch", "192.168.1.10"));
        let eb = e(&[], &[("lan, passerelle", "192.168.1.1")]);
        let l = [(&borne, Some(&eb)), (&sw, None)];
        // Box pas ajoutée : la route du PC la désigne. Sous VPN, c'est la passerelle des bornes.
        assert_eq!(sortie(Some("192.168.1.1"), &l).as_deref(), Some("192.168.1.1"));
        assert_eq!(sortie(Some("10.8.0.1"), &l).as_deref(), Some("192.168.1.1"));
        assert_eq!(sortie(Some("10.8.0.1"), &l[1..]), None);
        // Routeur derrière une box : c'est la box qui mène dehors. Adresse publique : on s'arrête là.
        let (r, b) = (c("openwrt", "192.168.1.1"), c("livebox", "192.168.0.1"));
        let (er, eb) = (e(&[("Adresse IPv4", "192.168.0.20")], &[]), e(&[("Adresse IPv4", "203.0.113.7"), ("Passerelle Internet", "203.0.113.1")], &[]));
        assert_eq!(sortie(Some("192.168.1.1"), &[(&r, Some(&er)), (&b, Some(&eb))]).as_deref(), Some("192.168.0.1"));
        assert_eq!(sortie(Some("192.168.0.1"), &[(&r, Some(&er)), (&b, Some(&eb))]).as_deref(), Some("192.168.0.1"));
    }

    /// Faux routeur à 3 étapes : le pare-feu est lu à la première, les appareils à la dernière.
    struct Faux { ping: bool, journal: Sender<String> }
    impl Routeur for Faux {
        fn connecter(&mut self, _: &str) -> Res<()> { Ok(()) }
        fn etapes(&self) -> usize { 3 }
        fn lire_etape(&mut self, n: usize, e: &mut Etat) -> Res<()> {
            let _ = self.journal.send(format!("lire{n}"));
            thread::sleep(Duration::from_millis(60));
            match n { 0 => e.parefeu = Some(Parefeu { ping4: self.ping, ..Default::default() }), 2 => e.clients.push(Client::default()), _ => {} }
            Ok(())
        }
        fn agir(&mut self, a: &Action) -> Res<String> {
            let _ = self.journal.send("agir".into());
            match a { Action::Ping(p, _) => { self.ping = *p; Ok(String::new()) } _ => Err("refus".into()) }
        }
        fn relire(&mut self, _: &Action, e: &mut Etat) -> Res<()> { if let Some(p) = &mut e.parefeu { p.ping4 = self.ping; } Ok(()) }
    }

    #[test]
    fn deplacement() {
        let m = [10.0, 50.0, 120.0];
        assert_eq!([(0, 40.0), (0, 60.0), (0, 500.0), (2, 60.0), (2, -5.0), (1, 50.0)].map(|(i, y)| place_voulue(&m, i, y)), [0, 1, 2, 2, 0, 1]);
    }
    #[test]
    fn seulement_l_utile_se_copie() {
        let oui = [("Adresse IPv4", "203.0.113.7"), ("Préfixe IPv6", "2001:db8:1::/56"), ("Serveurs DNS", "192.0.2.1\n192.0.2.2"), ("Adresse IPv4", "10.0.0.2 / 255.255.255.0"), ("Adresse MAC", "02:00:00:00:00:1A"), ("Modèle", "Livebox 5"), ("Numéro de série", "ABC123")];
        let non = [("Allumée depuis", "21 j 6 h"), ("Mémoire libre", "512 / 1024 Mo"), ("Signal fibre reçu", "-19.8 dBm (bon)"), ("Internet", "Connecté"), ("Date", "05/12/2026 06:41"), ("Logiciel", "24.10.1"), ("", "")];
        for (n, v) in oui { assert!(a_copier(n, v), "{n}"); }
        for (n, v) in non { assert!(!a_copier(n, v), "{n}"); }
    }
    #[test]
    fn copie_confirmee_en_bas_a_droite() {
        let ms = Duration::from_millis;
        assert_eq!([0, 75, 150, 1000, 1925, 2000, 5000].map(|t| force_copie(ms(t)).map(|f| (f * 100.0).round())), [Some(0.0), Some(50.0), Some(100.0), Some(100.0), Some(50.0), None, None]);
        let ctx = egui::Context::default();
        installer(&ctx);
        let fenetre = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0));
        let image = |copie: bool| {
            let mut s = ctx.run_ui(egui::RawInput { screen_rect: Some(fenetre), ..Default::default() }, |ui| { if copie { copier(ui, "192.168.1.192"); } montrer_copie(ui.ctx()); });
            s.textures_delta.clear();
            s
        };
        let mots = |s: &egui::FullOutput| s.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some((t.galley.text().to_owned(), t.visual_bounding_rect())) } else { None }).collect::<Vec<_>>();
        // Rien tant que rien n'est copié.
        assert!(mots(&image(false)).is_empty());
        let s = image(true);
        assert!(s.platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(t) if t == "192.168.1.192")));
        thread::sleep(ms(200));
        let m = mots(&image(false));
        // Le mot seul : ce qui est copié, peut-être un mot de passe, n'est pas affiché.
        assert_eq!(m.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), [ic::BIEN, tr("Copié", "Copied")]);
        assert!(m.iter().all(|m| m.1.left() > 850.0 && m.1.right() < 976.0 && m.1.top() > 580.0 && m.1.bottom() < 700.0 - PIED));
    }
    #[test]
    fn actualiser_a_la_demande() {
        let ((tx, demandes), (te, rx)) = (channel(), channel());
        let mut f = Fiche { c: Config { id: "f5".into(), genre: "openwrt".into(), nom: "Essai".into(), ip: "192.168.1.1".into(), utilisateur: String::new() }, tx, rx, connecte: false, occupe: false, mdp: String::new(), retenir: false, etat: None, lu: None, ancien: false,
            message: None, fait_le: Instant::now(), discret: false, attente: VecDeque::new(), debits: Debits { releve: None, vus: vec![], en_cours: false, prochain: Instant::now() } };
        // Pas connecté : rien n'est demandé.
        f.actualiser();
        assert!(demandes.try_recv().is_err() && !f.travaille());
        f.connecte = true;
        f.actualiser();
        assert!(matches!(demandes.try_recv(), Ok(Cmd::Lire)) && f.travaille());
        // Lecture en cours : pas de deuxième demande.
        f.actualiser();
        assert!(demandes.try_recv().is_err());
        // Lecture automatique, cachée : elle devient visible.
        f.occupe = false;
        te.send(Evt::Debut).unwrap();
        f.recevoir();
        assert!(f.occupe && !f.travaille());
        f.actualiser();
        assert!(demandes.try_recv().is_err() && f.travaille());
    }

    #[test]
    fn commande_entre_deux_lectures() {
        let ((tx, rx), (te, re), (tj, rj)) = (channel(), channel(), channel());
        let t = thread::spawn(move || travailler(Box::new(Faux { ping: false, journal: tj }), rx, te, None, Duration::from_secs(60), || (), SystemTime::now));
        tx.send(Cmd::Lire).unwrap();
        assert_eq!(rj.recv().unwrap(), "lire0");
        tx.send(Cmd::Agir(Action::Ping(true, false))).unwrap();
        tx.send(Cmd::Agir(Action::Upnp(true))).unwrap();
        let ordre: Vec<String> = (0..4).map(|_| rj.recv().unwrap()).collect();
        assert_eq!(ordre, ["agir", "agir", "lire1", "lire2"]);
        let fini = re.iter().find_map(|e| if let Evt::Etat(s) = e { Some(s.unwrap()) } else { None }).unwrap();
        // Lu avant la commande, mais corrigé après.
        assert!(fini.parefeu.unwrap().ping4);
        assert_eq!(fini.clients.len(), 1);
        drop(tx);
        t.join().unwrap();
    }

    #[test]
    fn actualisation_automatique() {
        let ((tx, rx), (te, re), (tj, rj)) = (channel(), channel(), channel());
        thread::spawn(move || travailler(Box::new(Faux { ping: false, journal: tj }), rx, te, None, Duration::from_millis(250), || (), SystemTime::now));
        // Pas connecté : rien ne part tout seul.
        assert!(rj.recv_timeout(Duration::from_millis(600)).is_err());
        tx.send(Cmd::Connecter("u".into(), "x".into())).unwrap();
        assert!(matches!(re.recv().unwrap(), Evt::Connecte(Ok(()))));
        assert!(matches!(re.recv_timeout(Duration::from_secs(2)).unwrap(), Evt::Debut));
        assert_eq!(rj.recv().unwrap(), "lire0");
    }

    #[test]
    fn sortie_de_veille() {
        // Le réseau met deux essais à revenir : rien n'est montré, puis la lecture passe.
        struct Endormi(u32);
        impl Routeur for Endormi {
            fn connecter(&mut self, _: &str) -> Res<()> { Ok(()) }
            fn lire_etape(&mut self, _: usize, _: &mut Etat) -> Res<()> { if self.0 == 0 { Ok(()) } else { self.0 -= 1; Err("Routeur injoignable".into()) } }
            fn agir(&mut self, _: &Action) -> Res<String> { Err("refus".into()) }
        }
        let ((tx, rx), (te, re)) = (channel(), channel());
        let heure = std::sync::Arc::new(std::sync::Mutex::new(SystemTime::now()));
        let h = heure.clone();
        // Les essais n'attendent pas 5 s : c'est l'horloge qui saute à chaque appel après le réveil.
        thread::spawn(move || travailler(Box::new(Endormi(2)), rx, te, None, Duration::from_secs(3600), || (), move || { let mut h = h.lock().unwrap(); if *h > SystemTime::now() + Duration::from_secs(9000) { *h = SystemTime::now(); } *h }));
        tx.send(Cmd::Connecter("u".into(), "x".into())).unwrap();
        assert!(matches!(re.recv().unwrap(), Evt::Connecte(Ok(()))));
        thread::sleep(Duration::from_millis(50));
        *heure.lock().unwrap() += Duration::from_secs(8000);
        let mut vus = vec![];
        loop {
            match re.recv_timeout(Duration::from_secs(8)).unwrap() { Evt::Debut => vus.push("debut"), Evt::Etat(Ok(_)) => { vus.push("lu"); break } _ => vus.push("autre") }
        }
        assert_eq!(vus, ["debut", "debut", "debut", "lu"]);
    }

    #[test]
    fn reglages_anciens_ou_incomplets() {
        let d = Reglages::default();
        assert_eq!((d.apparence, d.fond), (Apparence::Systeme, Fond::MicaAlt));
        let r: Reglages = serde_json::from_str("{\"fond\":\"Acrylique\",\"hors_ligne\":true}").unwrap();
        assert_eq!(r, Reglages { hors_ligne: true, ..Default::default() });
        assert_eq!(Reglages { actualisation: 1, ..r.clone() }.intervalle(), Duration::from_secs(120));
        assert!(Reglages { actualisation: 0, ..r }.intervalle() > Duration::from_secs(86_400 * 365));
    }

    #[test]
    fn intervalle_change_en_route() {
        let ((tx, rx), (te, re), (tj, rj)) = (channel(), channel(), channel());
        thread::spawn(move || travailler(Box::new(Faux { ping: false, journal: tj }), rx, te, None, Duration::from_secs(3600), || (), SystemTime::now));
        tx.send(Cmd::Connecter("u".into(), "x".into())).unwrap();
        assert!(matches!(re.recv().unwrap(), Evt::Connecte(Ok(()))));
        tx.send(Cmd::Intervalle(Duration::from_millis(100))).unwrap();
        assert!(matches!(re.recv_timeout(Duration::from_secs(2)).unwrap(), Evt::Debut));
        assert_eq!(rj.recv().unwrap(), "lire0");
    }

    #[test]
    fn connexion_refusee_garde_le_mot_de_passe() {
        assert!(!mdp_refuse("Routeur injoignable : l'ordinateur cible l'a expressément refusée. (os error 10061)"));
        for x in ["Mot de passe refusé (not auth)", "Mot de passe refusé pour l'utilisateur « root »", "Mot de passe refusé par la Livebox"] { assert!(mdp_refuse(x)); }
    }

    #[test]
    fn modifications_en_attente_superposees() {
        let mut e = Etat { parefeu: Some(Parefeu::default()), ..Default::default() };
        Action::Ping(true, false).anticiper(&mut e);
        Action::Reserver("A".into(), "192.168.1.9".into()).anticiper(&mut e);
        Action::Reserver("A".into(), "192.168.1.8".into()).anticiper(&mut e);
        assert!(e.parefeu.as_ref().unwrap().ping4);
        assert_eq!(e.reservations.len(), 1);
        assert_eq!(e.reservations[0].ip, "192.168.1.8");
    }
}
