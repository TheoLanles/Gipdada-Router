//! Switchs administrables de toutes marques (HP, Aruba, Dell, 3Com, Cisco, Netgear, TP-Link…), lus par SNMP. Les 3Com se règlent aussi, par leur ligne de commande.
use super::*;
use crate::{comware::{self, Cli}, outils::{en_direct, etaler, octets}, snmp::{Snmp, Val}};

pub struct Switch {
    ip: String, port: u16, communaute: String, ports: Vec<Port>,
    /// Compte de la ligne de commande. Vide : le switch est seulement lu.
    nom: String, mdp: String,
    /// Ports SSH et Telnet, et celui des deux qui a marché.
    acces: (u16, u16), proto: Option<&'static str>,
}

/// La communauté SNMP et le mot de passe sont retenus ensemble, séparés par un retour à la ligne.
fn separer(x: &str) -> (&str, &str) { x.split_once('\n').unwrap_or((x, "")) }

/// Vrai si l'app sait régler ce switch.
pub fn reglable(e: &Etat) -> bool { e.infos.iter().any(|(k, v)| k == "Fabricant" && v == "3Com" || k == "Description" && (v.contains("3Com") || v.contains("H3C"))) }

struct Port { index: u32, prise: Prise }

const SYSTEME: [&str; 6] = ["1.3.6.1.2.1.1.1.0", "1.3.6.1.2.1.1.2.0", "1.3.6.1.2.1.1.3.0", "1.3.6.1.2.1.1.4.0", "1.3.6.1.2.1.1.5.0", "1.3.6.1.2.1.1.6.0"];
/// Nombre de ports du pont réseau : ce qui distingue un switch d'une imprimante ou d'un serveur.
const PONT: &str = "1.3.6.1.2.1.17.1.2.0";
const ITF: &str = "1.3.6.1.2.1.2.2.1";
const ITFX: &str = "1.3.6.1.2.1.31.1.1.1";

/// Fabricant d'après son numéro officiel dans SNMP.
fn fabricant(id: &Val) -> &'static str {
    let Val::Oid(o) = id else { return "" };
    match o.get(6) {
        Some(11) => "HP", Some(47196 | 14823) => "Aruba", Some(25506) => "HPE / H3C", Some(674) => "Dell", Some(43) => "3Com", Some(9) => "Cisco", Some(4526) => "Netgear", Some(171) => "D-Link", Some(890) => "Zyxel", Some(11863) => "TP-Link",
        Some(207) => "Allied Telesis", Some(1991) => "Brocade", Some(1916) => "Extreme", Some(2636) => "Juniper", Some(2011) => "Huawei", Some(14988) => "MikroTik", Some(41112) => "Ubiquiti", Some(259) => "Edgecore", _ => "",
    }
}

/// Un switch UniFi ne donne pas son fabricant, mais son modèle : « US-8, 7.6.11, Linux 3.6.5 ».
fn marque(fabricant: &'static str, texte: &str) -> &'static str { if fabricant.is_empty() && ["US-", "USW"].iter().any(|m| texte.starts_with(m)) && texte.contains("Linux") { "UniFi" } else { fabricant } }

/// Ce qu'on peut dire d'un switch qui répond à la communauté d'usine. None : pas un switch, ou SNMP fermé.
pub fn identite(ip: &str) -> Option<(String, String)> { reconnaitre(Snmp::new(ip, 161, "public", Duration::from_millis(450))?) }

fn reconnaitre(mut s: Snmp) -> Option<(String, String)> {
    if !s.repond() || s.get(&[PONT])?[0].nombre()? < 4 { return None; }
    let v = s.get(&SYSTEME)?;
    let texte = v[0].texte();
    let marque = marque(fabricant(&v[1]), &texte);
    let nom = if marque.is_empty() { "Switch".to_string() } else { format!("Switch {marque}") };
    Some((nom, texte.chars().take(90).collect()))
}

/// Switch reconnu à sa page web, d'après son titre et ses en-têtes. Les mots sont précis : HP fait aussi des imprimantes, TP-Link des routeurs.
pub fn par_page(texte: &str) -> Option<&'static str> {
    let t = texte.to_lowercase();
    [("procurve", "Switch HP ProCurve"), ("ehttp v", "Switch HP ProCurve"), ("officeconnect", "Switch HPE OfficeConnect"), ("aruba instant on 1", "Switch Aruba Instant On"), ("aruba 2", "Switch Aruba"), ("arubaos-switch", "Switch Aruba"), ("hp 18", "Switch HP"), ("hp 19", "Switch HP"), ("hp v1", "Switch HP"),
     ("openmanage switch", "Switch Dell"), ("powerconnect", "Switch Dell PowerConnect"), ("dell emc networking", "Switch Dell"), ("dell networking", "Switch Dell"), ("3com", "Switch 3Com"), ("h3c", "Switch H3C"),
     ("tl-sg", "Switch TP-Link"), ("tl-sl", "Switch TP-Link"), ("tl-sx", "Switch TP-Link"), ("jetstream", "Switch TP-Link JetStream"), ("easy smart", "Switch TP-Link Easy Smart"),
     ("netgear gs", "Switch Netgear"), ("netgear xs", "Switch Netgear"), ("netgear fs", "Switch Netgear"), ("netgear ms", "Switch Netgear"), ("netgear prosafe", "Switch Netgear ProSAFE"), ("dgs-", "Switch D-Link"), ("des-1", "Switch D-Link"), ("des-3", "Switch D-Link"), ("dxs-", "Switch D-Link"),
     ("catalyst", "Switch Cisco"), ("cisco small business", "Switch Cisco"), ("cisco systems, inc. sg", "Switch Cisco"), ("level_15_access", "Switch Cisco"), ("level_15 access", "Switch Cisco"), ("edgeswitch", "Switch Ubiquiti EdgeSwitch"), ("teg-", "Switch TRENDnet"), ("allied telesis", "Switch Allied Telesis"),
     ("switch administrator", "Switch"), ("managed switch", "Switch"), ("smart switch", "Switch"), ("web smart", "Switch"), ("gigabit switch", "Switch")]
        .iter().find(|(m, _)| t.contains(m)).map(|x| x.1)
}

fn mac(o: &[u32]) -> String { o.iter().map(|n| format!("{n:02X}")).collect::<Vec<_>>().join(":") }

impl Switch {
    pub fn new(ip: &str) -> Self { Self { ip: ip.into(), port: 161, communaute: String::new(), ports: vec![], nom: String::new(), mdp: String::new(), acces: (22, 23), proto: None } }

    fn commander(&mut self) -> Res<Cli> {
        if self.nom.is_empty() || self.mdp.is_empty() { return Err(tr("Connecte-toi au switch avec son compte pour le régler", "Sign in to the switch with its account to change it").into()); }
        let c = comware::ouvrir(&self.ip, self.acces, &self.nom, &self.mdp, self.proto)?;
        self.proto = Some(c.proto);
        Ok(c)
    }

    /// Réglages de chaque port, lus par la ligne de commande.
    fn lire_reglages(&mut self, e: &mut Etat) -> Res<()> {
        let mut c = self.commander()?;
        let l = c.ports()?;
        let ici = comware::mon_ip(&self.ip).and_then(|ip| c.port_de(&ip));
        for p in &mut self.ports {
            let n = comware::court(&p.prise.nom);
            p.prise.reglage = l.iter().find(|r| comware::court(&r.itf) == n).map(|r| ReglagePort { ce_pc: ici.as_ref() == Some(&n), ..r.clone() });
        }
        e.prises = self.ports.iter().map(|p| p.prise.clone()).collect();
        e.infos.push(("Réglages par".into(), if c.proto == "SSH" { "SSH".into() } else { "Telnet (non chiffré)".into() }));
        Ok(())
    }

    fn ouvrir(&self) -> Res<Snmp> {
        let mut s = Snmp::new(&self.ip, self.port, &self.communaute, Duration::from_millis(1500)).ok_or(tr("Réseau indisponible", "Network unavailable"))?;
        if s.repond() { Ok(s) } else { Err(tr("Le switch ne répond pas en SNMP : active-le en lecture sur sa page web, ou vérifie la communauté", "The switch does not answer over SNMP: enable read access on its web page, or check the community").into()) }
    }

    /// Débit, trafic et état de chaque port. La liste des ports elle-même n'est lue qu'une fois.
    fn mesurer(&mut self, s: &mut Snmp) -> Res<()> {
        if self.ports.is_empty() {
            let genres = s.colonne(&format!("{ITF}.3"));
            let mut noms: HashMap<u32, String> = s.colonne(&format!("{ITF}.2")).into_iter().map(|(i, v)| (i[0], v.texte())).collect();
            // Le nom court, quand il existe.
            for (i, v) in s.colonne(&format!("{ITFX}.1")) { let t = v.texte(); if !t.is_empty() { noms.insert(i[0], t); } }
            let notes: HashMap<u32, String> = s.colonne(&format!("{ITFX}.18")).into_iter().map(|(i, v)| (i[0], v.texte())).collect();
            // 6 et 117 : de vraies prises Ethernet, pas les VLAN ni les groupes.
            self.ports = genres.iter().filter(|(_, g)| matches!(g.nombre(), Some(6 | 62 | 69 | 117))).map(|(i, _)| {
                let nom = noms.get(&i[0]).cloned().unwrap_or_default();
                let nom = if nom.is_empty() { format!("Port {}", i[0]) } else if nom.chars().all(|c| c.is_ascii_digit()) { format!("Port {nom}") } else { nom };
                let note = notes.get(&i[0]).filter(|n| !n.is_empty() && **n != nom);
                Port { index: i[0], prise: Prise { nom: note.map_or(nom.clone(), |n| format!("{nom} ({n})")), ..Default::default() } }
            }).collect();
        }
        if self.ports.is_empty() { return Err(tr("Ce switch ne donne pas la liste de ses ports", "This switch does not list its ports").into()); }
        let mut lire = |c: String| -> HashMap<u32, u64> { s.colonne(&c).into_iter().filter_map(|(i, v)| Some((*i.first()?, v.nombre()?))).collect() };
        let (etat, vite, vite_x) = (lire(format!("{ITF}.8")), lire(format!("{ITF}.5")), lire(format!("{ITFX}.15")));
        let (mut recu, mut envoye) = (lire(format!("{ITFX}.6")), lire(format!("{ITFX}.10")));
        // Vieux switchs : compteurs courts seulement.
        if recu.is_empty() { (recu, envoye) = (lire(format!("{ITF}.10")), lire(format!("{ITF}.16"))); }
        for p in &mut self.ports {
            let v = |m: &HashMap<u32, u64>| m.get(&p.index).copied().unwrap_or(0);
            p.prise.branchee = v(&etat) == 1;
            let mbits = if v(&vite_x) > 0 { v(&vite_x) } else { v(&vite) / 1_000_000 } as u32;
            p.prise.vitesse = if p.prise.branchee { debit(mbits) } else { String::new() };
            (p.prise.recu, p.prise.envoye) = (v(&recu), v(&envoye));
        }
        Ok(())
    }

    /// Appareils vus derrière chaque port.
    fn appareils(&self, s: &mut Snmp) -> Vec<Client> {
        let pont: HashMap<u64, u32> = s.colonne("1.3.6.1.2.1.17.1.4.1.2").into_iter().filter_map(|(i, v)| Some((*i.first()? as u64, v.nombre()? as u32))).collect();
        let mut table = s.colonne("1.3.6.1.2.1.17.4.3.1.2");
        // Avec des VLAN, l'adresse est précédée du numéro du VLAN.
        if table.is_empty() { table = s.colonne("1.3.6.1.2.1.17.7.1.2.2.1.2"); }
        let mut l: Vec<Client> = vec![];
        for (o, v) in table {
            let (Some(n), Some(m)) = (v.nombre().filter(|n| *n > 0), o.len().checked_sub(6).map(|d| mac(&o[d..]))) else { continue };
            let index = pont.get(&n).copied().unwrap_or(n as u32);
            // Sa propre adresse, ou un port logique : rien à montrer.
            let Some(p) = self.ports.iter().find(|p| p.index == index) else { continue };
            if l.iter().any(|c| c.mac == m) { continue; }
            l.push(Client { mac: m, lien: format!("Câble {}", p.prise.nom.trim_start_matches("Port ")), actif: true, ..Default::default() });
        }
        // Un port où passent plusieurs appareils mène à une borne, une box ou un autre switch.
        let nombre: HashMap<String, usize> = l.iter().fold(HashMap::new(), |mut h, c| { *h.entry(c.lien.clone()).or_default() += 1; h });
        for c in &mut l { if let Some(n) = nombre.get(&c.lien).filter(|n| **n > 1) { c.ajouter("Appareils sur ce port", n.to_string()); } }
        l
    }
}

impl Routeur for Switch {
    fn sans_mdp(&self) -> bool { true }

    fn utilisateur(&mut self, nom: &str) { self.nom = nom.into(); }

    fn connecter(&mut self, mdp: &str) -> Res<()> {
        let (com, m) = separer(mdp);
        self.communaute = if com.trim().is_empty() { "public".into() } else { com.trim().into() };
        (self.mdp, self.proto) = (m.into(), None);
        self.ouvrir()?;
        if self.nom.is_empty() || m.is_empty() { return Ok(()); }
        // Compte refusé : on le dit. Ligne de commande fermée : la lecture par SNMP marche quand même, et chaque lecture le rappelle.
        match self.commander() { Err(x) if mdp_refuse(&x) => Err(x), _ => Ok(()) }
    }

    fn etapes(&self) -> usize { if self.nom.is_empty() || self.mdp.is_empty() { 1 } else { 2 } }

    fn lire_prises(&mut self) -> Res<Vec<Prise>> {
        let mut s = self.ouvrir()?;
        self.mesurer(&mut s)?;
        Ok(self.ports.iter().map(|p| p.prise.clone()).collect())
    }

    fn lire_etape(&mut self, n: usize, e: &mut Etat) -> Res<()> {
        if n == 1 { if let Err(x) = self.lire_reglages(e) { e.avertissements.push(x); } return Ok(()); }
        let mut s = self.ouvrir()?;
        let v = s.get(&SYSTEME).ok_or(tr("Le switch ne répond plus", "The switch no longer answers"))?;
        let premier = |s: &mut Snmp, n: u32| s.colonne(&format!("1.3.6.1.2.1.47.1.1.1.1.{n}")).into_iter().map(|x| x.1.texte()).find(|t| !t.is_empty()).unwrap_or_default();
        let (modele, micro, logiciel) = (premier(&mut s, 13), premier(&mut s, 9), premier(&mut s, 10));
        self.ports.clear();
        if let Err(x) = self.mesurer(&mut s) { e.avertissements.push(x); }
        e.prises = self.ports.iter().map(|p| p.prise.clone()).collect();
        e.clients = self.appareils(&mut s);
        e.infos = [("Fabricant", fabricant(&v[1]).into()), ("Modèle", modele), ("Description", v[0].texte()), ("Nom", v[4].texte()), ("Logiciel", logiciel), ("Micrologiciel", micro), ("Allumé depuis", v[2].nombre().map_or(String::new(), |t| duree(t as i64 / 100))), ("Emplacement", v[5].texte()), ("Contact", v[3].texte()),
            ("Ports branchés", format!("{} / {}", e.prises.iter().filter(|p| p.branchee).count(), e.prises.len()))]
            .into_iter().filter(|x| !x.1.is_empty()).map(|(k, v)| (k.to_string(), v)).collect();
        // Alimentation par le câble : ce qui est tiré, et le maximum.
        let watts = |s: &mut Snmp, n: u32| s.colonne(&format!("1.3.6.1.2.1.105.1.3.1.1.{n}")).iter().filter_map(|x| x.1.nombre()).sum::<u64>();
        let max = watts(&mut s, 2);
        if max > 0 { e.infos.push(("Alimentation PoE".into(), format!("{} / {max} W", watts(&mut s, 4)))); }
        let erreurs: Vec<(u32, u64)> = [14, 20].iter().flat_map(|c| s.colonne(&format!("{ITF}.{c}"))).filter_map(|(i, v)| Some((*i.first()?, v.nombre()?))).collect();
        for p in &self.ports {
            let n: u64 = erreurs.iter().filter(|x| x.0 == p.index).map(|x| x.1).sum();
            if n > 0 { e.plus.push((format!("Erreurs {}", p.prise.nom), n.to_string())); }
        }
        Ok(())
    }

    fn agir(&mut self, a: &Action) -> Res<String> {
        match a {
            Action::Port(avant, apres) => {
                let mut c = self.commander()?;
                // Vérifié au dernier moment : le PC a pu changer de port depuis la lecture.
                let ici = comware::mon_ip(&self.ip).and_then(|ip| c.port_de(&ip));
                if ici.is_some_and(|p| p == comware::court(&avant.itf)) && (ReglagePort { nom: avant.nom.clone(), ..apres.clone() }) != *avant {
                    return Err(tr("Ce PC passe par ce port : seul son nom peut être changé d'ici, sinon la connexion serait coupée", "This PC goes through this port: only its name can be changed from here, otherwise the connection would drop").into());
                }
                // Le port a pu être réglé ailleurs entre-temps.
                let actuel = c.ports()?.into_iter().find(|p| p.itf == avant.itf).ok_or(tr("Port introuvable sur le switch", "Port not found on the switch"))?;
                if (ReglagePort { ce_pc: avant.ce_pc, ..actuel }) != *avant { return Err(tr("Ce port a été réglé ailleurs entre-temps. Vérifie ses réglages et recommence", "This port was changed elsewhere in the meantime. Check its settings and try again").into()); }
                c.regler(avant, apres)?;
                Ok(match c.enregistrer() {
                    Ok(()) => tr("Port réglé et enregistré dans le switch", "Port set and saved in the switch").into(),
                    Err(x) => f!("Port réglé, mais pas enregistré : le réglage sera perdu au prochain redémarrage du switch ({x})" => "Port set, but not saved: the setting will be lost when the switch restarts ({x})"),
                })
            }
            Action::Redemarrer => { self.commander()?.redemarrer()?; Ok(tr("Le switch redémarre", "The switch is restarting").into()) }
            _ => Err(tr("L'app ne fait pas ce réglage sur un switch : ouvre sa page web", "The app does not change this on a switch: open its web page").into()),
        }
    }
}

impl App {
    /// Formulaire montré quand le switch ne répond pas avec la communauté d'usine.
    pub fn connexion_switch(ui: &mut egui::Ui, f: &mut Fiche) -> bool {
        ui.label(tr("L'app lit les ports du switch par SNMP. Active SNMP en lecture seule sur sa page web, puis réessaie.", "The app reads the switch's ports over SNMP. Enable read-only SNMP on its web page, then try again."));
        ui.label(RichText::new(tr("Communauté de lecture (vide : « public », celle d'usine)", "Read community (empty: \"public\", the factory one)")).weak());
        let (mut com, mut mdp) = { let (a, b) = separer(&f.mdp); (a.to_string(), b.to_string()) };
        let champ = ui.add_enabled(!f.occupe, champ_secret(&mut com).hint_text("public").desired_width(280.0));
        ui.add_space(6.0);
        ui.label(tr("Switch 3Com : avec son compte, l'app peut aussi le régler. Laisse vide pour seulement le lire.", "3Com switch: with its account, the app can also change it. Leave empty to only read it."));
        let compte = Self::compte_switch(ui, f, &mut mdp);
        f.mdp = if mdp.is_empty() { com } else { format!("{com}\n{mdp}") };
        ui.checkbox(&mut f.retenir, tr("Retenir (Gestionnaire d'identification Windows)", "Remember (Windows Credential Manager)"));
        let entree = (champ.lost_focus() || compte) && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let mut fait = false;
        ui.horizontal(|ui| {
            if (ui.add_enabled(!f.occupe, principal(tr("Lire le switch", "Read the switch"))).clicked() || entree) && !f.occupe { f.connecter(); fait = true; }
            if ui.button(tr("Ouvrir sa page web", "Open its web page")).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(format!("http://{}/", f.c.ip))); }
            if f.occupe { ui.spinner(); }
        });
        fait
    }

    /// Nom et mot de passe du switch. Vrai si le curseur vient de quitter le mot de passe.
    fn compte_switch(ui: &mut egui::Ui, f: &mut Fiche, mdp: &mut String) -> bool {
        ui.label(RichText::new(tr("Utilisateur", "User")).weak());
        ui.add_enabled(!f.occupe, champ_texte(&mut f.c.utilisateur).desired_width(280.0));
        ui.label(RichText::new(tr("Mot de passe du switch", "Switch password")).weak());
        ui.add_enabled(!f.occupe, champ_secret(mdp).desired_width(280.0)).lost_focus()
    }

    /// Switch lu mais pas encore réglable : de quoi s'y connecter.
    fn regler_switch(&mut self, ui: &mut egui::Ui) {
        let i = self.courant();
        let f = &mut self.fiches[i];
        let mut garder = false;
        ui.add_space(8.0);
        carte(ui, |ui| {
            ui.label(titre(tr("Régler ce switch", "Change this switch")));
            ui.label(tr("Avec le compte du switch, l'app peut allumer, nommer et régler ses ports, et le redémarrer. Elle essaie SSH, puis Telnet, qui n'est pas chiffré.", "With the switch's account, the app can turn its ports on or off, name and set them, and restart it. It tries SSH, then Telnet, which is not encrypted."));
            let mut mdp = separer(&f.mdp).1.to_string();
            let entree = Self::compte_switch(ui, f, &mut mdp) && ui.input(|i| i.key_pressed(egui::Key::Enter));
            // La communauté déjà retenue reste la même.
            if mdp != separer(&f.mdp).1 { let com = f.c.mdp().map(|m| separer(&m).0.to_string()).unwrap_or_default(); f.mdp = format!("{com}\n{mdp}"); }
            ui.checkbox(&mut f.retenir, tr("Retenir (Gestionnaire d'identification Windows)", "Remember (Windows Credential Manager)"));
            let pret = f.repos() && !mdp.is_empty() && !f.c.utilisateur.trim().is_empty();
            ui.horizontal(|ui| {
                if (ui.add_enabled(pret, principal(tr("Se connecter", "Sign in"))).clicked() || entree) && pret { f.connecter(); garder = true; }
                if f.travaille() { ui.spinner(); }
            });
        });
        if garder { self.enregistrer(); }
    }

    /// Ports d'un switch que l'app peut régler. Les largeurs ne changent pas pendant une modification : rien ne bouge.
    pub fn ports_switch(&mut self, ui: &mut egui::Ui, e: &Etat) {
        let i = self.courant();
        let id = self.fiches[i].c.id.clone();
        let faible = |t: &str| RichText::new(t).weak();
        let f = &self.fiches[i];
        let libre = f.connecte && f.libre();
        let frais = f.debits.releve.as_ref().is_some_and(|r| r.0.elapsed() < f.rythme() * 3);
        let vus = if frais { f.debits.vus.clone() } else { vec![] };
        // Réglage envoyé, ou port changé ailleurs : la modification en cours n'a plus lieu d'être.
        let mut edition = self.port_modifie.take().filter(|m| m.0 == id && e.prises.iter().any(|p| p.reglage.as_ref() == Some(&m.1)));
        let mut demande = None;
        let mut tableau = |ui: &mut egui::Ui, large: f32| {
            let l = etaler(ui, large, &[215.0, 185.0, 60.0, 85.0, 90.0, 90.0, 185.0], &[2.0, 0.5, 0.0, 0.0, 1.0, 1.0, 0.0]);
            egui::Grid::new("ports_switch").num_columns(7).min_row_height(28.0).spacing([ui.spacing().item_spacing.x, 5.0]).show(ui, |ui| {
                let case = |ui: &mut egui::Ui, i: usize, f: &mut dyn FnMut(&mut egui::Ui)| { ui.horizontal(|ui| { ui.set_width(l[i]); f(ui); }); };
                for (i, t) in ["Port", tr("Branché à", "Linked at"), "VLAN", tr("Allumé", "On"), tr("Reçoit", "Receiving"), tr("Envoie", "Sending"), ""].into_iter().enumerate() { case(ui, i, &mut |ui| { ui.strong(t); }); }
                ui.end_row();
                for p in &e.prises {
                    let Some(r) = &p.reglage else { continue };
                    let ici = tr("Ce PC passe par ce port : le changer couperait la connexion", "This PC goes through this port: changing it would cut the connection");
                    let vu = vus.iter().find(|v| v.0 == p.nom).filter(|_| p.branchee);
                    let mut finir = false;
                    let en_cours = edition.as_mut().filter(|m| m.1.itf == r.itf);
                    if let Some((_, avant, n, vlan)) = en_cours {
                        case(ui, 0, &mut |ui| { ui.add(champ_texte(&mut n.nom).hint_text(&n.itf).char_limit(80).desired_width(l[0] - 12.0)); });
                        case(ui, 1, &mut |ui| { ui.add_enabled_ui(!r.ce_pc, |ui| {
                            let max = if n.itf.starts_with('G') { 4 } else { 3 };
                            egui::ComboBox::from_id_salt("vitesse du port").width(78.0).selected_text(vitesse(&n.vitesse)).show_ui(ui, |ui| for v in &["auto", "10", "100", "1000"][..max] { option(ui, &mut n.vitesse, v.to_string(), vitesse(v)); });
                            egui::ComboBox::from_id_salt("duplex du port").width(78.0).selected_text(duplex(&n.duplex)).show_ui(ui, |ui| for v in ["auto", "full", "half"] { option(ui, &mut n.duplex, v.to_string(), duplex(v)); });
                        }).response.on_disabled_hover_text(ici); });
                        case(ui, 2, &mut |ui| { ui.add_enabled(!r.ce_pc && r.mode == "access", champ_texte(vlan).char_limit(4).desired_width(38.0)).on_disabled_hover_text(if r.ce_pc { ici } else { tr("Ce port porte plusieurs VLAN", "This port carries several VLANs") }); });
                        case(ui, 3, &mut |ui| { ui.add_enabled(!r.ce_pc, egui::Checkbox::without_text(&mut n.allume)).on_disabled_hover_text(ici); });
                        for i in [4, 5] { case(ui, i, &mut |ui| { ui.label(faible("–")); }); }
                        n.vlan = vlan.trim().parse().unwrap_or(0);
                        case(ui, 6, &mut |ui| {
                            let pret = libre && *n != *avant && (1..=4094).contains(&n.vlan);
                            if ui.add_enabled(pret, principal(tr("Enregistrer", "Save"))).clicked() { demande = Some((avant.clone(), n.clone(), p.branchee)); }
                            finir = ui.button(tr("Annuler", "Cancel")).clicked();
                        });
                    } else {
                        case(ui, 0, &mut |ui| { point(ui, if p.branchee { vert() } else { encre(160) }); ui.add(egui::Label::new(&p.nom).truncate()).on_hover_text(&p.nom); });
                        case(ui, 1, &mut |ui| {
                            let fixe = if r.vitesse == "auto" && r.duplex == "auto" { String::new() } else { format!(" ({}, {})", vitesse(&r.vitesse), duplex(&r.duplex)) };
                            if p.branchee { ui.label(format!("{}{fixe}", if p.vitesse.is_empty() { tr("branché", "plugged in") } else { &p.vitesse })); } else { ui.label(faible(&format!("{}{fixe}", tr("rien de branché", "nothing plugged in")))); }
                        });
                        case(ui, 2, &mut |ui| { ui.label(if r.mode == "route" { "–".into() } else if r.mode == "access" { r.vlan.to_string() } else { format!("{} +", r.vlan) }).on_hover_text(if r.mode == "access" { tr("VLAN de ce port", "VLAN of this port") } else { tr("Ce port porte plusieurs VLAN", "This port carries several VLANs") }); });
                        case(ui, 3, &mut |ui| { if r.allume { ui.label(tr("oui", "yes")); } else { ui.colored_label(orange(), tr("éteint", "off")); } });
                        case(ui, 4, &mut |ui| { ui.label(vu.map_or(faible("–"), |v| en_direct(v.1).into())).on_hover_text(f!("Total : {}" => "Total: {}", octets(p.recu))); });
                        case(ui, 5, &mut |ui| { ui.label(vu.map_or(faible("–"), |v| en_direct(v.2).into())).on_hover_text(f!("Total : {}" => "Total: {}", octets(p.envoye))); });
                        case(ui, 6, &mut |ui| {
                            if action(ui, libre, tr("Modifier", "Edit")).clicked() { edition = Some((id.clone(), r.clone(), r.clone(), r.vlan.to_string())); }
                            if r.ce_pc { ui.label(faible(tr("ce PC", "this PC"))).on_hover_text(ici); }
                        });
                    }
                    if finir { edition = None; }
                    ui.end_row();
                }
            });
        };
        let min = 1000.0;
        if ui.available_width() < min { egui::ScrollArea::horizontal().id_salt("ports du switch").show(ui, |ui| tableau(ui, min)); } else { let l = ui.available_width(); tableau(ui, l); }
        self.port_modifie = edition;
        if let Some((a, n, branche)) = demande {
            let coupe = branche && (a.vlan != n.vlan || !n.allume || a.vitesse != n.vitesse || a.duplex != n.duplex);
            let mut t = f!("Changer les réglages du port {} et les enregistrer dans le switch ?" => "Change the settings of port {} and save them in the switch?", a.itf);
            if coupe { t += tr(" Ce qui y est branché peut perdre le réseau, téléphone compris.", " Whatever is plugged into it may lose the network, telephone included."); }
            if a.vlan != n.vlan { t += &f!(" Le VLAN {} est créé s'il n'existe pas ; seuls les appareils du même VLAN se voient." => " VLAN {} is created if it does not exist; only devices in the same VLAN see each other.", n.vlan); }
            self.demander(Action::Port(a, n), t);
        }
    }

    /// Carte des ports d'un switch : à régler, ou de quoi s'y connecter. Faux si l'affichage ordinaire suffit.
    pub fn carte_switch(&mut self, ui: &mut egui::Ui, e: &Etat) -> bool {
        if self.fiches[self.courant()].c.genre != "switch" { return false; }
        if !e.prises.iter().any(|p| p.reglage.is_some()) { if reglable(e) { self.regler_switch(ui); } return false; }
        true
    }
}

fn vitesse(v: &str) -> String { match v { "auto" => "Auto".into(), "1000" => debit(1000), _ => v.parse().map_or(v.into(), debit) } }
fn duplex(v: &str) -> &str { match v { "auto" => "Auto", "full" => "Full", "half" => "Half", _ => v } }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snmp::{essais::serveur, oid};

    fn texte(t: &str) -> Val { Val::Octets(t.into()) }

    #[test]
    fn switch_unifi() {
        assert_eq!(["US-8, 7.6.11.17272, Linux 3.6.5", "USW-Lite-8-PoE, 7.0.50, Linux 4.4.153", "Linux nas 6.1"].map(|t| super::marque("", t)), ["UniFi", "UniFi", ""]);
        assert_eq!(super::marque("HP", "US-8, Linux"), "HP");
    }

    #[test]
    fn pages_reconnues() {
        for (t, m) in [("server: eHTTP v2.0\n", "Switch HP ProCurve"), ("HPE OfficeConnect Switch 1820 24G J9980A", "Switch HPE OfficeConnect"), ("Dell OpenManage Switch Administrator", "Switch Dell"), ("3Com Baseline Switch 2928-SFP Plus", "Switch 3Com"), ("TL-SG108E", "Switch TP-Link"), ("NETGEAR GS308E", "Switch Netgear"), ("DGS-1210-24", "Switch D-Link")] { assert_eq!(par_page(t), Some(m), "{t}"); }
        for t in ["HP LaserJet Pro M404", "server: HP HTTP Server; HP OfficeJet 8010", "TP-Link Archer C50", "NETGEAR Router R7000", "Livebox", "server: Router\nLuCI"] { assert_eq!(par_page(t), None, "{t}"); }
    }

    #[test]
    fn un_switch_entier() {
        let objets = || vec![
            ("1.3.6.1.2.1.1.1.0", texte("ProCurve J9450A Switch 1810G - 24")), ("1.3.6.1.2.1.1.2.0", Val::Oid(oid("1.3.6.1.4.1.11.2.3.7.11.111"))), ("1.3.6.1.2.1.1.3.0", Val::Nombre(9_000_000)), ("1.3.6.1.2.1.1.5.0", texte("Baie")),
            (PONT, Val::Nombre(24)), ("1.3.6.1.2.1.17.1.4.1.2.1", Val::Nombre(101)), ("1.3.6.1.2.1.17.1.4.1.2.2", Val::Nombre(102)),
            ("1.3.6.1.2.1.17.4.3.1.2.2.0.0.0.0.10", Val::Nombre(1)), ("1.3.6.1.2.1.17.4.3.1.2.2.0.0.0.0.11", Val::Nombre(2)), ("1.3.6.1.2.1.17.4.3.1.2.2.0.0.0.0.12", Val::Nombre(2)), ("1.3.6.1.2.1.17.4.3.1.2.2.0.0.0.0.1", Val::Nombre(0)),
            ("1.3.6.1.2.1.2.2.1.2.101", texte("Port 1")), ("1.3.6.1.2.1.2.2.1.2.102", texte("Port 2")), ("1.3.6.1.2.1.2.2.1.2.200", texte("VLAN 1")),
            ("1.3.6.1.2.1.2.2.1.3.101", Val::Nombre(6)), ("1.3.6.1.2.1.2.2.1.3.102", Val::Nombre(6)), ("1.3.6.1.2.1.2.2.1.3.200", Val::Nombre(53)),
            ("1.3.6.1.2.1.2.2.1.8.101", Val::Nombre(1)), ("1.3.6.1.2.1.2.2.1.8.102", Val::Nombre(2)), ("1.3.6.1.2.1.31.1.1.1.15.101", Val::Nombre(1000)),
            ("1.3.6.1.2.1.31.1.1.1.6.101", Val::Nombre(5_000_000_000)), ("1.3.6.1.2.1.31.1.1.1.10.101", Val::Nombre(7)), ("1.3.6.1.2.1.31.1.1.1.18.101", texte("Salon")), ("1.3.6.1.2.1.2.2.1.14.101", Val::Nombre(3))];
        let port = serveur("public", false, objets());
        assert_eq!(super::reconnaitre(Snmp::new("127.0.0.1", port, "public", Duration::from_millis(200)).unwrap()), Some(("Switch HP".into(), "ProCurve J9450A Switch 1810G - 24".into())));
        let mut s = Switch { port, ..Switch::new("127.0.0.1") };
        s.connecter("").unwrap();
        let e = s.lire().unwrap();
        assert!(e.avertissements.is_empty(), "{:?}", e.avertissements);
        assert_eq!(e.prises.iter().map(|p| (p.nom.as_str(), p.branchee, p.vitesse.as_str(), p.recu)).collect::<Vec<_>>(), [("Port 1 (Salon)", true, "1 Gb/s", 5_000_000_000), ("Port 2", false, "", 0)]);
        assert_eq!(e.clients.iter().map(|c| (c.mac.as_str(), c.lien.as_str(), c.detail("Appareils sur ce port"))).collect::<Vec<_>>(), [("02:00:00:00:00:0A", "Câble 1 (Salon)", ""), ("02:00:00:00:00:0B", "Câble 2", "2"), ("02:00:00:00:00:0C", "Câble 2", "2")]);
        assert_eq!((e.infos[0].1.as_str(), e.plus[0].1.as_str()), ("HP", "3"));
        assert!(s.agir(&Action::Redemarrer).is_err());
        // Avec un compte : les réglages se lisent et se changent, SSH étant fermé, par Telnet.
        let (telnet, recu) = comware::essais::faux();
        let essai = |u: &str, m: &str| {
            let port = serveur("public", false, objets().into_iter().map(|(o, v)| (o, match o { "1.3.6.1.2.1.2.2.1.2.101" => texte("Ethernet1/0/1"), "1.3.6.1.2.1.2.2.1.2.102" => texte("Ethernet1/0/2"), _ => v })).collect());
            let mut s = Switch { port, acces: (1, telnet), ..Switch::new("127.0.0.1") };
            s.utilisateur(u);
            (s.connecter(m), s)
        };
        assert!(mdp_refuse(&essai("gerant", "\nfaux").0.unwrap_err()));
        let (r, mut s) = essai("gerant", "\nessai");
        r.unwrap();
        let e = s.lire().unwrap();
        assert!(e.avertissements.is_empty(), "{:?}", e.avertissements);
        assert_eq!(e.infos.last().unwrap().1, "Telnet (non chiffré)");
        let l: Vec<ReglagePort> = e.prises.iter().map(|p| p.reglage.clone().unwrap()).collect();
        assert_eq!(l.iter().map(|r| (r.nom.as_str(), r.vlan, r.ce_pc)).collect::<Vec<_>>(), [("Salon", 20, true), ("", 1, false)]);
        recu.lock().unwrap().clear();
        // Le port de ce PC : rien d'autre que son nom.
        assert!(s.agir(&Action::Port(l[0].clone(), ReglagePort { allume: false, ..l[0].clone() })).is_err());
        assert!(!recu.lock().unwrap().iter().any(|c| c == "system-view"));
        let eteint = ReglagePort { allume: false, ..l[1].clone() };
        assert_eq!(s.agir(&Action::Port(l[1].clone(), eteint.clone())).unwrap(), "Port réglé et enregistré dans le switch");
        assert_eq!(recu.lock().unwrap()[3..], ["system-view", "interface Ethernet1/0/2", "shutdown", "return", "save"]);
        assert_eq!(s.lire().unwrap().prises[1].reglage, Some(eteint));
        // Réglage périmé : le port a changé depuis.
        assert!(s.agir(&Action::Port(l[1].clone(), ReglagePort { vlan: 7, ..l[1].clone() })).is_err());
        s.agir(&Action::Redemarrer).unwrap();
        assert_eq!(recu.lock().unwrap().last().unwrap(), "y");
        // Un serveur ou une imprimante parle aussi SNMP, mais n'est pas un pont.
        let p = serveur("public", false, vec![("1.3.6.1.2.1.1.3.0", Val::Nombre(1)), ("1.3.6.1.2.1.1.1.0", texte("HP LaserJet"))]);
        assert!(super::reconnaitre(Snmp::new("127.0.0.1", p, "public", Duration::from_millis(200)).unwrap()).is_none());
    }
}
