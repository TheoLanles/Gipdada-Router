//! Freebox (API Freebox OS v4, documentée sur dev.freebox.fr). Pas de mot de passe : on autorise l'app sur la Freebox.
use crate::langue::{f, tr};
use crate::modele::*;
use serde_json::{json, Value};
use std::{collections::HashMap, thread::sleep, time::Duration};

const APP: &str = "ovh.gipdada.router";

pub struct Freebox { http: ureq::Agent, base: String, jeton: String, session: String, reglages: bool }

fn onde(bande: &Value) -> String { match txt(bande).as_str() { "2d4g" => "Wi-Fi 2,4".into(), "5g" => "Wi-Fi 5".into(), "6g" => "Wi-Fi 6".into(), _ => "Wi-Fi".into() } }

impl Freebox {
    pub fn new(ip: &str) -> Self { Self { http: agent(), base: format!("http://{ip}/api"), jeton: String::new(), session: String::new(), reglages: false } }

    /// Err((code d'erreur Freebox, message)).
    fn demande(&self, verbe: &str, chemin: &str, corps: Option<&Value>) -> Result<Value, (String, String)> {
        let r = self.http.request(verbe, &format!("{}/{chemin}", self.base)).set("X-Fbx-App-Auth", &self.session);
        let r = match corps { Some(c) => r.send_json(c.clone()), None => r.call() };
        let r = match r { Ok(r) | Err(ureq::Error::Status(_, r)) => r, Err(ureq::Error::Transport(t)) => return Err((String::new(), f!("Freebox injoignable ({})" => "Freebox unreachable ({})", t.kind()))) };
        let code = r.status();
        let mut v: Value = r.into_json().map_err(|_| (String::new(), f!("{chemin} : erreur HTTP {code}" => "{chemin}: HTTP error {code}")))?;
        if v["success"] == true { Ok(v["result"].take()) } else { Err((txt(&v["error_code"]), f!("{chemin} : {}" => "{chemin}: {}", txt(&v["msg"])))) }
    }

    fn ouvrir(&mut self) -> Res<()> {
        let d = self.demande("GET", "v4/login/", None).map_err(|e| e.1)?;
        let p = hex(&hmac::<sha1::Sha1>(self.jeton.as_bytes(), txt(&d["challenge"]).as_bytes()));
        match self.demande("POST", "v4/login/session/", Some(&json!({"app_id": APP, "password": p}))) {
            Ok(s) => { self.session = txt(&s["session_token"]); self.reglages = s["permissions"]["settings"] == true; Ok(()) }
            Err((c, _)) if c == "invalid_token" => { self.jeton.clear(); Err(tr("Mot de passe refusé : l'autorisation a été retirée sur la Freebox, redemande l'accès", "Password rejected: the authorisation was removed on the Freebox, request access again").into()) }
            Err(e) => Err(e.1),
        }
    }

    /// Demande l'accès ; quelqu'un doit accepter sur l'écran de la Freebox.
    fn autoriser(&mut self) -> Res<()> {
        let v = self.demande("POST", "v4/login/authorize/", Some(&json!({"app_id": APP, "app_name": "Gipdada-Router", "app_version": env!("CARGO_PKG_VERSION"), "device_name": tr("PC Windows", "Windows PC")}))).map_err(|e| e.1)?;
        for _ in 0..120 {
            let s = self.demande("GET", &format!("v4/login/authorize/{}", txt(&v["track_id"])), None).map_err(|e| e.1)?;
            match s["status"].as_str().unwrap_or("") {
                "granted" => { self.jeton = txt(&v["app_token"]); return Ok(()); }
                "pending" => sleep(Duration::from_secs(1)),
                "denied" => return Err(tr("Accès refusé sur l'écran de la Freebox", "Access denied on the Freebox screen").into()),
                _ => break,
            }
        }
        Err(tr("Personne n'a accepté sur la Freebox à temps : recommence", "Nobody accepted on the Freebox in time: try again").into())
    }

    fn appel(&mut self, verbe: &str, chemin: &str, corps: Option<Value>) -> Res<Value> {
        if self.jeton.is_empty() { return Err(tr("Non connecté", "Not connected").into()); }
        for essai in 0..2 {
            if self.session.is_empty() { self.ouvrir()?; }
            match self.demande(verbe, chemin, corps.as_ref()) {
                Err((c, _)) if c == "auth_required" && essai == 0 => self.session.clear(),
                Err((c, _)) if c == "insufficient_rights" => return Err(tr("Modification non autorisée : dans Freebox OS, Paramètres, Gestion des accès, Applications, coche « Modification des réglages de la Freebox »", "Changes not allowed: in Freebox OS, Paramètres, Gestion des accès, Applications, tick \"Modification des réglages de la Freebox\"").into()),
                r => return r.map_err(|e| e.1),
            }
        }
        Err(tr("Session refusée", "Session rejected").into())
    }

    fn lire(&mut self, chemin: &str) -> Res<Value> { self.appel("GET", chemin, None) }

    fn lire_infos(&mut self, e: &mut Etat) -> Res<()> {
        let s = self.lire("v4/system/")?;
        e.infos = vec![("Modèle".into(), txt(&s["board_name"])), ("Logiciel".into(), txt(&s["firmware_version"])), ("Allumée depuis".into(), nombre(&s["uptime_val"]).map(duree).unwrap_or_default())];
        match self.lire("v4/connection/") {
            Ok(c) => {
                let debit = |k: &str| nombre(&c[k]).map(|n| format!("{} Mbit/s", n / 1_000_000)).unwrap_or_default();
                e.infos.extend([("Internet".into(), if c["state"] == "up" { "Connecté".into() } else { "Coupé".into() }), ("Adresse IPv4".into(), txt(&c["ipv4"])), ("Adresse IPv6".into(), txt(&c["ipv6"])),
                    ("Débit descendant max".into(), debit("bandwidth_down")), ("Débit montant max".into(), debit("bandwidth_up"))]);
            }
            Err(x) => e.avertissements.push(x),
        }
        e.infos.retain(|i| !i.1.is_empty());
        if !self.reglages { e.avertissements.push(tr("Lecture seule : dans Freebox OS, Paramètres, Gestion des accès, Applications, coche « Modification des réglages de la Freebox »", "Read-only: in Freebox OS, Paramètres, Gestion des accès, Applications, tick \"Modification des réglages de la Freebox\"").into()); }
        Ok(())
    }

    fn lire_wifi(&mut self, e: &mut Etat) -> Res<()> {
        e.principal = true;
        e.wifi = Some(self.lire("v2/wifi/config/")?["enabled"] == true);
        let (bornes, reseaux) = (self.lire("v2/wifi/ap/")?, self.lire("v2/wifi/bss/")?);
        for b in bornes.as_array().into_iter().flatten() {
            let id = txt(&b["id"]);
            let combinaisons = self.lire(&format!("v2/wifi/ap/{id}/allowed_channel_comb")).unwrap_or_default();
            let mut canaux: Vec<u32> = combinaisons.as_array().into_iter().flatten().filter(|c| c["band"] == b["config"]["band"]).filter_map(|c| nombre(&c["primary"])).map(|c| c as u32).collect();
            canaux.sort();
            canaux.dedup();
            let bss = reseaux.as_array().into_iter().flatten().find(|r| txt(&r["phy_id"]) == id).map(|r| r["config"].clone()).unwrap_or_default();
            let ht = &b["config"]["ht"];
            let normes = [("ht_enabled", "n"), ("ac_enabled", "ac"), ("he_enabled", "ax"), ("eht_enabled", "be")].into_iter().filter(|(k, _)| ht[*k] == true).map(|x| x.1).collect::<Vec<_>>().join("/");
            e.radios.push(Radio {
                normes, cachee: bss["hide_ssid"] == true, cle: bss["key"].as_str().filter(|k| !k.is_empty()).map(|k| Secret(k.into())),
                bande: match txt(&b["config"]["band"]).as_str() { "2d4g" => "2.4GHz".into(), "5g" => "5GHz".into(), "6g" => "6GHz".into(), x => x.into() },
                ssid: txt(&bss["ssid"]),
                canal: nombre(&b["status"]["primary_channel"]).unwrap_or(0) as u32, auto: nombre(&b["config"]["primary_channel"]) == Some(0),
                largeur: format!("{} MHz", txt(&b["status"]["channel_width"])), active: b["status"]["state"] == "active", canaux, id, ..Default::default() });
        }
        Ok(())
    }

    fn appels(&mut self) -> Res<Telephone> {
        let mut l = self.lire("v4/call/log/")?.as_array().cloned().unwrap_or_default();
        l.sort_by_key(|a| std::cmp::Reverse(nombre(&a["datetime"])));
        Ok(Telephone { lignes: vec![], appels: l.iter().map(|a| {
            let (nom, numero) = (txt(&a["name"]), txt(&a["number"]));
            Appel { entrant: a["type"] != "outgoing", manque: a["type"] == "missed", nom: if nom == numero { String::new() } else { nom }, numero, date: crate::livebox::date(&json!(iso(nombre(&a["datetime"]).unwrap_or(0)))), duree: nombre(&a["duration"]).unwrap_or(0) }
        }).collect() })
    }

    fn les_prises(&mut self) -> Res<Vec<Prise>> {
        let mut l = vec![];
        for p in self.lire("v4/switch/status/")?.as_array().into_iter().flatten() {
            let (id, on) = (txt(&p["id"]), p["link"] == "up");
            let s = self.lire(&format!("v4/switch/port/{id}/stats")).unwrap_or_default();
            let octets = |k: &str| nombre(&s[k]).unwrap_or(0) as u64;
            l.push(Prise { nom: format!("Port {id}"), branchee: on, vitesse: if on { debit(txt(&p["speed"]).parse().unwrap_or(0)) } else { String::new() }, recu: octets("rx_good_bytes"), envoye: octets("tx_bytes"), max: 0, reglage: None });
        }
        l.sort_by(|a, b| a.nom.cmp(&b.nom));
        Ok(l)
    }

    fn lire_regles(&mut self, e: &mut Etat) -> Res<()> {
        for r in self.lire("v4/fw/redir/")?.as_array().into_iter().flatten() {
            let (a, b) = (nombre(&r["wan_port_start"]).unwrap_or(0), nombre(&r["wan_port_end"]).unwrap_or(0));
            let l = nombre(&r["lan_port"]).unwrap_or(0);
            let plage = |a: i64, b: i64| if a == b { a.to_string() } else { format!("{a}-{b}") };
            let nom = txt(&r["comment"]);
            e.regles.push(Regle { id: txt(&r["id"]), description: if nom.is_empty() { tr("(sans nom)", "(no name)").into() } else { nom }, origine: "webui".into(), protocole: txt(&r["ip_proto"]).to_uppercase(), port_ext: plage(a, b),
                dest: format!("{}:{}", txt(&r["lan_ip"]), plage(l, l + b - a)), active: r["enabled"] == true });
        }
        // Erreur normale quand l'UPnP est coupé.
        for r in self.lire("v4/upnpigd/redir/").unwrap_or_default().as_array().into_iter().flatten() {
            e.regles.push(Regle { id: format!("upnp {}", txt(&r["id"])), description: txt(&r["desc"]), origine: "upnp".into(), protocole: txt(&r["proto"]).to_uppercase(), port_ext: txt(&r["ext_port"]),
                dest: format!("{}:{}", txt(&r["int_ip"]), txt(&r["int_port"])), active: r["enabled"] == true });
        }
        Ok(())
    }

    fn lire_parefeu(&mut self, e: &mut Etat) -> Res<()> {
        let (c, u, d) = (self.lire("v4/connection/config/")?, self.lire("v4/upnpigd/config/")?, self.lire("v4/fw/dmz/")?);
        e.parefeu = Some(Parefeu { ping4: c["ping"] == true, upnp: u["enabled"] == true, dmz: (d["enabled"] == true).then(|| txt(&d["ip"])), ..Default::default() });
        Ok(())
    }

    fn lire_dhcp(&mut self, e: &mut Etat) -> Res<()> {
        e.reservations = self.lire("v4/dhcp/static_lease/")?.as_array().into_iter().flatten().map(|r| Reservation { mac: txt(&r["mac"]).to_uppercase(), ip: txt(&r["ip"]) }).collect();
        let c = self.lire("v4/dhcp/config/")?;
        if c["enabled"] == true { e.plage_dhcp = format!("{} à {}", txt(&c["ip_range_start"]), txt(&c["ip_range_end"])); }
        Ok(())
    }

    /// Freebox Player. Son état demande un droit à part, et les modèles sous Android ne le donnent pas.
    fn lecteurs(&mut self, clients: &mut [Client]) {
        for p in self.lire("latest/player/").unwrap_or_default().as_array().into_iter().flatten() {
            let mac = txt(&p["mac"]).to_uppercase();
            let Some(c) = clients.iter_mut().find(|c| c.mac == mac) else { continue };
            c.role = Role::Decodeur;
            c.ajouter("Modèle", txt(&p["device_model"]));
            if p["reachable"] != true || p["api_available"] != true { continue; }
            let version = txt(&p["api_version"]).split('.').next().and_then(|v| v.parse::<u32>().ok()).unwrap_or(6);
            if let Ok(s) = self.lire(&format!("latest/player/{}/api/v{version}/status/", txt(&p["id"]))) {
                c.ajouter("État", match txt(&s["power_state"]).as_str() { "running" => "En marche", "standby" => "En veille", _ => "" });
            }
        }
    }

    /// Répéteurs Wi-Fi de Free, et les appareils reliés à chacun. Free ne documente pas ces pages : une erreur n'est pas signalée.
    fn repeteurs(&mut self, clients: &mut Vec<Client>) {
        for r in self.lire("latest/repeater/").unwrap_or_default().as_array().into_iter().flatten() {
            let mac = txt(&r["main_mac"]).to_uppercase();
            if mac.is_empty() { continue; }
            let actif = r["connection"] == "connected";
            if !clients.iter().any(|c| c.mac == mac) { clients.push(Client { mac: mac.clone(), ip: txt(&r["ip"]["v4"]), ..Default::default() }); }
            let Some(c) = clients.iter_mut().find(|c| c.mac == mac) else { continue };
            (c.actif, c.role) = (actif, Role::Repeteur);
            let nom = txt(&r["name"]);
            if !nom.is_empty() { c.nom = nom; }
            c.ajouter("Modèle", txt(&r["model"]));
            c.ajouter("Logiciel", txt(&r["firmware_version"]));
            // La liaison dont la Freebox se sert vers le répéteur.
            if let Some(b) = r["backhaul"].as_array().into_iter().flatten().find(|b| b["best"] == true) {
                (c.lien, c.signal) = if b["type"] == "wifi" { (onde(&b["band"]), nombre(&b["signal"]).filter(|s| *s < 0)) } else { ("Câble".into(), None) };
            }
            if !actif { continue; }
            let l = self.lire(&format!("latest/repeater/{}/host/", txt(&r["id"]))).unwrap_or_default();
            let mut enfants = vec![];
            for h in l.as_array().into_iter().flatten() {
                let m = Some(txt(&h["l2ident"]["id"])).filter(|m| !m.is_empty()).unwrap_or_else(|| txt(&h["l2ident"][0]["id"])).to_uppercase();
                let a = &h["access_point"];
                if let Some(c) = clients.iter_mut().find(|c| c.mac == m && a["connectivity_type"] == "wifi") {
                    (c.lien, c.signal) = (onde(&a["wifi_information"]["band"]), nombre(&a["wifi_information"]["signal"]).filter(|s| *s < 0));
                }
                enfants.push(m);
            }
            crate::equipements::relier(clients, &mac, &enfants);
        }
    }

    fn lire_appareils(&mut self, e: &mut Etat) -> Res<()> {
        let mut ondes: HashMap<String, (String, Option<i64>)> = HashMap::new();
        for r in e.radios.clone() {
            for s in self.lire(&format!("v2/wifi/ap/{}/stations/", r.id)).unwrap_or_default().as_array().into_iter().flatten() {
                ondes.insert(txt(&s["mac"]).to_uppercase(), (format!("Wi-Fi {}", r.bande.trim_end_matches("GHz")), nombre(&s["signal"])));
            }
        }
        let bloques: Vec<String> = self.lire("v4/parental/filter/").unwrap_or_default().as_array().into_iter().flatten().filter(|f| f["forced"] == true && f["forced_mode"] == "denied")
            .flat_map(|f| f["macs"].as_array().cloned().unwrap_or_default()).map(|m| txt(&m).to_uppercase()).collect();
        for h in self.lire("v4/lan/browser/pub/")?.as_array().into_iter().flatten() {
            let mac = txt(&h["l2ident"]["id"]);
            let mac = if mac.is_empty() { txt(&h["l2ident"][0]["id"]) } else { mac }.to_uppercase();
            if mac.is_empty() { continue; }
            let ips = |af: &str| h["l3connectivities"].as_array().into_iter().flatten().filter(|c| c["af"] == af).map(|c| (c["active"] == true, txt(&c["addr"]))).collect::<Vec<_>>();
            let v4 = ips("ipv4");
            let (lien, signal) = ondes.get(&mac).cloned().unwrap_or((if h["active"] == true { "Câble".into() } else { String::new() }, None));
            let details = [("Fabricant", txt(&h["vendor_name"])), ("Type", txt(&h["host_type"])), ("Adresses IPv6", ips("ipv6").into_iter().map(|x| x.1).collect::<Vec<_>>().join("\n"))];
            e.clients.push(Client { nom: txt(&h["primary_name"]), ip: v4.iter().find(|x| x.0).or(v4.first()).map(|x| x.1.clone()).unwrap_or_default(), bloque: bloques.contains(&mac), lien, signal, actif: h["active"] == true,
                details: details.into_iter().filter(|d| !d.1.is_empty()).map(|(k, v)| (k.into(), v)).collect(), mac,
                ..Default::default() });
        }
        self.lecteurs(&mut e.clients);
        self.repeteurs(&mut e.clients);
        Ok(())
    }

    /// Réseau diffusé par une radio.
    fn bss(&mut self, radio: &str) -> Res<String> {
        self.lire("v2/wifi/bss/")?.as_array().into_iter().flatten().find(|r| txt(&r["phy_id"]) == radio).map(|r| txt(&r["id"])).ok_or(tr("Réseau Wi-Fi introuvable", "Wi-Fi network not found").into())
    }

    fn bloquer(&mut self, mac: &str, oui: bool) -> Res<()> {
        let l = self.lire("v4/parental/filter/")?;
        let f = l.as_array().into_iter().flatten().find(|f| f["macs"].as_array().is_some_and(|m| m.iter().any(|m| txt(m).eq_ignore_ascii_case(mac))));
        if f.is_some_and(|f| f["macs"].as_array().is_some_and(|m| m.len() > 1)) { return Err(tr("Cet appareil partage une règle de contrôle parental avec d'autres : modifie-la dans Freebox OS", "This device shares a parental control rule with others: change it in Freebox OS").into()); }
        let id = match f { Some(f) => txt(&f["id"]), None if !oui => return Ok(()), None => txt(&self.appel("POST", "v4/parental/filter/", Some(json!({"macs": [mac]})))?["id"]) };
        self.appel("PUT", &format!("v4/parental/filter/{id}"), Some(if oui { json!({"forced": true, "forced_mode": "denied"}) } else { json!({"forced": false}) }))?;
        Ok(())
    }
}

impl Routeur for Freebox {
    fn lire_prises(&mut self) -> Res<Vec<Prise>> { self.les_prises() }
    fn jeton(&self) -> Option<String> { Some(self.jeton.clone()) }

    /// `jeton` vide : première fois, il faut accepter sur la Freebox.
    fn connecter(&mut self, jeton: &str) -> Res<()> {
        self.session.clear();
        self.jeton = jeton.into();
        if jeton.is_empty() { self.autoriser()?; }
        self.ouvrir()
    }

    fn etapes(&self) -> usize { 6 }

    fn lire_etape(&mut self, n: usize, e: &mut Etat) -> Res<()> {
        let r = match n { 0 => return self.lire_infos(e), 1 => self.lire_wifi(e), 2 => self.lire_regles(e), 3 => self.lire_parefeu(e), 4 => self.lire_dhcp(e), _ => self.lire_appareils(e) };
        if let Err(x) = r { e.avertissements.push(x); }
        // Facultatif : droits de l'application, ou modèle sans téléphone.
        if n == 1 { e.prises = self.les_prises().unwrap_or_default(); e.telephone = self.appels().ok(); }
        Ok(())
    }

    fn modifier_regle(&mut self, avant: &Regle, n: &NouvelleRegle) -> Res<String> {
        let ((a, b), (l, _)) = (ports(&n.ext).ok_or(tr("Port externe invalide", "Invalid external port"))?, ports(&n.int).ok_or(tr("Port interne invalide", "Invalid internal port"))?);
        // Une règle de la Freebox n'a qu'un protocole : les deux à la fois en demandent une de plus, dans le même état.
        let mut p = n.proto.split(',');
        let corps = |p: &str| json!({"enabled": avant.active, "comment": n.nom.trim(), "ip_proto": p.to_lowercase(), "wan_port_start": a, "wan_port_end": b, "lan_port": l, "lan_ip": n.ip.trim()});
        self.appel("PUT", &format!("v4/fw/redir/{}", avant.id), Some(corps(p.next().unwrap_or("TCP"))))?;
        for p in p { let mut c = corps(p); c["src_ip"] = json!("0.0.0.0"); self.appel("POST", "v4/fw/redir/", Some(c))?; }
        Ok(tr("Règle modifiée", "Rule changed").into())
    }

    fn agir(&mut self, a: &Action) -> Res<String> {
        let (verbe, chemin, corps) = match a {
            Action::Wifi(on) => ("PUT", "v2/wifi/config/".into(), Some(json!({"enabled": on}))),
            Action::Canal(id, c) => ("PUT", format!("v2/wifi/ap/{id}"), Some(json!({"config": {"primary_channel": c.unwrap_or(0), "secondary_channel": 0}}))),
            Action::Reseau(radios, nom, cle) => {
                for r in radios {
                    let mut c = json!({"ssid": nom});
                    if let Some(k) = cle { c["key"] = json!(k.0); }
                    let id = self.bss(r)?;
                    self.appel("PUT", &format!("v2/wifi/bss/{id}"), Some(json!({"config": c})))?;
                }
                return Ok(tr("Wi-Fi modifié", "Wi-Fi changed").into());
            }
            Action::Cacher(r, oui) => ("PUT", format!("v2/wifi/bss/{}", self.bss(r)?), Some(json!({"config": {"hide_ssid": oui}}))),
            Action::Plage(a, b) => ("PUT", "v4/dhcp/config/".into(), Some(json!({"ip_range_start": a, "ip_range_end": b}))),
            Action::RegleActive(id, on) => ("PUT", format!("v4/fw/redir/{id}"), Some(json!({"enabled": on}))),
            Action::SupprimerRegle(id) => ("DELETE", id.strip_prefix("upnp ").map_or_else(|| format!("v4/fw/redir/{id}"), |i| format!("v4/upnpigd/redir/{i}")), None),
            Action::AjouterRegle(n) => {
                let ((a, b), (l, _)) = (ports(&n.ext).ok_or(tr("Port externe invalide", "Invalid external port"))?, ports(&n.int).ok_or(tr("Port interne invalide", "Invalid internal port"))?);
                for p in n.proto.split(',') {
                    self.appel("POST", "v4/fw/redir/", Some(json!({"enabled": true, "comment": n.nom.trim(), "ip_proto": p.to_lowercase(), "wan_port_start": a, "wan_port_end": b, "lan_port": l, "lan_ip": n.ip.trim(), "src_ip": "0.0.0.0"})))?;
                }
                return Ok(tr("Règle créée", "Rule created").into());
            }
            Action::Ping(on, _) => ("PUT", "v4/connection/config/".into(), Some(json!({"ping": on}))),
            Action::Upnp(on) => ("PUT", "v4/upnpigd/config/".into(), Some(json!({"enabled": on}))),
            Action::Dmz(ip) => ("PUT", "v4/fw/dmz/".into(), Some(match ip { Some(i) => json!({"enabled": true, "ip": i}), None => json!({"enabled": false}) })),
            Action::Reserver(mac, ip) => {
                let existe = self.lire("v4/dhcp/static_lease/")?.as_array().into_iter().flatten().find(|r| txt(&r["mac"]).eq_ignore_ascii_case(mac)).map(|r| txt(&r["id"]));
                match existe { Some(id) => ("PUT", format!("v4/dhcp/static_lease/{id}"), Some(json!({"ip": ip}))), None => ("POST", "v4/dhcp/static_lease/".into(), Some(json!({"mac": mac, "ip": ip}))) }
            }
            Action::Liberer(mac) => ("DELETE", format!("v4/dhcp/static_lease/{mac}"), None),
            Action::Reveiller(mac) => ("POST", "v4/lan/wol/pub/".into(), Some(json!({"mac": mac, "password": ""}))),
            Action::Renommer(mac, nom) => { let id = format!("ether-{}", mac.to_lowercase()); ("PUT", format!("v4/lan/browser/pub/{id}/"), Some(json!({"id": id, "primary_name": nom}))) }
            Action::Bloquer(mac, b) => { self.bloquer(mac, *b)?; return Ok(tr("Accès modifié", "Access changed").into()); }
            Action::Redemarrer => ("POST", "v4/system/reboot/".into(), None),
            _ => return Err(tr("Non disponible sur la Freebox", "Not available on the Freebox").into()),
        };
        self.appel(verbe, &chemin, corps)?;
        Ok(tr("Commande acceptée par la Freebox", "Command accepted by the Freebox").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::essais::serveur;

    #[test]
    fn autorisation_lecture_et_regles() {
        let mut regles: Vec<Value> = vec![];
        let (mut bss, mut dhcp) = (json!({"id": "aa:bb", "phy_id": 0, "config": {"ssid": "Freebox", "key": "vieille-cle"}}), json!({"enabled": true}));
        let port = serveur(move |verbe, chemin, corps| {
            let c: Value = serde_json::from_str(corps).unwrap_or_default();
            let bon = hex(&hmac::<sha1::Sha1>(b"jeton", b"defi"));
            let r = match (verbe, chemin.trim_start_matches("/api/")) {
                ("POST", "v4/login/authorize/") => json!({"app_token": "jeton", "track_id": 7}),
                ("GET", "v4/login/authorize/7") => json!({"status": "granted"}),
                ("GET", "v4/login/") => json!({"challenge": "defi"}),
                ("POST", "v4/login/session/") => if c["password"] == bon.as_str() { json!({"session_token": "s", "permissions": {"settings": true}}) }
                    else { return (403, json!({"success": false, "error_code": "invalid_token", "msg": "x"}).to_string()) },
                ("POST", "v4/fw/redir/") => { let mut n = c.clone(); n["id"] = json!(regles.len() + 1); regles.push(n); json!({}) }
                ("PUT", "v4/fw/redir/1") => { regles[0]["enabled"] = c["enabled"].clone(); json!({}) }
                ("GET", "v4/fw/redir/") => json!(regles),
                ("GET", "v2/wifi/ap/") => json!([{"id": 0, "config": {"band": "5g"}}]),
                ("GET", "v2/wifi/bss/") => json!([bss]),
                ("PUT", "v2/wifi/bss/aa:bb") => { for (k, x) in c["config"].as_object().unwrap() { bss["config"][k] = x.clone(); } json!({}) }
                ("GET", "v4/dhcp/config/") => dhcp.clone(),
                ("PUT", "v4/dhcp/config/") => { for (k, x) in c.as_object().unwrap() { dhcp[k] = x.clone(); } json!({}) }
                ("GET", "v4/lan/browser/pub/") => json!([{"primary_name": "tv", "active": true, "l2ident": {"id": "00:24:d4:7e:00:4c"}, "l3connectivities": [{"addr": "192.168.1.5", "af": "ipv4", "active": true}]}]),
                ("GET", "latest/player/") => json!([{"id": 1, "mac": "00:24:d4:7e:00:4c", "device_model": "fbx7hd", "reachable": true, "api_available": true, "api_version": "6.0"}]),
                ("GET", "latest/player/1/api/v6/status/") => json!({"power_state": "standby"}),
                ("GET", "latest/repeater/") => json!([{"id": 2, "name": "Étage", "connection": "connected", "main_mac": "02:00:00:00:00:02", "model": "fbxwmr-r1", "ip": {"v4": "192.168.1.6"}, "backhaul": [{"type": "wifi", "band": "5g", "signal": -58, "best": true}]}]),
                ("GET", "latest/repeater/2/host/") => json!([{"l2ident": {"id": "00:24:d4:7e:00:4c"}, "access_point": {"connectivity_type": "wifi", "wifi_information": {"band": "2d4g", "signal": -61}}}]),
                ("GET", _) => json!({}),
                _ => return (404, "{}".into()),
            };
            (200, json!({"success": true, "result": r}).to_string())
        });
        let mut f = Freebox::new("x");
        f.base = format!("http://127.0.0.1:{port}/api");
        assert!(f.connecter("ancien").unwrap_err().starts_with("Mot de passe refusé"));
        f.connecter("").unwrap();
        assert_eq!(f.jeton().as_deref(), Some("jeton"));
        f.agir(&Action::AjouterRegle(NouvelleRegle { nom: "jeu".into(), proto: "TCP,UDP".into(), ext: "5000-5002".into(), int: "6000-6002".into(), ip: "192.168.1.5".into() })).unwrap();
        f.agir(&Action::RegleActive("1".into(), false)).unwrap();
        assert!(f.modifier_regle(&Regle { id: "1".into(), ..Default::default() }, &NouvelleRegle { nom: "x".into(), proto: "TCP".into(), ext: "abc".into(), int: "1".into(), ip: "192.168.1.5".into() }).is_err());
        f.agir(&Action::Reseau(vec!["0".into()], "Maison".into(), None)).unwrap();
        f.agir(&Action::Cacher("0".into(), true)).unwrap();
        f.agir(&Action::Plage("192.168.1.20".into(), "192.168.1.90".into())).unwrap();
        let e = Routeur::lire(&mut f).unwrap();
        assert_eq!((e.radios[0].ssid.as_str(), e.radios[0].cachee, e.radios[0].cle.clone().unwrap().0.as_str(), e.plage_dhcp.as_str()), ("Maison", true, "vieille-cle", "192.168.1.20 à 192.168.1.90"));
        assert!(e.avertissements.is_empty(), "{:?}", e.avertissements);
        assert_eq!((e.regles.len(), e.regles[0].dest.as_str(), e.regles[0].port_ext.as_str(), e.regles[0].active), (2, "192.168.1.5:6000-6002", "5000-5002", false));
        assert_eq!((e.clients[0].nom.as_str(), e.clients[0].ip.as_str(), e.clients[0].mac.as_str()), ("tv", "192.168.1.5", "00:24:D4:7E:00:4C"));
        let (tv, r) = (&e.clients[0], &e.clients[1]);
        assert_eq!((tv.role(), tv.detail("État"), tv.borne.as_str(), tv.lien.as_str(), tv.signal), (Role::Decodeur, "En veille", r.mac.as_str(), "Wi-Fi 2,4", Some(-61)));
        assert_eq!((r.role(), r.nom.as_str(), r.signal, r.detail("Appareils connectés")), (Role::Repeteur, "Étage", Some(-58), "1"));
    }
}
