//! Outils propres à certains routeurs : puissance et largeur du Wi-Fi, réseaux voisins, nom, voyants, horloge, normes Wi-Fi, prises, services, journal.
use super::*;

/// Puissance ou largeur, telle que le routeur l'écrit, en clair.
fn valeur(v: &str) -> String {
    match v {
        "" => "?".into(),
        "auto" | "0" | "Auto" | "-1" => tr("Automatique", "Automatic").into(),
        "max" => tr("Haute", "High").into(), "mid" => tr("Moyenne", "Medium").into(), "min" => tr("Basse", "Low").into(),
        // HE80 : Wi-Fi 6, 80 MHz.
        v => match v.find(|c: char| c.is_ascii_digit()) {
            Some(0) | None => v.into(),
            Some(i) => format!("{} MHz ({})", v[i..].trim_end_matches(['+', '-']), match &v[..i] { "HT" => "Wi-Fi 4", "VHT" => "Wi-Fi 5", "HE" => "Wi-Fi 6", "EHT" => "Wi-Fi 7", x => x }),
        },
    }
}

pub fn octets(n: u64) -> String {
    let (n, u) = if n >= 1 << 30 { (n as f64 / (1u64 << 30) as f64, tr("Go", "GB")) } else { (n as f64 / (1u64 << 20) as f64, tr("Mo", "MB")) };
    let t = format!("{n:.1} {u}");
    if langue::anglais() { t } else { t.replace('.', ",") }
}

/// Octets par seconde → débit en bits, comme sur les offres Internet.
pub fn en_direct(o: f64) -> String {
    let b = o * 8.0;
    let t = if b >= 1e9 { format!("{:.2} Gb/s", b / 1e9) } else if b >= 1e6 { format!("{:.1} Mb/s", b / 1e6) } else { format!("{:.0} kb/s", b / 1e3) };
    if langue::anglais() { t } else { t.replace('.', ",") }
}

/// Largeurs de colonnes qui remplissent toute la page : la place en trop est partagée selon `poids`.
pub fn etaler(ui: &egui::Ui, large: f32, min: &[f32], poids: &[f32]) -> Vec<f32> {
    let s = ui.spacing();
    let pris = min.iter().sum::<f32>() + s.item_spacing.x * (min.len() - 1) as f32 + s.scroll.allocated_width() + 1.0;
    let reste = (large - pris).max(0.0) / poids.iter().sum::<f32>();
    min.iter().zip(poids).map(|(m, p)| (m + reste * p).floor()).collect()
}

impl App {
    /// Réglages d'une radio que tous les routeurs n'ont pas.
    pub fn puissance_et_largeur(&mut self, ui: &mut egui::Ui, r: &Radio, libre: bool) {
        for (puissance, nom, actuel, l) in [(true, tr("Puissance", "Power"), &r.puissance, &r.puissances), (false, tr("Largeur", "Width"), &r.reglage_largeur, &r.largeurs)] {
            if l.is_empty() { continue; }
            // La Livebox compte en pour cent de sa puissance.
            let pourcent = self.fiches[self.courant()].c.genre == "livebox";
            // Un nombre seul : des dBm pour la puissance, des MHz pour la largeur.
            let clair = |v: &str| match v.parse::<i32>() { Ok(n) if n > 0 => format!("{n} {}", if !puissance { "MHz" } else if pourcent { "%" } else { "dBm" }), _ => valeur(v).replace("MHz", " MHz").replace("  ", " ") };
            let mut v = actuel.clone();
            ui.add_space(10.0);
            ui.label(RichText::new(nom).weak());
            ui.add_enabled_ui(libre, |ui| egui::ComboBox::from_id_salt((&r.id, puissance)).selected_text(clair(actuel)).show_ui(ui, |ui| for x in l { ui.selectable_value(&mut v, x.clone(), clair(x)); }));
            if v != *actuel {
                let t = clair(&v);
                if puissance { self.demander(Action::Puissance(r.id.clone(), v), f!("Régler la puissance du Wi-Fi {} sur « {t} » ? Moins de puissance réduit la portée. Courte coupure possible." => "Set the {} Wi-Fi power to \"{t}\"? Less power means less range. It may drop briefly.", r.bande)); }
                else { self.demander(Action::Largeur(r.id.clone(), v), f!("Régler la largeur du Wi-Fi {} sur « {t} » ? Plus large : plus rapide de près, mais plus d'interférences. Courte coupure." => "Set the {} Wi-Fi width to \"{t}\"? Wider is faster up close, with more interference. It will drop briefly.", r.bande)); }
            }
        }
    }

    /// Dans le résumé : normes Wi-Fi et prises réseau, avec leur débit en direct.
    pub fn materiel(&mut self, ui: &mut egui::Ui, e: &Etat) {
        if !self.capacites().local { return; }
        let faible = |t: &str| RichText::new(t).weak();
        let radios: Vec<(&Radio, Vec<&str>)> = e.radios.iter().map(|r| (r, normes(&r.normes))).filter(|x| !x.1.is_empty()).collect();
        if !e.radios.is_empty() {
            ui.add_space(12.0);
            carte(ui, |ui| {
                ui.label(titre(tr("Normes Wi-Fi", "Wi-Fi standards")));
                if radios.is_empty() { ui.label(faible(tr("Ce routeur ne dit pas quelles normes il accepte.", "This router does not say which standards it supports."))); return; }
                egui::Grid::new("normes").num_columns(4).spacing([28.0, 5.0]).show(ui, |ui| for (r, l) in &radios {
                    ui.label(champ(&r.bande.replace("GHz", " GHz").replace('.', if langue::anglais() { "." } else { "," })));
                    ui.strong(generation(l, &r.bande));
                    ui.label(faible(&format!("802.11 {}", l.join("/"))));
                    ui.label(faible(&if r.debit > 0 { f!("jusqu'à {}" => "up to {}", debit(r.debit)) } else { String::new() }));
                    ui.end_row();
                });
            });
        }
        let a_regler = self.carte_switch(ui, e);
        ui.add_space(8.0);
        carte(ui, |ui| {
            ui.label(titre(tr("Ports Ethernet", "Ethernet ports")));
            if e.prises.is_empty() { ui.label(faible(tr("Ce routeur ne donne pas le débit de ses ports.", "This router does not give the speed of its ports."))); return; }
            let i = self.courant();
            let f = &mut self.fiches[i];
            // Fenêtre à l'arrière-plan : le routeur n'est pas dérangé.
            if ui.input(|i| i.viewport().focused != Some(false)) || cfg!(debug_assertions) && std::env::var_os("RESEAU_GESTES").is_some() {
                f.suivre_debit();
                ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
            }
            if a_regler { self.ports_switch(ui, e); return; }
            let frais = f.debits.releve.as_ref().is_some_and(|r| r.0.elapsed() < f.rythme() * 3);
            let l = etaler(ui, ui.available_width(), &[80.0, 120.0, 90.0, 110.0, 110.0, 90.0, 90.0], &[1.0; 7]);
            egui::Grid::new("ports_ethernet").num_columns(7).spacing([ui.spacing().item_spacing.x, 5.0]).show(ui, |ui| {
                let case = |ui: &mut egui::Ui, i: usize, t: RichText| { ui.horizontal(|ui| { ui.set_min_width(l[i]); ui.label(t); }); };
                for (i, t) in ["Port", tr("Branché à", "Linked at"), tr("Débit max", "Max speed"), tr("Reçoit", "Receiving"), tr("Envoie", "Sending"), tr("Total reçu", "Total received"), tr("Total envoyé", "Total sent")].into_iter().enumerate() { case(ui, i, RichText::new(t).strong()); }
                ui.end_row();
                for p in &e.prises {
                    ui.horizontal(|ui| { ui.set_min_width(l[0]); point(ui, if p.branchee { vert() } else { encre(160) }); ui.label(&p.nom); });
                    case(ui, 1, if !p.branchee { faible(tr("rien de branché", "nothing plugged in")) } else if p.vitesse.is_empty() { tr("branché", "plugged in").into() } else { (&p.vitesse).into() });
                    case(ui, 2, if p.max > 0 { debit(p.max).into() } else { faible("–") });
                    let v = f.debits.vus.iter().find(|v| v.0 == p.nom).filter(|_| frais && p.branchee);
                    case(ui, 3, v.map_or(faible("–"), |v| en_direct(v.1).into()));
                    case(ui, 4, v.map_or(faible("–"), |v| en_direct(v.2).into()));
                    case(ui, 5, faible(&octets(p.recu)));
                    case(ui, 6, faible(&octets(p.envoye)));
                    ui.end_row();
                }
            });
            ui.label(faible(tr("Trafic vu du routeur, port par port. Les totaux repartent parfois de zéro.", "Traffic as seen by the router, port by port. Totals sometimes restart from zero.")));
        });
    }

    /// Réseaux Wi-Fi autour du routeur, cherchés sur demande.
    pub fn voisins(&mut self, ui: &mut egui::Ui, e: &Etat, libre: bool) {
        if !self.capacites().voisins { return; }
        carte(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(titre(tr("Réseaux Wi-Fi voisins", "Nearby Wi-Fi networks")));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if action(ui, libre, tr("Chercher…", "Search…")).clicked() {
                    let bbox = self.fiches[self.courant()].c.genre == "bbox";
                    self.demander(Action::Voisins, if bbox { tr("Chercher les réseaux Wi-Fi voisins ? Le Wi-Fi peut se couper jusqu'à deux minutes.", "Look for nearby Wi-Fi networks? The Wi-Fi may drop for up to two minutes.") } else { tr("Chercher les réseaux Wi-Fi voisins ? Le Wi-Fi peut ralentir ou se couper quelques secondes.", "Look for nearby Wi-Fi networks? The Wi-Fi may slow down or drop for a few seconds.") });
                });
            });
            if e.voisins.is_empty() { ui.label(RichText::new(tr("Pour voir quels canaux sont déjà pris autour de toi.", "To see which channels are already used around you.")).weak()); return; }
            if e.voisins.iter().any(|v| v.bande == 2) { ui.label(f!("Canal 2,4 GHz le moins encombré : {}" => "Least crowded 2.4 GHz channel: {}", canal_calme(&e.voisins))); }
            egui::Grid::new("voisins").num_columns(4).spacing([28.0, 4.0]).show(ui, |ui| {
                for t in [tr("Réseau", "Network"), tr("Bande", "Band"), tr("Canal", "Channel"), "Signal"] { ui.strong(t); }
                ui.end_row();
                for v in &e.voisins {
                    ui.label(format!("{}{}", if v.nom.is_empty() { tr("(nom caché)", "(hidden name)") } else { &v.nom }, if v.protege { "" } else { tr("  (ouvert)", "  (open)") }));
                    ui.label(if v.bande == 2 { tr("2,4 GHz", "2.4 GHz").into() } else { format!("{} GHz", v.bande) });
                    ui.label(v.canal.to_string());
                    ui.label(format!("{} dBm", v.signal));
                    ui.end_row();
                }
            });
        });
    }

    pub fn a_des_outils(&self, e: &Etat) -> bool { let k = self.capacites(); k.nommer || k.journal || k.reconnecter || e.voyants.is_some() || !e.services.is_empty() }

    pub fn outils(&mut self, ui: &mut egui::Ui, e: &Etat, libre: bool) {
        let k = self.capacites();
        let droite = || egui::Layout::right_to_left(egui::Align::Center);
        if k.nommer || k.reconnecter || e.voyants.is_some() || e.decalage.is_some() {
            carte(ui, |ui| {
                ui.label(titre(tr("Routeur", "Router")));
                if k.nommer {
                    let nom = e.infos.iter().find(|i| i.0 == "Nom").map(|i| i.1.clone()).unwrap_or_default();
                    let id = self.fiches[self.courant()].c.id.clone();
                    if self.avance.nom.as_ref().is_none_or(|n| n.0 != id) { self.avance.nom = Some((id, nom.clone())); }
                    let Some((_, saisi)) = &mut self.avance.nom else { return };
                    let mut change = None;
                    ui.horizontal(|ui| {
                        ui.label(tr("Nom", "Name"));
                        ui.add(champ_texte(saisi).desired_width(220.0));
                        let n = saisi.trim().to_string();
                        if ui.add_enabled(libre && !n.is_empty() && n != nom && n.len() <= 32, egui::Button::new(tr("Changer…", "Change…"))).clicked() { change = Some(n); }
                    });
                    if let Some(n) = change { self.demander(Action::NommerRouteur(n.clone()), f!("Appeler ce routeur « {n} » ? Le nom du Wi-Fi ne change pas." => "Call this router \"{n}\"? The Wi-Fi name does not change.")); }
                }
                if let Some(on) = e.voyants { ui.horizontal(|ui| {
                    ui.label(tr("Voyants allumés", "Lights on"));
                    if bascule(ui, on, libre) { self.demander(Action::Voyants(!on), if on { tr("Éteindre les voyants du routeur ? Il continue de marcher normalement.", "Turn off the router's lights? It keeps working normally.") } else { tr("Rallumer les voyants du routeur ?", "Turn the router's lights back on?") }); }
                }); }
                if let Some(d) = e.decalage { ui.horizontal(|ui| {
                    ui.label(tr("Horloge", "Clock"));
                    if d.abs() <= 5 { point(ui, vert()); ui.label(tr("à la même heure que ce PC", "same time as this PC")); return; }
                    point(ui, orange());
                    ui.label(f!("{} de {} min sur ce PC" => "{} this PC by {} min", if d > 0 { tr("en avance", "ahead of") } else { tr("en retard", "behind") }, d.abs()));
                    let Some((zone, regle)) = fuseau() else { return };
                    if action(ui, libre, f!("Mettre le fuseau {zone}…" => "Set time zone {zone}…")).clicked() { self.demander(Action::Fuseau(zone.into(), regle.into()), f!("Régler le fuseau horaire du routeur sur {zone} ? Ses tâches planifiées suivront la nouvelle heure." => "Set the router's time zone to {zone}? Its scheduled tasks will follow the new time.")); }
                }); }
                if k.reconnecter { ui.horizontal(|ui| {
                    ui.label(tr("Connexion Internet", "Internet connection"));
                    if action(ui, libre, tr("Couper et relancer…", "Drop and restart…")).clicked() { self.demander(Action::Reconnecter, tr("Relancer la connexion Internet ? Toute la maison sera coupée jusqu'à une minute.", "Restart the Internet connection? The whole home will be offline for up to a minute.")); }
                }); }
            });
        }
        if !e.services.is_empty() {
            carte(ui, |ui| {
                ui.label(titre("Services"));
                ui.label(RichText::new(tr("Programmes du routeur, sauf ceux indispensables à son fonctionnement.", "Programs on the router, except those it needs to work.")).weak());
                for s in &e.services {
                    ui.horizontal(|ui| {
                        point(ui, if s.marche { vert() } else { encre(160) });
                        ui.label(&s.nom);
                        ui.label(RichText::new(if s.marche { tr("en marche", "running") } else { tr("à l'arrêt ou terminé", "stopped or finished") }).weak());
                        if !s.auto { ui.label(RichText::new(tr("pas lancé au démarrage", "not started at boot")).weak()); }
                        ui.with_layout(droite(), |ui| {
                            // Sans dnsmasq, plus d'adresses ni de noms de sites : il se relance, mais ne s'arrête pas.
                            let actions: &[(&str, &str)] = if s.marche && s.nom == "dnsmasq" { &[("restart", tr("Relancer", "Restart"))] } else if s.marche { &[("stop", tr("Arrêter", "Stop")), ("restart", tr("Relancer", "Restart"))] } else { &[("start", tr("Démarrer", "Start"))] };
                            for (quoi, t) in actions {
                                if ui.add_enabled(libre, egui::Button::new(*t).small()).clicked() {
                                    self.demander(Action::Service(s.nom.clone(), (*quoi).into()), match *quoi {
                                        "stop" => f!("Arrêter « {} » ? Ce qu'il fait sur le routeur ne marchera plus. Il {} au prochain démarrage." => "Stop \"{}\"? What it does on the router will no longer work. It {} at the next start.", s.nom, if s.auto { tr("reviendra", "will come back") } else { tr("ne reviendra pas", "will not come back") }),
                                        "start" => f!("Démarrer « {} » ?" => "Start \"{}\"?", s.nom),
                                        _ => f!("Relancer « {} » ? Il s'arrête quelques secondes." => "Restart \"{}\"? It stops for a few seconds.", s.nom),
                                    });
                                }
                            }
                        });
                    });
                }
            });
        }
        if k.journal {
            carte(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(titre(tr("Journal du routeur", "Router log")));
                    ui.with_layout(droite(), |ui| {
                        if action(ui, libre, if e.journal.is_empty() { tr("Lire", "Read") } else { tr("Relire", "Read again") }).clicked() { let i = self.courant(); self.fiches[i].envoyer(Cmd::Agir(Action::Journal)); }
                        if !e.journal.is_empty() { let b = ui.button(tr("Copier", "Copy")); if b.clicked() { copier(ui, b.rect, &e.journal.join("\n")); } }
                    });
                });
                if e.journal.is_empty() { ui.label(RichText::new(tr("Les 300 derniers messages, le plus récent en haut.", "The last 300 messages, most recent first.")).weak()); return; }
                let haut = ui.text_style_height(&egui::TextStyle::Monospace);
                egui::ScrollArea::both().id_salt("journal du routeur").max_height(320.0).min_scrolled_height(320.0).auto_shrink([false, true]).show_rows(ui, haut, e.journal.len(), |ui, l| for t in &e.journal[l] { ui.add(egui::Label::new(RichText::new(t).monospace()).extend()); });
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valeurs_en_clair() { assert_eq!([valeur("HE80"), valeur("VHT80+80"), valeur("max"), valeur("0"), valeur("HT40+")], ["80 MHz (Wi-Fi 6)", "80+80 MHz (Wi-Fi 5)", "Haute", "Automatique", "40 MHz (Wi-Fi 4)"]); }
}
