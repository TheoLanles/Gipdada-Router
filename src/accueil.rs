//! Page d'accueil : l'état de la maison d'un coup d'œil, ce qui mérite attention, puis les routeurs.
use super::*;

/// Chose à savoir ou à faire, avec la page où s'en occuper.
struct Alerte { ic: &'static str, c: Color32, texte: String, suite: String, bouton: &'static str, vers: Page }

/// Jours depuis 1970 d'une date « 23/12/2026 18:29 ».
fn jour(d: &str) -> Option<i64> {
    let mut l = d.split(' ').next()?.split('/').map(|x| x.parse::<i64>().ok());
    let (j, m, a) = (l.next()??, l.next()??, l.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&j) || a < 1970 { return None; }
    let a = if m <= 2 { a - 1 } else { a };
    let (ere, mois) = (a.div_euclid(400), (m + 9) % 12);
    let an = a.rem_euclid(400);
    Some(ere * 146097 + an * 365 + an / 4 - an / 100 + (153 * mois + 2) / 5 + j - 1 - 719468)
}

/// Nombre de jours entre cette date et aujourd'hui : 0 = aujourd'hui, 1 = hier.
fn age(d: &str) -> Option<i64> {
    let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs() as i64;
    Some(jour(&livebox::date(&serde_json::Value::from(iso(t))))? - jour(d)?)
}

/// Vu pour la première fois par la box aujourd'hui ou hier.
fn nouveau(c: &Client) -> bool { age(c.detail("Première connexion")).is_some_and(|n| (0..=1).contains(&n)) }

fn pluriel(n: usize) -> &'static str { if n > 1 { "s" } else { "" } }

pub fn niveau(p: &Parefeu) -> &'static str {
    match p.niveau4.as_str() { "Low" => tr("Faible", "Low"), "Medium" => tr("Moyen", "Medium"), "High" => tr("Élevé", "High"), "" => tr("Actif", "On"), _ => tr("Personnalisé", "Custom") }
}

/// « 2.4GHz » → « 2,4 GHz ».
pub fn bande(b: &str) -> String { let b = b.replace("GHz", " GHz").replace("  ", " "); if langue::anglais() { b } else { b.replace('.', ",") } }

impl Fiche {
    /// Trafic en direct en octets par seconde : (reçu, envoyé, par le port Internet ?). Sans port Internet connu, tous les ports câblés, vus des appareils.
    pub fn trafic(&self) -> Option<(f64, f64, bool)> {
        self.debits.releve.as_ref().filter(|r| r.0.elapsed() < self.rythme() * 3 && !self.debits.vus.is_empty())?;
        if let Some(w) = self.debits.vus.iter().find(|v| v.0.to_lowercase().contains("wan")) { return Some((w.1, w.2, true)); }
        Some((self.debits.vus.iter().map(|v| v.2).sum(), self.debits.vus.iter().map(|v| v.1).sum(), false))
    }
}

impl App {
    /// Relève les ports de ce routeur tant qu'on le regarde. Fenêtre à l'arrière-plan : il n'est pas dérangé.
    pub fn suivre_ports(&mut self, ui: &egui::Ui, i: usize) {
        if ui.input(|i| i.viewport().focused != Some(false)) || cfg!(debug_assertions) && std::env::var_os("RESEAU_GESTES").is_some() {
            self.fiches[i].suivre_debit();
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
    }

    fn alertes(&self, boite: Option<usize>) -> Vec<Alerte> {
        let (mut graves, mut moyennes, mut infos) = (vec![], vec![], vec![]);
        // Une seule alerte pour tous ceux qui attendent leur mot de passe.
        let fermes: Vec<&Fiche> = self.fiches.iter().filter(|f| !f.connecte && !f.occupe && !matches!(f.message, Some((false, _)))).collect();
        if let Some(p) = fermes.first() {
            let (n, nom) = (fermes.len(), &p.c.nom);
            let (texte, suite) = if n == 1 { (f!("{nom} attend son mot de passe" => "{nom} is waiting for its password"), tr("Connecte-toi pour voir son état.", "Sign in to see its status.").to_string()) }
                else { (f!("{n} routeurs attendent leur mot de passe" => "{n} routers are waiting for their password"), fermes.iter().map(|f| f.c.nom.as_str()).collect::<Vec<_>>().join(", ")) };
            moyennes.push(Alerte { ic: ic::CADENAS, c: orange(), texte, suite, bouton: tr("Se connecter", "Sign in"), vers: Page::Routeur(p.c.id.clone(), Onglet::Resume) });
        }
        for (i, f) in self.fiches.iter().enumerate() {
            let (nom, id) = (&f.c.nom, &f.c.id);
            let page = |o| Page::Routeur(id.clone(), o);
            let voir = tr("Voir", "View");
            if !f.connecte && !f.occupe {
                if let Some((false, x)) = &f.message {
                    graves.push(Alerte { ic: ic::ATTENTION, c: rouge(), texte: f!("{nom} n'est pas joignable" => "{nom} cannot be reached"), suite: x.clone(), bouton: tr("Ouvrir", "Open"), vers: page(Onglet::Resume) });
                }
            }
            let Some(e) = &f.etat else { continue };
            if e.decalage.is_some_and(|d| d.abs() > 5) { moyennes.push(Alerte { ic: ic::HORLOGE, c: orange(), texte: f!("L'horloge de {nom} n'est pas à l'heure" => "The clock of {nom} is wrong"), suite: tr("Ses horaires et son journal sont décalés.", "Its schedules and its log are shifted.").into(), bouton: tr("Régler", "Fix"), vers: page(Onglet::Systeme) }); }
            if let Some(m) = e.maj.as_ref().filter(|m| !m.nouvelle.is_empty()) { infos.push(Alerte { ic: ic::MAJ, c: accent(), texte: f!("Mise à jour {} pour {nom}" => "Update {} for {nom}", m.nouvelle), suite: f!("Version installée : {}" => "Installed version: {}", m.version), bouton: voir, vers: page(Onglet::Systeme) }); }
            if e.wifi == Some(false) { moyennes.push(Alerte { ic: ic::WIFI, c: orange(), texte: f!("Le Wi-Fi de {nom} est éteint" => "The Wi-Fi of {nom} is off"), suite: String::new(), bouton: tr("Régler", "Fix"), vers: page(Onglet::Wifi) }); }
            if let Some(r) = e.radios.iter().find(|r| r.active && !r.ssid.is_empty() && r.cle.as_ref().is_some_and(|c| c.0.is_empty())) { moyennes.push(Alerte { ic: ic::WIFI, c: orange(), texte: f!("Le Wi-Fi « {} » n'a pas de mot de passe" => "The Wi-Fi \"{}\" has no password", r.ssid), suite: tr("N'importe qui à portée peut s'y connecter.", "Anyone within range can join.").into(), bouton: voir, vers: page(Onglet::Wifi) }); }
            if Some(i) != boite { continue; }
            let internet = e.info("Internet");
            if !internet.is_empty() && internet != "Connecté" { graves.push(Alerte { ic: ic::MONDE, c: rouge(), texte: tr("Internet est coupé", "Internet is down").into(), suite: champ(internet), bouton: voir, vers: page(Onglet::Resume) }); }
            if e.info("Signal fibre reçu").contains('(') && !e.info("Signal fibre reçu").contains("(bon)") { moyennes.push(Alerte { ic: ic::MONDE, c: orange(), texte: tr("Le signal de la fibre n'est pas bon", "The fibre signal is not good").into(), suite: champ(e.info("Signal fibre reçu")), bouton: voir, vers: page(Onglet::Resume) }); }
            if let Some(p) = &e.parefeu {
                if let Some(ip) = &p.dmz { moyennes.push(Alerte { ic: ic::BOUCLIER, c: orange(), texte: f!("{ip} est entièrement exposé à Internet" => "{ip} is fully exposed to the Internet"), suite: tr("La DMZ est active.", "The DMZ is on.").into(), bouton: voir, vers: page(Onglet::Parefeu) }); }
                if p.niveau4 == "Low" { moyennes.push(Alerte { ic: ic::BOUCLIER, c: orange(), texte: tr("Le pare-feu est au niveau faible", "The firewall is set to low").into(), suite: tr("Le niveau moyen convient à presque toutes les maisons.", "The medium level suits almost every home.").into(), bouton: tr("Régler", "Fix"), vers: page(Onglet::Parefeu) }); }
            }
            if e.reglages.iter().any(|r| r.id == "acces_distant" && r.valeur == Valeur::Oui(true)) { moyennes.push(Alerte { ic: ic::BOUCLIER, c: orange(), texte: tr("La page de réglage de la box est ouverte depuis Internet", "The router's settings page is open from the Internet").into(), suite: String::new(), bouton: tr("Régler", "Fix"), vers: page(Onglet::Parefeu) }); }
            if let Some((d, _)) = e.redemarrages.first().filter(|r| r.1 == "Oops" && age(&r.0).is_some_and(|n| n <= 2)) { moyennes.push(Alerte { ic: ic::MARCHE, c: orange(), texte: f!("{nom} a redémarré après un plantage" => "{nom} restarted after a crash"), suite: d.clone(), bouton: voir, vers: page(Onglet::Systeme) }); }
            let neufs: Vec<&str> = e.clients.iter().filter(|c| nouveau(c)).map(|c| if c.nom.is_empty() { c.mac.as_str() } else { &c.nom }).collect();
            if !neufs.is_empty() {
                let (n, montres) = (neufs.len(), neufs.iter().take(4).copied().collect::<Vec<_>>().join(", "));
                infos.push(Alerte { ic: ic::APPAREILS, c: accent(), texte: if n > 1 { f!("{n} nouveaux appareils sur le réseau" => "{n} new devices on the network") } else { tr("Nouvel appareil sur le réseau", "New device on the network").into() }, suite: if n > 4 { format!("{montres}…") } else { montres }, bouton: voir, vers: page(Onglet::Appareils) });
            }
        }
        graves.into_iter().chain(moyennes).chain(infos).collect()
    }

    pub fn accueil(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr("Accueil", "Home"));
        ui.add_space(4.0);
        if self.fiches.is_empty() {
            carte(ui, |ui| ui.vertical_centered(|ui| {
                ui.add_space(30.0);
                ui.label(icone(ic::ROUTEUR, 44.0).color(accent()));
                ui.label(titre(tr("Aucun routeur pour l'instant", "No router yet")));
                ui.label(RichText::new(tr("Cherche les box et les bornes de ton réseau, puis choisis celles à ajouter.", "Find the routers and access points on your network, then choose which to add.")).weak());
                ui.add_space(6.0);
                if ui.add(principal(tr("Chercher mes routeurs", "Find my routers"))).clicked() { self.aller(Page::Decouverte); }
                ui.add_space(30.0);
            }));
            return;
        }
        let (mut vers, mut neufs) = (None, vec![]);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            // La vraie box d'abord ; sans elle, ce que les autres routeurs savent.
            let boite = self.internet_n().or_else(|| self.boite_n());
            if let Some(i) = boite {
                self.suivre_ports(ui, i);
                self.internet(ui, i, &mut vers);
                self.tuiles(ui, i, &mut vers);
            }
            if self.a_savoir(ui, boite, &mut vers) { neufs = boite.and_then(|i| self.fiches[i].etat.as_ref()).map_or(vec![], |e| e.clients.iter().filter(|c| nouveau(c)).map(|c| c.mac.clone()).collect()); }
            self.mes_routeurs(ui, &mut vers);
        });
        if let Some(p) = vers { self.aller(p); }
        // « Voir » les nouveaux appareils : la liste s'ouvre avec un contour autour d'eux.
        if !neufs.is_empty() { (self.montres, self.contour, self.viser, self.en_carte) = (neufs, true, true, false); }
    }

    /// Bandeau du haut : Internet marche ou non, par qui, et le trafic en direct.
    fn internet(&self, ui: &mut egui::Ui, i: usize, vers: &mut Option<Page>) {
        let f = &self.fiches[i];
        let vide = Etat::default();
        let e = f.etat.as_ref().unwrap_or(&vide);
        let sait = self.sait_internet(i);
        let etat = e.info("Internet");
        let (c, t) = if !sait { (accent(), tr("Internet passe par ta box", "Internet goes through your main router").to_string()) }
            else if etat == "Connecté" { (vert(), tr("Connecté à Internet", "Connected to the Internet").into()) }
            else if !etat.is_empty() { (rouge(), tr("Internet est coupé", "Internet is down").into()) }
            else { (encre(170), if f.lu.is_some() || !f.occupe { tr("État d'Internet inconnu", "Internet status unknown") } else { tr("Lecture…", "Reading…") }.into()) };
        carte(ui, |ui| ui.horizontal(|ui| {
            medaillon(ui, ic::MONDE, c, 52.0);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(RichText::new(t).font(egui::FontId::new(20.0, gras())));
                if !sait {
                    ui.horizontal(|ui| {
                        if let Some(ip) = self.sortie_ip() { copiable(ui, RichText::new(&ip).weak(), &ip); }
                        ui.label(RichText::new(tr("Elle n'est pas dans l'app.", "It is not in the app.")).weak());
                        if ui.link(tr("Ajouter la box", "Add the main router")).clicked() { *vers = Some(Page::Decouverte); }
                    });
                    return;
                }
                let depuis = e.infos.iter().find(|i| i.0.starts_with("Allumé")).map(|i| f!("allumée depuis {}" => "up for {}", i.1));
                let fibre = Some(e.info("Signal fibre reçu")).filter(|x| !x.is_empty()).map(|x| f!("fibre {}" => "fibre {}", champ(x)));
                let max = Some(e.info("Débit descendant max")).filter(|x| !x.is_empty()).map(|x| f!("jusqu'à {x}" => "up to {x}"));
                ui.label(RichText::new([Some(f!("par {}" => "through {}", f.c.nom)), depuis, fibre, max].into_iter().flatten().collect::<Vec<_>>().join("  ·  ")).weak());
                ui.horizontal(|ui| {
                    for (n, k) in [("IPv4", "Adresse IPv4"), ("IPv6", "Adresse IPv6")] {
                        if e.info(k).is_empty() { continue; }
                        ui.label(RichText::new(n).small().weak());
                        copiable(ui, e.info(k), e.info(k));
                        ui.add_space(8.0);
                    }
                });
            });
            if ui.available_width() < 215.0 { return; }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let Some((recu, envoye, internet)) = f.trafic() else { return };
                let large = if ui.available_width() < 260.0 { 98.0 } else { 112.0 };
                let aide = if internet { tr("Trafic Internet en ce moment", "Internet traffic right now") } else { tr("Trafic en ce moment sur les ports câblés de la box, bornes Wi-Fi comprises", "Traffic right now on the router's cable ports, including access points") };
                for (ic, t, v) in [(ic::MONTE, tr("Envoi", "Upload"), envoye), (ic::DESCEND, tr("Réception", "Download"), recu)] {
                    ui.allocate_ui_with_layout(egui::vec2(large, 46.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_min_width(large);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| { ui.label(icone(ic, 13.0).color(accent())); ui.label(RichText::new(t).small().weak()); });
                        ui.label(RichText::new(outils::en_direct(v)).font(egui::FontId::new(17.0, gras()))).on_hover_text(aide);
                    });
                }
            });
        }));
    }

    /// Ce routeur dit-il l'état d'Internet ? Une borne seule ne le connaît pas.
    fn sait_internet(&self, i: usize) -> bool { let f = &self.fiches[i]; f.capacites().clients || est_box(&f.c.genre) || f.c.genre == "upnp" }

    /// Quatre cartes cliquables : appareils, Wi-Fi, pare-feu, et téléphone ou logiciel.
    fn tuiles(&mut self, ui: &mut egui::Ui, i: usize, vers: &mut Option<Page>) {
        let f = &self.fiches[i];
        let vide = Etat::default();
        let e = f.etat.as_ref().unwrap_or(&vide);
        let (id, k, sait) = (f.c.id.clone(), f.capacites(), self.sait_internet(i));
        let page = |o| Page::Routeur(id.clone(), o);
        let attente = if f.lu.is_some() || !(f.occupe || !k.clients && self.fiches.iter().any(|f| f.occupe)) { tr("Inconnu", "Unknown") } else { tr("Lecture…", "Reading…") };
        let (mut invite, mut qr) = (None, None);
        let tuile = |ui: &mut egui::Ui, ic: &str, t: &str, valeur: &str, c: Color32, suite: &mut dyn FnMut(&mut egui::Ui)| {
            carte_cliquable(ui, t, |ui| {
                ui.set_height(98.0);
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.spacing_mut().interact_size.y = 18.0;
                ui.horizontal(|ui| {
                    ui.label(icone(ic, 16.0).color(accent()));
                    ui.label(RichText::new(t).weak());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(icone(ic::OUVRIR, 10.0).weak()));
                });
                ui.add(egui::Label::new(RichText::new(valeur).font(egui::FontId::new(19.0, gras())).color(c)).truncate());
                suite(ui);
            }).clicked()
        };
        let ligne = |ui: &mut egui::Ui, t: String, c: Option<Color32>| { let t = RichText::new(t).small(); ui.add(egui::Label::new(match c { Some(c) => t.color(c), None => t.weak() }).truncate()); };
        // (réseaux Wi-Fi de toute la maison, routeurs qui les donnent)
        let mut reseaux: Vec<&str> = vec![];
        for r in self.fiches.iter().filter_map(|f| f.etat.as_ref()).flat_map(|e| &e.radios).filter(|r| r.active && !r.ssid.is_empty()) { if !reseaux.contains(&r.ssid.as_str()) { reseaux.push(&r.ssid); } }
        let bornes = self.fiches.iter().filter_map(|f| f.etat.as_ref()).filter(|e| e.radios.iter().any(|r| r.active)).count();
        // Le Wi-Fi se règle sur la box ; si elle n'en a pas, sur le premier routeur qui en a.
        let wifi = std::iter::once(i).chain(0..self.fiches.len()).find(|n| self.fiches[*n].etat.as_ref().is_some_and(|e| !e.radios.is_empty()));
        let etroit = ui.available_width() < 860.0;
        let mut dessiner = |ui: &mut egui::Ui, n: usize| match n {
            0 => {
                // Aucun routeur ne connaît tout le monde : sans la box, on additionne ce que chacun voit, sans compter deux fois.
                let (sans_fil, total) = if k.clients { let l = || e.clients.iter().filter(|c| c.actif); (l().filter(|c| c.lien.starts_with("Wi-Fi")).count(), l().count()) } else { self.vus_partout() };
                let lu = if k.clients { f.lu.is_some() || total > 0 } else { self.fiches.iter().any(|f| f.lu.is_some() || f.ancien) };
                let faibles = self.fiches.iter().filter_map(|f| f.etat.as_ref()).flat_map(|e| &e.clients).filter(|c| c.actif && c.signal.is_some_and(|s| s < -75)).count();
                if tuile(ui, ic::APPAREILS, tr("Appareils", "Devices"), &if !lu { attente.into() } else if total == 0 { tr("Aucun", "None").into() } else if k.clients { f!("{total} connecté{}" => "{total} connected{}", if langue::anglais() { "" } else { pluriel(total) }) } else { f!("{total} vu{}" => "{total} seen{}", if langue::anglais() { "" } else { pluriel(total) }) }, encre(255), &mut |ui| {
                    if !lu { let n = e.clients.len(); if n > 0 { ligne(ui, f!("{n} déjà vus sur ce réseau" => "{n} seen before on this network"), None); } }
                    else if k.clients { ligne(ui, f!("{sans_fil} en Wi-Fi sur la box, {} autres" => "{sans_fil} on the router's Wi-Fi, {} others", total - sans_fil), None); } else { ligne(ui, f!("{sans_fil} en Wi-Fi, {} autres, par tes routeurs" => "{sans_fil} on Wi-Fi, {} others, through your routers", total - sans_fil), None); }
                    if faibles > 0 { ligne(ui, f!("{faibles} avec un signal faible" => "{faibles} with a weak signal"), Some(orange())); }
                }) { *vers = Some(if k.clients { page(Onglet::Appareils) } else { Page::Carte }); }
            }
            1 => {
                let Some(w) = wifi else { if tuile(ui, ic::WIFI, "Wi-Fi", if f.lu.is_some() { tr("Aucun", "None") } else { attente }, encre(255), &mut |_| ()) { *vers = Some(Page::Decouverte); } return; };
                let (fw, ew) = (&self.fiches[w], self.fiches[w].etat.as_ref().unwrap_or(&vide));
                let nom = match reseaux.len() { 0 => tr("Éteint", "Off").to_string(), 1 => reseaux[0].into(), n => f!("{n} réseaux" => "{n} networks") };
                if tuile(ui, ic::WIFI, "Wi-Fi", &nom, if reseaux.is_empty() { orange() } else { encre(255) }, &mut |ui| {
                    ligne(ui, if reseaux.len() > 1 { reseaux.join(", ") } else if bornes > 1 { f!("donné par {bornes} routeurs" => "from {bornes} routers") } else { ew.radios.iter().filter(|r| r.active).map(|r| bande(&r.bande)).collect::<Vec<_>>().join(", ") }, None);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().button_padding = egui::vec2(8.0, 2.0);
                        if let Some(on) = ew.invite {
                            ui.label(RichText::new(tr("Invité", "Guest")).small().weak());
                            if bascule(ui, on, fw.libre()) { invite = Some((w, on)); }
                        }
                        let ouvrable = ew.radios.iter().find(|r| r.active && !r.ssid.is_empty() && r.cle.is_some());
                        if let Some(r) = ouvrable { ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if ui.add(egui::Button::new(icone(ic::QR, 14.0))).on_hover_text(tr("QR code pour rejoindre le Wi-Fi", "QR code to join the Wi-Fi")).clicked() { qr = Some((fw.c.id.clone(), pages::cle_qr(r))); }); }
                    });
                }) { *vers = Some(Page::Routeur(fw.c.id.clone(), Onglet::Wifi)); }
            }
            2 => {
                if !sait { if tuile(ui, ic::BOUCLIER, tr("Pare-feu", "Firewall"), tr("Sur la box", "On the main router"), encre(255), &mut |ui| ligne(ui, tr("Ajoute-la pour le voir.", "Add it to see this.").into(), None)) { *vers = Some(Page::Decouverte); } return; }
                let ports = e.regles.iter().filter(|r| r.active).count();
                let faible = e.parefeu.as_ref().is_some_and(|p| p.niveau4 == "Low");
                if tuile(ui, ic::BOUCLIER, tr("Pare-feu", "Firewall"), e.parefeu.as_ref().map_or(attente, niveau), if faible { orange() } else { encre(255) }, &mut |ui| {
                    ligne(ui, match ports { 0 => tr("Aucun port ouvert depuis Internet", "No port open from the Internet").into(), 1 => tr("1 port ouvert depuis Internet", "1 port open from the Internet").into(), n => f!("{n} ports ouverts depuis Internet" => "{n} ports open from the Internet") }, None);
                    let seuls = e.regles.iter().filter(|r| r.active && r.origine != "webui").count();
                    if seuls > 0 { ligne(ui, f!("dont {seuls} par des appareils (UPnP)" => "{seuls} of them by devices (UPnP)"), None); }
                }) { *vers = Some(page(if ports > 0 || e.parefeu.is_none() { Onglet::Ports } else { Onglet::Parefeu })); }
            }
            _ => if let Some(t) = &e.telephone {
                let manques: Vec<&Appel> = t.appels.iter().filter(|a| a.manque && age(&a.date).is_some_and(|n| n <= 1)).collect();
                let hors = t.lignes.iter().any(|l| !l.numero.is_empty() && !l.marche);
                if tuile(ui, ic::TELEPHONE, tr("Téléphone", "Telephone"), &if hors { tr("Ligne coupée", "Line down").into() } else { match manques.len() { 0 => tr("Rien de manqué", "Nothing missed").into(), n => f!("{n} manqué{}" => "{n} missed{}", if langue::anglais() { "" } else { pluriel(n) }) } }, if hors { rouge() } else if manques.is_empty() { encre(255) } else { orange() }, &mut |ui| {
                    ligne(ui, tr("depuis hier", "since yesterday").into(), None);
                    if let Some(a) = manques.first().copied().or(t.appels.first()) { ligne(ui, f!("Dernier : {}, {}" => "Last: {}, {}", if !a.nom.is_empty() { &a.nom } else if a.numero.is_empty() { tr("numéro masqué", "hidden number") } else { &a.numero }, a.date.split(' ').next_back().unwrap_or("")), None); }
                }) { *vers = Some(page(Onglet::Telephone)); }
            } else {
                let v = e.info("Logiciel");
                let neuve = e.maj.as_ref().map_or("", |m| m.nouvelle.as_str());
                if tuile(ui, ic::MAJ, tr("Logiciel", "Software"), if v.is_empty() { attente } else { v }, encre(255), &mut |ui| {
                    ligne(ui, e.info("Modèle").into(), None);
                    if !neuve.is_empty() { ligne(ui, f!("Version {neuve} disponible" => "Version {neuve} available"), Some(orange())); }
                    else if let Some(d) = e.maj.as_ref().map(|m| &m.derniere).filter(|d| !d.is_empty()) { ligne(ui, f!("Mis à jour le {}" => "Updated on {}", d.split(' ').next().unwrap_or("")), None); }
                }) { *vers = Some(page(if e.maj.is_some() { Onglet::Systeme } else { Onglet::Resume })); }
            },
        };
        if etroit { for l in [[0, 1], [2, 3]] { ui.columns(2, |c| for (n, u) in l.into_iter().zip(c) { dessiner(u, n); }); } }
        else { ui.columns(4, |c| for (n, u) in c.iter_mut().enumerate() { dessiner(u, n); }); }
        if let Some((w, on)) = invite {
            self.demander(Action::Invite(!on), if on { tr("Éteindre le Wi-Fi invité ?", "Turn off guest Wi-Fi?") } else { tr("Allumer le Wi-Fi invité ?", "Turn on guest Wi-Fi?") });
            if let Some(d) = &mut self.demande { d.fiche = w; }
        }
        if let Some((id, cle)) = qr { *vers = None; self.aller(Page::Routeur(id, Onglet::Wifi)); self.qr = Some(cle); }
    }

    /// Vrai si on vient de demander à voir les nouveaux appareils.
    fn a_savoir(&self, ui: &mut egui::Ui, boite: Option<usize>, vers: &mut Option<Page>) -> bool {
        let l = self.alertes(boite);
        // Rien de lu encore : on ne peut pas dire que tout va bien.
        if l.is_empty() && !self.fiches.iter().any(|f| f.lu.is_some()) { return false; }
        groupe(ui, tr("À savoir", "Good to know"), |ui| {
            if l.is_empty() { rangee(ui, ic::BIEN, tr("Tout va bien", "All good"), tr("Aucun problème vu sur tes routeurs.", "No problem seen on your routers."), |ui| point(ui, vert())); return false; }
            let id = egui::Id::unique("toutes les alertes");
            let tout = ui.data(|d| d.get_temp(id)).unwrap_or(false);
            const MAX: usize = 4;
            let mut neufs = false;
            for a in l.iter().take(if tout { usize::MAX } else { MAX }) {
                neufs |= carte_alerte(ui, a, vers) && matches!(a.vers, Page::Routeur(_, Onglet::Appareils));
            }
            if l.len() > MAX && ui.link(if tout { tr("Montrer moins", "Show less").into() } else { f!("Voir les {} autres" => "Show {} more", l.len() - MAX) }).clicked() { ui.data_mut(|d| d.insert_temp(id, !tout)); }
            neufs
        })
    }

    fn mes_routeurs(&mut self, ui: &mut egui::Ui, vers: &mut Option<Page>) {
        let places = groupe(ui, tr("Mes routeurs", "My routers"), |ui| {
            let mut places = vec![];
            for f in &self.fiches {
                let vide = Etat::default();
                let e = f.etat.as_ref().unwrap_or(&vide);
                let r = carte_cliquable(ui, &f.c.id, |ui| {
                    // De droite à gauche : la place qui reste va au nom.
                    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 40.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.set_height(40.0);
                        ui.label(icone(ic::OUVRIR, 11.0).weak());
                        let cote = |ui: &mut egui::Ui, large: f32, t: &str, v: &str| {
                            ui.allocate_ui_with_layout(egui::vec2(large, 38.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.set_min_size(egui::vec2(large, 38.0));
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(RichText::new(t).small().weak());
                                ui.add(egui::Label::new(if v.is_empty() { RichText::new("–").weak() } else { v.into() }).truncate()).on_hover_text(v);
                            });
                        };
                        let place = ui.available_width();
                        let depuis = e.infos.iter().find(|i| i.0.starts_with("Allumé")).map_or("", |i| i.1.as_str());
                        cote(ui, 92.0, tr("Allumé depuis", "Up for"), depuis);
                        let n = e.clients.iter().filter(|c| c.actif).count();
                        cote(ui, 72.0, tr("Appareils", "Devices"), &if f.lu.is_some() || n > 0 { n.to_string() } else { String::new() });
                        if place > 640.0 {
                            if e.radios.is_empty() {
                                let (b, t) = (e.prises.iter().filter(|p| p.branchee).count(), e.prises.len());
                                cote(ui, 190.0, tr("Ports branchés", "Ports in use"), &if t > 0 { format!("{b} / {t}") } else { String::new() });
                            } else {
                                let l: Vec<String> = e.radios.iter().map(|r| { let b = bande(&r.bande); if !r.active { f!("{b} : éteint" => "{b}: off") } else if r.canal == 0 { b } else { format!("{} ({b})", r.canal) } }).collect();
                                cote(ui, 190.0, tr("Canaux Wi-Fi", "Wi-Fi channels"), &l.join(", "));
                            }
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            logos::logo(ui, &f.c.genre, &f.c.nom);
                            ui.add_space(4.0);
                            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 38.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.set_min_height(38.0);
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.spacing_mut().interact_size.y = 18.0;
                                ui.add(egui::Label::new(titre(&f.c.nom)).truncate());
                                ui.horizontal(|ui| {
                                    let (c, t) = f.situation();
                                    point(ui, c);
                                    ui.label(RichText::new(t).small().weak());
                                    copiable(ui, RichText::new(&f.c.ip).small().weak(), &f.c.ip);
                                    let m = e.info("Modèle");
                                    if !m.is_empty() { ui.add(egui::Label::new(RichText::new(m).small().weak()).truncate()); }
                                });
                            });
                        });
                    });
                });
                if r.clicked() { *vers = Some(Page::Routeur(f.c.id.clone(), Onglet::Resume)); }
                if self.est_tenu(&f.c.id) { ui.painter().rect_stroke(r.rect, 6, egui::Stroke::new(1.5_f32, accent()), egui::StrokeKind::Inside); }
                places.push(r);
            }
            places
        });
        self.deplacer(ui.ctx(), "accueil", &places);
    }
}

fn carte_alerte(ui: &mut egui::Ui, a: &Alerte, vers: &mut Option<Page>) -> bool {
    // Teinte légère, comme les bandeaux d'information de Windows.
    let debut = ui.painter().add(egui::Shape::Noop);
    let haut = ui.cursor().top();
    let clic = rangee_coloree(ui, a.ic, a.c, &a.texte, &a.suite, |ui| ui.button(a.bouton).clicked());
    if clic { *vers = Some(a.vers.clone()); }
    let r = egui::Rect::from_min_max(egui::pos2(ui.min_rect().left(), haut), egui::pos2(ui.min_rect().right(), ui.min_rect().bottom()));
    ui.painter().set(debut, egui::Shape::rect_filled(r, 6, a.c.gamma_multiply(0.07)));
    clic
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jours() {
        assert_eq!([jour("01/01/1970 10:00"), jour("24/12/2026"), jour("29/02/2024 00:00"), jour(""), jour("40/12/2026")], [Some(0), Some(20811), Some(19782), None, None]);
        let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs() as i64;
        let d = |n: i64| livebox::date(&serde_json::Value::from(iso(t - n * 86400)));
        assert_eq!([age(&d(0)), age(&d(3))], [Some(0), Some(3)]);
    }
}
