//! Réglages simples que chaque routeur annonce lui-même, mise à jour de son logiciel, ouvertures IPv6 et informations complètes.
//! Un pilote donne un identifiant et une valeur ; les textes et le dessin sont ici, une seule fois pour tous.
use super::*;

pub struct Texte { pub nom: &'static str, pub aide: &'static str, /** Ce que fait l'allumage, le changement ou le bouton. */ pub oui: &'static str, /** Ce que fait l'extinction. */ pub non: &'static str, pub page: Onglet }

/// `id` peut porter une cible après « : ».
pub fn fiche(id: &str) -> Texte {
    let t = |nom, aide, oui, non, page| Texte { nom, aide, oui, non, page };
    match id.split(':').next().unwrap_or("") {
        "wps" => t(tr("Associer un appareil (WPS)", "Pair a device (WPS)"), tr("Pour un appareil qui a un bouton WPS : le Wi-Fi l'accepte sans mot de passe pendant deux minutes.", "For a device with a WPS button: the Wi-Fi lets it in without a password for two minutes."),
            tr("Ouvrir l'association WPS pendant deux minutes ? Appuie ensuite sur le bouton WPS de l'appareil. Pendant ce temps, n'importe qui à portée peut se connecter.", "Open WPS pairing for two minutes? Then press the WPS button on the device. Meanwhile, anyone within range can connect."), "", Onglet::Wifi),
        "chiffrement" => t(tr("Sécurité", "Security"), "", tr("Les appareils de ce Wi-Fi seront coupés un instant. Les plus anciens n'acceptent pas toujours le WPA3.", "Devices on this Wi-Fi will drop for a moment. Older ones do not always accept WPA3."), "", Onglet::Wifi),
        "isolation" => t(tr("Isoler les appareils", "Isolate devices"), tr("Les appareils de ce Wi-Fi ne se voient plus entre eux.", "Devices on this Wi-Fi no longer see each other."),
            tr("Les appareils de ce Wi-Fi ne pourront plus se parler : adieu l'imprimante, la télé ou les enceintes depuis le téléphone.", "Devices on this Wi-Fi will no longer reach each other: no more printer, TV or speakers from the phone."), tr("Les appareils de ce Wi-Fi pourront de nouveau se parler.", "Devices on this Wi-Fi will be able to reach each other again."), Onglet::Wifi),
        "itinerance" => t(tr("Aide au changement de borne", "Roaming help"), tr("Indique aux appareils les autres bornes du même Wi-Fi (802.11k et 802.11v).", "Tells devices about the other access points of the same Wi-Fi (802.11k and 802.11v)."),
            tr("Le Wi-Fi sera coupé quelques secondes.", "The Wi-Fi will drop for a few seconds."), tr("Le Wi-Fi sera coupé quelques secondes.", "The Wi-Fi will drop for a few seconds."), Onglet::Wifi),
        "pays" => t(tr("Pays du Wi-Fi", "Wi-Fi country"), tr("Fixe les canaux et la puissance permis par la loi.", "Sets the channels and power allowed by law."), tr("Choisis le pays où se trouve le routeur. Le Wi-Fi sera coupé un instant.", "Choose the country where the router is. The Wi-Fi will drop for a moment."), "", Onglet::Wifi),
        "acces_distant" => t(tr("Accès à distance", "Remote access"), tr("La page de réglage de la box est ouverte depuis Internet.", "The router's settings page is open from the Internet."), "", tr("La box ne sera plus réglable que depuis la maison.", "The router will only be manageable from home."), Onglet::Parefeu),
        "acceleration" => t(tr("Accélération du trafic", "Traffic acceleration"), tr("Décharge le processeur du routeur. Incompatible avec certains outils de priorité (SQM).", "Takes load off the router's CPU. Not compatible with some priority tools (SQM)."),
            tr("Internet peut se couper une seconde.", "Internet may drop for a second."), tr("Internet peut se couper une seconde.", "Internet may drop for a second."), Onglet::Parefeu),
        "dns" => t(tr("Serveurs DNS", "DNS servers"), tr("Adresses IP séparées par une espace. Vide : ceux du fournisseur d'accès.", "IP addresses separated by a space. Empty: those of the Internet provider."), tr("Une mauvaise adresse empêche toute la maison d'ouvrir les sites.", "A wrong address stops the whole home from opening websites."), "", Onglet::Parefeu),
        "qos" => t(tr("Partage du débit (QoS)", "Bandwidth sharing (QoS)"), tr("Le routeur répartit Internet entre les appareils.", "The router shares Internet between devices."), tr("Le débit maximal peut baisser un peu.", "The top speed may drop a little."), tr("Chaque appareil prendra ce qu'il peut.", "Each device will take what it can."), Onglet::Parefeu),
        "qos_mode" => t(tr("Priorité", "Priority"), "", tr("Les autres usages passeront après.", "Other uses will come second."), "", Onglet::Parefeu),
        "sauvegarde_auto" => t(tr("Sauvegarde automatique", "Automatic backup"), tr("La box envoie elle-même une copie de ses réglages à l'opérateur.", "The router sends a copy of its settings to the provider by itself."),
            tr("La box enverra ses réglages à l'opérateur à chaque changement.", "The router will send its settings to the provider after each change."), tr("La copie actuelle ne suivra plus les changements.", "The current copy will no longer follow changes."), Onglet::Systeme),
        "restaurer" => t(tr("Restaurer les réglages…", "Restore the settings…"), tr("Remet les réglages de la dernière sauvegarde.", "Puts back the settings of the last backup."),
            tr("Remettre les réglages de la dernière sauvegarde ? Tout ce qui a changé depuis sera perdu, et la box redémarre : Internet, télévision et téléphone coupés plusieurs minutes. Vérifie que personne ne téléphone.", "Put back the settings of the last backup? Everything changed since will be lost, and the router restarts: Internet, television and telephone down for several minutes. Check that nobody is on the phone."), "", Onglet::Systeme),
        "sauvegarde_pc" => t(tr("Sauvegarder sur ce PC…", "Back up to this PC…"), tr("Copie des réglages du routeur, dans Téléchargements. À garder avant une mise à jour.", "Copy of the router's settings, in Downloads. Worth keeping before an update."),
            tr("Enregistrer une copie des réglages dans Téléchargements ? Le fichier contient les mots de passe du Wi-Fi : garde-le pour toi.", "Save a copy of the settings to Downloads? The file holds the Wi-Fi passwords: keep it to yourself."), "", Onglet::Systeme),
        "journal_pc" => t(tr("Enregistrer le journal…", "Save the log…"), tr("Journal complet du routeur, dans Téléchargements.", "The router's full log, in Downloads."), tr("Enregistrer le journal du routeur dans Téléchargements ?", "Save the router's log to Downloads?"), "", Onglet::Systeme),
        "ntp" => t(tr("Horloge réglée par Internet", "Clock set from the Internet"), "", tr("Le routeur se mettra seul à l'heure.", "The router will set its own clock."), tr("L'heure du routeur dérivera, et avec elle ses tâches planifiées.", "The router's clock will drift, and its scheduled tasks with it."), Onglet::Systeme),
        "ecran_cle" => t(tr("Mot de passe du Wi-Fi sur l'écran", "Wi-Fi password on the screen"), tr("L'écran de la box peut montrer le mot de passe du Wi-Fi.", "The router's screen can show the Wi-Fi password."), tr("Toute personne devant la box pourra le lire.", "Anyone in front of the router will be able to read it."), tr("Il restera visible dans l'app.", "It will still be visible in the app."), Onglet::Systeme),
        "voyant_orange" => t(tr("Voyant orange", "Orange light"), "", "", "", Onglet::Systeme),
        "voyant_blanc" => t(tr("Voyant blanc", "White light"), "", "", "", Onglet::Systeme),
        _ => t(tr("Réglage", "Setting"), "", "", "", Onglet::Systeme),
    }
}

/// Valeur d'un choix, telle que le routeur l'écrit, en clair.
fn clair(id: &str, v: &str) -> String {
    match id.split(':').next().unwrap_or("") {
        "chiffrement" => match v {
            "psk2" | "psk2+ccmp" | "WPA2-Personal" => "WPA2".into(),
            "sae-mixed" | "WPA2-WPA3-Personal" => tr("WPA2 et WPA3", "WPA2 and WPA3").into(),
            "sae" | "WPA3-Personal" => "WPA3".into(),
            "psk-mixed" | "WPA-WPA2-Personal" => tr("WPA et WPA2 (ancien)", "WPA and WPA2 (old)").into(),
            "WPA-Personal" | "psk" => tr("WPA (ancien)", "WPA (old)").into(),
            v => v.into(),
        },
        "qos_mode" => match v { "3" => tr("Automatique", "Automatic"), "4" => tr("Jeux", "Games"), "5" => tr("Pages web", "Web pages"), "6" => tr("Vidéo", "Video"), v => return v.into() }.into(),
        "voyant_orange" | "voyant_blanc" => if v == "0" { tr("Éteint", "Off").into() } else { format!("{v} %") },
        _ => v.into(),
    }
}

/// Ce routeur a-t-il des réglages simples pour cette page ?
pub fn present(e: &Etat, page: Onglet) -> bool { e.reglages.iter().any(|r| fiche(&r.id).page == page) }

/// Icône d'un réglage simple.
fn icone_de(id: &str) -> &'static str {
    match id.split(':').next().unwrap_or("") {
        "wps" => ic::LIEN, "chiffrement" | "isolation" | "ecran_cle" => ic::CADENAS, "itinerance" => ic::WIFI, "pays" | "acces_distant" | "dns" => ic::MONDE, "ntp" => ic::HORLOGE,
        "sauvegarde_auto" | "sauvegarde_pc" => ic::SAUVER, "restaurer" => ic::REPRENDRE, "journal_pc" => ic::JOURNAL, "voyant_orange" | "voyant_blanc" => ic::LUMIERE, "acceleration" | "qos" | "qos_mode" => ic::ANALYSE, _ => ic::REGLAGES,
    }
}

impl App {
    /// Réglages simples de cette page, une ligne chacun. Rien si le routeur n'en annonce pas.
    pub fn reglages_simples(&mut self, ui: &mut egui::Ui, e: &Etat, page: Onglet) {
        let libre = self.fiches[self.courant()].libre();
        {
            for r in e.reglages.iter().filter(|r| fiche(&r.id).page == page) {
                let t = fiche(&r.id);
                let nom = if r.sur.is_empty() { t.nom.trim_end_matches('…').to_string() } else { format!("{} ({})", t.nom, accueil::bande(&champ(&r.sur))) };
                let mut demande: Option<(Valeur, String)> = None;
                ui.push_id(&r.id, |ui| {
                    rangee(ui, icone_de(&r.id), &nom, t.aide, |ui| match &r.valeur {
                        Valeur::Oui(on) => if bascule(ui, *on, libre) {
                            demande = Some((Valeur::Oui(!on), if *on { f!("Désactiver « {nom} » ? {}" => "Turn off \"{nom}\"? {}", t.non) } else { f!("Activer « {nom} » ? {}" => "Turn on \"{nom}\"? {}", t.oui) }));
                        },
                        Valeur::Choix(actuel, l) => {
                            let mut v = actuel.clone();
                            ui.add_enabled_ui(libre, |ui| egui::ComboBox::from_id_salt(&r.id).width(170.0).selected_text(clair(&r.id, actuel)).show_ui(ui, |ui| for x in l { ui.selectable_value(&mut v, x.clone(), clair(&r.id, x)); }));
                            if v != *actuel { let c = clair(&r.id, &v); demande = Some((Valeur::Choix(v, l.clone()), f!("{nom} : passer à « {c} » ? {}" => "{nom}: switch to \"{c}\"? {}", t.oui))); }
                        }
                        Valeur::Texte(actuel) => {
                            let cle = (self.fiches[self.courant()].c.id.clone(), r.id.clone());
                            let saisi = self.saisies.entry(cle.clone()).or_insert_with(|| actuel.clone());
                            let change = saisi.trim() != actuel;
                            let n = saisi.trim().to_string();
                            if action(ui, libre && change, tr("Changer…", "Change…")).clicked() { demande = Some((Valeur::Texte(n.clone()), f!("{nom} : mettre « {n} » ? {}" => "{nom}: set \"{n}\"? {}", t.oui))); }
                            let Some(saisi) = self.saisies.get_mut(&cle) else { return };
                            let b = ui.add(champ_texte(saisi).desired_width(190.0));
                            if !b.has_focus() && !change { saisi.clone_from(actuel); }
                        }
                        Valeur::Bouton => if action(ui, libre, t.nom).clicked() { demande = Some((Valeur::Bouton, t.oui.into())); },
                    });
                });
                if let Some((v, q)) = demande { self.demander(Action::Regler(r.id.clone(), v), q.trim().to_string()); }
            }
        }
    }

    /// Logiciel du routeur : version, dates, recherche et installation d'une mise à jour.
    pub fn maj_routeur(&mut self, ui: &mut egui::Ui, e: &Etat) {
        let Some(m) = &e.maj else { return };
        let f = &self.fiches[self.courant()];
        let (libre, repos, nom, telephone) = (f.libre(), f.repos(), f.c.nom.clone(), est_box(&f.c.genre));
        carte(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(titre(tr("Mise à jour du routeur", "Router update")));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if m.directe {
                        let b = ui.add_enabled(repos, egui::Button::new(tr("Chercher et installer…", "Search and install…"))).on_disabled_hover_text(tr("Attends la fin de la lecture en cours", "Wait for the current read to finish"));
                        if b.clicked() { self.demander(Action::MettreAJour(String::new()), f!("Demander à « {nom} » de chercher une mise à jour ? Si elle en trouve une, elle l'installe tout de suite et redémarre : Internet, télévision et téléphone coupés plusieurs minutes. Vérifie que personne ne téléphone, et ne la débranche pas pendant ce temps."
                            => "Ask \"{nom}\" to look for an update? If it finds one, it installs it right away and restarts: Internet, television and telephone down for several minutes. Check that nobody is on the phone, and do not unplug it meanwhile.")); }
                        return;
                    }
                    if !m.nouvelle.is_empty() && ui.add_enabled(repos, principal(&f!("Installer {}…" => "Install {}…", m.nouvelle))).clicked() {
                        let coupe = if telephone { tr("Internet, télévision et téléphone seront coupés plusieurs minutes. Vérifie que personne ne téléphone.", "Internet, television and telephone will be down for several minutes. Check that nobody is on the phone.") } else if e.principal { tr("Internet et le Wi-Fi seront coupés 5 à 10 minutes pour toute la maison.", "Internet and Wi-Fi will be down for 5 to 10 minutes for the whole home.") } else { tr("Son Wi-Fi sera coupé 5 à 10 minutes.", "Its Wi-Fi will be down for 5 to 10 minutes.") };
                        self.demander(Action::MettreAJour(m.nouvelle.clone()), f!("Installer la version {} sur « {nom} » ? Il redémarre tout seul. {coupe} Ne le débranche surtout pas : il pourrait ne plus démarrer. Fais d'abord une sauvegarde de ses réglages." => "Install version {} on \"{nom}\"? It restarts by itself. {coupe} Do not unplug it: it might not start again. Back up its settings first.", m.nouvelle));
                    }
                    if action(ui, libre, tr("Chercher", "Check")).clicked() { let i = self.courant(); self.fiches[i].envoyer(Cmd::Agir(Action::ChercherMaj)); }
                });
            });
            egui::Grid::new("maj du routeur").num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
                let mut ligne = |k: &str, v: String| { ui.label(RichText::new(k).weak()); ui.label(v); ui.end_row(); };
                ligne(tr("Version installée", "Installed version"), m.version.clone());
                if !m.derniere.is_empty() { ligne(tr("Dernière mise à jour", "Last update"), m.derniere.clone()); }
                if !m.nouvelle.is_empty() { ligne(tr("Nouvelle version", "New version"), m.nouvelle.clone()); }
            });
            if m.directe { ui.label(RichText::new(tr("La box se met aussi à jour toute seule. Elle ne sait pas chercher sans installer.", "The router also updates itself. It cannot search without installing.")).weak()); }
            if !m.autre.is_empty() { ui.label(RichText::new(f!("La version {} existe aussi. Ce changement de famille est plus risqué : il se fait depuis la page web du routeur." => "Version {} also exists. That change of release series is riskier: do it from the router's web page.", m.autre)).weak()); }
            if !m.notes.is_empty() { egui::CollapsingHeader::new(tr("Ce qui change", "What changes")).show(ui, |ui| ui.label(&m.notes)); }
        });
    }

    /// Tout ce que le routeur dit d'autre, fermé au départ : le résumé reste court.
    pub fn toutes_les_infos(&mut self, ui: &mut egui::Ui, e: &Etat) {
        if e.plus.is_empty() { return; }
        groupe(ui, "", |ui| carte(ui, |ui| egui::CollapsingHeader::new(titre(tr("Toutes les informations", "All information"))).id_salt("toutes les infos").show_unindented(ui, |ui| {
            let deux = ui.available_width() > 860.0 && e.plus.len() > 6;
            let moitie = if deux { e.plus.len().div_ceil(2) } else { e.plus.len() };
            ui.columns(if deux { 2 } else { 1 }, |c| for (i, l) in e.plus.chunks(moitie).enumerate() {
                egui::Grid::new(("plus", i)).num_columns(2).spacing([20.0, 4.0]).show(&mut c[i], |ui| for (k, v) in l {
                    ui.label(RichText::new(champ(k)).weak());
                    let t = champ(v);
                    copiable(ui, &t, &t);
                    ui.end_row();
                });
            });
        })));
    }

    /// Ouvertures IPv6, sous les ports : chaque appareil a sa propre adresse, il n'y a rien à rediriger.
    pub fn ouvertures(&mut self, ui: &mut egui::Ui, e: &Etat, libre: bool) {
        let Some(l) = &e.ouvertures else { return };
        carte(ui, |ui| egui::CollapsingHeader::new(f!("Ouvertures IPv6 ({})" => "IPv6 openings ({})", l.len())).id_salt("ouvertures").show_unindented(ui, |ui| {
            ui.label(RichText::new(tr("Laisse Internet joindre un port d'un appareil par son adresse IPv6.", "Lets the Internet reach a device's port through its IPv6 address.")).weak());
            for o in l { ui.horizontal(|ui| {
                point(ui, if o.active { vert() } else { encre(160) });
                ui.label(&o.nom);
                ui.label(RichText::new(format!("{} {}", o.proto, o.port)).weak());
                copiable(ui, &o.ip, &o.ip);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if ui.add_enabled(libre, egui::Button::new(tr("Fermer", "Close")).small()).clicked() {
                    self.demander(Action::SupprimerOuverture(o.clone()), f!("Fermer le port IPv6 {} vers {} ?" => "Close IPv6 port {} to {}?", o.port, o.ip));
                });
            }); }
            let mut ajouter = None;
            ui.horizontal(|ui| {
                let o = &mut self.ouverture;
                if o.proto.is_empty() { o.proto = "TCP".into(); }
                ui.add(champ_texte(&mut o.nom).hint_text(tr("Nom", "Name")).desired_width(130.0));
                egui::ComboBox::from_id_salt("proto6").width(85.0).selected_text(&o.proto).show_ui(ui, |ui| for p in ["TCP", "UDP", "TCP,UDP"] { ui.selectable_value(&mut o.proto, p.into(), p); });
                ui.add(champ_texte(&mut o.port).hint_text("Port").desired_width(90.0));
                ui.add(champ_texte(&mut o.ip).hint_text(tr("Adresse IPv6 de l'appareil", "Device's IPv6 address")).desired_width(250.0));
                let x = verifier_ouverture(o, l);
                let b = ui.add_enabled(libre && x.is_none(), egui::Button::new(tr("Ajouter…", "Add…")));
                if b.clicked() { ajouter = Some(o.clone()); }
                if let Some(x) = x { b.on_disabled_hover_text(x); }
            });
            if let Some(o) = ajouter { self.demander(Action::AjouterOuverture(o.clone()), f!("Laisser tout Internet joindre {} sur le port {} ({}) ?" => "Let the whole Internet reach {} on port {} ({})?", o.ip, o.port, o.proto)); }
        }));
    }
}

/// Message d'erreur si l'ouverture n'est pas valable.
fn verifier_ouverture(o: &Ouverture, l: &[Ouverture]) -> Option<&'static str> {
    if o.nom.trim().is_empty() { return Some(tr("Donne un nom à l'ouverture", "Give the opening a name")); }
    if l.iter().any(|x| x.nom.eq_ignore_ascii_case(o.nom.trim())) { return Some(tr("Ce nom est déjà pris", "This name is already taken")); }
    if ports(&o.port).is_none() { return Some(tr("Port invalide (ex. 8080 ou 5000-5010)", "Invalid port (e.g. 8080 or 5000-5010)")); }
    // Une adresse locale (fe80, fd…) n'est pas joignable depuis Internet.
    (!o.ip.trim().parse::<std::net::Ipv6Addr>().is_ok_and(|i| i.segments()[0] & 0xe000 == 0x2000)).then_some(tr("Il faut l'adresse IPv6 publique de l'appareil : elle commence par 2 ou 3", "This needs the device's public IPv6 address: it starts with 2 or 3"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn textes_et_ouvertures() {
        for id in ["wps", "chiffrement:x", "isolation:x", "itinerance:x", "pays", "acces_distant", "acceleration", "dns", "qos", "qos_mode", "sauvegarde_auto", "restaurer", "sauvegarde_pc", "journal_pc", "ntp", "ecran_cle", "voyant_orange", "voyant_blanc"] { assert_ne!(fiche(id).nom, "Réglage", "{id}"); }
        let o = |port: &str, ip: &str| verifier_ouverture(&Ouverture { nom: "web".into(), port: port.into(), ip: ip.into(), ..Default::default() }, &[]).is_none();
        assert!(o("443", "2001:db8::5") && !o("443", "fe80::1") && !o("443", "192.168.1.5") && !o("0", "2001:db8::5"));
    }
}
