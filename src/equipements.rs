//! Décodeurs TV et répéteurs Wi-Fi vus par les routeurs. Lecture seule : aucune commande ne leur est envoyée.
use crate::langue::{champ, f, tr};
use crate::modele::*;
use crate::theme::*;
use crate::{carte, point, titre, App};
use eframe::egui::{self, RichText};
use serde_json::Value;
use std::time::Duration;

impl Client {
    pub fn detail(&self, k: &str) -> &str { self.details.iter().find(|d| d.0 == k).map_or("", |d| d.1.as_str()) }

    pub fn ajouter(&mut self, k: &str, v: impl Into<String>) {
        let v = v.into();
        if v.is_empty() { return; }
        match self.details.iter_mut().find(|d| d.0 == k) { Some(d) => d.1 = v, None => self.details.push((k.into(), v)) }
    }

    /// Dit par le routeur, sinon deviné d'après le type ou le nom que l'appareil donne au réseau.
    pub fn role(&self) -> Role {
        if self.role != Role::Appareil { return self.role; }
        let (t, n) = (self.detail("Type").to_lowercase(), self.nom.to_lowercase());
        let tele = ["set-top", "stb", "décodeur", "decodeur"].iter().any(|m| t.contains(m)) || t.starts_with("freebox_player")
            || ["décodeur", "decodeur", "freebox player", "freebox-player", "bbox tv", "bbox-tv", "bboxtv"].iter().any(|m| n.contains(m)) || n.starts_with("stb");
        let relais = (t.contains("répéteur") || t.contains("repeater")) && !autre_marque(&format!("{} {} {}", self.detail("Fabricant"), self.detail("Modèle"), self.nom));
        if tele { Role::Decodeur } else if relais { Role::Repeteur } else { Role::Appareil }
    }
}

/// Marques vendues à part : jamais le répéteur d'une box. Leur type, choisi à la main sur la box, ne compte pas.
pub fn autre_marque(texte: &str) -> bool {
    let t = texte.to_lowercase();
    ["xiaomi", "miwifi", "beijing", "tp-link", "tplink", "mercusys", "netgear", "asus", "d-link", "dlink", "linksys", "belkin", "zyxel", "tenda", "huawei", "honor", "devolo", "strong", "ubiquiti", "unifi", "mikrotik", "routerboard", "google", "eero", "amazon", "avm", "fritz", "openwrt", "gl.inet", "cudy", "totolink", "aruba", "cisco", "synology", "wavlink", "comfast"].iter().any(|m| t.contains(m))
}

/// Note par quel répéteur passent des appareils. Aucun n'est pas affiché : une box ne voit pas toujours ce qu'il y a derrière un répéteur d'une autre marque.
pub fn relier(clients: &mut [Client], borne: &str, enfants: &[String]) {
    let nom = clients.iter().find(|c| c.mac == borne).map(|c| if c.nom.is_empty() { borne.to_string() } else { c.nom.clone() }).unwrap_or_else(|| borne.into());
    let mut n = 0;
    for c in clients.iter_mut().filter(|c| c.actif && c.mac != borne && enfants.contains(&c.mac)) {
        c.borne = borne.into();
        c.ajouter("Borne Wi-Fi", nom.clone());
        n += 1;
    }
    if let Some(b) = clients.iter_mut().find(|c| c.mac == borne) { b.role = Role::Repeteur; if n > 0 { b.ajouter("Appareils connectés", n.to_string()); } }
}

/// État d'un décodeur Orange, demandé au décodeur lui-même. « operation=10 » lit seulement : ni touche, ni réveil.
pub fn decodeur_orange(ip: &str) -> Vec<(&'static str, String)> {
    if !ip.parse::<std::net::Ipv4Addr>().is_ok_and(|i| i.is_private()) { return vec![]; }
    etat_orange(&format!("http://{ip}:8080"))
}

fn etat_orange(base: &str) -> Vec<(&'static str, String)> {
    let http = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(1)).timeout(Duration::from_secs(3)).redirects(0).build();
    let v: Value = http.get(&format!("{base}/remoteControl/cmd?operation=10")).call().ok().and_then(|r| r.into_json().ok()).unwrap_or_default();
    let d = &v["result"]["data"];
    match nombre(&d["activeStandbyState"]) {
        Some(0) => vec![("État", "En marche".into()), ("Utilisation", match txt(&d["osdContext"]).as_str() { "LIVE" => "Télévision en direct", "VOD" => "Vidéo à la demande", _ => "" }.into())],
        Some(_) => vec![("État", "En veille".into())],
        None => vec![("État", "Ne répond pas, sans doute en veille".into())],
    }
}

impl App {
    /// Dans le résumé : décodeurs TV et répéteurs que ce routeur voit.
    pub fn equipements(&mut self, ui: &mut egui::Ui, e: &Etat) {
        let mut l: Vec<&Client> = e.clients.iter().filter(|c| c.role() != Role::Appareil).collect();
        if l.is_empty() { return; }
        l.sort_by_key(|c| (c.role() == Role::Repeteur, !c.actif, c.nom.to_lowercase()));
        let mut ouvrir = None;
        ui.add_space(8.0);
        carte(ui, |ui| {
            ui.label(titre(tr("Décodeurs TV et répéteurs Wi-Fi", "TV boxes and Wi-Fi repeaters")));
            let large = crate::outils::etaler(ui, ui.available_width(), &[190.0, 110.0, 110.0, 80.0, 190.0, 60.0], &[2.0, 1.0, 1.0, 1.0, 2.0, 0.0]);
            egui::Grid::new("decodeurs").num_columns(6).spacing([ui.spacing().item_spacing.x, 6.0]).show(ui, |ui| {
                let case = |ui: &mut egui::Ui, i: usize, t: RichText| { ui.horizontal(|ui| { ui.set_min_width(large[i]); ui.set_max_width(large[i]); ui.add(egui::Label::new(t).truncate()); }); };
                for (i, t) in [tr("Nom", "Name"), "Type", tr("Liaison", "Link"), "Signal", tr("État", "Status"), ""].into_iter().enumerate() { case(ui, i, RichText::new(t).strong()); }
                ui.end_row();
                for c in l {
                    ui.horizontal(|ui| { ui.set_min_width(large[0]); ui.set_max_width(large[0]); point(ui, if c.actif { vert() } else { encre(160) }); ui.add(egui::Label::new(if c.nom.is_empty() { &c.mac } else { &c.nom }).truncate()); });
                    case(ui, 1, if c.role() == Role::Decodeur { tr("Décodeur TV", "TV box") } else { tr("Répéteur Wi-Fi", "Wi-Fi repeater") }.into());
                    case(ui, 2, champ(&crate::carte::joli(&c.lien)).into());
                    case(ui, 3, c.signal.filter(|_| c.actif).map_or("–".into(), |s| format!("{s} dBm")).into());
                    case(ui, 4, RichText::new(etat(c)).weak());
                    if ui.button(tr("Fiche", "Details")).clicked() { ouvrir = Some(c.clone()); }
                    ui.end_row();
                }
            });
        });
        if let Some(c) = ouvrir { let ip = c.ip.clone(); self.detail = Some((c, ip)); }
    }
}

fn etat(c: &Client) -> String {
    if !c.actif { return tr("Hors ligne", "Offline").into(); }
    let n: usize = c.detail("Appareils connectés").parse().unwrap_or(0);
    let t = champ(c.detail("État"));
    if !t.is_empty() { t } else if n > 0 { f!("{n} appareil{}" => "{n} device{}", if n > 1 { "s" } else { "" }) } else { tr("Connecté", "Connected").into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::essais::serveur;

    #[test]
    fn roles_devines() {
        let c = |nom: &str, t: &str| Client { nom: nom.into(), details: vec![("Type".into(), t.into())], ..Default::default() }.role();
        for (n, t) in [("Décodeur TV UHD", "Set-top Box"), ("x", "freebox_player"), ("STB8", ""), ("Bbox TV", "")] { assert_eq!(c(n, t), Role::Decodeur, "{n}"); }
        assert_eq!(c("x", "Répéteur Wi-Fi"), Role::Repeteur);
        // Un autre routeur, étiqueté « répéteur » à la main sur la box, n'en est pas un de la box.
        for (n, t) in [("MiWiFi-R4AC", "Répéteur Wi-Fi"), ("Archer TP-Link", "Repeater")] { assert_eq!(c(n, t), Role::Appareil, "{n}"); }
        for (n, t) in [("Samsung 65 Oled", "TV"), ("PC", "Desktop"), ("mistb", ""), ("x", "freebox_hdd")] { assert_eq!(c(n, t), Role::Appareil, "{n}"); }
    }

    #[test]
    fn decodeur() {
        let rep = |etat: &'static str| { let p = serveur(move |v, c, _| { assert_eq!((v, c), ("GET", "/remoteControl/cmd?operation=10")); (200, format!(r#"{{"result":{{"responseCode":"0","message":"ok","data":{{"osdContext":"LIVE","activeStandbyState":"{etat}"}}}}}}"#)) }); etat_orange(&format!("http://127.0.0.1:{p}")) };
        assert_eq!(rep("0"), [("État", "En marche".to_string()), ("Utilisation", "Télévision en direct".into())]);
        assert_eq!(rep("1"), [("État", "En veille".to_string())]);
        assert!(decodeur_orange("8.8.8.8").is_empty());
    }
}
