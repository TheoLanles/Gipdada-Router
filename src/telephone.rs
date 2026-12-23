//! Onglet Téléphone : lignes et derniers appels. Lecture seule, aucune commande n'existe ici : ni appeler, ni faire sonner, ni effacer.
use super::*;

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Tri { #[default] Tous, Manques, Recus, Passes }

/// « 0612345678 » ou « +33612345678 » → « 06 12 34 56 78 ». Les autres numéros restent tels quels.
fn lisible(n: &str) -> String {
    let c = n.strip_prefix("+33").map_or(n.to_string(), |x| format!("0{x}"));
    if c.len() != 10 || !c.starts_with('0') || !c.bytes().all(|b| b.is_ascii_digit()) { return n.into(); }
    (0..5).map(|i| &c[i * 2..i * 2 + 2]).collect::<Vec<_>>().join(" ")
}

fn temps(s: i64) -> String {
    match s { s if s >= 3600 => format!("{} h {:02} min", s / 3600, s % 3600 / 60), s if s >= 60 => format!("{} min {:02} s", s / 60, s % 60), s => format!("{s} s") }
}

fn sens(a: &Appel) -> (&'static str, Color32) {
    if a.manque { (tr("Manqué", "Missed"), rouge()) } else if a.entrant { (tr("Reçu", "Received"), vert()) } else { (tr("Passé", "Made"), encre(160)) }
}

impl App {
    pub fn page_telephone(&mut self, ui: &mut egui::Ui, t: &Telephone) {
        ui.label(RichText::new(tr("Lecture seule : l'application ne peut ni appeler, ni faire sonner, ni effacer un appel. La liste n'est pas enregistrée sur ce PC.", "Read-only: the application cannot call, ring or delete a call. The list is not saved on this PC.")).weak());
        if !t.lignes.is_empty() {
            carte(ui, |ui| egui::Grid::new("lignes").num_columns(3).spacing([28.0, 5.0]).show(ui, |ui| for l in &t.lignes {
                ui.horizontal(|ui| { point(ui, if l.marche { vert() } else { encre(160) }); ui.label(champ(&l.nom)); });
                ui.label(if l.marche { tr("en service", "in service") } else { tr("hors service", "out of service") });
                copiable(ui, lisible(&l.numero), &l.numero);
                ui.end_row();
            }));
        }
        ui.horizontal(|ui| {
            ui.add(champ_texte(&mut self.filtre).hint_text(tr("Nom ou numéro", "Name or number")).desired_width(220.0));
            for (v, n) in [(Tri::Tous, tr("Tous", "All")), (Tri::Manques, tr("Manqués", "Missed")), (Tri::Recus, tr("Reçus", "Received")), (Tri::Passes, tr("Passés", "Made"))] { ui.selectable_value(&mut self.tri_appels, v, n); }
        });
        let q = self.filtre.trim().to_lowercase();
        let chiffres: String = q.chars().filter(|c| !c.is_whitespace()).collect();
        let l: Vec<&Appel> = t.appels.iter().filter(|a| match self.tri_appels { Tri::Tous => true, Tri::Manques => a.manque, Tri::Recus => a.entrant && !a.manque, Tri::Passes => !a.entrant })
            .filter(|a| q.is_empty() || a.nom.to_lowercase().contains(&q) || lisible(&a.numero).replace(' ', "").contains(&chiffres)).collect();
        if l.is_empty() { ui.label(RichText::new(tr("Aucun appel.", "No calls.")).weak()); return; }
        let c = outils::etaler(ui, ui.available_width(), &[100.0, 170.0, 130.0, 140.0, 110.0], &[0.5, 3.0, 2.0, 2.0, 1.0]);
        let mut table = TableBuilder::new(ui).striped(true).cell_layout(egui::Layout::left_to_right(egui::Align::Center));
        for w in c { table = table.column(Column::exact(w).clip(true)); }
        table.header(25.0, |mut h| for t in [tr("Appel", "Call"), tr("Nom", "Name"), tr("Numéro", "Number"), "Date", tr("Durée", "Duration")] { h.col(|ui| { ui.strong(t); }); })
            .body(|b| b.rows(33.0, l.len(), |mut ligne| {
                let a = l[ligne.index()];
                let (mot, couleur) = sens(a);
                ligne.col(|ui| { point(ui, couleur); ui.label(mot); });
                ligne.col(|ui| { ui.label(&a.nom).on_hover_text(&a.nom); });
                ligne.col(|ui| if a.numero.is_empty() { ui.label(RichText::new(tr("numéro masqué", "hidden number")).weak()); } else { copiable(ui, lisible(&a.numero), &a.numero) });
                ligne.col(|ui| { ui.label(&a.date); });
                ligne.col(|ui| { ui.label(if a.manque { "–".into() } else { temps(a.duree) }); });
            }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numeros_et_durees() {
        assert_eq!(["0612345678", "+33612345678", "3900", "+441234567890", ""].map(lisible), ["06 12 34 56 78", "06 12 34 56 78", "3900", "+441234567890", ""]);
        assert_eq!([5, 1359, 3725].map(temps), ["5 s", "22 min 39 s", "1 h 02 min"]);
    }
}
