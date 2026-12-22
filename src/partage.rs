//! Partage du Wi-Fi : QR code, image, et fenêtre de partage de Windows.
use crate::langue::{f, tr};
use crate::modele::Res;
use qrcodegen::{QrCode, QrCodeEcc};
use std::path::PathBuf;
use windows::{core::{factory, AgileReference, HSTRING}, ApplicationModel::DataTransfer::*, Foundation::TypedEventHandler, Storage::{IStorageItem, StorageFile},
    Win32::{Foundation::HWND, UI::Shell::IDataTransferManagerInterop}};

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

fn dossier() -> PathBuf { std::env::temp_dir().join("Gipdada-Router-partage") }

/// Le fichier de connexion contient le mot de passe : il ne reste pas sur le disque après la fermeture.
pub fn nettoyer() { let _ = std::fs::remove_dir_all(dossier()); }

/// Profil qu'un iPhone, un iPad ou un Mac installe pour rejoindre le réseau tout seul.
pub fn profil_apple(ssid: &str, cle: &str, cachee: bool) -> String {
    use sha2::Digest;
    let x = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let id = |n: &str| {
        let h: String = sha2::Sha256::digest(format!("{n}{ssid}")).iter().take(16).map(|b| format!("{b:02X}")).collect();
        format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
    };
    let mdp = if cle.is_empty() { "<key>EncryptionType</key><string>None</string>".into() } else { format!("<key>EncryptionType</key><string>WPA</string><key>Password</key><string>{}</string>", x(cle)) };
    format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>PayloadType</key><string>Configuration</string><key>PayloadVersion</key><integer>1</integer>
<key>PayloadIdentifier</key><string>gipdada.router.{0}</string><key>PayloadUUID</key><string>{0}</string>
<key>PayloadDisplayName</key><string>Wi-Fi {2}</string>
<key>PayloadContent</key><array><dict>
<key>PayloadType</key><string>com.apple.wifi.managed</string><key>PayloadVersion</key><integer>1</integer>
<key>PayloadIdentifier</key><string>gipdada.router.{0}.wifi</string><key>PayloadUUID</key><string>{1}</string>
<key>PayloadDisplayName</key><string>Wi-Fi {2}</string>
<key>SSID_STR</key><string>{2}</string><key>HIDDEN_NETWORK</key><{3}/><key>AutoJoin</key><true/>{4}
</dict></array></dict></plist>
"#, id("profil"), id("wifi"), x(ssid), cachee, mdp)
}

/// Ce qu'on envoie : le nom et le mot de passe en texte, ou un fichier de connexion.
/// Préparé hors de la fenêtre : Windows met un instant à ouvrir un fichier.
pub struct Envoi { ssid: String, texte: String, fichier: Option<AgileReference<StorageFile>> }

pub fn preparer(ssid: &str, cle: &str, cachee: bool, apple: bool) -> Res<Envoi> {
    let texte = if cle.is_empty() { f!("Connexion au Wi-Fi\nRéseau : {ssid}\nSans mot de passe" => "Wi-Fi connection\nNetwork: {ssid}\nNo password") } else { f!("Connexion au Wi-Fi\nRéseau : {ssid}\nMot de passe : {cle}" => "Wi-Fi connection\nNetwork: {ssid}\nPassword: {cle}") };
    if !apple { return Ok(Envoi { ssid: ssid.into(), texte, fichier: None }); }
    let d = dossier();
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let f = d.join(nom_image(ssid)).with_extension("mobileconfig");
    std::fs::write(&f, profil_apple(ssid, cle, cachee)).map_err(|e| e.to_string())?;
    let f = StorageFile::GetFileFromPathAsync(&HSTRING::from(f.as_os_str())).and_then(|a| a.join()).and_then(|f| AgileReference::new(&f)).map_err(|e| e.message())?;
    Ok(Envoi { ssid: ssid.into(), texte, fichier: Some(f) })
}

/// Garde l'abonnement en cours, pour ne pas empiler les réponses d'un partage à l'autre.
#[derive(Default)]
pub struct Partage(Option<(DataTransferManager, i64)>);

impl Partage {
    /// Ouvre la fenêtre de partage de Windows. À appeler depuis le fil de la fenêtre.
    pub fn ouvrir(&mut self, fenetre: isize, e: Envoi) -> Res<()> {
        let mut essai = || -> windows::core::Result<()> {
            let h = HWND(fenetre as *mut _);
            let aide = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
            let m: DataTransferManager = unsafe { aide.GetForWindow(h) }?;
            if let Some((m, j)) = self.0.take() { let _ = m.RemoveDataRequested(j); }
            let (ssid, texte, fichier) = (HSTRING::from(format!("Wi-Fi {}", e.ssid)), HSTRING::from(&e.texte), e.fichier.clone());
            let j = m.DataRequested(&TypedEventHandler::new(move |_, a: windows::core::Ref<DataRequestedEventArgs>| {
                let d = a.ok()?.Request()?.Data()?;
                d.Properties()?.SetTitle(&ssid)?;
                let Some(f) = &fichier else { return d.SetText(&texte) };
                let l: Vec<Option<IStorageItem>> = vec![Some(windows::core::Interface::cast(&f.resolve()?)?)];
                d.SetStorageItemsReadOnly(&windows_collections::IIterable::from(l))
            }))?;
            self.0 = Some((m, j));
            unsafe { aide.ShowShareUIForWindow(h) }
        };
        essai().map_err(|e| f!("partage Windows indisponible : {}" => "Windows sharing unavailable: {}", e.message()))
    }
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
    fn profil_apple_valide() {
        let t = profil_apple("a&b", "c<d", true);
        let o = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
        let x = roxmltree::Document::parse_with_options(&t, o).unwrap();
        let suivant = |k: &str| x.descendants().find(|n| n.text() == Some(k)).and_then(|n| n.next_sibling_element()).unwrap();
        assert_eq!((suivant("SSID_STR").text(), suivant("Password").text(), suivant("HIDDEN_NETWORK").tag_name().name()), (Some("a&b"), Some("c<d"), "true"));
        assert_eq!(suivant("PayloadUUID").text().unwrap().len(), 36);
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
