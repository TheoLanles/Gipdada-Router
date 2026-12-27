//! Pages d'un routeur : résumé, Wi-Fi, pare-feu, adresses. Chaque réglage est une ligne, rangée par thème.
use super::*;

/// Réseau dont le QR code est ouvert : son nom et sa clé.
pub fn cle_qr(r: &Radio) -> String { format!("{}\n{}", r.ssid, r.cle.as_ref().map_or("", |c| &c.0)) }

impl App {
    pub fn resume(&mut self, ui: &mut egui::Ui, e: &Etat) {
        let i = self.courant();
        let k = self.capacites();
        let f = &self.fiches[i];
        let (genre, lu) = (f.c.genre.clone(), f.lu.is_some() || f.ancien);
        // L'essentiel en quatre chiffres. Ce qui y est déjà n'est pas répété dessous.
        let mut l: Vec<(&str, &str, String, Color32, String)> = vec![];
        let mut vus: Vec<&str> = vec![];
        if !e.info("Internet").is_empty() {
            let ok = e.info("Internet") == "Connecté";
            l.push((ic::MONDE, "Internet", champ(e.info("Internet")), if ok { vert() } else { rouge() }, e.info("Adresse IPv4").into()));
            vus.push("Internet");
        } else if genre == "switch" && !e.prises.is_empty() {
            l.push((ic::PRISE, tr("Ports branchés", "Ports in use"), format!("{} / {}", e.prises.iter().filter(|p| p.branchee).count(), e.prises.len()), encre(255), String::new()));
            vus.push("Ports branchés");
        } else if !e.radios.is_empty() {
            let on = e.radios.iter().filter(|r| r.active).count();
            l.push((ic::WIFI, "Wi-Fi", if on > 0 { e.radios.iter().find(|r| r.active).map_or(String::new(), |r| r.ssid.clone()) } else { tr("Éteint", "Off").into() }, if on > 0 { encre(255) } else { orange() }, e.radios.iter().filter(|r| r.active).map(|r| accueil::bande(&r.bande)).collect::<Vec<_>>().join(", ")));
        }
        if k.local {
            let actifs = || e.clients.iter().filter(|c| c.actif);
            let (n, w) = (actifs().count(), actifs().filter(|c| c.lien.starts_with("Wi-Fi")).count());
            l.push((ic::APPAREILS, tr("Appareils connectés", "Connected devices"), if lu { n.to_string() } else { tr("lecture…", "reading…").into() }, encre(255), if w > 0 { f!("dont {w} en Wi-Fi" => "{w} of them on Wi-Fi") } else { String::new() }));
        }
        if let Some((n, v)) = e.infos.iter().find(|i| i.0.starts_with("Allumé")) {
            l.push((ic::HORLOGE, tr("Allumé depuis", "Up for"), v.clone(), encre(255), e.redemarrages.first().map_or(String::new(), |r| r.0.clone())));
            vus.push(n);
        }
        if !e.info("Logiciel").is_empty() {
            let m = e.maj.clone().unwrap_or_default();
            l.push((ic::MAJ, tr("Logiciel", "Software"), e.info("Logiciel").into(), encre(255), if !m.nouvelle.is_empty() { f!("version {} disponible" => "version {} available", m.nouvelle) } else if !m.derniere.is_empty() { f!("mis à jour le {}" => "updated on {}", m.derniere.split(' ').next().unwrap_or("")) } else { String::new() }));
            vus.push("Logiciel");
        }
        if l.len() > 1 { ui.columns(l.len(), |c| for (u, (ic, t, v, c, s)) in c.iter_mut().zip(&l) { chiffre(u, ic, t, v, *c, s); }); } else { vus.clear(); }
        self.raccourcis(ui, e);
        if e.maj.as_ref().is_some_and(|m| !m.nouvelle.is_empty()) { groupe(ui, "", |ui| self.maj_routeur(ui, e)); }
        // Sur un switch, les ports passent avant tout.
        if genre == "switch" { self.materiel(ui, e); }
        let infos: Vec<(String, String)> = e.infos.iter().filter(|i| !vus.contains(&i.0.as_str())).cloned().collect();
        if !infos.is_empty() { groupe(ui, tr("Informations", "Information"), |ui| carte(ui, |ui| {
            // Longue liste et assez de place : deux colonnes, pour voir le reste de la page sans défiler.
            let deux = infos.len() > 5 && ui.available_width() > 800.0;
            let max = if deux { ui.available_width() / 2.0 - 230.0 } else { (ui.available_width() - 240.0).max(300.0) };
            let colonne = |ui: &mut egui::Ui, n: usize, l: &[(String, String)]| {
                egui::Grid::new(("infos", n)).num_columns(2).spacing([24.0, 9.0]).show(ui, |ui| for (k, v) in l {
                    ui.add(egui::Label::new(RichText::new(champ(k)).weak()).extend());
                    let v = champ(v);
                    let r = texte_long(ui, &v, max);
                    if a_copier(k, &v) {
                        if r.clicked() { copier(ui, &v); }
                        r.on_hover_text(tr("Cliquer pour copier", "Click to copy"));
                    }
                    ui.end_row();
                });
            };
            if deux { let (a, b) = infos.split_at(infos.len().div_ceil(2)); ui.columns(2, |c| { colonne(&mut c[0], 0, a); colonne(&mut c[1], 1, b); }); } else { colonne(ui, 0, &infos); }
        })); }
        self.equipements(ui, e);
        if genre != "switch" { self.materiel(ui, e); }
        self.toutes_les_infos(ui, e);
        ui.add_space(10.0);
    }

    /// Ce qu'on vient faire le plus souvent, à portée de clic.
    fn raccourcis(&mut self, ui: &mut egui::Ui, e: &Etat) {
        let i = self.courant();
        let (id, ip, libre) = (self.fiches[i].c.id.clone(), self.fiches[i].c.ip.clone(), self.fiches[i].libre());
        let (mut vers, mut qr) = (None, None);
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            if let Some(r) = e.radios.iter().find(|r| r.active && !r.ssid.is_empty() && r.cle.is_some()) { if bouton(ui, true, ic::QR, tr("QR code du Wi-Fi", "Wi-Fi QR code")).clicked() { qr = Some(cle_qr(r)); } }
            if let Some(on) = e.invite { if bouton(ui, libre, ic::INVITE, if on { tr("Éteindre le Wi-Fi invité", "Turn off guest Wi-Fi") } else { tr("Allumer le Wi-Fi invité", "Turn on guest Wi-Fi") }).clicked() { self.demander_invite(on); } }
            if self.capacites().ports && bouton(ui, true, ic::MONDE, tr("Ouvrir un port", "Open a port")).clicked() { vers = Some(Onglet::Ports); }
            if bouton(ui, true, ic::LIEN, tr("Sa page web", "Its web page")).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(format!("http://{ip}/"))); }
            if self.redemarrable(e) && bouton(ui, self.fiches[i].repos(), ic::MARCHE, tr("Redémarrer…", "Restart…")).clicked() { self.demander_redemarrage(); }
        });
        if let Some(o) = vers { self.aller(Page::Routeur(id.clone(), o)); }
        if let Some(c) = qr { self.aller(Page::Routeur(id, Onglet::Wifi)); self.qr = Some(c); }
    }

    pub fn redemarrable(&self, e: &Etat) -> bool { let k = self.capacites(); k.local && (!k.lecture || e.prises.iter().any(|p| p.reglage.is_some())) }

    pub fn demander_redemarrage(&mut self) {
        let genre = &self.fiches[self.courant()].c.genre;
        let t = if genre == "switch" {
            tr("Redémarrer le switch ? Tout ce qui y est branché perd le réseau une à deux minutes : box, bornes Wi-Fi, téléphones. Vérifie que personne n'est en appel. Un réglage fait ailleurs et non enregistré sera perdu.", "Restart the switch? Everything plugged into it loses the network for one or two minutes: router, access points, telephones. Make sure nobody is on a call. A setting made elsewhere and not saved will be lost.")
        } else if est_box(genre) {
            tr("Redémarrer la box ? Internet, le Wi-Fi, la télé et le téléphone seront coupés quelques minutes. Vérifie que personne n'est en appel.", "Restart the router? Internet, Wi-Fi, TV and the telephone will be down for a few minutes. Make sure nobody is on a call.")
        } else if self.sur_principal() { tr("Redémarrer ce routeur ? Internet et le Wi-Fi seront coupés une à deux minutes.", "Restart this router? Internet and Wi-Fi will be down for one or two minutes.") } else { tr("Redémarrer cette borne ? Son Wi-Fi sera coupé une à deux minutes.", "Restart this access point? Its Wi-Fi will be down for one or two minutes.") };
        self.demander(Action::Redemarrer, t);
    }

    fn demander_invite(&mut self, on: bool) { self.demander(Action::Invite(!on), if on { tr("Éteindre le Wi-Fi invité ?", "Turn off guest Wi-Fi?") } else { tr("Allumer le Wi-Fi invité ?", "Turn on guest Wi-Fi?") }); }

    pub fn wifi(&mut self, ui: &mut egui::Ui, e: &Etat) {
        let libre = self.fiches[self.courant()].libre();
        let mut l: Vec<(&Radio, Vec<&str>)> = vec![];
        // Le même nom et la même clé sur deux bandes : un seul réseau.
        for r in e.radios.iter().filter(|r| !r.ssid.is_empty()) {
            match l.iter_mut().find(|x| x.0.active == r.active && x.0.ssid == r.ssid && x.0.cle == r.cle) { Some(x) => x.1.push(&r.bande), None => l.push((r, vec![&r.bande])) }
        }
        if e.wifi.is_some() || e.invite.is_some() || !l.is_empty() { groupe(ui, tr("Réseaux", "Networks"), |ui| {
            if let Some(on) = e.wifi {
                rangee(ui, ic::WIFI, tr("Wi-Fi de la box", "Router Wi-Fi"), tr("Allume ou éteint toutes les bandes.", "Turns every band on or off."), |ui| if bascule(ui, on, libre) {
                    self.demander(Action::Wifi(!on), if on { tr("Éteindre tout le Wi-Fi de la box ? Tous les appareils en Wi-Fi seront coupés, caméras et alarmes comprises.", "Turn off all of the router's Wi-Fi? Every Wi-Fi device will be cut off, including cameras and alarms.") } else { tr("Allumer le Wi-Fi de la box ?", "Turn on the router's Wi-Fi?") });
                });
            }
            for (r, bandes) in &l { self.reseau(ui, e, r, bandes, None, libre); }
            if let Some(on) = e.invite {
                let vide = Radio { id: "invite".into(), ..Default::default() };
                self.reseau(ui, e, e.reseau_invite.as_ref().unwrap_or(&vide), &[], Some(on), libre);
            }
            if e.radios.iter().any(|r| r.active && !r.ssid.is_empty()) && e.radios.iter().all(|r| r.cle.is_none()) {
                let lu = self.fiches[self.courant()].lu.is_some();
                ui.label(RichText::new(if lu { tr("QR code indisponible : ce routeur ne donne pas le mot de passe du Wi-Fi.", "No QR code: this router does not give out its Wi-Fi password.") } else { tr("QR code du Wi-Fi : disponible après la première lecture.", "Wi-Fi QR code: available after the first read.") }).small().weak());
            }
        }); }
        if !e.radios.is_empty() { groupe(ui, tr("Bandes et canaux", "Bands and channels"), |ui| for r in &e.radios { self.radio(ui, r, libre); }); }
        if e.horaires.is_some() || reglages::present(e, Onglet::Wifi) { groupe(ui, tr("Options", "Options"), |ui| {
            self.horaires(ui, e, libre);
            self.reglages_simples(ui, e, Onglet::Wifi);
        }); }
        if self.capacites().voisins { groupe(ui, tr("Autour de toi", "Around you"), |ui| self.voisins(ui, e, libre)); }
        ui.add_space(10.0);
    }

    /// Un réseau Wi-Fi : son nom, son QR code et son mot de passe. `invite` : le réseau invité, allumé ou non.
    fn reseau(&mut self, ui: &mut egui::Ui, e: &Etat, r: &Radio, bandes: &[&str], invite: Option<bool>, libre: bool) {
        let k = self.capacites();
        let cle = r.cle.as_ref().filter(|_| !r.ssid.is_empty()).map(|c| c.0.as_str());
        let code = cle_qr(r);
        let ouvert = cle.is_some() && self.qr.as_ref() == Some(&code);
        carte(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(icone(if invite.is_some() { ic::INVITE } else { ic::WIFI }, 18.0).color(if invite.unwrap_or(r.active) { accent() } else { encre(150) }));
                ui.add_space(4.0);
                ui.label(titre(if invite.is_some() { tr("Wi-Fi invité", "Guest Wi-Fi") } else { &r.ssid }));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(on) = invite {
                        if bascule(ui, on, libre) { self.demander_invite(on); }
                        self.duree_invite(ui, libre);
                    }
                    if (k.reseau || invite.is_some()) && !r.ssid.is_empty() && action(ui, libre, tr("Nom et mot de passe…", "Name and password…")).clicked() { self.ouvrir_reseau(r, e); }
                    if let Some(c) = cle {
                        if !c.is_empty() { let b = ui.button(tr("Copier le mot de passe", "Copy the password")); if b.clicked() { copier(ui, c); } }
                        if bouton(ui, true, ic::QR, if ouvert { tr("Masquer", "Hide") } else { "QR code" }).clicked() { self.qr = (!ouvert).then(|| code.clone()); self.qr_image = None; }
                    }
                    let t = match invite {
                        Some(true) if !e.invite_fin.is_empty() => f!("{}  ·  s'éteindra le {}" => "{}  ·  will turn off on {}", r.ssid, e.invite_fin),
                        Some(_) => r.ssid.clone(),
                        None => bandes.iter().map(|b| accueil::bande(b)).collect::<Vec<_>>().join(tr(" et ", " and ")) + if r.active { "" } else { tr(", éteint", ", off") } + if r.cachee { tr(", nom caché", ", hidden name") } else { "" },
                    };
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(RichText::new(t).weak()).truncate()));
                });
            });
            if let Some(c) = cle.filter(|_| ouvert) { self.qr_code(ui, r, c, invite.unwrap_or(r.active)); }
        });
    }

    fn qr_code(&mut self, ui: &mut egui::Ui, r: &Radio, cle: &str, active: bool) {
        let contenu = partage::contenu(&r.ssid, cle, r.cachee);
        ui.horizontal(|ui| {
            match partage::matrice(&contenu) {
                Ok((n, m)) => {
                    // Nombre entier de pixels par case : des bords nets.
                    let p = ui.ctx().pixels_per_point();
                    let case = (210.0 * p / (n + 8) as f32).floor() / p;
                    let (zone, _) = ui.allocate_exact_size(egui::Vec2::splat(case * (n + 8) as f32), egui::Sense::hover());
                    let coin = egui::pos2((zone.left() * p).round() / p, (zone.top() * p).round() / p) + egui::Vec2::splat(4.0 * case);
                    ui.painter().rect_filled(zone, 6, Color32::WHITE);
                    let mut dessin = egui::Mesh::default();
                    for i in (0..n * n).filter(|i| m[*i]) { dessin.add_colored_rect(egui::Rect::from_min_size(coin + case * egui::vec2((i % n) as f32, (i / n) as f32), egui::Vec2::splat(case)), Color32::BLACK); }
                    ui.painter().add(dessin);
                }
                Err(x) => { ui.colored_label(rouge(), x); }
            }
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.label(tr("Vise ce code avec l'appareil photo d'un téléphone pour rejoindre le Wi-Fi.", "Point a phone's camera at this code to join the Wi-Fi."));
                if !active { ui.colored_label(orange(), tr("Ce Wi-Fi est éteint : allume-le d'abord.", "This Wi-Fi is off: turn it on first.")); }
                ui.add_space(6.0);
                if cle.is_empty() { ui.label(tr("Réseau ouvert, sans mot de passe.", "Open network, no password.")); } else {
                    ui.label(RichText::new(tr("Mot de passe", "Password")).weak());
                    copiable(ui, RichText::new(cle).monospace().size(16.0), cle);
                }
                ui.add_space(6.0);
                if ui.button(tr("Enregistrer l'image", "Save the image")).clicked() { self.qr_image = Some(partage::enregistrer(&r.ssid, &contenu)); }
                match &self.qr_image {
                    Some(Ok(f)) => { ui.label(RichText::new(f!("Enregistrée : {}" => "Saved: {}", f.display())).color(vert())); }
                    Some(Err(x)) => { ui.colored_label(orange(), x); }
                    None => {}
                }
            });
        });
    }

    /// Une bande : ce qu'elle sait faire, puis son canal, sa puissance et sa largeur.
    fn radio(&mut self, ui: &mut egui::Ui, r: &Radio, libre: bool) {
        let k = self.capacites();
        let canal_reglable = k.canal && !r.canaux.is_empty();
        carte(ui, |ui| {
            ui.horizontal(|ui| {
                point(ui, if r.active { vert() } else { encre(150) });
                ui.label(titre(accueil::bande(&r.bande)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if k.radio && bascule(ui, r.active, libre) {
                        self.demander(Action::Radio(r.id.clone(), !r.active), f!("{} le Wi-Fi {} ?{}" => "{} the {} Wi-Fi?{}", if r.active { tr("Éteindre", "Turn off") } else { tr("Allumer", "Turn on") }, r.bande, if r.active { tr(" Ses appareils seront coupés, sauf ceux qui peuvent passer sur une autre bande.", " Its devices will be cut off, except those that can move to another band.") } else { "" }));
                    }
                    if k.cacher && !r.ssid.is_empty() && action(ui, libre, if r.cachee { tr("Rendre le nom visible", "Make the name visible") } else { tr("Cacher le nom", "Hide the name") }).clicked() {
                        self.demander(Action::Cacher(r.id.clone(), !r.cachee), if r.cachee { tr("Afficher de nouveau ce Wi-Fi dans la liste des réseaux ?", "Show this Wi-Fi again in the list of networks?") } else { tr("Cacher le nom de ce Wi-Fi ? Il faudra le taper sur chaque nouvel appareil, et certains objets connectés ne le trouveront plus. La sécurité reste la même.", "Hide this Wi-Fi's name? It must be typed on each new device, and some connected objects will no longer find it. Security stays the same.") });
                    }
                    let n = normes(&r.normes);
                    let mut l = vec![r.ssid.clone()];
                    if !n.is_empty() { l.extend([generation(&n, &r.bande).to_string(), format!("802.11 {}", n.join("/"))]); }
                    if r.debit > 0 { l.push(f!("jusqu'à {}" => "up to {}", debit(r.debit))); }
                    // Canal 0 : le routeur ne le donne pas.
                    if !canal_reglable && r.canal > 0 { l.push(f!("canal {}{}" => "channel {}{}", r.canal, if r.auto { " (auto)" } else { "" })); }
                    if r.largeurs.is_empty() { l.push(r.largeur.clone()); }
                    l.retain(|x| !x.is_empty());
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| { let t = l.join("  ·  "); ui.add(egui::Label::new(RichText::new(&t).weak()).truncate()).on_hover_text(t); });
                });
            });
            if !canal_reglable && r.puissances.is_empty() && r.largeurs.is_empty() { return; }
            ui.horizontal(|ui| {
                if canal_reglable {
                    let mut canal = if r.auto { None } else { Some(r.canal) };
                    let avant = canal;
                    let auto = if r.canal > 0 { f!("Automatique ({})" => "Automatic ({})", r.canal) } else { tr("Automatique", "Automatic").into() };
                    ui.label(RichText::new(tr("Canal", "Channel")).weak());
                    ui.add_enabled_ui(libre, |ui| egui::ComboBox::from_id_salt(&r.id).width(160.0).selected_text(canal.map_or(auto, |c| c.to_string())).show_ui(ui, |ui| {
                        option(ui, &mut canal, None, tr("Automatique", "Automatic"));
                        for c in &r.canaux { option(ui, &mut canal, Some(*c), f!("Canal {c}" => "Channel {c}")); }
                    }));
                    if canal != avant {
                        self.demander(Action::Canal(r.id.clone(), canal), f!("Passer le Wi-Fi {} sur {} ? Les appareils de cette bande seront coupés quelques instants{}." => "Switch the {} Wi-Fi to {}? Devices on this band will be cut off for a moment{}.", r.bande,
                            canal.map_or(tr("le canal automatique", "the automatic channel").into(), |c| f!("le canal {c}" => "channel {c}")),
                            if canal.is_some_and(|c| (52..=144).contains(&c)) { tr(", et jusqu'à 10 minutes à cause de la détection radar de ce canal", ", and for up to 10 minutes because of radar detection on this channel") } else { "" }));
                    }
                }
                self.puissance_et_largeur(ui, r, libre);
            });
        });
    }

    pub fn page_parefeu(&mut self, ui: &mut egui::Ui, e: &Etat) {
        let Some(p) = &e.parefeu else { ui.label(tr("Lecture en cours…", "Reading…")); return };
        let libre = self.boite_libre();
        let k = self.capacites();
        if k.niveaux { groupe(ui, tr("Niveau de protection", "Protection level"), |ui| for (v6, nom, actuel) in [(false, "IPv4", &p.niveau4), (true, "IPv6", &p.niveau6)] {
            let aide = match actuel.as_str() {
                "Low" => tr("Peu de filtrage : ton réseau est moins protégé.", "Little filtering: your network is less protected."), "Medium" => tr("Convient à presque toutes les maisons.", "Suits almost every home."),
                "High" => tr("Filtrage strict : certains jeux, VPN ou applications peuvent être gênés.", "Strict filtering: some games, VPNs or applications may be affected."),
                "Custom" => tr("La box suit les règles personnalisées, plus bas.", "The router follows the custom rules below."), _ => "" };
            rangee(ui, ic::BOUCLIER, &f!("Pare-feu {nom}" => "{nom} firewall"), aide, |ui| for (cle, texte) in [("High", tr("Élevé", "High")), ("Medium", tr("Moyen", "Medium")), ("Low", tr("Faible", "Low")), ("Custom", tr("Personnalisé", "Custom"))] {
                // Sans la liste de ses règles, ce niveau se choisirait à l'aveugle.
                if cle == "Custom" && e.filtres.is_none() && actuel != "Custom" { continue; }
                if choix(ui, actuel == cle, libre, texte).clicked() && actuel != cle {
                    self.demander(Action::Parefeu(v6, cle.into()), f!("Passer le pare-feu {nom} au niveau {texte} ?{}" => "Set the {nom} firewall to {texte}?{}", match cle {
                        "Low" => tr(" Ton réseau sera moins protégé.", " Your network will be less protected."), "High" => tr(" Certains jeux, VPN ou applications peuvent ne plus fonctionner.", " Some games, VPNs or applications may stop working."),
                        "Custom" => tr(" La box suivra les règles personnalisées de la liste. S'il en manque une, Internet peut ne plus marcher : vérifie-les avant. Pour revenir en arrière, choisis « Moyen ».", " The router will follow the custom rules in the list. If one is missing, the Internet may stop working: check them first. To go back, choose \"Medium\"."), _ => "" }));
                }
            });
        }); }
        if k.ping || k.upnp || k.dmz { groupe(ui, tr("Accès depuis Internet", "Access from the Internet"), |ui| {
            if k.upnp { rangee(ui, ic::APPAREILS, "UPnP", if p.sans_upnp { tr("Pas installé sur ce routeur (paquet miniupnpd).", "Not installed on this router (miniupnpd package).") } else { tr("Les consoles, caméras et logiciels peuvent ouvrir des ports tout seuls.", "Consoles, cameras and programs can open ports by themselves.") }, |ui| {
                if !p.sans_upnp && bascule(ui, p.upnp, libre) {
                    self.demander(Action::Upnp(!p.upnp), if p.upnp { tr("Désactiver l'UPnP ? Les consoles, caméras et accès à distance peuvent ne plus marcher depuis l'extérieur.", "Disable UPnP? Consoles, cameras and remote access may stop working from outside.") } else { tr("Activer l'UPnP ? Les appareils pourront ouvrir des ports tout seuls.", "Enable UPnP? Devices will be able to open ports by themselves.") });
                }
            }); }
            if k.ping {
                let t = tr("Changer la réponse au ping depuis Internet ?", "Change the answer to pings from the Internet?");
                rangee(ui, ic::MONDE, tr("Répondre au ping en IPv4", "Answer IPv4 pings"), tr("Permet de vérifier de l'extérieur que la box est allumée.", "Lets you check from outside that the router is on."), |ui| if bascule(ui, p.ping4, libre) { self.demander(Action::Ping(!p.ping4, p.ping6), t); });
                if k.niveaux { rangee(ui, ic::MONDE, tr("Répondre au ping en IPv6", "Answer IPv6 pings"), "", |ui| if bascule(ui, p.ping6, libre) { self.demander(Action::Ping(p.ping4, !p.ping6), t); }); }
            }
            if k.dmz { match &p.dmz {
                Some(ip) => rangee_coloree(ui, ic::ATTENTION, orange(), "DMZ", &f!("{ip} est entièrement exposé à Internet" => "{ip} is fully exposed to the Internet"), |ui| if action(ui, libre, tr("Supprimer", "Delete")).clicked() { self.demander(Action::Dmz(None), tr("Supprimer la DMZ ?", "Delete the DMZ?")); }),
                None => rangee(ui, ic::ATTENTION, "DMZ", tr("Expose un appareil à tout Internet. Risqué : une redirection de port suffit presque toujours.", "Exposes one device to the whole Internet. Risky: a port forward is almost always enough."), |ui| {
                    let ip = self.dmz.trim().to_string();
                    if ui.add_enabled(libre && ip_voisine(&ip, &self.boite_ip()), egui::Button::new(tr("Mettre en DMZ…", "Put in DMZ…"))).clicked() {
                        self.demander(Action::Dmz(Some(ip.clone())), f!("Exposer {ip} à tout Internet ? C'est risqué : tous ses ports seront accessibles. Une redirection de port suffit presque toujours." => "Expose {ip} to the whole Internet? This is risky: all its ports will be reachable. A port forward is almost always enough."));
                    }
                    ui.add(champ_texte(&mut self.dmz).hint_text("192.168.1.x").desired_width(130.0));
                }),
            } }
        }); }
        self.filtres(ui, e, p, libre);
        if reglages::present(e, Onglet::Parefeu) { groupe(ui, tr("Internet et débit", "Internet and bandwidth"), |ui| self.reglages_simples(ui, e, Onglet::Parefeu)); }
        ui.add_space(10.0);
    }

    /// Règles personnalisées du pare-feu : la liste, puis de quoi en ajouter une.
    fn filtres(&mut self, ui: &mut egui::Ui, e: &Etat, p: &Parefeu, libre: bool) {
        let Some(l) = &e.filtres else { return };
        // La Livebox ne parle pas de sens, et ne suit ses règles qu'à un seul niveau.
        let livebox = self.capacites().niveaux;
        let openwrt = self.fiches[self.courant()].c.genre == "openwrt";
        let tout = tr("Tout", "All");
        let nom_proto = |p: &str| match p { "" => tout.to_string(), "TCP,UDP" => "TCP + UDP".into(), "ICMP" => "ICMP (ping)".into(), p => p.into() };
        let action_ = |oui: bool| if oui { tr("Autoriser", "Allow") } else { tr("Bloquer", "Block") };
        let version = |v: u8| match v { 4 => "IPv4", 6 => "IPv6", _ => "IPv4 + IPv6" };
        let cotes = |s: &str| match s { "sortie" => (tr("Maison", "Home"), "Internet"), "entree" => ("Internet", tr("Maison", "Home")), "routeur" => ("Internet", tr("Ce routeur", "This router")), _ => (tr("Partout", "Anywhere"), tr("Partout", "Anywhere")) };
        let bout = |cote: &str, ip: &str, port: &str| { let a = if ip.is_empty() { cote } else { ip }; if port.is_empty() { a.to_string() } else { f!("{a}, port {port}" => "{a}, port {port}") } };
        let lignes: Vec<[String; 5]> = l.iter().map(|f| { let (a, b) = cotes(&f.sens); [f.nom.clone(), action_(f.autorise).into(), format!("{} {}", version(f.ip), if f.proto.is_empty() { tout } else { &f.proto }), bout(a, &f.source, &f.port_source), bout(b, &f.dest, &f.port_dest)] }).collect();
        groupe(ui, tr("Règles personnalisées", "Custom rules"), |ui| {
            let inactives = [(&p.niveau4, 4, "IPv4"), (&p.niveau6, 6, "IPv6")].into_iter().filter(|(n, v, _)| livebox && n.as_str() != "Custom" && l.iter().any(|f| f.ip == *v)).map(|x| x.2).collect::<Vec<_>>().join(tr(" et ", " and "));
            if !inactives.is_empty() { rangee_coloree(ui, ic::ATTENTION, orange(), &f!("Règles {inactives} sans effet pour l'instant" => "{inactives} rules have no effect for now"), tr("La Livebox ne les suit qu'au niveau « Personnalisé ».", "The Livebox only follows them at the \"Custom\" level."), |_| {}); }
            carte(ui, |ui| {
                if l.is_empty() { ui.label(RichText::new(tr("Aucune règle personnalisée.", "No custom rule.")).weak()); return; }
                if !livebox { ui.label(RichText::new(tr("Le routeur les lit dans l'ordre : la première qui correspond décide.", "The router reads them in order: the first match decides.")).small().weak()); }
                let mut mini: Vec<f32> = [90.0, 70.0, 90.0, 90.0, 90.0].iter().enumerate().map(|(i, m)| (largeur(ui, egui::TextStyle::Body, lignes.iter().map(|x| x[i].as_str())) + if i == 0 { 26.0 } else { 8.0 }).clamp(*m, 260.0)).chain([190.0]).collect();
                for (n, m) in [(4, 130.0), (3, 100.0), (0, 110.0)] { outils::serrer(ui, &mut mini, n, m); }
                let c = outils::repartir(ui, &mini);
                ui.push_id("filtres", |ui| outils::defilement(ui, &mini).show(ui, |ui| {
                    let mut t = TableBuilder::new(ui).striped(true).vscroll(false).cell_layout(egui::Layout::left_to_right(egui::Align::Center));
                    for w in &c { t = t.column(Column::exact(*w).clip(true)); }
                    t.header(25.0, |mut h| for t in [tr("Nom", "Name"), "Action", tr("Trafic", "Traffic"), tr("De", "From"), tr("Vers", "To"), ""] { h.col(|ui| { ui.strong(t); }); })
                        .body(|b| b.rows(33.0, l.len(), |mut row| {
                            let (f, x) = (&l[row.index()], &lignes[row.index()]);
                            row.col(|ui| { point(ui, if f.active { vert() } else { encre(160) }); ui.label(&x[0]).on_hover_text(&x[0]); });
                            row.col(|ui| { ui.label(RichText::new(&x[1]).color(if !f.active { encre(160) } else if f.autorise { vert() } else { orange() })); });
                            for t in &x[2..] { row.col(|ui| { ui.label(t).on_hover_text(t); }); }
                            row.col(|ui| {
                                if ui.add_enabled(libre, egui::Button::new(if f.active { tr("Désactiver", "Disable") } else { tr("Activer", "Enable") }).small().min_size(egui::vec2(88.0, 0.0))).clicked() {
                                    self.demander(Action::FiltreActif(f.clone(), !f.active), f!("{} la règle « {} » ?" => "{} the rule \"{}\"?", if f.active { tr("Désactiver", "Disable") } else { tr("Activer", "Enable") }, f.nom));
                                }
                                if ui.add_enabled(libre, egui::Button::new(tr("Supprimer", "Delete")).small()).clicked() {
                                    self.demander(Action::SupprimerFiltre(f.clone()), f!("Supprimer la règle « {} » ({} {}, de {} vers {}) ?" => "Delete the rule \"{}\" ({} {}, from {} to {})?", f.nom, x[1], x[2], x[3], x[4]));
                                }
                            });
                        }));
                }));
            });
            let mut ajouter = None;
            carte(ui, |ui| {
                ui.label(tr("Nouvelle règle", "New rule"));
                ui.label(RichText::new(tr("Une case vide veut dire « peu importe ».", "An empty box means \"any\".")).small().weak());
                let f = &mut self.filtre_neuf;
                // Ce que ce routeur n'accepte pas revient à une valeur permise.
                if f.ip == 0 && !openwrt { f.ip = 4; }
                if livebox { f.sens.clear(); } else if f.sens.is_empty() { f.sens = "sortie".into(); }
                let protos: &[&str] = if livebox { &["TCP,UDP", "TCP", "UDP", "ESP", "AH", "GRE"] } else { &["", "TCP,UDP", "TCP", "UDP", "ICMP"] };
                if !protos.contains(&f.proto.as_str()) { f.proto = protos[0].into(); }

                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add(champ_texte(&mut f.nom).hint_text(tr("Nom", "Name")).desired_width(150.0));
                    egui::ComboBox::from_id_salt("filtre action").width(105.0).selected_text(action_(f.autorise)).show_ui(ui, |ui| for x in [true, false] { option(ui, &mut f.autorise, x, action_(x)); });
                    if !livebox {
                        let nom = |s: &str| { let (a, b) = cotes(s); format!("{a} > {b}") };
                        egui::ComboBox::from_id_salt("filtre sens").width(170.0).selected_text(nom(&f.sens)).show_ui(ui, |ui| for s in ["sortie", "entree", "routeur"] { option(ui, &mut f.sens, s.into(), nom(s)); });
                    }
                    egui::ComboBox::from_id_salt("filtre ip").width(if openwrt { 115.0 } else { 75.0 }).selected_text(version(f.ip)).show_ui(ui, |ui| for v in if openwrt { &[0u8, 4, 6][..] } else { &[4, 6] } { option(ui, &mut f.ip, *v, version(*v)); });
                    egui::ComboBox::from_id_salt("filtre proto").width(110.0).selected_text(nom_proto(&f.proto)).show_ui(ui, |ui| for p in protos { option(ui, &mut f.proto, p.to_string(), nom_proto(p)); });
                });
                ui.horizontal_wrapped(|ui| {
                    let exemple = if f.ip == 6 { "2001:db8::5" } else { "192.168.1.20" };
                    let (ports, large) = (f.a_des_ports(), if f.ip == 6 { 210.0 } else { 140.0 });
                    for (t, ip, port) in [(tr("De", "From"), &mut f.source, &mut f.port_source), (tr("Vers", "To"), &mut f.dest, &mut f.port_dest)] {
                        ui.label(t);
                        ui.add(champ_texte(ip).hint_text(exemple).desired_width(large));
                        // Sans TCP ni UDP, il n'y a pas de port.
                        if ports { ui.add(champ_texte(port).hint_text("Port").desired_width(80.0)); }
                        ui.add_space(4.0);
                    }
                    let erreur = f.verifier(l);
                    let b = ui.add_enabled(libre && erreur.is_none(), egui::Button::new(tr("Ajouter…", "Add…")));
                    if b.clicked() { ajouter = Some(f.propre()); }
                    if let Some(x) = erreur { b.on_disabled_hover_text(x); }
                });
            });
            if let Some(f) = ajouter {
                let (a, b) = cotes(&f.sens);
                let danger = if f.autorise && f.sens != "sortie" && f.source.is_empty() { tr(" Tout Internet pourra passer par là.", " The whole Internet will be able to get in this way.") }
                    else if !f.autorise && f.source.is_empty() && f.dest.is_empty() && f.port_source.is_empty() && f.port_dest.is_empty() && f.sens != "routeur" { tr(" Sans adresse ni port, elle peut couper Internet à toute la maison.", " With no address or port, it can cut off the Internet for the whole home.") } else { "" };
                let t = f!("{} {} {}, de {} vers {} ?{danger}" => "{} {} {}, from {} to {}?{danger}", action_(f.autorise), version(f.ip), nom_proto(&f.proto), bout(a, &f.source, &f.port_source), bout(b, &f.dest, &f.port_dest));
                self.demander(Action::AjouterFiltre(f), t);
            }
        });
    }

    pub fn page_dhcp(&mut self, ui: &mut egui::Ui, e: &Etat) {
        let libre = self.boite_libre();
        let boite_ip = self.boite_ip();
        groupe(ui, "", |ui| {
            self.plage(ui, e, libre);
            let (mac, ip) = (self.reserve.0.trim().replace('-', ":").to_uppercase(), self.reserve.1.trim().to_string());
            let mac_ok = mac.split(':').count() == 6 && mac.split(':').all(|o| o.len() == 2 && u8::from_str_radix(o, 16).is_ok());
            let prise = e.reservations.iter().any(|r| r.ip == ip || r.mac == mac);
            rangee(ui, ic::CADENAS, tr("Nouvelle réservation", "New reservation"), if prise { tr("Adresse déjà réservée.", "Address already reserved.") } else { tr("L'appareil garde toujours la même adresse.", "The device always keeps the same address.") }, |ui| {
                if ui.add_enabled(libre && !e.plage_dhcp.is_empty() && mac_ok && ip_voisine(&ip, &boite_ip) && !prise, egui::Button::new(tr("Ajouter…", "Add…"))).clicked() {
                    self.demander(Action::Reserver(mac.clone(), ip.clone()), f!("Réserver {ip} pour {mac} ?" => "Reserve {ip} for {mac}?"));
                }
                ui.add(champ_texte(&mut self.reserve.1).hint_text("192.168.1.x").desired_width(125.0));
                ui.add(champ_texte(&mut self.reserve.0).hint_text("AA:BB:CC:DD:EE:FF").desired_width(155.0));
            });
        });
        ui.add_space(2.0);
        let noms: HashMap<&str, &Client> = e.clients.iter().map(|c| (c.mac.as_str(), c)).collect();
        // (nom, IP, MAC, connecté)
        type Ligne = (String, String, String, bool);
        let mut reserves: Vec<Ligne> = e.reservations.iter().map(|r| {
            let c = noms.get(r.mac.as_str());
            (c.map_or(tr("(inconnu)", "(unknown)").into(), |c| c.nom.clone()), r.ip.clone(), r.mac.clone(), c.is_some_and(|c| c.actif))
        }).collect();
        let mut libres: Vec<Ligne> = e.clients.iter().filter(|c| ip_voisine(&c.ip, &boite_ip) && !e.reservations.iter().any(|r| r.mac == c.mac))
            .map(|c| (if c.nom.is_empty() { tr("(sans nom)", "(no name)").into() } else { c.nom.clone() }, c.ip.clone(), c.mac.clone(), c.actif)).collect();
        let ordre = |l: &Ligne| l.1.parse::<std::net::Ipv4Addr>().map_or(u32::MAX, u32::from);
        reserves.sort_by_key(ordre);
        // Les appareils connectés d'abord.
        libres.sort_by_key(|l| (!l.3, ordre(l)));
        const ECART: f32 = 10.0;
        const MARGES: f32 = 28.0;
        let haut = ui.available_height() - MARGES - 2.0;
        // Les deux listes se partagent toute la largeur ; trop étroit, elles défilent.
        let moitie = ((ui.available_width() - ECART) / 2.0).floor();
        let mut listes = |ui: &mut egui::Ui| ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = ECART;
            for (reservee, titre_, l) in [(true, tr("Toujours la même adresse", "Always the same address"), &reserves), (false, tr("Adresse automatique", "Automatic address"), &libres)] {
                let large = moitie.max(530.0);
                ui.push_id(titre_, |ui| ui.allocate_ui_with_layout(egui::vec2(large, haut), egui::Layout::top_down(egui::Align::Min), |ui| carte(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let c = outils::etaler(ui, large - MARGES, &[100.0, 140.0, 110.0, 88.0], &[1.0, 1.0, 4.0, 0.0]);
                    ui.set_min_height(haut - 2.0);
                    ui.label(titre(format!("{titre_} ({})", l.len())));
                    TableBuilder::new(ui).striped(true).cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                        .column(Column::exact(c[0])).column(Column::exact(c[1])).column(Column::exact(c[2]).clip(true)).column(Column::exact(c[3]))
                        .header(25.0, |mut h| for t in [tr("Adresse IP", "IP address"), tr("Adresse MAC", "MAC address"), tr("Appareil", "Device"), ""] { h.col(|ui| { ui.label(RichText::new(t).small().weak()); }); })
                        .body(|b| b.rows(33.0, l.len(), |mut row| {
                            let (nom, ip, mac, actif) = &l[row.index()];
                            row.col(|ui| copiable(ui, ip, ip));
                            row.col(|ui| copiable(ui, RichText::new(mac).monospace(), mac));
                            row.col(|ui| { point(ui, if *actif { vert() } else { encre(160) }); ui.label(nom).on_hover_text(nom); });
                            row.col(|ui| if reservee {
                                if ui.add_enabled(libre, egui::Button::new(tr("Supprimer", "Delete")).small()).clicked() { self.demander(Action::Liberer(mac.clone()), f!("Supprimer la réservation {ip} de « {nom} » ?" => "Delete reservation {ip} of \"{nom}\"?")); }
                            } else {
                                // Un appareil hors ligne garde sa dernière IP, parfois donnée à un autre depuis.
                                let prise = e.reservations.iter().any(|r| &r.ip == ip);
                                let b = ui.add_enabled(libre && !e.plage_dhcp.is_empty() && !prise, egui::Button::new(tr("Réserver", "Reserve")).small());
                                if b.clicked() { self.demander(Action::Reserver(mac.clone(), ip.clone()), f!("Donner toujours l'adresse {ip} à « {nom} » ?" => "Always give address {ip} to \"{nom}\"?")); }
                                if prise { b.on_disabled_hover_text(tr("Cette adresse est déjà réservée à un autre appareil", "This address is already reserved for another device")); }
                            });
                        }));
                })));
            }
        });
        // La barre de défilement n'existe que si la fenêtre est trop étroite.
        if moitie < 530.0 { egui::ScrollArea::horizontal().show(ui, &mut listes); } else { listes(ui); }
    }
}
