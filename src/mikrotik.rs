//! MikroTik sous RouterOS 7, par son API REST (/rest). Le service web « www » du routeur doit être allumé.
use crate::langue::{f, tr};
use crate::modele::*;
use serde_json::{json, Value};

pub struct MikroTik { http: ureq::Agent, base: String, nom: String, mdp: String }

/// Début du commentaire des blocages posés par l'app : elle n'enlève que les siens.
const BLOCAGE: &str = "Gipdada-Router";

fn vrai(v: &Value) -> bool { matches!(txt(v).as_str(), "true" | "yes") }
fn elements(v: &Value) -> impl Iterator<Item = &Value> { v.as_array().into_iter().flatten() }

/// « 1w2d3h4m5s » en secondes.
fn depuis(t: &str) -> i64 {
    let (mut total, mut n) = (0, 0);
    for c in t.chars() {
        match c.to_digit(10) { Some(d) => n = n * 10 + d as i64, None => { total += n * match c { 'w' => 604800, 'd' => 86400, 'h' => 3600, 'm' => 60, 's' => 1, _ => 0 }; n = 0; } }
    }
    total
}

fn port(p: &str) -> bool { ports(p).is_some() }

/// Redirections simples (port, vers une adresse), et DMZ (tout, vers une adresse).
fn redirections(nat: &Value) -> (Vec<Regle>, Option<(String, String)>) {
    let (mut l, mut dmz) = (vec![], None);
    for r in elements(nat).filter(|r| r["chain"] == "dstnat" && matches!(txt(&r["action"]).as_str(), "dst-nat" | "netmap") && !vrai(&r["dynamic"])) {
        let (ext, ip, int) = (txt(&r["dst-port"]), txt(&r["to-addresses"]), txt(&r["to-ports"]));
        if ext.is_empty() { if r["protocol"].is_null() && !vrai(&r["disabled"]) { dmz = Some((txt(&r[".id"]), ip)); } continue; }
        let proto = txt(&r["protocol"]).to_uppercase();
        let nom = txt(&r["comment"]);
        l.push(Regle { id: txt(&r[".id"]), description: if nom.is_empty() { format!("{proto} {ext}") } else { nom }, origine: "webui".into(), protocole: proto, dest: format!("{ip}:{}", if int.is_empty() { &ext } else { &int }), port_ext: ext, active: !vrai(&r["disabled"]) });
    }
    (l, dmz)
}

impl MikroTik {
    pub fn new(ip: &str) -> Self { Self { http: agent(), base: format!("http://{ip}/rest"), nom: "admin".into(), mdp: String::new() } }

    fn appel(&self, verbe: &str, chemin: &str, corps: Option<Value>) -> Res<Value> {
        let r = self.http.request(verbe, &format!("{}/{chemin}", self.base)).set("Authorization", &format!("Basic {}", crate::asus::base64(format!("{}:{}", self.nom, self.mdp).as_bytes())));
        match match corps { Some(c) => r.send_json(c), None => r.call() } {
            Ok(r) => { let t = r.into_string().map_err(|e| e.to_string())?; if t.trim().is_empty() { Ok(Value::Null) } else { serde_json::from_str(&t).map_err(|e| e.to_string()) } }
            Err(ureq::Error::Status(401, _)) => Err(f!("Mot de passe refusé pour l'utilisateur « {} »" => "Password rejected for user \"{}\"", self.nom)),
            Err(ureq::Error::Status(c, r)) => { let v: Value = r.into_json().unwrap_or_default(); let d = [&v["detail"], &v["message"]].into_iter().map(txt).find(|x| !x.is_empty()); Err(f!("{chemin} : {}" => "{chemin}: {}", d.unwrap_or(format!("HTTP {c}")))) }
            Err(ureq::Error::Transport(t)) => Err(f!("Routeur injoignable ({})" => "Router unreachable ({})", t.kind())),
        }
    }

    fn table(&self, chemin: &str) -> Res<Value> { self.appel("GET", chemin, None) }

    /// Le chemin des radios change selon le pilote Wi-Fi de RouterOS : (chemin, radios).
    fn radios(&self) -> Option<(&'static str, Value)> {
        ["interface/wifi", "interface/wireless", "interface/wifiwave2"].into_iter().find_map(|c| self.table(c).ok().filter(|v| v.as_array().is_some_and(|l| !l.is_empty())).map(|v| (c, v)))
    }

    fn tout(&self) -> Res<Etat> {
        let mut e = Etat::default();
        let s = self.table("system/resource")?;
        let mo = |k: &str| nombre(&s[k]).unwrap_or(0) >> 20;
        e.infos = vec![("Modèle".into(), format!("MikroTik {}", txt(&s["board-name"])))];
        if let Ok(n) = self.table("system/identity") { e.infos.push(("Nom".into(), txt(&n["name"]))); }
        e.infos.extend([("Logiciel".into(), format!("RouterOS {}", txt(&s["version"]))), ("Allumé depuis".into(), duree(depuis(&txt(&s["uptime"])))), ("Processeur".into(), format!("{} %", txt(&s["cpu-load"]))), ("Mémoire disponible".into(), format!("{} / {} Mo", mo("free-memory"), mo("total-memory")))]);
        let serveurs = self.table("ip/dhcp-server")?;
        let serveur = elements(&serveurs).find(|d| !vrai(&d["disabled"]));
        e.principal = serveur.is_some();
        e.infos.push(("Rôle".into(), if e.principal { "Routeur principal" } else { "Réplique : la box principale gère Internet et les adresses" }.into()));

        if let Some(d) = serveur {
            if let Ok(p) = self.table("ip/pool") { if let Some((a, b)) = elements(&p).find(|p| p["name"] == d["address-pool"]).and_then(|p| txt(&p["ranges"]).split(',').next().and_then(|r| r.split_once('-').map(|(a, b)| (a.to_string(), b.to_string())))) { e.plage_dhcp = format!("{a} à {b}"); } }
            let (regles, dmz) = redirections(&self.table("ip/firewall/nat")?);
            e.regles = regles;
            let filtre = self.table("ip/firewall/filter")?;
            e.filtres = Some([filtres(&filtre, 4), filtres(&self.table(table_filtre(6)).unwrap_or_default(), 6)].concat());
            let upnp = self.table("ip/upnp").unwrap_or_default();
            e.parefeu = Some(Parefeu { ping4: ping(&filtre).is_some_and(|r| !vrai(&r["disabled"])), upnp: vrai(&upnp["enabled"]), dmz: dmz.map(|d| d.1), ..Default::default() });
            for b in elements(&self.table("ip/dhcp-server/lease")?) {
                let mac = txt(&b["mac-address"]).to_uppercase();
                if mac.is_empty() { continue; }
                if !vrai(&b["dynamic"]) { e.reservations.push(Reservation { mac: mac.clone(), ip: txt(&b["address"]) }); }
                let bloque = elements(&filtre).any(|r| r["src-mac-address"].as_str().is_some_and(|m| m.eq_ignore_ascii_case(&mac)) && matches!(txt(&r["action"]).as_str(), "drop" | "reject") && !vrai(&r["disabled"]));
                e.clients.push(Client { nom: [txt(&b["comment"]), txt(&b["host-name"])].into_iter().find(|n| !n.is_empty()).unwrap_or_default(), ip: txt(&b["address"]), lien: "Bail DHCP".into(), actif: b["status"] == "bound", bloque, mac, ..Default::default() });
            }
        }
        for r in elements(&self.table("ip/arp").unwrap_or_default()).filter(|r| vrai(&r["complete"])) {
            // Côté Internet, la table ne montre que le fournisseur.
            let mac = txt(&r["mac-address"]).to_uppercase();
            if let Some(c) = e.clients.iter_mut().find(|c| c.mac == mac) { c.actif = true; }
        }
        if let Some((chemin, l)) = self.radios() {
            for r in elements(&l) {
                let v = |k: [&str; 2]| k.iter().map(|k| txt(&r[*k])).find(|x| !x.is_empty()).unwrap_or_default();
                let (b, frequence) = (v(["channel.band", "band"]), nombre(&r["frequency"]).or_else(|| nombre(&r["channel.frequency"])).unwrap_or(0));
                e.radios.push(Radio { id: txt(&r["name"]), normes: b.split_once('-').map(|x| x.1.replace("onlyn", "n").replace("onlyac", "ac").replace("onlyg", "g")).unwrap_or_default(), bande: if b.starts_with('2') || (2400..2500).contains(&frequence) { "2.4GHz" } else if b.starts_with('6') { "6GHz" } else if b.starts_with('5') || frequence > 5000 { "5GHz" } else { "?" }.into(), ssid: v(["configuration.ssid", "ssid"]), auto: frequence == 0,
                    canal: match frequence { 2484 => 14, x if (2400..2500).contains(&x) => (x - 2407) / 5, x if (5000..5925).contains(&x) => (x - 5000) / 5, _ => 0 } as u32, active: !vrai(&r["disabled"]), cachee: vrai(&json!(v(["configuration.hide-ssid", "hide-ssid"]))),
                    cle: Some(Secret(txt(&r["security.passphrase"]))).filter(|c| !c.0.is_empty()), ..Default::default() });
            }
            for s in elements(&self.table(&format!("{chemin}/registration-table")).unwrap_or_default()) {
                let (mac, itf) = (txt(&s["mac-address"]).to_uppercase(), txt(&s["interface"]));
                let i = e.clients.iter().position(|c| c.mac == mac).unwrap_or_else(|| { e.clients.push(Client { mac, ..Default::default() }); e.clients.len() - 1 });
                let c = &mut e.clients[i];
                c.actif = true;
                c.lien = format!("Wi-Fi {}", e.radios.iter().find(|r| r.id == itf).map_or("", |r| r.bande.trim_end_matches("GHz"))).trim_end().into();
                c.signal = [&s["signal"], &s["signal-strength"]].iter().find_map(|x| txt(x).split("dBm").next().and_then(|x| x.trim().parse().ok()));
            }
        }
        Ok(e)
    }

    /// Côté Internet pour une nouvelle règle : la liste « WAN » de la configuration d'usine, sinon la carte de la route par défaut.
    fn internet(&self, sens: &str) -> Res<(String, String)> {
        if elements(&self.table("interface/list/member")?).any(|m| m["list"] == "WAN" && !vrai(&m["disabled"])) { return Ok((format!("{sens}-interface-list"), "WAN".into())); }
        elements(&self.table("ip/dhcp-client")?).find(|c| !vrai(&c["disabled"])).map(|c| (format!("{sens}-interface"), txt(&c["interface"])))
            .ok_or(tr("Côté Internet introuvable : mets sa carte dans la liste d'interfaces « WAN » du routeur", "Internet side not found: put its interface in the router's \"WAN\" interface list").into())
    }

    /// Ajoute une règle, devant `devant` quand il y en a une.
    fn ajouter(&self, chemin: &str, mut regle: Value, devant: Option<String>) -> Res<()> {
        if let Some(d) = devant { regle["place-before"] = json!(d); }
        self.appel("PUT", chemin, Some(regle)).map(|_| ())
    }

    /// La règle doit être restée la même depuis sa lecture.
    fn filtre(&self, f: &Filtre) -> Res<String> {
        if filtres(&self.table(table_filtre(f.ip))?, f.ip).contains(f) { Ok(f.id.clone()) } else { Err(tr("Cette règle a changé entre-temps : relis la page", "This rule has changed meanwhile: reload the page").into()) }
    }

    fn bail(&self, mac: &str) -> Res<Option<Value>> { Ok(elements(&self.table("ip/dhcp-server/lease")?).find(|b| b["mac-address"].as_str().is_some_and(|m| m.eq_ignore_ascii_case(mac))).cloned()) }
}

/// Table du pare-feu : IPv4 et IPv6 sont séparés.
fn table_filtre(ip: u8) -> &'static str { if ip == 6 { "ipv6/firewall/filter" } else { "ip/firewall/filter" } }

/// Règles écrites à la main : ni celles d'usine, ni les blocages de l'app, ni celles que l'app ne sait pas montrer en entier.
fn filtres(t: &Value, ip: u8) -> Vec<Filtre> {
    const CONNUS: [&str; 19] = [".id", "chain", "action", "comment", "disabled", "dynamic", "invalid", "bytes", "packets", "protocol", "src-address", "dst-address", "src-port", "dst-port", "in-interface", "in-interface-list", "out-interface", "out-interface-list", "log"];
    elements(t).filter_map(|r| {
        let v = |k: &str| txt(&r[k]);
        let nom = v("comment");
        if vrai(&r["dynamic"]) || nom.starts_with("defconf") || nom.starts_with(BLOCAGE) || !matches!(v("action").as_str(), "accept" | "drop" | "reject") { return None; }
        // Un critère de plus (état de connexion, liste d'adresses…) : la règle dirait autre chose que ce qu'elle fait.
        if r.as_object()?.keys().any(|k| !CONNUS.contains(&k.as_str()) && k != "log-prefix" && k != "reject-with") { return None; }
        let a = |c: &str| !v(&format!("{c}-interface")).is_empty() || !v(&format!("{c}-interface-list")).is_empty();
        let sens = match (v("chain").as_str(), a("in"), a("out")) { ("forward", false, true) => "sortie", ("forward", true, false) => "entree", ("input", true, false) => "routeur", _ => return None };
        Some(Filtre { id: v(".id"), nom: if nom.is_empty() { tr("sans nom", "no name").into() } else { nom }, active: !vrai(&r["disabled"]), autorise: v("action") == "accept", ip, proto: v("protocol").replace("icmpv6", "icmp").to_uppercase(), sens: sens.into(),
            source: v("src-address"), port_source: v("src-port"), dest: v("dst-address"), port_dest: v("dst-port") })
    }).collect()
}

/// Règle d'usine qui accepte le ping.
fn ping(filtre: &Value) -> Option<&Value> { elements(filtre).find(|r| r["chain"] == "input" && r["protocol"] == "icmp" && r["action"] == "accept") }

impl Routeur for MikroTik {
    fn utilisateur(&mut self, nom: &str) { self.nom = nom.into(); }

    fn connecter(&mut self, mdp: &str) -> Res<()> { self.mdp = mdp.into(); self.table("system/resource").map(|_| ()) }

    fn lire_etape(&mut self, _: usize, e: &mut Etat) -> Res<()> { *e = self.tout()?; e.prises = self.lire_prises().unwrap_or_default(); Ok(()) }

    fn lire_prises(&mut self) -> Res<Vec<Prise>> {
        // « 1G-baseT-full », ou « 1000M-full » avant RouterOS 7.12.
        let vitesse = |t: &str| { let t = t.split('-').next().unwrap_or(""); if let Some(n) = t.strip_suffix('G') { n.parse::<f32>().ok().map(|n| (n * 1000.0) as u32) } else { t.strip_suffix('M').and_then(|n| n.parse().ok()) } };
        Ok(elements(&self.table("interface/ethernet")?).map(|p| Prise { nom: txt(&p["name"]), branchee: vrai(&p["running"]), vitesse: String::new(), max: txt(&p["advertise"]).split(',').filter_map(vitesse).max().unwrap_or(0),
            recu: txt(&p["rx-bytes"]).parse().unwrap_or(0), envoye: txt(&p["tx-bytes"]).parse().unwrap_or(0), reglage: None }).collect())
    }

    fn modifier_regle(&mut self, avant: &Regle, n: &NouvelleRegle) -> Res<String> {
        if !port(&n.ext) || !port(&n.int) { return Err(tr("Port invalide", "Invalid port").into()); }
        // Une règle de RouterOS n'a qu'un protocole : les deux à la fois en demandent une de plus, dans le même état.
        let mut p = n.proto.split(',');
        self.appel("PATCH", &format!("ip/firewall/nat/{}", avant.id), Some(json!({"protocol": p.next().unwrap_or("TCP").to_lowercase(), "dst-port": n.ext.trim(), "to-addresses": n.ip.trim(), "to-ports": n.int.trim(), "comment": n.nom.trim()})))?;
        for p in p {
            let cote = self.internet("in")?;
            let dmz = redirections(&self.table("ip/firewall/nat")?).1.map(|d| d.0);
            self.ajouter("ip/firewall/nat", json!({"chain": "dstnat", "action": "dst-nat", "protocol": p.to_lowercase(), "dst-port": n.ext.trim(), "to-addresses": n.ip.trim(), "to-ports": n.int.trim(), "comment": n.nom.trim(), "disabled": if avant.active { "false" } else { "true" }, cote.0.clone(): cote.1}), dmz)?;
        }
        Ok(tr("Règle modifiée", "Rule changed").into())
    }

    fn agir(&mut self, a: &Action) -> Res<String> {
        let non = |on: &bool| json!({"disabled": if *on { "false" } else { "true" }});
        match a {
            Action::Radio(id, on) => {
                let (chemin, l) = self.radios().ok_or(tr("Radio introuvable", "Radio not found"))?;
                let r = elements(&l).find(|r| r["name"] == id.as_str()).ok_or(tr("Radio introuvable", "Radio not found"))?;
                self.appel("PATCH", &format!("{chemin}/{}", txt(&r[".id"])), Some(non(on)))?;
            }
            Action::RegleActive(id, on) => { self.appel("PATCH", &format!("ip/firewall/nat/{id}"), Some(non(on)))?; }
            Action::SupprimerRegle(id) => { self.appel("DELETE", &format!("ip/firewall/nat/{id}"), None)?; }
            Action::AjouterRegle(n) => {
                if !port(&n.ext) || !port(&n.int) { return Err(tr("Port invalide", "Invalid port").into()); }
                let cote = self.internet("in")?;
                // La première règle qui correspond gagne : la DMZ doit rester après.
                let dmz = redirections(&self.table("ip/firewall/nat")?).1.map(|d| d.0);
                for p in n.proto.split(',') {
                    self.ajouter("ip/firewall/nat", json!({"chain": "dstnat", "action": "dst-nat", "protocol": p.to_lowercase(), "dst-port": n.ext.trim(), "to-addresses": n.ip.trim(), "to-ports": n.int.trim(), "comment": n.nom.trim(), cote.0.clone(): cote.1}), dmz.clone())?;
                }
            }
            Action::Dmz(ip) => {
                let cote = self.internet("in")?;
                if let Some((id, _)) = redirections(&self.table("ip/firewall/nat")?).1 { self.appel("DELETE", &format!("ip/firewall/nat/{id}"), None)?; }
                if let Some(ip) = ip { self.ajouter("ip/firewall/nat", json!({"chain": "dstnat", "action": "dst-nat", "to-addresses": ip, "comment": "DMZ", cote.0: cote.1}), None)?; }
            }
            Action::Ping(on, _) => {
                let l = self.table("ip/firewall/filter")?;
                let r = ping(&l).ok_or(tr("Aucune règle de ping dans le pare-feu de ce routeur : règle-le dans WinBox", "No ping rule in this router's firewall: set it in WinBox"))?;
                self.appel("PATCH", &format!("ip/firewall/filter/{}", txt(&r[".id"])), Some(non(on)))?;
            }
            Action::FiltreActif(f, on) => { let id = self.filtre(f)?; self.appel("PATCH", &format!("{}/{id}", table_filtre(f.ip)), Some(non(on)))?; }
            Action::SupprimerFiltre(f) => { let id = self.filtre(f)?; self.appel("DELETE", &format!("{}/{id}", table_filtre(f.ip)), None)?; }
            Action::AjouterFiltre(f) => {
                let f = f.propre();
                let t = self.table(table_filtre(f.ip))?;
                if let Some(x) = f.verifier(&filtres(&t, f.ip)) { return Err(x.into()); }
                let (chaine, cote) = match f.sens.as_str() { "sortie" => ("forward", "out"), "entree" => ("forward", "in"), "routeur" => ("input", "in"), _ => return Err(tr("Choisis un sens", "Choose a direction").into()) };
                let cote = self.internet(cote)?;
                // Devant les règles d'usine, sinon elles décident avant ; derrière les appareils bloqués par l'app, qui le restent.
                let devant = elements(&t).find(|r| r["chain"] == chaine && !vrai(&r["dynamic"]) && !txt(&r["comment"]).starts_with(BLOCAGE)).map(|r| txt(&r[".id"]));
                // Une règle de RouterOS n'a qu'un protocole : les deux à la fois en demandent deux.
                for p in f.proto.split(',') {
                    let mut v = json!({"chain": chaine, "action": if f.autorise { "accept" } else { "drop" }, "comment": f.nom, cote.0.clone(): cote.1});
                    let p = p.to_lowercase();
                    for (k, x) in [("protocol", if p == "icmp" && f.ip == 6 { "icmpv6" } else { &p }), ("src-address", &f.source), ("src-port", &f.port_source), ("dst-address", &f.dest), ("dst-port", &f.port_dest)] { if !x.is_empty() { v[k] = json!(x); } }
                    self.ajouter(table_filtre(f.ip), v, devant.clone())?;
                }
            }
            Action::Upnp(on) => {
                if *on && elements(&self.table("ip/upnp/interfaces")?).next().is_none() { return Err(tr("Choisis d'abord les cartes interne et externe de l'UPnP dans WinBox (IP, UPnP, Interfaces)", "First choose the internal and external UPnP interfaces in WinBox (IP, UPnP, Interfaces)").into()); }
                self.appel("POST", "ip/upnp/set", Some(json!({"enabled": if *on { "yes" } else { "no" }})))?;
            }
            Action::Bloquer(mac, true) => {
                let l = self.table("ip/firewall/filter")?;
                if elements(&l).any(|r| r["src-mac-address"].as_str().is_some_and(|m| m.eq_ignore_ascii_case(mac)) && r["action"] == "drop" && !vrai(&r["disabled"])) { return Ok(tr("Déjà bloqué", "Already blocked").into()); }
                // Tout en haut, sinon les règles d'usine laissent passer avant.
                let premiere = elements(&l).find(|r| r["chain"] == "forward" && !vrai(&r["dynamic"])).map(|r| txt(&r[".id"]));
                let cote = self.internet("out")?;
                self.ajouter("ip/firewall/filter", json!({"chain": "forward", "action": "drop", "src-mac-address": mac, "comment": format!("{BLOCAGE} {mac}"), cote.0: cote.1}), premiere)?;
            }
            Action::Bloquer(mac, false) => {
                let l = self.table("ip/firewall/filter")?;
                let v: Vec<&Value> = elements(&l).filter(|r| r["src-mac-address"].as_str().is_some_and(|m| m.eq_ignore_ascii_case(mac)) && !vrai(&r["disabled"])).collect();
                if v.iter().any(|r| !txt(&r["comment"]).starts_with(BLOCAGE)) { return Err(tr("Ce blocage n'a pas été créé par l'app : enlève-le dans WinBox", "This block was not created by the app: remove it in WinBox").into()); }
                for r in v { self.appel("DELETE", &format!("ip/firewall/filter/{}", txt(&r[".id"])), None)?; }
            }
            Action::Reserver(mac, ip) => match self.bail(mac)? {
                Some(b) => {
                    if vrai(&b["dynamic"]) { self.appel("POST", "ip/dhcp-server/lease/make-static", Some(json!({".id": b[".id"]})))?; }
                    let b = self.bail(mac)?.ok_or(tr("Bail introuvable", "Lease not found"))?;
                    self.appel("PATCH", &format!("ip/dhcp-server/lease/{}", txt(&b[".id"])), Some(json!({"address": ip})))?;
                }
                None => { self.appel("PUT", "ip/dhcp-server/lease", Some(json!({"mac-address": mac, "address": ip})))?; }
            },
            Action::Liberer(mac) => {
                let b = self.bail(mac)?.filter(|b| !vrai(&b["dynamic"])).ok_or(tr("Cette réservation n'existe plus", "This reservation no longer exists"))?;
                self.appel("DELETE", &format!("ip/dhcp-server/lease/{}", txt(&b[".id"])), None)?;
            }
            Action::Reveiller(mac) => reveiller(mac)?,
            Action::Redemarrer => { self.appel("POST", "system/reboot", Some(json!({})))?; }
            _ => return Err(tr("Non disponible sur cet appareil", "Not available on this device").into()),
        }
        Ok(tr("Changement accepté par le routeur", "Change accepted by the router").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::essais::serveur;

    #[test]
    fn durees() { assert_eq!((depuis("1w2d3h4m5s"), depuis("5m")), (788645, 300)); }

    /// Faux RouterOS : tables en mémoire, avec place-before et make-static.
    fn faux() -> MikroTik {
        let mut t = json!({"system/resource": {"board-name": "hAP ax2", "version": "7.16", "uptime": "1h", "cpu-load": "3", "free-memory": "104857600", "total-memory": "1073741824"}, "system/identity": {"name": "MikroTik"},
            "ip/dhcp-server": [{".id": "*1", "address-pool": "p", "disabled": "false"}], "ip/pool": [{"name": "p", "ranges": "192.168.88.10-192.168.88.254"}], "interface/list/member": [{"list": "WAN", "interface": "ether1"}], "ip/firewall/nat": [],
            "ip/firewall/filter": [{".id": "*2", "chain": "input", "protocol": "icmp", "action": "accept"}, {".id": "*3", "chain": "forward", "action": "fasttrack-connection"}], "ip/upnp": {"enabled": "false"}, "ip/arp": [], "ipv6/firewall/filter": [],
            "ip/dhcp-server/lease": [{".id": "*4", "mac-address": "AA:BB:CC:DD:EE:01", "address": "192.168.88.20", "host-name": "pc", "dynamic": "true", "status": "bound"}],
            "interface/wifi": [{".id": "*5", "name": "wifi1", "disabled": "false", "channel.band": "5ghz-ax", "configuration.ssid": "Maison"}], "interface/wifi/registration-table": [{"interface": "wifi1", "mac-address": "AA:BB:CC:DD:EE:01", "signal": "-55"}]});
        let mut n = 100;
        let port = serveur(move |verbe, chemin, corps| {
            let c = chemin.trim_start_matches("/rest/").to_string();
            let mut v: Value = serde_json::from_str(corps).unwrap_or_default();
            if verbe == "POST" { if c.ends_with("make-static") { t["ip/dhcp-server/lease"][0]["dynamic"] = json!("false"); } return (200, "[]".into()); }
            if verbe == "GET" { return if t[&c].is_null() { (404, r#"{"error":404,"message":"Not Found"}"#.into()) } else { (200, t[&c].to_string()) }; }
            if verbe == "PUT" {
                n += 1;
                v[".id"] = json!(format!("*{n}"));
                let l = t[&c].as_array_mut().unwrap();
                let devant = v.as_object_mut().unwrap().remove("place-before");
                let i = devant.and_then(|d| l.iter().position(|r| r[".id"] == d)).unwrap_or(l.len());
                l.insert(i, v);
                return (201, "{}".into());
            }
            let (table, id) = c.rsplit_once('/').unwrap();
            let l = t[table].as_array_mut().unwrap();
            let i = l.iter().position(|r| r[".id"] == id).unwrap();
            if verbe == "DELETE" { l.remove(i); return (204, String::new()); }
            for (k, x) in v.as_object().unwrap() { l[i][k] = x.clone(); }
            (200, "{}".into())
        });
        MikroTik { base: format!("http://127.0.0.1:{port}/rest"), ..MikroTik::new("x") }
    }

    #[test]
    fn regles_du_parefeu() {
        let mut m = faux();
        m.connecter("x").unwrap();
        m.agir(&Action::Bloquer("AA:BB:CC:DD:EE:01".into(), true)).unwrap();
        let f = Filtre { nom: "jeux".into(), ip: 4, sens: "sortie".into(), proto: "TCP,UDP".into(), port_dest: "3074".into(), ..Default::default() };
        m.agir(&Action::AjouterFiltre(f.clone())).unwrap();
        m.agir(&Action::AjouterFiltre(Filtre { nom: "ping6".into(), ip: 6, sens: "routeur".into(), proto: "ICMP".into(), autorise: true, ..Default::default() })).unwrap();
        assert!(m.agir(&Action::AjouterFiltre(f)).is_err());
        // Après l'appareil bloqué, avant les règles d'usine.
        assert_eq!(elements(&m.table("ip/firewall/filter").unwrap()).map(|r| txt(&r["comment"])).collect::<Vec<_>>(), ["", "Gipdada-Router AA:BB:CC:DD:EE:01", "jeux", "jeux", ""]);
        assert_eq!(m.table("ipv6/firewall/filter").unwrap()[0]["protocol"], "icmpv6");
        let l = Routeur::lire(&mut m).unwrap().filtres.unwrap();
        assert_eq!(l.iter().map(|f| (f.nom.as_str(), f.ip, f.proto.as_str(), f.sens.as_str(), f.active)).collect::<Vec<_>>(), [("jeux", 4, "TCP", "sortie", true), ("jeux", 4, "UDP", "sortie", true), ("ping6", 6, "ICMP", "routeur", true)]);
        m.agir(&Action::FiltreActif(l[0].clone(), false)).unwrap();
        assert!(m.agir(&Action::SupprimerFiltre(l[0].clone())).is_err());
        m.agir(&Action::SupprimerFiltre(l[2].clone())).unwrap();
        let l = Routeur::lire(&mut m).unwrap().filtres.unwrap();
        assert_eq!(l.iter().map(|f| f.active).collect::<Vec<_>>(), [false, true]);
        // Une règle avec un critère que l'app ne montre pas n'est pas listée.
        assert!(filtres(&json!([{"chain": "forward", "action": "drop", "in-interface-list": "WAN", "connection-state": "new"}]), 4).is_empty());
    }

    #[test]
    fn lecture_et_reglages() {
        let mut m = faux();
        m.connecter("x").unwrap();
        let mac = "AA:BB:CC:DD:EE:01".to_string();
        let e = Routeur::lire(&mut m).unwrap();
        assert!(e.principal && e.reservations.is_empty() && e.parefeu.as_ref().is_some_and(|p| p.ping4 && p.dmz.is_none()), "{e:?}");
        assert_eq!((e.plage_dhcp.as_str(), e.clients.len(), e.clients[0].lien.as_str(), e.clients[0].signal, e.radios[0].bande.as_str()), ("192.168.88.10 à 192.168.88.254", 1, "Wi-Fi 5", Some(-55), "5GHz"));
        m.agir(&Action::Dmz(Some("192.168.88.9".into()))).unwrap();
        m.agir(&Action::AjouterRegle(NouvelleRegle { nom: "web".into(), proto: "TCP,UDP".into(), ext: "8080".into(), int: "80".into(), ip: "192.168.88.20".into() })).unwrap();
        m.agir(&Action::Bloquer(mac.clone(), true)).unwrap();
        m.agir(&Action::Reserver(mac.clone(), "192.168.88.30".into())).unwrap();
        m.agir(&Action::Ping(false, false)).unwrap();
        m.agir(&Action::Radio("wifi1".into(), false)).unwrap();
        // La DMZ reste derrière les redirections, le blocage passe devant les règles d'usine.
        assert_eq!(elements(&m.table("ip/firewall/nat").unwrap()).map(|r| txt(&r["comment"])).collect::<Vec<_>>(), ["web", "web", "DMZ"]);
        assert_eq!(m.table("ip/firewall/filter").unwrap()[1]["src-mac-address"], mac.as_str());
        let e = Routeur::lire(&mut m).unwrap();
        assert_eq!((e.regles.len(), e.regles[0].dest.as_str(), e.clients[0].bloque, e.reservations[0].ip.as_str(), e.radios[0].active), (2, "192.168.88.20:80", true, "192.168.88.30", false));
        assert!(e.parefeu.is_some_and(|p| !p.ping4 && p.dmz.as_deref() == Some("192.168.88.9")));
        m.agir(&Action::RegleActive(e.regles[0].id.clone(), false)).unwrap();
        m.modifier_regle(&Regle { active: false, ..e.regles[0].clone() }, &NouvelleRegle { nom: "neuve".into(), proto: "UDP".into(), ext: "9090".into(), int: "90".into(), ip: "192.168.88.21".into() }).unwrap();
        let x = Routeur::lire(&mut m).unwrap().regles[0].clone();
        assert_eq!((x.id == e.regles[0].id, x.description.as_str(), x.protocole.as_str(), x.port_ext.as_str(), x.dest.as_str(), x.active), (true, "neuve", "UDP", "9090", "192.168.88.21:90", false));
        m.agir(&Action::SupprimerRegle(e.regles[1].id.clone())).unwrap();
        m.agir(&Action::Bloquer(mac.clone(), false)).unwrap();
        m.agir(&Action::Liberer(mac)).unwrap();
        m.agir(&Action::Dmz(None)).unwrap();
        let e = Routeur::lire(&mut m).unwrap();
        assert!(e.regles.len() == 1 && !e.regles[0].active && e.reservations.is_empty() && e.parefeu.unwrap().dmz.is_none());
        assert!(m.agir(&Action::Upnp(true)).is_err());
    }
}
