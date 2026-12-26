//! Logo de la marque d'un routeur, sinon l'icône de routeur de Windows. Voir ressources/routeurs/LISEZ-MOI.md.
use crate::theme::{clair, encre, icones, ic};
use eframe::egui::{vec2, Align2, FontId, Image, ImageSource, Rect, Response, Sense, Ui};

macro_rules! svg { ($n:literal) => { ImageSource::Bytes { uri: concat!("bytes://", $n, ".svg").into(), bytes: include_bytes!(concat!("../ressources/routeurs/", $n, ".svg")).into() } } }

/// Marque d'après le pilote, sinon d'après un mot du nom.
fn marque(genre: &str, nom: &str) -> Option<&'static str> {
    match genre { "livebox" => return Some("orange"), "freebox" => return Some("free"), "openwrt" => return Some("openwrt"), "miwifi" => return Some("xiaomi"), "bbox" => return Some("bouygues"), "sfr" => return None, "asus" => return Some("asus"), "fritz" => return Some("fritzbox"), "mikrotik" => return Some("mikrotik"), "unifi" => return Some("unifi"), _ => {} }
    let n = nom.to_lowercase();
    [("livebox", "orange"), ("bbox", "bouygues"), ("freebox", "free"), ("openwrt", "openwrt"), ("xiaomi", "xiaomi"), ("tp-link", "tp-link"), ("tplink", "tp-link"), ("archer", "tp-link"), ("asus", "asus"), ("netgear", "netgear"), ("d-link", "d-link"),
     ("linksys", "linksys"), ("zyxel", "zyxel"), ("ubiquiti", "unifi"), ("unifi", "unifi"), ("mikrotik", "mikrotik"), ("routeros", "mikrotik"), ("tenda", "tenda"), ("fritz!box", "fritzbox"), ("gl.inet", "glinet"), ("gl-", "glinet"), ("huawei", "huawei")]
        .iter().find(|m| n.contains(m.0)).map(|m| m.1)
}

fn source(m: &str) -> Option<ImageSource<'static>> {
    Some(match (m, clair()) {
        ("orange", _) => svg!("orange"), ("bouygues", _) => svg!("bouygues-symbole"), ("free", _) => svg!("free"), ("openwrt", _) => svg!("openwrt"), ("xiaomi", _) => svg!("xiaomi"), ("tp-link", _) => svg!("tp-link"), ("asus", _) => svg!("asus"),
        ("netgear", true) => svg!("netgear"), ("netgear", false) => svg!("netgear-sombre"), ("d-link", _) => svg!("d-link"), ("linksys", _) => svg!("linksys"), ("zyxel", _) => svg!("zyxel"), ("unifi", _) => svg!("unifi"),
        ("mikrotik", true) => svg!("mikrotik"), ("mikrotik", false) => svg!("mikrotik-sombre"), ("tenda", _) => svg!("tenda"),
        ("fritzbox", true) => svg!("fritzbox"), ("fritzbox", false) => svg!("fritzbox-sombre"), ("glinet", true) => svg!("glinet"), ("glinet", false) => svg!("glinet-sombre"), ("huawei", _) => svg!("huawei"),
        _ => return None,
    })
}

/// Dessine le logo au milieu de `r`, sans le déformer.
pub fn dans(ui: &Ui, r: Rect, genre: &str, nom: &str) {
    match marque(genre, nom).and_then(source) {
        Some(s) => {
            let i = Image::new(s).maintain_aspect_ratio(true);
            // Première image : la taille n'est pas encore connue, on attend la suivante.
            if let Some(t) = i.load_and_calc_size(ui, r.size()) { i.paint_at(ui, Rect::from_center_size(r.center(), t)); }
        }
        None => { ui.painter().text(r.center(), Align2::CENTER_CENTER, ic::ROUTEUR, FontId::new(r.height(), icones()), encre(235)); }
    }
}

/// Même chose dans une ligne : la place est la même pour toutes les marques, les textes restent alignés.
pub fn logo(ui: &mut Ui, genre: &str, nom: &str) -> Response {
    let (r, rep) = ui.allocate_exact_size(vec2(40.0, 28.0), Sense::hover());
    dans(ui, r, genre, nom);
    rep
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marques() {
        assert_eq!([("livebox", "Salon"), ("upnp", "Archer C50"), ("upnp", "Bbox"), ("bbox", "Salon"), ("sfr", "Box SFR"), ("", "FRITZ!Box")].map(|(g, n)| marque(g, n)), [Some("orange"), Some("tp-link"), Some("bouygues"), Some("bouygues"), None, Some("fritzbox")]);
        for m in ["orange", "bouygues", "free", "openwrt", "xiaomi", "tp-link", "asus", "netgear", "d-link", "linksys", "zyxel", "unifi", "mikrotik", "tenda", "fritzbox", "glinet", "huawei"] { assert!(source(m).is_some(), "{m}"); }
    }
}
