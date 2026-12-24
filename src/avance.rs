//! Réglages plus rares : nom et clé du Wi-Fi, horaires, plage d'adresses, onglet Système.
use super::*;

/// Fenêtre « Nom et mot de passe » du Wi-Fi.
struct Reseau { fiche: usize, nom: String, cle: String, protege: bool, voir: bool, radios: Vec<Bande> }

struct Bande { id: String, nom: String, ssid: String, choisie: bool }

/// Fenêtre des horaires : une ligne par jour, (éteindre ?, début, fin).
struct Programme { fiche: usize, jours: Vec<(bool, u16, u16)> }

#[derive(Default)]
pub struct Avance { reseau: Option<Reseau>, programme: Option<Programme>, plage: Option<(String, String, String)>, dns: NouveauDns, pub nom: Option<(String, String)> }

impl Avance {
    pub fn ouverte(&self) -> bool { self.reseau.is_some() || self.programme.is_some() }
    pub fn fermer(&mut self) { self.reseau = None; self.programme = None; }
}

fn jour(n: u8) -> &'static str {
    match n { 1 => tr("Lundi", "Monday"), 2 => tr("Mardi", "Tuesday"), 3 => tr("Mercredi", "Wednesday"), 4 => tr("Jeudi", "Thursday"), 5 => tr("Vendredi", "Friday"), 6 => tr("Samedi", "Saturday"), _ => tr("Dimanche", "Sunday") }
}

fn heure(m: u16) -> String { f!("{} h {:02}" => "{}:{:02}", m / 60, m % 60) }

/// Heure au choix par demi-heure ; une heure d'origine plus précise reste proposée.
fn choix_heure(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, m: &mut u16) {
    let avant = *m;
    egui::ComboBox::from_id_salt(id).width(90.0).selected_text(heure(*m)).show_ui(ui, |ui| {
        if avant % 30 != 0 { ui.selectable_value(m, avant, heure(avant)); }
        for h in (0..1440).step_by(30) { ui.selectable_value(m, h, heure(h)); }
    });
}

/// Raison d'un redémarrage, telle que la Livebox la donne, en clair.
fn raison(r: &str) -> (Color32, String) {
    match r {
        "Oops" => (orange(), tr("Plantage de la box", "Router crash").into()),
        "NMC" => (vert(), tr("Redémarrage normal", "Normal restart").into()),
        "TR069 reboot" => (vert(), tr("Demandé par l'opérateur", "Requested by the provider").into()),
        "GUI_Reboot" | "GUI Reboot" => (vert(), tr("Demandé depuis une application ou sa page web", "Requested from an application or its web page").into()),
        "" | "Unsupported" => (encre(160), tr("Raison inconnue", "Unknown reason").into()),
        x => (encre(160), x.into()),
    }
}

impl App {
    pub fn fenetres_avancees(&mut self, ctx: &egui::Context) { self.fenetre_reseau(ctx); self.fenetre_programme(ctx); }

    pub fn ouvrir_reseau(&mut self, r: &Radio, e: &Etat) {
        let protege = r.cle.as_ref().is_none_or(|c| !c.0.is_empty());
        // Les autres bandes du même réseau changent avec, sauf si on les décoche.
        // Le réseau invité se règle seul.
        let radios = e.radios.iter().filter(|_| r.id != "invite").chain(e.reseau_invite.iter().filter(|_| r.id == "invite")).filter(|x| !x.ssid.is_empty()).map(|x| Bande { id: x.id.clone(), nom: x.bande.replace("GHz", " GHz"), ssid: x.ssid.clone(), choisie: x.id == r.id || x.ssid == r.ssid }).collect();
        self.avance.reseau = Some(Reseau { fiche: self.courant(), nom: r.ssid.clone(), cle: String::new(), protege, voir: false, radios });
    }

    fn fenetre_reseau(&mut self, ctx: &egui::Context) {
        let Some(r) = &mut self.avance.reseau else { return };
        let f = &mut self.fiches[r.fiche];
        let (mut oui, mut non) = (false, false);
        let m = dialogue("reseau", ctx).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading(tr("Nom et mot de passe du Wi-Fi", "Wi-Fi name and password"));
            ui.label(RichText::new(tr("Nom du réseau", "Network name")).weak());
            ui.add(champ_texte(&mut r.nom).desired_width(440.0));
            if r.protege {
                ui.label(RichText::new(tr("Nouveau mot de passe (vide : garder l'actuel)", "New password (empty: keep the current one)")).weak());
                ui.horizontal(|ui| {
                    let c = if r.voir { champ_texte(&mut r.cle) } else { champ_secret(&mut r.cle) };
                    ui.add(c.desired_width(340.0));
                    ui.checkbox(&mut r.voir, tr("Afficher", "Show"));
                });
            } else { ui.label(RichText::new(tr("Ce réseau est ouvert, sans mot de passe : seul son nom se change ici.", "This network is open, without a password: only its name can be changed here.")).weak()); }
            if r.radios.len() > 1 { ui.horizontal(|ui| { ui.label(tr("Bandes", "Bands")); for b in &mut r.radios { ui.checkbox(&mut b.choisie, b.nom.as_str()); } }); }
            ui.add_space(4.0);
            ui.colored_label(orange(), tr("Tous les appareils de ce Wi-Fi seront coupés et devront être reconnectés un par un, ce PC compris s'il est en Wi-Fi.", "Every device on this Wi-Fi will be cut off and must be reconnected one by one, including this PC if it uses Wi-Fi."));
            let cle = (!r.cle.is_empty()).then_some(r.cle.as_str());
            let erreur = verifier_reseau(&r.nom, cle).or((!r.radios.iter().any(|b| b.choisie)).then_some(tr("Choisis au moins une bande", "Choose at least one band")));
            if let Some(x) = erreur { ui.colored_label(rouge(), x); }
            let change = cle.is_some() || r.radios.iter().any(|b| b.choisie && b.ssid != r.nom);
            ui.horizontal(|ui| {
                oui = ui.add_enabled(change && erreur.is_none() && f.libre(), principal(tr("Changer", "Change"))).clicked();
                non = ui.button(tr("Annuler", "Cancel")).clicked();
            });
        });
        if oui {
            let ids = r.radios.iter().filter(|b| b.choisie).map(|b| b.id.clone()).collect();
            f.envoyer(Cmd::Agir(Action::Reseau(ids, r.nom.clone(), (!r.cle.is_empty()).then(|| Secret(r.cle.clone())))));
        }
        if oui || non || m.should_close() { self.avance.reseau = None; }
    }

    /// Menu « pendant… » à côté de l'interrupteur du Wi-Fi invité.
    pub fn duree_invite(&mut self, ui: &mut egui::Ui, libre: bool) {
        if self.fiches[self.courant()].c.genre != "livebox" { return; }
        let mut heures = None;
        ui.add_enabled_ui(libre, |ui| menu(ui, tr("Allumer pendant…", "Turn on for…"), |ui| for h in [1, 3, 6, 12, 24, 48] {
            if ui.button(f!("{h} heure{}" => "{h} hour{}", if h > 1 { "s" } else { "" })).clicked() { heures = Some(h); ui.close(); }
        }));
        if let Some(h) = heures { self.demander(Action::InviteDuree(h), f!("Allumer le Wi-Fi invité pendant {h} h ? Il s'éteindra ensuite tout seul." => "Turn on guest Wi-Fi for {h} h? It will then turn off by itself.")); }
    }

    pub fn horaires(&mut self, ui: &mut egui::Ui, e: &Etat, libre: bool) {
        let Some(h) = &e.horaires else { return };
        carte(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(titre(tr("Couper le Wi-Fi à certaines heures", "Turn the Wi-Fi off at certain times")));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !h.coupures.is_empty() && bascule(ui, h.actif, libre) {
                        self.demander(Action::Horaires(Horaires { actif: !h.actif, ..h.clone() }), if h.actif { tr("Arrêter le programme ? Le Wi-Fi restera allumé tout le temps.", "Stop the schedule? The Wi-Fi will stay on all the time.") } else { tr("Activer ce programme ? À ces heures, tout le Wi-Fi sera coupé, caméras et alarmes comprises.", "Turn on this schedule? At these times all Wi-Fi will be off, including for cameras and alarms.") });
                    }
                    if action(ui, libre, tr("Modifier les heures…", "Change the times…")).clicked() {
                        let jours = (1..=7).map(|j| h.coupures.iter().find(|c| c.jour == j).map_or((false, 0, 360), |c| (true, c.debut, c.fin))).collect();
                        self.avance.programme = Some(Programme { fiche: self.courant(), jours });
                    }
                });
            });
            if h.coupures.is_empty() { ui.label(RichText::new(tr("Aucune heure choisie.", "No times chosen.")).weak()); return; }
            egui::Grid::new("coupures").num_columns(2).spacing([20.0, 2.0]).show(ui, |ui| for c in &h.coupures {
                let encre = if h.actif { encre(240) } else { encre(150) };
                ui.colored_label(encre, jour(c.jour));
                ui.colored_label(encre, f!("éteint de {} à {}{}" => "off from {} to {}{}", heure(c.debut), heure(c.fin), if c.fin <= c.debut { tr(" le lendemain", " the next day") } else { "" }));
                ui.end_row();
            });
            if !h.actif { ui.label(RichText::new(tr("Programme arrêté : le Wi-Fi reste allumé.", "Schedule stopped: the Wi-Fi stays on.")).weak()); }
        });
    }

    fn fenetre_programme(&mut self, ctx: &egui::Context) {
        let Some(p) = &mut self.avance.programme else { return };
        let f = &mut self.fiches[p.fiche];
        let (mut oui, mut non) = (false, false);
        let m = dialogue("programme", ctx).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading(tr("Heures sans Wi-Fi", "Hours without Wi-Fi"));
            ui.label(tr("Jours où le Wi-Fi s'éteint. Si la fin est avant le début, elle tombe le lendemain.", "Days when the Wi-Fi turns off. If the end is before the start, it falls on the next day."));
            egui::Grid::new("jours").num_columns(4).spacing([12.0, 6.0]).show(ui, |ui| for (i, (on, debut, fin)) in p.jours.iter_mut().enumerate() {
                ui.checkbox(on, jour(i as u8 + 1));
                ui.add_enabled_ui(*on, |ui| choix_heure(ui, ("debut", i), debut));
                ui.label(tr("à", "to"));
                ui.add_enabled_ui(*on, |ui| choix_heure(ui, ("fin", i), fin));
                ui.end_row();
            });
            let copie = p.jours.iter().find(|j| j.0).copied();
            if ui.add_enabled(copie.is_some(), egui::Button::new(tr("Mêmes heures tous les jours", "Same times every day"))).clicked() { if let Some(c) = copie { p.jours.fill(c); } }
            ui.colored_label(orange(), tr("Coupe tout le Wi-Fi, caméras et alarmes comprises. Le câble et le téléphone continuent de marcher.", "Cuts all Wi-Fi, including cameras and alarms. Cable and telephone keep working."));
            let vide = p.jours.iter().any(|j| j.0 && j.1 == j.2);
            if vide { ui.colored_label(rouge(), tr("Le début et la fin doivent être différents", "The start and the end must be different")); }
            ui.horizontal(|ui| {
                oui = ui.add_enabled(copie.is_some() && !vide && f.libre(), principal(tr("Enregistrer et activer", "Save and turn on"))).clicked();
                non = ui.button(tr("Annuler", "Cancel")).clicked();
            });
        });
        if oui {
            let coupures = p.jours.iter().enumerate().filter(|(_, j)| j.0).map(|(i, j)| Coupure { jour: i as u8 + 1, debut: j.1, fin: j.2 }).collect();
            f.envoyer(Cmd::Agir(Action::Horaires(Horaires { actif: true, coupures })));
        }
        if oui || non || m.should_close() { self.avance.programme = None; }
    }

    /// Plage d'adresses distribuées, modifiable sur les routeurs qui le permettent.
    pub fn plage(&mut self, ui: &mut egui::Ui, e: &Etat, libre: bool) {
        let nom = tr("Adresses distribuées", "Addresses handed out");
        let actuelle = if e.plage_dhcp.is_empty() { tr("Aucune", "None").to_string() } else { f!("De {}" => "From {}", e.plage_dhcp.replace(" à ", tr(" à ", " to "))) };
        let Some((a, b)) = bornes(&e.plage_dhcp).filter(|_| self.capacites().plage) else { return rangee(ui, ic::APPAREILS, nom, &actuelle, |_| ()) };
        let id = self.fiches[self.courant()].c.id.clone();
        if self.avance.plage.as_ref().is_some_and(|p| p.0 != id) { self.avance.plage = None; }
        let boite_ip = self.boite_ip();
        let Some((_, x, y)) = &mut self.avance.plage else {
            if rangee(ui, ic::APPAREILS, nom, &actuelle, |ui| action(ui, libre, tr("Changer la plage…", "Change the range…")).clicked()) { self.avance.plage = Some((id, a, b)); }
            return;
        };
        let mut fini = false;
        let mut demande = None;
        let (debut, fin) = (x.trim().to_string(), y.trim().to_string());
        let erreur = verifier_plage(&debut, &fin, &boite_ip);
        rangee(ui, ic::APPAREILS, nom, erreur.unwrap_or(&actuelle), |ui| {
            if ui.button(tr("Annuler", "Cancel")).clicked() { fini = true; }
            if ui.add_enabled(libre && erreur.is_none() && (debut != a || fin != b), principal(tr("Appliquer…", "Apply…"))).clicked() { demande = Some((debut, fin)); }
            ui.add(champ_texte(y).desired_width(125.0));
            ui.label(tr("à", "to"));
            ui.add(champ_texte(x).desired_width(125.0));
        });
        if let Some((x, y)) = demande {
            self.demander(Action::Plage(x.clone(), y.clone()), f!("Distribuer les adresses de {x} à {y} ? Courte coupure possible. Vérifie les adresses réservées hors de cette plage." => "Hand out addresses from {x} to {y}? The network may drop briefly. Check reserved addresses outside this range."));
            fini = true;
        }
        if fini { self.avance.plage = None; }
    }

    pub fn page_systeme(&mut self, ui: &mut egui::Ui, e: &Etat) {
        let libre = self.fiches[self.courant()].libre();
        if e.maj.is_some() { groupe(ui, "", |ui| self.maj_routeur(ui, e)); }
        groupe(ui, tr("Routeur", "Router"), |ui| {
            self.outils(ui, e, libre);
            if self.redemarrable(e) { let repos = self.fiches[self.courant()].repos(); rangee(ui, ic::MARCHE, tr("Redémarrer", "Restart"), tr("Coupe le réseau quelques minutes.", "Cuts the network for a few minutes."), |ui| if action(ui, repos, RichText::new(tr("Redémarrer…", "Restart…")).color(rouge())).clicked() { self.demander_redemarrage(); }); }
        });
        if e.sauvegarde.is_some() || reglages::present(e, Onglet::Systeme) { groupe(ui, tr("Réglages et sauvegarde", "Settings and backup"), |ui| {
            if let Some(s) = &e.sauvegarde {
                rangee(ui, ic::SAUVER, tr("Sauvegarde des réglages", "Settings backup"), &match (s.date.as_str(), s.auto) {
                    ("", _) => tr("Aucune sauvegarde connue.", "No known backup.").to_string(),
                    (d, true) => f!("Chez l'opérateur, automatique. Dernière : {d}" => "At the provider, automatic. Last one: {d}"),
                    (d, false) => f!("Chez l'opérateur, automatique désactivée. Dernière : {d}" => "At the provider, automatic backup off. Last one: {d}"),
                }, |ui| if action(ui, libre, tr("Sauvegarder maintenant", "Back up now")).clicked() {
                    self.demander(Action::Sauvegarder, tr("Sauvegarder les réglages de la box chez l'opérateur ? Cette copie remplace la précédente.", "Back up the router's settings to the provider? This copy replaces the previous one."));
                });
            }
            self.reglages_simples(ui, e, Onglet::Systeme);
        }); }
        if let Some(d) = &e.dyndns { groupe(ui, "", |ui| self.dyndns(ui, d, libre)); }
        if !e.services.is_empty() || self.capacites().journal || !e.redemarrages.is_empty() { groupe(ui, tr("Diagnostic", "Diagnostics"), |ui| self.diagnostic(ui, e, libre)); }
        ui.add_space(10.0);
    }

    fn diagnostic(&mut self, ui: &mut egui::Ui, e: &Etat, libre: bool) {
        self.services_et_journal(ui, e, libre);
        if !e.redemarrages.is_empty() {
            carte(ui, |ui| {
                ui.label(titre(tr("Derniers démarrages", "Last starts")));
                let plantages = e.redemarrages.iter().filter(|r| r.1 == "Oops").count();
                if plantages > 0 { ui.label(RichText::new(f!("{plantages} plantage{} sur les {} derniers démarrages" => "{plantages} crash{} in the last {} starts", if plantages > 1 { tr("s", "es") } else { "" }, e.redemarrages.len())).color(orange())); }
                egui::Grid::new("demarrages").num_columns(2).spacing([28.0, 5.0]).show(ui, |ui| for (d, r) in &e.redemarrages {
                    let (c, t) = raison(r);
                    ui.label(d);
                    ui.horizontal(|ui| { point(ui, c); ui.label(t); });
                    ui.end_row();
                });
            });
        }
    }

    fn dyndns(&mut self, ui: &mut egui::Ui, d: &DynDns, libre: bool) {
        carte(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(titre(tr("Nom Internet (DynDNS)", "Internet name (DynDNS)")));
                    ui.label(RichText::new(tr("Un nom fixe, comme maison.ddns.net, pour joindre ta box. Crée-le d'abord chez le service choisi.", "A fixed name, such as home.ddns.net, to reach your router. Create it first with the chosen service.")).weak());
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if bascule(ui, d.actif, libre) {
                    self.demander(Action::DynDns(!d.actif), if d.actif { tr("Arrêter la mise à jour des noms Internet ? Ils ne suivront plus l'adresse de la box.", "Stop updating the Internet names? They will no longer follow the router's address.") } else { tr("Activer la mise à jour des noms Internet ?", "Turn on updating of the Internet names?") });
                });
            });
            for h in &d.hotes {
                ui.horizontal(|ui| {
                    copiable(ui, &h.nom, &h.nom);
                    ui.label(RichText::new([&h.service, &h.utilisateur, &h.etat, &h.date].into_iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join("  ·  ")).weak());
                    if ui.add_enabled(libre, egui::Button::new(tr("Supprimer", "Delete")).small()).clicked() { self.demander(Action::SupprimerDns(h.nom.clone()), f!("Supprimer {} de la box ? Le nom reste chez {}." => "Delete {} from the router? The name stays with {}.", h.nom, h.service)); }
                });
            }
            if d.services.is_empty() { return; }
            let mut ajouter = false;
            ui.horizontal(|ui| {
                let n = &mut self.avance.dns;
                if !d.services.contains(&n.service) { n.service = d.services[0].clone(); }
                egui::ComboBox::from_id_salt("service").width(100.0).selected_text(&n.service).show_ui(ui, |ui| for s in &d.services { ui.selectable_value(&mut n.service, s.clone(), s); });
                ui.add(champ_texte(&mut n.nom).hint_text(tr("maison.ddns.net", "home.ddns.net")).desired_width(180.0));
                ui.add(champ_texte(&mut n.utilisateur).hint_text(tr("Utilisateur", "User")).desired_width(150.0));
                ui.add(champ_secret(&mut n.mdp.0).hint_text(tr("Mot de passe", "Password")).desired_width(150.0));
                let ok = n.nom.contains('.') && n.nom.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c)) && !n.utilisateur.trim().is_empty() && !n.mdp.0.is_empty() && !d.hotes.iter().any(|h| h.nom == n.nom);
                ajouter = ui.add_enabled(libre && ok, egui::Button::new(tr("Ajouter…", "Add…"))).clicked();
            });
            if ajouter {
                let n = std::mem::take(&mut self.avance.dns);
                let t = f!("Ajouter {} ({}) ? La box enverra son adresse et ces identifiants à ce service." => "Add {} ({})? The router will send its address and these credentials to this service.", n.nom, n.service);
                self.demander(Action::AjouterDns(n), t);
            }
        });
    }
}
