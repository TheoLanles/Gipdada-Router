//! FRITZ!Box, par TR-064 (port 49000) : des commandes SOAP comme l'UPnP, avec un mot de passe.
use crate::langue::{f, tr};
use crate::modele::*;
use crate::upnp::{champs, enveloppe, services};
use md5::Digest;
use serde_json::Value;
use std::collections::BTreeMap;

pub struct Fritz { http: ureq::Agent, base: String, nom: String, mdp: String, services: Vec<(String, String)>, defi: Option<Defi> }

/// Ce que la box demande de calculer pour prouver le mot de passe.
#[derive(Clone)]
struct Defi { realm: String, nonce: String, n: u32 }

type Champs = BTreeMap<String, String>;

fn md5(t: String) -> String { hex(&md5::Md5::digest(t.as_bytes())) }

/// Réponse au défi (RFC 2617, qop « auth »).
fn reponse(d: &Defi, nom: &str, mdp: &str, verbe: &str, uri: &str, cn: &str) -> String {
    md5(format!("{}:{}:{:08x}:{cn}:auth:{}", md5(format!("{nom}:{}:{mdp}", d.realm)), d.nonce, d.n, md5(format!("{verbe}:{uri}"))))
}

fn defi(entete: &str) -> Option<Defi> {
    let v = |k: &str| { let i = entete.find(&format!("{k}=\""))? + k.len() + 2; Some(entete[i..i + entete[i..].find('"')?].to_string()) };
    Some(Defi { realm: v("realm")?, nonce: v("nonce")?, n: 0 })
}

fn chemin(url: &str) -> &str { url.splitn(4, '/').nth(3).map_or("/", |c| &url[url.len() - c.len() - 1..]) }

/// La liste des appareils donnée par la box, en un seul document.
fn appareils(xml: &str) -> Vec<Client> {
    let Ok(d) = roxmltree::Document::parse(xml) else { return vec![] };
    d.descendants().filter(|n| n.tag_name().name() == "Item").filter_map(|n| {
        let v = |k: &str| n.children().find(|c| c.tag_name().name() == k).and_then(|c| c.text()).unwrap_or("").trim().to_string();
        let mac = v("MACAddress").to_uppercase();
        if mac.is_empty() { return None; }
        let actif = v("Active") == "1";
        Some(Client { nom: [v("X_AVM-DE_FriendlyName"), v("HostName")].into_iter().find(|x| !x.is_empty()).unwrap_or_default(), ip: v("IPAddress"), actif, bloque: v("X_AVM-DE_Disallow") == "1" || v("X_AVM-DE_WANAccess") == "denied",
            lien: match v("InterfaceType").as_str() { "802.11" => "Wi-Fi", "Ethernet" => "Câble", _ => "" }.into(), mac, ..Default::default() })
    }).collect()
}

/// Réseau maillé : les répéteurs, et par lequel passe chaque appareil.
fn maillage(v: &Value, clients: &mut Vec<Client>) {
    let liste = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let mac = |v: &Value| txt(v).to_uppercase();
    let bande = |i: &Value| { let n = txt(&i["name"]); if n.contains("2G") { "Wi-Fi 2,4" } else if n.contains("5G") { "Wi-Fi 5" } else if n.contains("6G") { "Wi-Fi 6" } else { "Wi-Fi" } };
    let noeuds = liste(&v["nodes"]);
    // Prise ou radio → (son appareil, elle-même).
    let bouts: std::collections::HashMap<String, (usize, Value)> = noeuds.iter().enumerate().flat_map(|(n, x)| liste(&x["node_interfaces"]).into_iter().map(move |i| (txt(&i["uid"]), (n, i)))).collect();
    let repeteur = |n: &Value| n["is_meshed"] == true && n["mesh_role"] == "slave";
    let macs = |n: &Value| -> Vec<String> { std::iter::once(mac(&n["device_mac_address"])).chain(liste(&n["node_interfaces"]).iter().map(|i| mac(&i["mac_address"]))).filter(|m| !m.is_empty()).collect() };
    // Adresse sous laquelle chaque nœud est dans la liste des appareils.
    let mut connus: Vec<Option<String>> = noeuds.iter().map(|n| macs(n).into_iter().find(|m| clients.iter().any(|c| c.mac == *m))).collect();
    for (i, n) in noeuds.iter().enumerate().filter(|x| repeteur(x.1)) {
        if connus[i].is_none() { if let Some(m) = macs(n).first() { clients.push(Client { nom: txt(&n["device_name"]), mac: m.clone(), actif: true, ..Default::default() }); connus[i] = Some(m.clone()); } }
        if let Some(c) = clients.iter_mut().find(|c| Some(&c.mac) == connus[i].as_ref()) { c.role = Role::Repeteur; c.ajouter("Modèle", txt(&n["device_model"])); c.ajouter("Logiciel", txt(&n["device_firmware_version"])); }
    }
    let mut enfants: Vec<Vec<String>> = vec![vec![]; noeuds.len()];
    for (i, n) in noeuds.iter().enumerate().filter(|x| x.1["is_meshed"] != true || repeteur(x.1)) {
        let Some(c) = connus[i].as_ref().and_then(|m| clients.iter_mut().find(|c| c.mac == *m)) else { continue };
        for la in liste(&n["node_interfaces"]) { for l in liste(&la["node_links"]).iter().filter(|l| l["state"] == "CONNECTED") {
            let Some((j, en_face)) = ["node_interface_1_uid", "node_interface_2_uid"].iter().filter_map(|k| bouts.get(&txt(&l[*k]))).find(|b| b.0 != i) else { continue };
            // Un répéteur a aussi des liens vers ses propres appareils : seul compte celui qui monte.
            if noeuds[*j]["is_meshed"] != true { continue; }
            if repeteur(&noeuds[*j]) { enfants[*j].push(c.mac.clone()); }
            if l["type"] == "WLAN" {
                c.lien = bande(en_face).into();
                c.signal = nombre(&l["rx_rcpi"]).filter(|s| *s < 0);
                if let Some(d) = nombre(&l["cur_data_rate_rx"]).filter(|d| *d >= 1000) { c.ajouter("Débit de la liaison", debit((d / 1000) as u32)); }
            }
        } }
    }
    for (i, l) in enfants.iter().enumerate() { if let (true, Some(m)) = (repeteur(&noeuds[i]), &connus[i]) { crate::equipements::relier(clients, m, l); } }
}

impl Fritz {
    pub fn new(ip: &str) -> Self {
        // En vrai l'adresse n'a pas de port ; les essais en donnent un.
        let base = if ip.contains(':') { format!("http://{ip}") } else { format!("http://{ip}:49000") };
        Self { http: agent(), base, nom: String::new(), mdp: String::new(), services: vec![], defi: None }
    }

    fn demande(&mut self, verbe: &str, url: &str, soap: Option<(&str, &str)>) -> Res<(u16, String)> {
        for essai in 0..2 {
            let mut r = self.http.request(verbe, url);
            if let Some((a, _)) = soap { r = r.set("Content-Type", "text/xml; charset=\"utf-8\"").set("SOAPAction", &format!("\"{a}\"")); }
            if let Some(d) = &mut self.defi {
                d.n += 1;
                let (uri, cn) = (chemin(url), md5(format!("{}{:?}", d.nonce, std::time::Instant::now())));
                r = r.set("Authorization", &format!("Digest username=\"{}\", realm=\"{}\", nonce=\"{}\", uri=\"{uri}\", algorithm=MD5, response=\"{}\", qop=auth, nc={:08x}, cnonce=\"{cn}\"", self.nom, d.realm, d.nonce, reponse(d, &self.nom, &self.mdp, verbe, uri, &cn), d.n));
            }
            let r = match match soap { Some((_, c)) => r.send_string(c), None => r.call() } { Ok(r) | Err(ureq::Error::Status(_, r)) => r, Err(ureq::Error::Transport(t)) => return Err(f!("FRITZ!Box injoignable ({})" => "FRITZ!Box unreachable ({})", t.kind())) };
            let c = r.status();
            // Le premier 401 donne le défi, ou un nouveau quand l'ancien est périmé.
            if c == 401 && essai == 0 { self.defi = r.header("www-authenticate").and_then(defi); if self.defi.is_some() { continue; } }
            if c == 401 { self.defi = None; return Err(f!("Mot de passe refusé pour l'utilisateur « {} »" => "Password rejected for user \"{}\"", self.nom)); }
            return Ok((c, r.into_string().map_err(|e| e.to_string())?));
        }
        Err(tr("Session refusée", "Session rejected").into())
    }

    fn commande(&mut self, service: &str, nom: &str, params: &[(&str, String)]) -> Res<Champs> {
        let s = self.services.iter().find(|s| s.0.contains(&format!(":{service}"))).cloned().ok_or_else(|| f!("{service} : absent de cette FRITZ!Box" => "{service}: missing on this FRITZ!Box"))?;
        let (c, x) = self.demande("POST", &s.1, Some((&format!("{}#{nom}", s.0), &enveloppe(&s.0, nom, params))))?;
        let r = champs(&x);
        if let Some(e) = r.get("errorCode") {
            return Err(format!("{e} : {}", match e.as_str() {
                "606" => tr("cet utilisateur n'a pas ce droit : dans fritz.box, donne-lui « Réglages FRITZ!Box »", "this user lacks the right: in fritz.box, give it \"FRITZ!Box settings\""),
                "718" => tr("ce port est déjà pris par un autre appareil", "this port is already used by another device"),
                "866" | "867" | "868" => tr("la FRITZ!Box demande de confirmer sur un téléphone ou un bouton : fais ce réglage sur fritz.box", "the FRITZ!Box asks for confirmation on a telephone or button: change this on fritz.box"),
                _ => r.get("errorDescription").map_or(tr("refusé par la box", "refused by the router"), |s| s),
            }));
        }
        if c >= 400 { return Err(f!("{nom} : erreur HTTP {c}" => "{nom}: HTTP error {c}")); }
        Ok(r)
    }

    /// Numéros des réseaux Wi-Fi ; le dernier est le réseau invité.
    fn wifis(&self) -> Vec<String> {
        let mut l: Vec<String> = self.services.iter().filter_map(|s| s.0.split_once(":WLANConfiguration:").map(|x| x.1.to_string())).collect();
        l.sort();
        l.dedup();
        l
    }

    fn internet(&mut self) -> &'static str {
        if self.commande("Layer3Forwarding", "GetDefaultConnectionService", &[]).is_ok_and(|r| r.get("NewDefaultConnectionService").is_some_and(|s| s.contains("WANPPP"))) { "WANPPPConnection" } else { "WANIPConnection" }
    }

    fn lire_infos(&mut self, e: &mut Etat) -> Res<()> {
        e.principal = true;
        let d = self.commande("DeviceInfo", "GetInfo", &[])?;
        let v = |m: &Champs, k: &str| m.get(k).cloned().unwrap_or_default();
        e.infos = vec![("Modèle".into(), v(&d, "NewModelName")), ("Logiciel".into(), v(&d, "NewSoftwareVersion")), ("Allumée depuis".into(), duree(v(&d, "NewUpTime").parse().unwrap_or(0)))];
        let s = self.internet();
        match self.commande(s, "GetInfo", &[]) {
            Ok(i) => {
                e.infos.push(("Internet".into(), if v(&i, "NewConnectionStatus") == "Connected" { "Connecté" } else { "Coupé" }.into()));
                if !v(&i, "NewExternalIPAddress").is_empty() { e.infos.push(("Adresse IPv4".into(), v(&i, "NewExternalIPAddress"))); }
            }
            Err(x) => e.avertissements.push(x),
        }
        if let Ok(l) = self.commande("WANCommonInterfaceConfig", "GetCommonLinkProperties", &[]) {
            for (nom, k) in [("Débit descendant max", "NewLayer1DownstreamMaxBitRate"), ("Débit montant max", "NewLayer1UpstreamMaxBitRate")] { if let Some(n) = v(&l, k).parse::<i64>().ok().filter(|n| *n > 0) { e.infos.push((nom.into(), format!("{} Mbit/s", n / 1_000_000))); } }
        }
        Ok(())
    }

    /// La FRITZ!Box compte toutes ses prises ensemble.
    fn les_prises(&mut self) -> Res<Vec<Prise>> {
        let i = self.commande("LANEthernetInterfaceConfig", "GetInfo", &[])?;
        let s = self.commande("LANEthernetInterfaceConfig", "GetStatistics", &[])?;
        let v = |m: &Champs, k: &str| m.get(k).cloned().unwrap_or_default();
        let on = v(&i, "NewStatus") == "Up";
        Ok(vec![Prise { nom: "LAN".into(), branchee: on, vitesse: if on { debit(v(&i, "NewMaxBitRate").parse().unwrap_or(0)) } else { String::new() }, recu: v(&s, "NewBytesReceived").parse().unwrap_or(0), envoye: v(&s, "NewBytesSent").parse().unwrap_or(0), max: 0, reglage: None }])
    }

    fn lire_wifi(&mut self, e: &mut Etat) -> Res<()> {
        let l = self.wifis();
        for (i, n) in l.iter().enumerate() {
            let s = format!("WLANConfiguration:{n}");
            let r = match self.commande(&s, "GetInfo", &[]) { Ok(r) => r, Err(x) => { if i + 1 < l.len() { return Err(x); } continue } };
            let v = |k: &str| r.get(k).cloned().unwrap_or_default();
            let on = v("NewEnable") == "1";
            if l.len() > 2 && i + 1 == l.len() { e.invite = Some(on); continue; }
            let canaux: Vec<u32> = self.commande(&s, "GetChannelInfo", &[]).ok().and_then(|c| c.get("NewPossibleChannels").map(|c| c.split(',').filter_map(|x| x.trim().parse().ok()).filter(|c| *c > 0).collect())).unwrap_or_default();
            let canal = v("NewChannel").parse().unwrap_or(0);
            let cle = self.commande(&s, "GetSecurityKeys", &[]).ok().and_then(|k| k.get("NewKeyPassphrase").cloned()).filter(|k| !k.is_empty()).map(Secret);
            e.radios.push(Radio { id: n.clone(), normes: v("NewStandard"), bande: if canaux.contains(&36) || canal > 14 || (canaux.is_empty() && i == 1) { "5GHz" } else if i > 1 { "6GHz" } else { "2.4GHz" }.into(), ssid: v("NewSSID"), canal, active: on, canaux, cle, ..Default::default() });
        }
        Ok(())
    }

    fn lire_appareils(&mut self, e: &mut Etat) -> Res<()> {
        let c = self.commande("Hosts", "X_AVM-DE_GetHostListPath", &[])?.remove("NewX_AVM-DE_HostListPath").filter(|c| c.starts_with('/')).ok_or(tr("Liste des appareils indisponible : mets à jour la FRITZ!Box", "Device list unavailable: update the FRITZ!Box"))?;
        let (_, x) = self.demande("GET", &format!("{}{c}", self.base), None)?;
        e.clients = appareils(&x);
        // Facultatif : absent sans réseau maillé, ou quand la box est elle-même un répéteur.
        if let Some(c) = self.commande("Hosts", "X_AVM-DE_GetMeshListPath", &[]).ok().and_then(|mut r| r.remove("NewX_AVM-DE_MeshListPath")).filter(|c| c.starts_with('/')) {
            if let Some(v) = self.demande("GET", &format!("{}{c}", self.base), None).ok().and_then(|r| serde_json::from_str(&r.1).ok()) { maillage(&v, &mut e.clients); }
        }
        Ok(())
    }

    fn lire_ports(&mut self, e: &mut Etat) -> Res<()> {
        let s = self.internet();
        let n: usize = self.commande(s, "GetPortMappingNumberOfEntries", &[])?.get("NewPortMappingNumberOfEntries").and_then(|n| n.parse().ok()).unwrap_or(0);
        for i in 0..n.min(300) {
            let r = self.commande(s, "GetGenericPortMappingEntry", &[("NewPortMappingIndex", i.to_string())])?;
            let v = |k: &str| r.get(k).cloned().unwrap_or_default();
            let (proto, ext, nom) = (v("NewProtocol").to_uppercase(), v("NewExternalPort"), v("NewPortMappingDescription"));
            e.regles.push(Regle { id: format!("{proto} {ext}"), description: if nom.is_empty() { format!("{proto} {ext}") } else { nom }, origine: "webui".into(), dest: format!("{}:{}", v("NewInternalClient"), v("NewInternalPort")), protocole: proto, port_ext: ext, active: v("NewEnabled") == "1" });
        }
        Ok(())
    }

    fn ouvrir(&mut self, proto: &str, ext: u16, ip: &str, int: u16, nom: &str, on: bool) -> Res<()> {
        let s = self.internet();
        self.commande(s, "AddPortMapping", &[("NewRemoteHost", "0.0.0.0".into()), ("NewExternalPort", ext.to_string()), ("NewProtocol", proto.into()), ("NewInternalPort", int.to_string()), ("NewInternalClient", ip.into()), ("NewEnabled", (on as u8).to_string()), ("NewPortMappingDescription", nom.into()), ("NewLeaseDuration", "0".into())]).map(|_| ())
    }
}

impl Routeur for Fritz {
    fn lire_prises(&mut self) -> Res<Vec<Prise>> { self.les_prises() }
    fn utilisateur(&mut self, nom: &str) { self.nom = nom.into(); self.defi = None; }

    fn connecter(&mut self, mdp: &str) -> Res<()> {
        self.mdp = mdp.into();
        self.defi = None;
        let url = format!("{}/tr64desc.xml", self.base);
        let absent = || tr("Accès fermé : sur fritz.box, Réseau local, Paramètres réseau, autorise l'accès pour les applications (TR-064)", "Access closed: on fritz.box, Home Network, Network Settings, allow access for applications (TR-064)").to_string();
        let x = match self.http.get(&url).call() { Ok(r) => r.into_string().map_err(|e| e.to_string())?, Err(_) => return Err(absent()) };
        self.services = services(&x, &url, |_| true);
        if self.services.is_empty() { return Err(absent()); }
        self.commande("DeviceInfo", "GetInfo", &[]).map(|_| ())
    }

    fn etapes(&self) -> usize { 4 }

    fn lire_etape(&mut self, n: usize, e: &mut Etat) -> Res<()> {
        let r = match n { 0 => return self.lire_infos(e), 1 => self.lire_wifi(e), 2 => self.lire_appareils(e), _ => self.lire_ports(e) };
        if let Err(x) = r { e.avertissements.push(x); }
        if n == 1 { e.prises = self.les_prises().unwrap_or_default(); }
        Ok(())
    }

    fn agir(&mut self, a: &Action) -> Res<String> {
        let bit = |on: &bool| (*on as u8).to_string();
        match a {
            Action::Radio(id, on) => { self.commande(&format!("WLANConfiguration:{id}"), "SetEnable", &[("NewEnable", bit(on))])?; }
            Action::Invite(on) => {
                let l = self.wifis();
                let id = l.last().filter(|_| l.len() > 2).ok_or(tr("Pas de Wi-Fi invité sur cette box", "No guest Wi-Fi on this router"))?;
                self.commande(&format!("WLANConfiguration:{id}"), "SetEnable", &[("NewEnable", bit(on))])?;
            }
            Action::Renommer(mac, nom) => { self.commande("Hosts", "X_AVM-DE_SetHostNameByMACAddress", &[("NewMACAddress", mac.clone()), ("NewHostName", nom_machine(nom))])?; }
            Action::Reveiller(mac) => { self.commande("Hosts", "X_AVM-DE_WakeOnLANByMACAddress", &[("NewMACAddress", mac.clone())])?; }
            Action::Bloquer(mac, oui) => {
                let mut e = Etat::default();
                self.lire_appareils(&mut e)?;
                let ip = e.clients.iter().find(|c| c.mac == *mac).map(|c| c.ip.clone()).filter(|i| !i.is_empty()).ok_or(tr("Cet appareil n'a pas d'adresse en ce moment", "This device has no address at the moment"))?;
                self.commande("X_AVM-DE_HostFilter", "DisallowWANAccessByIP", &[("NewIPv4Address", ip), ("NewDisallow", bit(oui))])?;
            }
            Action::AjouterRegle(n) => {
                let ((e0, e1), (i0, _)) = (ports(&n.ext).ok_or(tr("Port externe invalide", "Invalid external port"))?, ports(&n.int).ok_or(tr("Port interne invalide", "Invalid internal port"))?);
                if e1 - e0 >= 20 { return Err(tr("20 ports à la fois au maximum sur une FRITZ!Box", "20 ports at a time at most on a FRITZ!Box").into()); }
                for k in 0..=e1 - e0 { for p in n.proto.split(',') { self.ouvrir(p, e0 + k, n.ip.trim(), i0 + k, n.nom.trim(), true)?; } }
            }
            Action::RegleActive(id, on) => {
                let mut e = Etat::default();
                self.lire_ports(&mut e)?;
                let r = e.regles.iter().find(|r| r.id == *id).ok_or(tr("Cette règle n'existe plus", "This rule no longer exists"))?;
                let (ip, int) = r.dest.split_once(':').ok_or(tr("Règle inconnue", "Unknown rule"))?;
                let (ext, int) = (ports(&r.port_ext).ok_or(tr("Règle inconnue", "Unknown rule"))?.0, ports(int).ok_or(tr("Règle inconnue", "Unknown rule"))?.0);
                self.ouvrir(&r.protocole, ext, ip, int, &r.description, *on)?;
            }
            Action::SupprimerRegle(id) => {
                let (p, port) = id.split_once(' ').ok_or(tr("Règle inconnue", "Unknown rule"))?;
                let s = self.internet();
                self.commande(s, "DeletePortMapping", &[("NewRemoteHost", "0.0.0.0".into()), ("NewExternalPort", port.into()), ("NewProtocol", p.into())])?;
            }
            Action::Redemarrer => { self.commande("DeviceConfig", "Reboot", &[])?; }
            _ => return Err(tr("Non disponible sur la FRITZ!Box", "Not available on the FRITZ!Box").into()),
        }
        Ok(tr("Commande acceptée par la FRITZ!Box", "Command accepted by the FRITZ!Box").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::essais::serveur;

    #[test]
    fn reseau_maille() {
        let i = |uid: &str, nom: &str, mac: &str, liens: Value| serde_json::json!({"uid": uid, "name": nom, "mac_address": mac, "node_links": liens});
        let l = |a: &str, b: &str| serde_json::json!({"type": "WLAN", "state": "CONNECTED", "node_interface_1_uid": a, "node_interface_2_uid": b, "cur_data_rate_rx": 866000, "rx_rcpi": -52});
        let v = serde_json::json!({"nodes": [
            {"device_name": "box", "device_mac_address": "02:00:00:00:00:01", "is_meshed": true, "mesh_role": "master", "node_interfaces": [i("b", "AP:5G:0", "02:00:00:00:00:01", serde_json::json!([l("b", "r1")]))]},
            {"device_name": "Étage", "device_model": "FRITZ!Repeater 1200", "device_mac_address": "02:00:00:00:00:02", "is_meshed": true, "mesh_role": "slave", "node_interfaces": [i("r1", "UPLINK:5G:0", "02:00:00:00:00:12", serde_json::json!([l("b", "r1")])), i("r2", "AP:2G:0", "02:00:00:00:00:02", serde_json::json!([l("r2", "p")]))]},
            {"device_name": "pc", "device_mac_address": "02:00:00:00:00:03", "is_meshed": false, "mesh_role": "unknown", "node_interfaces": [i("p", "WLAN", "02:00:00:00:00:03", serde_json::json!([l("r2", "p")]))]}]});
        let mut c = vec![Client { nom: "pc".into(), mac: "02:00:00:00:00:03".into(), actif: true, ..Default::default() }];
        maillage(&v, &mut c);
        assert_eq!((c[0].borne.as_str(), c[0].lien.as_str(), c[0].signal, c[0].detail("Borne Wi-Fi")), (c[1].mac.as_str(), "Wi-Fi 2,4", Some(-52), "Étage"));
        assert_eq!((c.len(), c[1].role(), c[1].lien.as_str(), c[1].detail("Modèle"), c[1].detail("Appareils connectés")), (2, Role::Repeteur, "Wi-Fi 5", "FRITZ!Repeater 1200", "1"));
        maillage(&Value::Null, &mut c);
        assert_eq!(c.len(), 2);
    }

    #[test]
    fn preuve_du_mot_de_passe() {
        // Exemple de la RFC 2617, 3.5.
        let h = "Digest realm=\"testrealm@host.com\", qop=\"auth,auth-int\", nonce=\"dcd98b7102dd2f0e8b11d0f600bfb0c093\", opaque=\"x\"";
        let d = Defi { n: 1, ..defi(h).unwrap() };
        assert_eq!(reponse(&d, "Mufasa", "Circle Of Life", "GET", "/dir/index.html", "0a4f113b"), "6629fae49393a05397450978507c4ef1");
        assert_eq!(chemin("http://1.2.3.4:49000/upnp/control/hosts"), "/upnp/control/hosts");
    }

    #[test]
    fn lecture_et_reglages() {
        let mut l: Vec<(String, String, String)> = vec![];
        let (mut wifi, mut bloque) = ([1, 1, 0], 0);
        let port = serveur(move |_, chemin, corps| {
            if chemin == "/tr64desc.xml" {
                let s = |t: &str, u: &str| format!("<service><serviceType>urn:dslforum-org:service:{t}</serviceType><controlURL>/{u}</controlURL></service>");
                return (200, format!("<root>{}</root>", [s("DeviceInfo:1", "d"), s("WLANConfiguration:1", "w1"), s("WLANConfiguration:2", "w2"), s("WLANConfiguration:3", "w3"), s("Hosts:1", "h"), s("X_AVM-DE_HostFilter:1", "f"), s("WANIPConnection:1", "i")].concat()));
            }
            if chemin == "/liste" { return (200, format!("<List><Item><IPAddress>192.168.178.20</IPAddress><MACAddress>aa:bb:cc:dd:ee:01</MACAddress><Active>1</Active><HostName>pc</HostName><InterfaceType>802.11</InterfaceType><X_AVM-DE_Disallow>{bloque}</X_AVM-DE_Disallow></Item></List>")); }
            let d = roxmltree::Document::parse(corps).unwrap();
            let v = |k: &str| d.descendants().find(|n| n.tag_name().name() == k).and_then(|n| n.text()).unwrap_or("").to_string();
            let a = d.descendants().find(|n| n.tag_name().name() == "Body").unwrap().first_element_child().unwrap().tag_name().name().to_string();
            let i = chemin.strip_prefix("/w").map(|n| n.parse::<usize>().unwrap() - 1);
            let r = match (a.as_str(), i) {
                ("SetEnable", Some(i)) => { wifi[i] = v("NewEnable").parse().unwrap(); String::new() }
                ("GetInfo", Some(i)) => format!("<NewEnable>{}</NewEnable><NewSSID>Maison</NewSSID><NewChannel>{}</NewChannel>", wifi[i], [6, 36, 6][i]),
                ("GetInfo", None) => "<NewModelName>FRITZ!Box 7590</NewModelName><NewUpTime>60</NewUpTime><NewConnectionStatus>Connected</NewConnectionStatus>".into(),
                ("X_AVM-DE_GetHostListPath", _) => "<NewX_AVM-DE_HostListPath>/liste</NewX_AVM-DE_HostListPath>".into(),
                ("DisallowWANAccessByIP", _) => { assert_eq!(v("NewIPv4Address"), "192.168.178.20"); bloque = v("NewDisallow").parse().unwrap(); String::new() }
                ("AddPortMapping", _) => { let n = (v("NewProtocol"), v("NewExternalPort"), v("NewEnabled")); l.retain(|r| (&r.0, &r.1) != (&n.0, &n.1)); l.push(n); String::new() }
                ("DeletePortMapping", _) => { l.retain(|r| (r.0.clone(), r.1.clone()) != (v("NewProtocol"), v("NewExternalPort"))); String::new() }
                ("GetPortMappingNumberOfEntries", _) => format!("<NewPortMappingNumberOfEntries>{}</NewPortMappingNumberOfEntries>", l.len()),
                ("GetGenericPortMappingEntry", _) => { let r = &l[v("NewPortMappingIndex").parse::<usize>().unwrap()]; format!("<NewProtocol>{}</NewProtocol><NewExternalPort>{}</NewExternalPort><NewInternalPort>80</NewInternalPort><NewInternalClient>192.168.178.20</NewInternalClient><NewEnabled>{}</NewEnabled>", r.0, r.1, r.2) }
                _ => return (500, "<a><errorCode>401</errorCode><errorDescription>Invalid Action</errorDescription></a>".into()),
            };
            (200, format!("<a>{r}</a>"))
        });
        let mut z = Fritz::new(&format!("127.0.0.1:{port}"));
        z.connecter("x").unwrap();
        let mac = "AA:BB:CC:DD:EE:01".to_string();
        let e = z.lire().unwrap();
        assert!(e.avertissements.is_empty(), "{:?}", e.avertissements);
        assert_eq!((e.radios.len(), e.radios[1].bande.as_str(), e.invite, e.clients.len(), e.clients[0].lien.as_str()), (2, "5GHz", Some(false), 1, "Wi-Fi"));
        z.agir(&Action::Radio("2".into(), false)).unwrap();
        z.agir(&Action::Invite(true)).unwrap();
        z.agir(&Action::Bloquer(mac, true)).unwrap();
        z.agir(&Action::AjouterRegle(NouvelleRegle { nom: "web".into(), proto: "TCP,UDP".into(), ext: "8080".into(), int: "80".into(), ip: "192.168.178.20".into() })).unwrap();
        z.agir(&Action::RegleActive("UDP 8080".into(), false)).unwrap();
        z.agir(&Action::SupprimerRegle("TCP 8080".into())).unwrap();
        let e = z.lire().unwrap();
        assert_eq!((e.radios[1].active, e.invite, e.clients[0].bloque, e.regles.len(), e.regles[0].id.as_str(), e.regles[0].active), (false, Some(true), true, 1, "UDP 8080", false));
    }
}
