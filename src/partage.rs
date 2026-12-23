//! Partage du Wi-Fi : QR code et image.
use crate::langue::tr;
use crate::modele::Res;
use qrcodegen::{QrCode, QrCodeEcc};
use std::path::PathBuf;

/// Texte que les téléphones comprennent : ils proposent de rejoindre le réseau.
pub fn contenu(ssid: &str, cle: &str, cachee: bool) -> String {
    let e = |s: &str| s.chars().flat_map(|c| matches!(c, '\\' | ';' | ',' | ':' | '"').then_some('\\').into_iter().chain([c])).collect::<String>();
    let fin = if cachee { "H:true;;" } else { ";" };
    if cle.is_empty() { format!("WIFI:T:nopass;S:{};{fin}", e(ssid)) } else { format!("WIFI:T:WPA;S:{};P:{};{fin}", e(ssid), e(cle)) }
}

/// Côté du QR code, et ses cases noires ligne par ligne.
pub fn matrice(t: &str) -> Res<(usize, Vec<bool>)> {
    let q = QrCode::encode_text(t, QrCodeEcc::Medium).map_err(|_| tr("nom ou mot de passe trop long pour un QR code", "name or password too long for a QR code").to_string())?;
    Ok((q.size() as usize, (0..q.size()).flat_map(|y| (0..q.size()).map(move |x| (x, y))).map(|(x, y)| q.get_module(x, y)).collect()))
}

/// Image avec la marge blanche de 4 cases que demande la norme.
pub fn png(t: &str) -> Res<Vec<u8>> {
    const CASE: usize = 12;
    let (n, m) = matrice(t)?;
    let cote = (n + 8) * CASE;
    let gris: Vec<u8> = (0..cote * cote).map(|i| {
        let (x, y) = ((i % cote) / CASE, (i / cote) / CASE);
        if (4..n + 4).contains(&x) && (4..n + 4).contains(&y) && m[(y - 4) * n + x - 4] { 0 } else { 255 }
    }).collect();
    let mut b = vec![];
    let mut e = png::Encoder::new(&mut b, cote as u32, cote as u32);
    e.set_color(png::ColorType::Grayscale);
    e.write_header().and_then(|mut w| w.write_image_data(&gris)).map_err(|e| e.to_string())?;
    Ok(b)
}

/// « Wi-Fi maison.png », sans les caractères que Windows refuse.
pub fn nom_image(ssid: &str) -> String {
    let s: String = ssid.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '-' } else { c }).collect();
    format!("Wi-Fi {}.png", s.trim())
}

/// Image dans Téléchargements (ailleurs pendant les essais).
pub fn enregistrer(ssid: &str, contenu: &str) -> Res<PathBuf> {
    let d = std::env::var_os("RESEAU_DOSSIER").map(PathBuf::from).or_else(crate::theme::telechargements).ok_or(tr("dossier Téléchargements introuvable", "Downloads folder not found"))?;
    let f = d.join(nom_image(ssid));
    std::fs::write(&f, png(contenu)?).map_err(|e| e.to_string())?;
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contenu_du_qr_code() {
        assert_eq!(contenu("maison", "abc", false), "WIFI:T:WPA;S:maison;P:abc;;");
        assert_eq!(contenu("a;b", r#"c:d,"\"#, true), r#"WIFI:T:WPA;S:a\;b;P:c\:d\,\"\\;H:true;;"#);
        assert_eq!(contenu("libre", "", false), "WIFI:T:nopass;S:libre;;");
        assert_eq!(nom_image("a/b: c"), "Wi-Fi a-b- c.png");
    }
    #[test]
    fn image_lisible() {
        let b = png("WIFI:T:WPA;S:maison;P:abc;;").unwrap();
        let mut r = png::Decoder::new(std::io::Cursor::new(b)).read_info().unwrap();
        let mut t = vec![0; r.output_buffer_size().unwrap()];
        let i = r.next_frame(&mut t).unwrap();
        // Marge blanche, puis le coin noir du repère.
        assert_eq!((i.width, t[0], t[(48 * i.width + 48) as usize]), (i.height, 255, 0));
    }
}
