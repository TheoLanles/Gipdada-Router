//! Apparence Windows 11 : fond Mica, polices Segoe, couleur d'accent du système et contrôles.
use eframe::egui::{self, *};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::{atomic::{AtomicBool, Ordering}, OnceLock};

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
}

/// Voile blanc, ou noir sur fond clair. a = opacité sur 255. (`from_white_alpha` d'egui corrige le gamma et sort bien trop clair.)
pub fn voile(a: u8) -> Color32 { if clair() { Color32::from_black_alpha((a as f32 * 0.7) as u8) } else { blanc(a) } }

/// Teintes de l'accent pour le thème sombre et pour le clair.
static ACCENT: OnceLock<(Color32, Color32)> = OnceLock::new();
pub fn accent() -> Color32 {
    let (sombre, fonce) = *ACCENT.get_or_init(|| accent_windows().unwrap_or((Color32::from_rgb(96, 205, 255), Color32::from_rgb(0, 95, 184))));
    if clair() { fonce } else { sombre }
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
extern "system" { fn MessageBoxW(h: isize, texte: *const u16, titre: *const u16, genre: u32) -> i32; }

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

/// Accent choisi dans Windows : teinte claire pour le thème sombre, teinte foncée pour le clair.
fn accent_windows() -> Option<(Color32, Color32)> {
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (mut d, mut n) = ([0u8; 32], 32u32);
    let (chemin, nom) = (w(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"), w("AccentPalette"));
    // HKEY_CURRENT_USER, RRF_RT_REG_BINARY. Les tampons vivent jusqu'à la fin de l'appel.
    let r = unsafe { RegGetValueW(0x8000_0001u32 as i32 as isize, chemin.as_ptr(), nom.as_ptr(), 8, std::ptr::null_mut(), d.as_mut_ptr(), &mut n) };
    if r != 0 || n < 20 { return None; }
    let poids = |i: usize| d[i] as u32 * 3 + d[i + 1] as u32 * 6 + d[i + 2] as u32;
    let c = |i: usize| Color32::from_rgb(d[i], d[i + 1], d[i + 2]);
    // Accent presque noir, ou trop clair pour du texte blanc : on garde le bleu de Windows, le même dans les deux thèmes.
    (poids(4) > 1000 && poids(16) < 1250).then(|| (c(4), c(16)))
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

pub fn carte<R>(ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    Frame::new().fill(fond_carte()).stroke(bord_carte()).corner_radius(6).inner_margin(14)
        .show(ui, |ui| { ui.set_width(ui.available_width()); f(ui) })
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

/// Onglet souligné, à la manière des applis Windows 11.
pub fn onglet(ui: &mut Ui, actif: bool, t: impl Into<String>) -> bool {
    let texte = RichText::new(t).color(if actif { encre(255) } else { encre(190) });
    let r = ui.add(Button::new(texte).frame(false).min_size(vec2(0.0, 34.0)));
    if actif || r.hovered() {
        let c = r.rect.center_bottom() - vec2(0.0, 2.0);
        ui.painter().rect_filled(Rect::from_center_size(c, vec2(if actif { 18.0 } else { 8.0 }, 3.0)), 2, if actif { accent() } else { voile(60) });
    }
    r.clicked()
}

/// Choix parmi quelques valeurs : la valeur active est à la couleur d'accent.
pub fn choix(ui: &mut Ui, actif: bool, libre: bool, t: impl Into<String>) -> Response {
    let t = RichText::new(t);
    ui.add_enabled(libre || actif, if actif { Button::new(t.color(sur_accent())).fill(accent()) } else { Button::new(t) })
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
    let p = ui.painter();
    let fond = match (actif, rep.hovered()) { (true, true) => 22, (true, false) => 16, (false, true) => 12, _ => 0 };
    p.rect_filled(r, 5, voile(fond));
    if actif { p.rect_filled(Rect::from_center_size(pos2(r.left() + 1.5, r.center().y), vec2(3.0, 16.0)), 2, accent()); }
    p.text(pos2(r.left() + 22.0, r.center().y), Align2::CENTER_CENTER, ic, FontId::new(16.0, icones()), encre(235));
    let place = r.width() - 42.0 - if etat.is_some() { 24.0 } else { 6.0 };
    let mut mise = text::LayoutJob::simple_singleline(t.into(), FontId::proportional(14.0), encre(245));
    mise.wrap = text::TextWrapping::truncate_at_width(place);
    let g = ui.fonts_mut(|f| f.layout_job(mise));
    p.galley(pos2(r.left() + 42.0, (r.center().y - g.size().y / 2.0).floor()), g, encre(255));
    if let Some(c) = etat { p.circle_filled(pos2(r.right() - 14.0, r.center().y), 4.0, c); }
    rep
}

#[cfg(test)]
mod tests {
    use super::*;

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
