//! Apparence Windows 11 : fond Mica, polices Segoe, couleur d'accent du système et contrôles.
use eframe::egui::{self, *};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Thème clair affiché.
static CLAIR: AtomicBool = AtomicBool::new(false);
pub fn clair() -> bool { CLAIR.load(Ordering::Relaxed) }

// Sur fond clair, les mêmes couleurs en plus sombre : elles servent aussi de couleur de texte.
pub fn vert() -> Color32 { if clair() { Color32::from_rgb(15, 123, 15) } else { Color32::from_rgb(108, 203, 95) } }
pub fn rouge() -> Color32 { if clair() { Color32::from_rgb(196, 43, 28) } else { Color32::from_rgb(255, 125, 130) } }
pub fn orange() -> Color32 { if clair() { Color32::from_rgb(157, 93, 0) } else { Color32::from_rgb(255, 190, 90) } }
/// Encre d'un texte ou d'une icône : 255 = la plus forte, 0 = la couleur du fond.
pub fn encre(force: u8) -> Color32 { Color32::from_gray(if clair() { ((255 - force) as f32 * 0.95) as u8 + 18 } else { force }) }
/// Texte posé sur la couleur d'accent.
pub fn sur_accent() -> Color32 { if clair() { Color32::WHITE } else { Color32::BLACK } }
const fn blanc(a: u8) -> Color32 { Color32::from_rgba_premultiplied(a, a, a, a) }
pub fn fond_carte() -> Color32 { if clair() { blanc(170) } else { blanc(13) } }
pub fn bord_carte() -> Stroke { Stroke::new(1.0_f32, Color32::from_black_alpha(if clair() { 24 } else { 45 })) }
/// Menus, fenêtres et petites bulles.
pub fn fond_bulle() -> Color32 { if clair() { Color32::from_gray(249) } else { Color32::from_gray(44) } }
/// Grande surface de droite, posée sur le fond de la fenêtre.
pub fn fond_page() -> Color32 { if clair() { blanc(125) } else { Color32::from_rgba_premultiplied(17, 17, 17, 76) } }
/// Hauteur de la barre de messages : son texte tombe au niveau de la dernière entrée de la barre de gauche.
pub const PIED: f32 = 48.0;
pub const LIGNE: f32 = 36.0;

pub mod ic {
    pub const ACCUEIL: &str = "\u{E80F}";
    pub const DECOUVERTE: &str = "\u{E773}";
    pub const CARTE: &str = "\u{F003}";
    pub const LISTE: &str = "\u{EA37}";
    pub const MAJ: &str = "\u{E777}";
    pub const OUVRIR: &str = "\u{E76C}";
    pub const JOURNAL: &str = "\u{E81C}";
    pub const REGLAGES: &str = "\u{E713}";
    pub const ANALYSE: &str = "\u{E9D9}";
    pub const ROUTEUR: &str = "\u{E968}";
    pub const RETOUR: &str = "\u{E72B}";
    pub const SUIVANT: &str = "\u{E72A}";
    pub const MONDE: &str = "\u{E774}";
    pub const APPAREILS: &str = "\u{E772}";
    pub const BOUCLIER: &str = "\u{E83D}";
    pub const PLUS: &str = "\u{E712}";
    pub const ACTUALISER: &str = "\u{E72C}";
    pub const WIFI: &str = "\u{E701}";
    pub const QR: &str = "\u{ED14}";
    pub const TELEPHONE: &str = "\u{E717}";
    pub const MARCHE: &str = "\u{E7E8}";
    pub const DESCEND: &str = "\u{E896}";
    pub const MONTE: &str = "\u{E898}";
    pub const ATTENTION: &str = "\u{E7BA}";
    pub const INFO: &str = "\u{E946}";
    pub const BIEN: &str = "\u{E73E}";
    pub const INVITE: &str = "\u{E716}";
    pub const HORLOGE: &str = "\u{E823}";
    pub const NOM: &str = "\u{E8AC}";
    pub const LUMIERE: &str = "\u{E706}";
    pub const SAUVER: &str = "\u{E74E}";
    pub const PRISE: &str = "\u{E839}";
    pub const CADENAS: &str = "\u{E72E}";
    pub const LANGUE: &str = "\u{F2B7}";
    pub const COULEUR: &str = "\u{E790}";
    pub const DOSSIER: &str = "\u{E838}";
    pub const REPRENDRE: &str = "\u{E777}";
    pub const LIEN: &str = "\u{E71B}";
    pub const ETIQUETTE: &str = "\u{E8EC}";
}

/// Voile blanc, ou noir sur fond clair. a = opacité sur 255. (`from_white_alpha` d'egui corrige le gamma et sort bien trop clair.)
pub fn voile(a: u8) -> Color32 { if clair() { Color32::from_black_alpha((a as f32 * 0.7) as u8) } else { blanc(a) } }

/// Teintes de l'accent pour le thème sombre et pour le clair.
static ACCENT: [AtomicU32; 2] = [AtomicU32::new(0x60CDFF), AtomicU32::new(0x005FB8)];
pub fn accent() -> Color32 {
    let [_, r, v, b] = ACCENT[clair() as usize].load(Ordering::Relaxed).to_be_bytes();
    Color32::from_rgb(r, v, b)
}

/// Reprend la couleur d'accent de Windows. Vrai si elle a changé : l'apparence est alors à refaire.
pub fn suivre_accent() -> bool {
    #[cfg(debug_assertions)]
    if std::env::var_os("RESEAU_BLEU").is_some() { return false; }
    let Some((sombre, fonce)) = accent_windows() else { return false };
    let mut change = false;
    for (place, c) in ACCENT.iter().zip([sombre, fonce]) {
        let n = u32::from_be_bytes([0, c.r(), c.g(), c.b()]);
        change |= place.swap(n, Ordering::Relaxed) != n;
    }
    change
}

/// Écart de clarté entre deux couleurs, de 1 à 21. Il en faut 4,5 pour lire un texte.
fn contraste(a: Color32, b: Color32) -> f32 {
    let l = |c: Color32| { let c = Rgba::from(c); 0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b() + 0.05 };
    let (a, b) = (l(a), l(b));
    a.max(b) / a.min(b)
}

/// Même teinte, éclaircie ou assombrie jusqu'à se lire sur ce fond.
fn lisible_sur(c: Color32, fond: Color32, eclaircir: bool) -> Color32 {
    let x = [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0);
    let (haut, bas) = (x.iter().copied().fold(0.0, f32::max), x.iter().copied().fold(1.0, f32::min));
    let (clarte, ecart) = ((haut + bas) / 2.0, haut - bas);
    let force = |l: f32| (1.0 - (2.0 * l - 1.0).abs()).max(0.001);
    let mut l = clarte;
    let mut c = c;
    while contraste(c, fond) < 5.0 && (0.0..=1.0).contains(&l) {
        l += if eclaircir { 0.01 } else { -0.01 };
        // La saturation reste la même : seule la clarté change.
        let k = if ecart > 0.0 { force(l) / force(clarte) } else { 0.0 };
        let [r, v, b] = x.map(|v| ((l + (v - clarte) * k).clamp(0.0, 1.0) * 255.0).round() as u8);
        c = Color32::from_rgb(r, v, b);
    }
    c
}

/// Fond de la fenêtre. Mica est dessiné par Windows 11.
#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Fond {
    Mica,
    /// Acrylique a existé dans la 0.5.1 : sans cet alias, tous les réglages seraient perdus.
    #[default]
    #[serde(alias = "Acrylique")]
    MicaAlt,
    /// Couleur unie, sans transparence.
    Simple,
}

#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Apparence { #[default] Systeme, Clair, Sombre }

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(h: isize, attribut: u32, valeur: *const u32, taille: u32) -> i32;
}
#[link(name = "user32")]
extern "system" { fn SystemParametersInfoW(action: u32, n: u32, valeur: *mut i32, drapeaux: u32) -> i32; fn MessageBoxW(h: isize, texte: *const u16, titre: *const u16, genre: u32) -> i32; }

/// Boîte d'erreur de Windows, pour quand la fenêtre de l'app n'existe pas.
pub fn message(t: &str) {
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe { MessageBoxW(0, w(t).as_ptr(), w("Gipdada-Router").as_ptr(), 0x10); }
}

#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(cle: isize, chemin: *const u16, nom: *const u16, drapeaux: u32, genre: *mut u32, donnees: *mut u8, taille: *mut u32) -> i32;
}

/// Texte du registre, chez l'utilisateur ou pour tout le PC.
pub fn registre(pc: bool, chemin: &str, nom: &str) -> Option<String> {
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (mut d, mut n) = ([0u16; 1024], 2048u32);
    // HKEY_LOCAL_MACHINE ou HKEY_CURRENT_USER, RRF_RT_REG_SZ : Windows remplace lui-même %USERPROFILE%. n est en octets.
    let r = unsafe { RegGetValueW((0x8000_0001u32 + pc as u32) as i32 as isize, w(chemin).as_ptr(), w(nom).as_ptr(), 2, std::ptr::null_mut(), d.as_mut_ptr().cast(), &mut n) };
    (r == 0).then(|| String::from_utf16_lossy(&d[..d.iter().position(|c| *c == 0).unwrap_or(0)]))
}

/// Dossier Téléchargements, même déplacé sur un autre disque.
pub fn telechargements() -> Option<std::path::PathBuf> {
    let lu = registre(false, r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders", "{374DE290-123F-4565-9164-39C4925E467B}").map(std::path::PathBuf::from);
    lu.into_iter().chain(std::env::var_os("USERPROFILE").map(|p| std::path::PathBuf::from(p).join("Downloads"))).find(|p: &std::path::PathBuf| p.is_dir())
}

/// Effets de transparence de Windows (Paramètres, Personnalisation, Couleurs). Sans réponse, ils sont actifs, comme par défaut.
pub fn transparence() -> bool {
    #[cfg(debug_assertions)]
    if std::env::var_os("RESEAU_OPAQUE").is_some() { return false; }
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (mut d, mut n) = ([0u8; 4], 4u32);
    let (chemin, nom) = (w(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w("EnableTransparency"));
    // HKEY_CURRENT_USER, RRF_RT_REG_DWORD.
    let r = unsafe { RegGetValueW(0x8000_0001u32 as i32 as isize, chemin.as_ptr(), nom.as_ptr(), 0x10, std::ptr::null_mut(), d.as_mut_ptr(), &mut n) };
    r != 0 || u32::from_le_bytes(d) != 0
}

/// Accent choisi dans Windows : teinte claire pour le thème sombre, teinte foncée pour le clair.
fn accent_windows() -> Option<(Color32, Color32)> {
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (mut d, mut n) = ([0u8; 32], 32u32);
    let (chemin, nom) = (w(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"), w("AccentPalette"));
    // HKEY_CURRENT_USER, RRF_RT_REG_BINARY. Les tampons vivent jusqu'à la fin de l'appel.
    let r = unsafe { RegGetValueW(0x8000_0001u32 as i32 as isize, chemin.as_ptr(), nom.as_ptr(), 8, std::ptr::null_mut(), d.as_mut_ptr(), &mut n) };
    if r != 0 || n < 20 { return None; }
    let c = |i: usize| Color32::from_rgb(d[i], d[i + 1], d[i + 2]);
    // Un accent presque noir, ou très clair, garde sa teinte mais devient lisible sur les cartes.
    // Sur fond clair, la nuance foncée d'un accent déjà sombre passerait pour du noir : on part alors de la nuance claire.
    let papier = Color32::from_gray(249);
    let fonce = if contraste(c(16), papier) > 9.0 { c(4) } else { c(16) };
    Some((lisible_sur(c(4), Color32::from_gray(50), true), lisible_sur(fonce, papier, false)))
}

/// Poignée Windows de la fenêtre, 0 si introuvable.
pub fn fenetre(cc: &eframe::CreationContext<'_>) -> isize {
    match cc.window_handle().map(|h| h.as_raw()) { Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(), _ => 0 }
}

/// Pose le fond choisi. Faux si l'app doit peindre une couleur unie (Windows d'avant 11 22H2).
pub fn poser_fond(h: isize, fond: Fond) -> bool {
    if h == 0 { return false; }
    let regler = |attribut: u32, v: u32| unsafe { DwmSetWindowAttribute(h, attribut, &v, 4) } == 0;
    regler(20, !clair() as u32); // barre de titre sombre ou claire
    if fond == Fond::Simple {
        // Barre de titre de la couleur de la fenêtre : Windows y mettrait sinon l'accent, avec un texte illisible dessus.
        regler(38, 1); regler(35, if clair() { 0xF3F3F3 } else { 0x202020 }); regler(36, if clair() { 0x1A1A1A } else { 0xFFFFFF });
        return false;
    }
    regler(36, 0xFFFF_FFFF);
    let ok = regler(38, if fond == Fond::Mica { 2 } else { 4 });
    if ok {
        regler(35, 0xFFFF_FFFE); // pas de couleur unie sur la barre de titre : le fond passe dessous
        // Pas de DwmExtendFrameIntoClientArea : fenêtre agrandie, il décale réduire/agrandir/fermer hors de la barre de titre.
    }
    ok
}

const MONTER: f32 = -0.09;

pub fn installer(ctx: &egui::Context) {
    egui_extras::install_image_loaders(ctx);
    let mut f = FontDefinitions::default();
    let dossier = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into())).join("Fonts");
    let secours = f.families[&FontFamily::Proportional].clone();
    let charger = |nom: &str, fichiers: &[&str], famille: FontFamily, f: &mut FontDefinitions| {
        let l = f.families.entry(famille).or_insert_with(|| secours.clone());
        if let Some(o) = fichiers.iter().find_map(|x| std::fs::read(dossier.join(x)).ok()) {
            l.insert(0, nom.into());
            let mut police = FontData::from_owned(o);
            // Segoe UI pose ses lettres trop bas dans la ligne : sans ça, le texte tombe sous les icônes et sous le milieu des boutons.
            if matches!(nom, "segoe" | "segoe-gras") { police.tweak.y_offset_factor = MONTER; }
            f.font_data.insert(nom.into(), std::sync::Arc::new(police));
        }
    };
    charger("segoe", &["segoeui.ttf"], FontFamily::Proportional, &mut f);
    charger("segoe-gras", &["seguisb.ttf", "segoeuib.ttf"], gras(), &mut f);
    charger("segoe-icones", &["SegoeIcons.ttf", "segmdl2.ttf"], icones(), &mut f);
    charger("cascadia", &["CascadiaMono.ttf", "consola.ttf"], FontFamily::Monospace, &mut f);
    ctx.set_fonts(f);

    appliquer(ctx, false);
}

/// Passe toute l'app en clair ou en sombre.
pub fn appliquer(ctx: &egui::Context, en_clair: bool) {
    CLAIR.store(en_clair, Ordering::Relaxed);
    let theme = if en_clair { Theme::Light } else { Theme::Dark };
    ctx.set_theme(theme);
    ctx.style_mut_of(theme, |s| {
        s.text_styles = [(TextStyle::Heading, FontId::new(24.0, gras())), (TextStyle::Body, FontId::proportional(14.0)), (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Small, FontId::proportional(12.0)), (TextStyle::Monospace, FontId::monospace(13.0))].into();
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(11.0, 5.0);
        // Impair comme la hauteur du texte (19) : le milieu tombe sur un pixel entier, boutons et textes voisins sont au même niveau.
        s.spacing.interact_size.y = 29.0;
        s.spacing.menu_margin = 8.into();
        // La barre de défilement a sa propre place : elle ne passe plus sur les lignes ni sur les boutons.
        s.spacing.scroll.floating_allocated_width = 10.0;
        let v = &mut s.visuals;
        // Lettres calées sur les pixels en hauteur seulement : calées aussi en largeur, leurs espaces devenaient inégaux (« Cop ié »).
        v.text_options.font_hinting = true;
        v.text_options.subpixel_binning = true;
        let bord = Stroke::new(1.0_f32, if en_clair { Color32::from_black_alpha(34) } else { voile(20) });
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = fond_bulle();
        v.window_stroke = Stroke::new(1.0_f32, Color32::from_gray(if en_clair { 212 } else { 66 }));
        v.window_corner_radius = 8.into();
        v.menu_corner_radius = 8.into();
        v.extreme_bg_color = if en_clair { blanc(190) } else { voile(14) };
        v.faint_bg_color = voile(7);
        v.hyperlink_color = accent();
        v.selection.bg_fill = accent().gamma_multiply(0.28);
        v.selection.stroke = Stroke::new(1.0_f32, accent());
        for (w, fond, texte) in [(&mut v.widgets.noninteractive, 0, 240), (&mut v.widgets.inactive, 15, 240), (&mut v.widgets.hovered, 24, 255), (&mut v.widgets.active, 10, 200), (&mut v.widgets.open, 15, 255)] {
            w.corner_radius = 4.into();
            w.expansion = 0.0;
            // Boutons clairs : blancs, un peu moins au survol et au clic.
            let f = if en_clair && fond > 0 { blanc(match fond { 15 => 200, 24 => 120, _ => 70 }) } else { voile(fond) };
            w.bg_fill = f;
            w.weak_bg_fill = f;
            w.bg_stroke = bord;
            w.fg_stroke = Stroke::new(1.0_f32, encre(texte));
        }
        // Sert de teinte aux textes secondaires et aux contrôles grisés.
        v.widgets.noninteractive.weak_bg_fill = Color32::from_gray(if en_clair { 150 } else { 95 });
    });
}

pub fn gras() -> FontFamily { FontFamily::Name("gras".into()) }
pub fn icones() -> FontFamily { FontFamily::Name("icones".into()) }

pub fn icone(c: &str, taille: f32) -> RichText { RichText::new(c).font(FontId::new(taille, icones())) }
pub fn titre(t: impl Into<String>) -> RichText { RichText::new(t).font(FontId::new(15.0, gras())) }

/// Champ de saisie d'une ligne : texte centré en hauteur, et curseur qui reste dans la case.
pub fn champ_texte(t: &mut String) -> TextEdit<'_> { champ::<false>(t) }
pub fn champ_secret(t: &mut String) -> TextEdit<'_> { champ::<true>(t).password(true) }

fn champ<const SECRET: bool>(t: &mut String) -> TextEdit<'_> {
    // Par défaut, egui cale le texte saisi 1 pixel plus bas que les libellés et les boutons voisins.
    // Fonction sans donnée capturée : ce Box::leak ne réserve aucune mémoire.
    let mise = Box::leak(Box::new(|ui: &Ui, t: &dyn TextBuffer, _: f32| {
        let t = if SECRET { "\u{2022}".repeat(t.as_str().chars().count()) } else { t.as_str().to_owned() };
        let mut j = text::LayoutJob::simple_singleline(t, TextStyle::Body.resolve(ui.style()), ui.visuals().text_color());
        j.keep_trailing_whitespace = true;
        for s in &mut j.sections { s.format.valign = Align::Center; }
        ui.fonts_mut(|f| f.layout_job(j))
    }));
    TextEdit::singleline(t).margin(Margin::symmetric(9, 4)).align(Align2::LEFT_CENTER).layouter(mise)
}

/// Entrées de menu de la même taille que les autres boutons, au niveau du texte des champs.
pub fn style_menu(ui: &mut Ui) { ui.spacing_mut().button_padding = vec2(10.0, 5.0); }

/// Bouton qui ouvre un menu. Il reste ouvert quand on clique dedans, sinon on ne pourrait pas y écrire.
pub fn menu(ui: &mut Ui, b: impl Into<WidgetText>, f: impl FnOnce(&mut Ui)) {
    let config = containers::menu::MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    containers::menu::MenuButton::from_button(Button::new(b.into())).config(config).ui(ui, |ui| { style_menu(ui); f(ui) });
}

/// Fenêtre de dialogue, avec plus de marge que les menus.
pub fn dialogue(id: &str, ctx: &egui::Context) -> Modal { Modal::new(Id::unique(id)).frame(Frame::popup(&ctx.global_style()).inner_margin(18)) }

/// Bouton principal, à la couleur d'accent.
pub fn principal(t: &str) -> Button<'static> { Button::new(RichText::new(t).color(sur_accent())).fill(accent()) }

/// Carte entière cliquable. Les boutons et textes à copier posés dedans gardent leur propre clic.
pub fn carte_cliquable(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, f: impl FnOnce(&mut Ui)) -> Response {
    ui.scope_builder(UiBuilder::new().id_salt(id).sense(Sense::click_and_drag()), |ui| {
        let r = ui.response();
        ui.style_mut().interaction.selectable_labels = false;
        carte(ui, f);
        if r.contains_pointer() { ui.painter().rect_filled(ui.min_rect(), 6, voile(if r.is_pointer_button_down_on() { 5 } else { 11 })); }
        r.on_hover_cursor(CursorIcon::PointingHand)
    }).inner
}

/// « Mise à jour » : l'icône de Windows Update avec sa pastille, jaune pour une petite version, rouge pour une grosse.
pub fn bouton_maj(ui: &mut Ui, t: &str, suite: &str, grosse: bool, libre: bool) -> Response {
    let (r, rep) = ui.allocate_exact_size(vec2(ui.available_width(), LIGNE + 10.0), if libre { Sense::click() } else { Sense::hover() });
    let force = if !libre { 0.4 } else if rep.hovered() { 0.88 } else { 1.0 };
    let (p, fond) = (ui.painter(), accent().gamma_multiply(force));
    p.rect_filled(r, 5, fond);
    let c = pos2(r.left() + 22.0, r.center().y);
    p.text(c, Align2::CENTER_CENTER, ic::MAJ, FontId::new(18.0, icones()), sur_accent());
    let pastille = c + vec2(7.0, 6.0);
    p.circle_filled(pastille, 6.0, accent());
    p.circle_filled(pastille, 4.5, if grosse { Color32::from_rgb(226, 24, 40) } else { Color32::from_rgb(255, 205, 0) });
    for (t, police, y) in [(t, FontId::new(14.0, gras()), 5.0), (suite, FontId::proportional(12.0), 24.0)] { p.text(pos2(r.left() + 42.0, r.top() + y), Align2::LEFT_TOP, t, police, sur_accent()); }
    rep.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn carte<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> { cadre(ui, Margin::same(14), f) }

fn cadre<R>(ui: &mut Ui, marge: Margin, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    Frame::new().fill(fond_carte()).stroke(bord_carte()).corner_radius(6).inner_margin(marge)
        // Dans un groupe, les cartes se touchent presque ; leur contenu, lui, garde l'écart ordinaire.
        .show(ui, |ui| { ui.set_width(ui.available_width()); ui.spacing_mut().item_spacing.y = 8.0; f(ui) })
}

/// Groupe de réglages : un titre, puis des cartes serrées, comme dans les Paramètres de Windows 11.
pub fn groupe<R>(ui: &mut Ui, t: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    if !t.is_empty() { ui.add_space(6.0); ui.label(RichText::new(t).font(FontId::new(14.0, gras()))); }
    ui.scope(|ui| { ui.spacing_mut().item_spacing.y = 4.0; f(ui) }).inner
}

/// Ligne de réglage : icône, nom et explication à gauche, réglage à droite. Le texte passe à la ligne avant de toucher le réglage.
pub fn rangee<R>(ui: &mut Ui, ic: &str, nom: &str, aide: &str, f: impl FnOnce(&mut Ui) -> R) -> R { rangee_coloree(ui, ic, encre(225), nom, aide, f) }

/// Comme `rangee`, avec une icône de couleur.
pub fn rangee_coloree<R>(ui: &mut Ui, ic: &str, c: Color32, nom: &str, aide: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    let id = ui.scope_id().with(("rangee", nom));
    // Largeur du réglage à l'image d'avant.
    let droite = ui.data(|d| d.get_temp::<f32>(id));
    let retrait = if ic.is_empty() { 0.0 } else { 36.0 };
    cadre(ui, Margin::symmetric(16, 11), |ui| {
        let place = (ui.available_width() - droite.unwrap_or(260.0) - retrait - 20.0).max(150.0);
        let mise = |ui: &Ui, t: &str, s: TextStyle, c: Color32| { let p = s.resolve(ui.style()); ui.fonts_mut(|f| f.layout(t.to_owned(), p, c, place)) };
        let mut l = vec![mise(ui, nom, TextStyle::Body, ui.visuals().text_color())];
        if !aide.is_empty() { l.push(mise(ui, aide, TextStyle::Small, ui.visuals().weak_text_color())); }
        let textes = l.iter().map(|g| g.size().y).sum::<f32>() + 2.0 * (l.len() - 1) as f32;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), textes.max(ui.spacing().interact_size.y)), Sense::hover());
        if retrait > 0.0 { ui.painter().text(pos2(r.left() + 9.0, r.center().y), Align2::CENTER_CENTER, ic, FontId::new(17.0, icones()), c); }
        let mut y = (r.center().y - textes / 2.0).round();
        for g in l {
            let ligne = Rect::from_min_size(pos2(r.left() + retrait, y), g.size());
            y = ligne.bottom() + 2.0;
            ui.put(ligne, Label::new(g));
        }
        let mut cote = ui.new_child(UiBuilder::new().id_salt(("reglage", nom)).max_rect(r).layout(Layout::right_to_left(Align::Center)));
        let x = f(&mut cote);
        let large = cote.min_rect().width().min(r.width());
        if droite.is_none_or(|d| (d - large).abs() > 0.5) { ui.data_mut(|d| d.insert_temp(id, large)); ui.ctx().request_repaint(); }
        x
    }).inner
}

/// Bouton avec une icône devant son texte.
pub fn bouton(ui: &mut Ui, libre: bool, ic: &str, t: &str) -> Response {
    let c = encre(if libre { 240 } else { 130 });
    ui.add_enabled(libre, Button::new((icone(ic, 14.0).color(c), RichText::new(t).color(c))))
}

/// Petite pastille ronde et teintée, avec une icône.
pub fn medaillon(ui: &mut Ui, ic: &str, c: Color32, taille: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(taille), Sense::hover());
    ui.painter().circle_filled(r.center(), taille / 2.0, c.gamma_multiply(0.18));
    ui.painter().text(r.center(), Align2::CENTER_CENTER, ic, FontId::new((taille * 0.46).round(), icones()), c);
}

/// Chiffre clé : petit titre, valeur en grand, précision dessous.
pub fn chiffre(ui: &mut Ui, ic: &str, t: &str, valeur: &str, c: Color32, suite: &str) {
    carte(ui, |ui| {
        ui.set_min_height(66.0);
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.horizontal(|ui| { ui.label(icone(ic, 14.0).color(accent())); ui.add(Label::new(RichText::new(t).small().weak()).truncate()); });
        ui.add(Label::new(RichText::new(valeur).font(FontId::new(17.0, gras())).color(c)).truncate()).on_hover_text(valeur);
        let l = Label::new(RichText::new(suite).small().weak()).truncate();
        if crate::a_copier("", suite) { crate::copiable_etiquette(ui, l, suite, Sense::click_and_drag()); } else { ui.add(l).on_hover_text(suite); }
    });
}

/// Interrupteur Windows. Vrai si on vient de cliquer dessus.
pub fn bascule(ui: &mut Ui, on: bool, libre: bool) -> bool {
    let (r, rep) = ui.allocate_exact_size(vec2(40.0, 20.0), if libre { Sense::click() } else { Sense::hover() });
    let force = if libre { 1.0 } else { 0.4 };
    let t = ui.ctx().animate_bool(rep.id, on);
    let p = ui.painter();
    if on { p.rect_filled(r, 10, accent().gamma_multiply(force)); }
    else { p.rect(r, 10, voile(if rep.hovered() { 20 } else { 8 }), Stroke::new(1.0_f32, encre(155).gamma_multiply(force)), StrokeKind::Inside); }
    let c = pos2(egui::lerp(r.left() + 10.0..=r.right() - 10.0, t), r.center().y);
    p.circle_filled(c, if rep.hovered() { 7.0 } else { 6.0 }, if on { sur_accent() } else { encre(205).gamma_multiply(force) });
    rep.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Windows, Accessibilité, Effets visuels : « Effets d'animation ».
fn animations() -> bool {
    let mut oui = 1i32;
    unsafe { SystemParametersInfoW(0x1042, 0, &mut oui, 0) == 0 || oui != 0 }
}

/// Dernière place affichée d'une barre d'accent, et départ de son trajet.
#[derive(Clone, Copy)]
struct Trajet { cle: Id, de: Rect, vu: Rect, debut: f64, image: u64 }

const GLISSE: f64 = 0.24;

/// Place de la barre à l'instant t (0 à 1) : le bord de devant part vite, celui de derrière le rattrape, la barre s'étire entre les deux.
fn glisser(de: Rect, vers: Rect, t: f32) -> Rect {
    let (vite, lent) = (1.0 - (1.0 - t).powi(4), t * t * (3.0 - 2.0 * t));
    let bords = |a: (f32, f32), b: (f32, f32)| { let (m, n) = if b.0 >= a.0 { (lent, vite) } else { (vite, lent) }; (lerp(a.0..=b.0, m), lerp(a.1..=b.1, n)) };
    let (x, y) = (bords((de.left(), de.right()), (vers.left(), vers.right())), bords((de.top(), de.bottom()), (vers.top(), vers.bottom())));
    Rect::from_min_max(pos2(x.0, y.0), pos2(x.1, y.1))
}

/// Barre d'accent du choix actif. Quand `cle` change, elle glisse de l'ancienne place à la nouvelle ; le reste du temps elle suit `cible` sans délai (défilement, fenêtre agrandie).
fn barre_active(ui: &Ui, id: Id, cle: Id, cible: Rect, cadre: Rect) {
    let ctx = ui.ctx();
    let (image, temps) = (ctx.cumulative_frame_nr(), ctx.input(|i| i.time));
    let fixe = Trajet { cle, de: cible, vu: cible, debut: f64::NEG_INFINITY, image };
    let mut t = match ctx.data(|d| d.get_temp::<Trajet>(id)) {
        // Pas affichée juste avant : elle apparaît directement à sa place.
        Some(t) if t.image + 1 >= image => if t.cle == cle { t } else if animations() { Trajet { cle, de: t.vu, debut: temps, ..t } } else { fixe },
        _ => fixe,
    };
    let avance = ((temps - t.debut) / GLISSE).clamp(0.0, 1.0) as f32;
    (t.vu, t.image) = (glisser(t.de, cible, avance), image);
    ctx.data_mut(|d| d.insert_temp(id, t));
    if avance < 1.0 { ctx.request_repaint(); }
    // En route, elle a le droit de sortir de la liste qui défile.
    let p = if avance < 1.0 { ui.painter().clone() } else { ui.painter().with_clip_rect(cadre.intersect(ui.clip_rect())) };
    p.rect_filled(t.vu, 2, accent());
}

/// Contenu affiché : ce que c'est, son rang parmi ses voisins, le sens de son arrivée et quand elle a commencé.
#[derive(Clone, Copy)]
struct Arrivee { cle: Id, rang: usize, sens: f32, debut: f64, image: u64 }

impl Arrivee {
    /// L'image suivante. Plus loin dans la liste, il arrive de ce côté ; plus près, de l'autre.
    fn suivre(avant: Option<Self>, cle: Id, rang: usize, image: u64, temps: f64, animer: bool) -> Self {
        match avant.filter(|a| a.image + 1 >= image) {
            Some(a) if a.cle == cle => Self { rang, image, ..a },
            Some(a) if animer => Self { cle, rang, sens: if rang < a.rang { -1.0 } else { 1.0 }, debut: temps, image },
            _ => Self { cle, rang, sens: 1.0, debut: f64::NEG_INFINITY, image },
        }
    }
}

/// Ce qu'une page en mouvement peut prendre de chaque côté sans toucher le menu ni le bord de la fenêtre.
const MARGE: f32 = 18.0;

/// Contenu qui glisse en fondu quand `cle` change, dans le sens où on se déplace : `rang` est sa place dans le menu (de haut en bas) ou parmi les onglets (`cote` : de gauche à droite).
pub fn entree<R>(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, cle: impl std::hash::Hash + std::fmt::Debug, rang: usize, cote: bool, f: impl FnOnce(&mut Ui) -> R) -> R {
    let id = Id::unique(("entree", id));
    let (image, temps) = (ui.ctx().cumulative_frame_nr(), ui.input(|i| i.time));
    let cle = Id::unique((id, cle));
    let a = Arrivee::suivre(ui.ctx().data(|d| d.get_temp(id)), cle, rang, image, temps, animations());
    ui.ctx().data_mut(|d| d.insert_temp(id, a));
    let t = ((temps - a.debut) / 0.26).clamp(0.0, 1.0) as f32;
    if t < 1.0 { ui.ctx().request_repaint(); }
    // Le mouvement ralentit à l'arrivée ; le fondu, plus court, laisse lire la page avant la fin.
    let (reste, voile) = ((1.0 - t).powi(4), (1.0 - t / 0.65).clamp(0.0, 1.0).powi(2) * 0.85);
    // De côté, le trajet tient dans la marge de la page : plus loin, son bord couperait les coins arrondis des cartes.
    let ecart = (a.sens * reste * if cote { MARGE - 2.0 } else { 40.0 }).round();
    let place = ui.available_rect_before_wrap();
    let zone = place.translate(if cote { vec2(ecart, 0.0) } else { vec2(0.0, ecart) });
    // Chaque page garde son propre défilement.
    let mut page = ui.new_child(UiBuilder::new().scope_id(cle).max_rect(zone));
    // En route, la page ne déborde ni sur le menu ni sur les onglets.
    if t < 1.0 { page.set_clip_rect(page.clip_rect().intersect(place.expand2(vec2(MARGE, 0.0)))); }
    page.multiply_opacity(1.0 - voile);
    let r = f(&mut page);
    // Seule la place à l'arrivée compte : sinon le cadre autour s'étire avec la page en mouvement, et ses coins ronds sortent de l'écran.
    ui.advance_cursor_after_rect(place);
    r
}

/// Onglets (icône, nom) soulignés, à la manière des applis Windows 11. Renvoie celui sur lequel on vient de cliquer.
pub fn onglets(ui: &mut Ui, id: &str, noms: &[(&str, String)], actif: usize) -> Option<usize> {
    let mut choisi = None;
    ui.horizontal(|ui| {
        // Fenêtre étroite : onglets plus serrés, puis sans icônes, pour que le dernier reste atteignable.
        let police = TextStyle::Button.resolve(ui.style());
        let textes: f32 = noms.iter().map(|(_, t)| ui.painter().layout_no_wrap(t.clone(), police.clone(), encre(255)).rect.width()).sum();
        let (n, place_libre) = (noms.len() as f32, ui.available_width());
        let tient = |icones: f32, ecart: f32| textes + n * icones + (n - 1.0) * ecart <= place_libre;
        let (icones, ecart) = if tient(22.0, 20.0) { (true, 20.0) } else if tient(22.0, 11.0) { (true, 11.0) } else if tient(0.0, 20.0) { (false, 20.0) } else { (false, 9.0) };
        ui.spacing_mut().item_spacing.x = ecart;
        ui.spacing_mut().icon_spacing = 6.0;
        let mut place = None;
        for (i, (ic, t)) in noms.iter().enumerate() {
            let texte = RichText::new(t).color(if i == actif { encre(255) } else { encre(190) });
            let dessin = icone(ic, 14.0).color(if i == actif { accent() } else { encre(190) });
            let b = if icones { Button::new((dessin, texte)) } else { Button::new(texte) };
            let r = ui.add(b.frame(false).min_size(vec2(0.0, 34.0)));
            let barre = |l: f32| Rect::from_center_size(r.rect.center_bottom() - vec2(0.0, 2.0), vec2(l, 3.0));
            if i == actif { place = Some(barre(18.0)); } else if r.hovered() { ui.painter().rect_filled(barre(8.0), 2, voile(60)); }
            if r.clicked() { choisi = Some(i); }
        }
        if let Some(p) = place { barre_active(ui, Id::unique(("onglets", id)), Id::unique(actif), p, ui.clip_rect()); }
    });
    choisi
}

/// Choix parmi quelques valeurs : la valeur active est à la couleur d'accent.
pub fn choix(ui: &mut Ui, actif: bool, libre: bool, t: impl Into<String>) -> Response {
    let t = RichText::new(t);
    ui.add_enabled(libre || actif, if actif { Button::new(t.color(sur_accent())).fill(accent()) } else { Button::new(t) })
}

/// Ligne d'une liste déroulante : la valeur choisie a un fond discret et une barre d'accent, comme dans Windows 11.
pub fn option<T: PartialEq>(ui: &mut Ui, valeur: &mut T, x: T, t: impl Into<String>) -> Response {
    let actif = *valeur == x;
    let mut r = ui.add(Button::selectable(false, t.into()).frame_when_inactive(actif));
    if actif { ui.painter().rect_filled(Rect::from_center_size(pos2(r.rect.left() + 1.5, r.rect.center().y), vec2(3.0, 15.0)), 2, accent()); }
    if r.clicked() && !actif { *valeur = x; r.mark_changed(); }
    r
}

/// Comme `choix`, avec une icône devant.
pub fn choix_icone(ui: &mut Ui, actif: bool, ic: &str, t: &str) -> Response {
    let c = if actif { sur_accent() } else { encre(240) };
    let b = Button::new((icone(ic, 14.0).color(c), RichText::new(t).color(c)));
    ui.add(if actif { b.fill(accent()) } else { b })
}

/// Entrée de la barre de gauche.
pub fn navigation(ui: &mut Ui, actif: bool, ic: &str, t: &str, etat: Option<Color32>) -> Response {
    let (r, rep) = ui.allocate_exact_size(vec2(ui.available_width(), LIGNE), Sense::click());
    let fond = match (actif, rep.hovered()) { (true, true) => 22.0, (true, false) => 16.0, (false, true) => 12.0, _ => 0.0 };
    let fond = ui.ctx().animate_value_with_time(rep.id.with("fond"), fond, 0.09);
    let p = ui.painter();
    p.rect_filled(r, 5, voile(fond.round() as u8));
    // Dessinée par `barre_navigation`, une fois toute la barre de gauche posée.
    if actif { ui.ctx().data_mut(|d| d.insert_temp(Id::unique("navigation active"), Some((rep.id, Rect::from_center_size(pos2(r.left() + 1.5, r.center().y), vec2(3.0, 16.0)), ui.clip_rect())))); }
    p.text(pos2(r.left() + 22.0, r.center().y), Align2::CENTER_CENTER, ic, FontId::new(16.0, icones()), encre(235));
    let place = r.width() - 42.0 - if etat.is_some() { 24.0 } else { 6.0 };
    let mut mise = text::LayoutJob::simple_singleline(t.into(), FontId::proportional(14.0), encre(245));
    mise.wrap = text::TextWrapping::truncate_at_width(place);
    let g = ui.fonts_mut(|f| f.layout_job(mise));
    p.galley(pos2(r.left() + 42.0, (r.center().y - g.size().y / 2.0).floor()), g, encre(255));
    if let Some(c) = etat { p.circle_filled(pos2(r.right() - 14.0, r.center().y), 4.0, c); }
    rep
}

/// Barre d'accent de l'entrée active : à appeler après toutes les entrées.
pub fn barre_navigation(ui: &Ui) {
    let Some((cle, place, cadre)) = ui.ctx().data_mut(|d| d.remove_temp::<Option<(Id, Rect, Rect)>>(Id::unique("navigation active")).flatten()) else {
        // Clic sur une entrée posée avant l'active : pendant une image, aucune ne l'est. La barre attend sur place pour partir de là.
        let id = Id::unique("navigation");
        if let Some(mut t) = ui.ctx().data(|d| d.get_temp::<Trajet>(id)) {
            t.image = ui.ctx().cumulative_frame_nr();
            ui.ctx().data_mut(|d| d.insert_temp(id, t));
            ui.painter().rect_filled(t.vu, 2, accent());
        }
        return;
    };
    barre_active(ui, Id::unique("navigation"), cle, place, cadre);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Accent foncé, vif, gris ou très clair : lisible dans les deux thèmes, et la teinte ne change pas.
    #[test]
    fn accent_toujours_lisible() {
        for c in [(77, 56, 122), (33, 24, 52), (0, 120, 212), (255, 185, 0), (90, 90, 90), (0, 0, 0), (255, 255, 255), (232, 17, 35)] {
            let c = Color32::from_rgb(c.0, c.1, c.2);
            let (s, f) = (lisible_sur(c, Color32::from_gray(50), true), lisible_sur(c, Color32::from_gray(249), false));
            assert!(contraste(s, Color32::from_gray(50)) >= 4.5 && contraste(s, Color32::BLACK) >= 4.5, "{c:?} {s:?}");
            assert!(contraste(f, Color32::from_gray(249)) >= 4.5 && contraste(f, Color32::WHITE) >= 4.5, "{c:?} {f:?}");
        }
        let v = lisible_sur(Color32::from_rgb(77, 56, 122), Color32::from_gray(50), true);
        assert!(v.b() > v.r() && v.r() > v.g(), "{v:?}");
    }

    /// Un contenu qui arrive de la gauche ou du haut n'agrandit pas le cadre de la page.
    #[test]
    fn le_cadre_ne_bouge_pas() {
        for cote in [true, false] {
            let ctx = egui::Context::default();
            let mut cadres = vec![];
            for (n, rang) in [(0, 5), (1, 5), (2, 1), (3, 1)] {
                let entree_ = egui::RawInput { time: Some(n as f64 * 0.02), screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))), ..Default::default() };
                let mut o = ctx.run_ui(entree_, |ui| { let r = egui::Frame::new().inner_margin(20.0).show(ui, |ui| entree(ui, "essai", rang, rang, cote, |ui| { ui.label("x"); ui.min_rect().min })); cadres.push((r.response.rect, r.inner)); });
                o.textures_delta.clear();
            }
            assert!(cadres.iter().all(|c| c.0 == cadres[0].0), "{cadres:?}");
            if animations() { assert!(cadres[2].1 != cadres[0].1, "le contenu doit bouger : {cadres:?}"); }
        }
    }

    #[test]
    fn la_barre_glisse() {
        let r = |y: f32| Rect::from_min_size(pos2(0.0, y), vec2(3.0, 16.0));
        assert_eq!((glisser(r(0.0), r(100.0), 0.0), glisser(r(0.0), r(100.0), 1.0)), (r(0.0), r(100.0)));
        for (de, vers) in [(0.0, 100.0), (100.0, 0.0)] {
            let m = glisser(r(de), r(vers), 0.4);
            assert!(m.height() > 30.0 && m.top() >= 0.0 && m.bottom() <= 116.0 && m.width() == 3.0, "{m:?}");
        }
    }

    #[test]
    fn la_page_arrive_du_bon_cote() {
        let (a, b) = (Id::unique("a"), Id::unique("b"));
        let posee = Arrivee::suivre(None, a, 3, 10, 5.0, true);
        assert_eq!((posee.sens, posee.debut), (1.0, f64::NEG_INFINITY));
        for (rang, sens) in [(5, 1.0), (1, -1.0)] {
            let n = Arrivee::suivre(Some(posee), b, rang, 11, 6.0, true);
            assert_eq!((n.sens, n.debut), (sens, 6.0));
            // Le sens reste le même jusqu'au bout du trajet.
            assert_eq!(Arrivee::suivre(Some(n), b, rang, 12, 6.1, true).sens, sens);
        }
        // Pas affichée juste avant, ou animations coupées dans Windows : aucun mouvement.
        assert_eq!([Arrivee::suivre(Some(posee), b, 5, 30, 6.0, true).debut, Arrivee::suivre(Some(posee), b, 5, 11, 6.0, false).debut], [f64::NEG_INFINITY; 2]);
    }

    /// Vers le haut comme vers le bas : l'image du clic, seules les entrées posées après lui voient la nouvelle page.
    #[test]
    fn la_barre_part_de_l_ancienne_place() {
        for (de, vers) in [(0usize, 3usize), (3, 0)] {
            let ctx = Context::default();
            let mut page = de;
            let mut image = |clic: Option<usize>| { ctx.run_ui(RawInput::default(), |ui| {
                for i in 0..4 { navigation(ui, page == i, "", "x", None); if clic == Some(i) { page = i; } }
                barre_navigation(ui);
            }).textures_delta.clear(); ctx.data(|d| d.get_temp::<Trajet>(Id::unique("navigation"))).unwrap() };
            image(None);
            let depart = image(None).vu;
            image(Some(vers));
            let t = image(None);
            // Animations coupées dans Windows : la barre est tout de suite à sa nouvelle place.
            if animations() { assert_eq!(t.de, depart, "de {de} vers {vers}"); assert!(t.debut.is_finite()); } else { assert!(t.vu != depart && t.de == t.vu); }
        }
    }

    /// Milieu visible des lettres par rapport au milieu de leur ligne, en pixels.
    fn ecart(ctx: &Context, t: &str, f: FontId) -> f32 {
        let g = ctx.fonts_mut(|p| p.layout_no_wrap(t.into(), f, Color32::WHITE));
        g.mesh_bounds.center().y - g.size().y / 2.0
    }

    #[test]
    fn textes_et_icones_centres() {
        let ctx = Context::default();
        installer(&ctx);
        ctx.run_ui(RawInput::default(), |_| ()).textures_delta.clear();
        for f in [FontFamily::Proportional, gras(), FontFamily::Monospace] {
            for s in [12.0, 13.0, 14.0, 15.0, 24.0] { let e = ecart(&ctx, "H", FontId::new(s, f.clone())); println!("{f} {s} : {e}"); assert!(e.abs() <= 0.5, "{f} {s} : {e}"); }
        }
        for i in [ic::ACCUEIL, ic::DECOUVERTE, ic::JOURNAL, ic::ANALYSE, ic::REGLAGES, ic::ROUTEUR, ic::RETOUR, ic::PLUS, ic::ACTUALISER] {
            for s in [14.0, 16.0] { assert!(ecart(&ctx, i, FontId::new(s, icones())).abs() <= 0.5); }
        }
    }
}
