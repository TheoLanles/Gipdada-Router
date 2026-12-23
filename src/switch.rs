//! Switchs administrables de toutes marques (HP, Aruba, Dell, 3Com, Cisco, Netgear, TP-Link…), lus par SNMP. Rien n'y est modifié.
use super::*;
use crate::snmp::{Snmp, Val};

pub struct Switch { ip: String, port: u16, communaute: String, ports: Vec<Port> }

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

/// Ce qu'on peut dire d'un switch qui répond à la communauté d'usine. None : pas un switch, ou SNMP fermé.
pub fn identite(ip: &str) -> Option<(String, String)> { reconnaitre(Snmp::new(ip, 161, "public", Duration::from_millis(450))?) }

fn reconnaitre(mut s: Snmp) -> Option<(String, String)> {
    if !s.repond() || s.get(&[PONT])?[0].nombre()? < 4 { return None; }
    let v = s.get(&SYSTEME)?;
    let (marque, texte) = (fabricant(&v[1]), v[0].texte());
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
    pub fn new(ip: &str) -> Self { Self { ip: ip.into(), port: 161, communaute: String::new(), ports: vec![] } }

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

    fn connecter(&mut self, mdp: &str) -> Res<()> {
        self.communaute = if mdp.trim().is_empty() { "public".into() } else { mdp.trim().into() };
        self.ouvrir().map(|_| ())
    }

    fn lire_prises(&mut self) -> Res<Vec<Prise>> {
        let mut s = self.ouvrir()?;
        self.mesurer(&mut s)?;
        Ok(self.ports.iter().map(|p| p.prise.clone()).collect())
    }

    fn lire_etape(&mut self, _: usize, e: &mut Etat) -> Res<()> {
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

    fn agir(&mut self, _: &Action) -> Res<String> { Err(tr("L'app lit ce switch sans le régler : ouvre sa page web", "The app reads this switch without changing it: open its web page").into()) }
}

impl App {
    /// Formulaire montré quand le switch ne répond pas avec la communauté d'usine.
    pub fn connexion_switch(ui: &mut egui::Ui, f: &mut Fiche) -> bool {
        ui.label(tr("L'app lit les ports du switch par SNMP, sans rien modifier. Active SNMP en lecture seule sur sa page web, puis réessaie.", "The app reads the switch's ports over SNMP, without changing anything. Enable read-only SNMP on its web page, then try again."));
        ui.label(RichText::new(tr("Communauté de lecture (vide : « public », celle d'usine)", "Read community (empty: \"public\", the factory one)")).weak());
        let champ = ui.add_enabled(!f.occupe, champ_secret(&mut f.mdp).hint_text("public").desired_width(280.0));
        ui.checkbox(&mut f.retenir, tr("Retenir (Gestionnaire d'identification Windows)", "Remember (Windows Credential Manager)"));
        let entree = champ.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let mut fait = false;
        ui.horizontal(|ui| {
            if (ui.add_enabled(!f.occupe, principal(tr("Lire le switch", "Read the switch"))).clicked() || entree) && !f.occupe { f.connecter(); fait = true; }
            if ui.button(tr("Ouvrir sa page web", "Open its web page")).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(format!("http://{}/", f.c.ip))); }
            if f.occupe { ui.spinner(); }
        });
        fait
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snmp::{essais::serveur, oid};

    fn texte(t: &str) -> Val { Val::Octets(t.into()) }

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
        // Un serveur ou une imprimante parle aussi SNMP, mais n'est pas un pont.
        let p = serveur("public", false, vec![("1.3.6.1.2.1.1.3.0", Val::Nombre(1)), ("1.3.6.1.2.1.1.1.0", texte("HP LaserJet"))]);
        assert!(super::reconnaitre(Snmp::new("127.0.0.1", p, "public", Duration::from_millis(200)).unwrap()).is_none());
    }
}
