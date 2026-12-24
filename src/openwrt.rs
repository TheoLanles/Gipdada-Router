//! Routeurs sous OpenWrt : ubus en JSON-RPC (POST /ubus).
//! En réplique (point d'accès derrière une box), seul le Wi-Fi est réglable. En routeur principal, tout l'est.
use crate::langue::{f, tr};
use crate::modele::*;
use serde_json::{json, Value};
use std::{collections::HashMap, thread::sleep, time::Duration};

#[path = "openwrt_plus.rs"]
mod plus;
#[path = "openwrt_maj.rs"]
mod maj;

pub struct OpenWrt { maj: MajRouteur, /** Service officiel de mise à jour. */ asu: String, voisins: Vec<Voisin>, journal: Vec<String>, http: ureq::Agent, ip: String, url: String, session: String, nom: String, mdp: String }

const ANONYME: &str = "00000000000000000000000000000000";

impl OpenWrt {
    pub fn new(ip: &str) -> Self {
        Self { maj: MajRouteur::default(), asu: maj::SERVICE.into(), voisins: vec![], journal: vec![], http: agent(), ip: ip.into(), url: format!("http://{ip}/ubus"), session: String::new(), nom: "root".into(), mdp: String::new() }
    }

    /// Renvoie (code ubus, données). Le code 6 signifie « accès refusé ».
    fn ubus(&self, session: &str, objet: &str, methode: &str, p: &Value) -> Res<(i64, Value)> {
        let r: Value = self.http.post(&self.url)
            .send_json(json!({"jsonrpc": "2.0", "id": 1, "method": "call", "params": [session, objet, methode, p]}))
            .map_err(|e| f!("Routeur injoignable : {e}" => "Router unreachable: {e}"))?
            .into_json().map_err(|e| e.to_string())?;
        if r["error"]["code"] == -32002 { return Ok((6, Value::Null)); }
        if let Some(m) = r["error"]["message"].as_str() { return Err(f!("{objet}.{methode} : {m}" => "{objet}.{methode}: {m}")); }
        Ok((r["result"][0].as_i64().unwrap_or(-1), r["result"][1].clone()))
    }

    #[cfg(debug_assertions)]
    pub fn brut(&mut self, objet: &str, methode: &str, params: &str) -> Res<String> {
        if !(methode.starts_with("get") || ["info", "status", "dump", "list", "board", "access", "read", "txpowerlist", "configs", "state", "scan"].contains(&methode)) || methode == "getUnixtime" { return Err("lecture seule".into()); }
        Ok(self.appel(objet, methode, serde_json::from_str(params).map_err(|e| e.to_string())?)?.to_string())
    }

    fn login(&mut self) -> Res<()> {
        let (_, v) = self.ubus(ANONYME, "session", "login", &json!({"username": self.nom, "password": self.mdp, "timeout": 3600}))?;
        match v["ubus_rpc_session"].as_str() {
            Some(s) => { self.session = s.into(); Ok(()) }
            None => { self.mdp.clear(); self.session.clear(); Err(f!("Mot de passe refusé pour l'utilisateur « {} »" => "Password rejected for user \"{}\"", self.nom)) }
        }
    }

    fn appel(&mut self, objet: &str, methode: &str, p: Value) -> Res<Value> {
        if self.mdp.is_empty() { return Err(tr("Non connecté", "Not connected").into()); }
        let (mut code, mut v) = self.ubus(&self.session, objet, methode, &p)?;
        if code == 6 {
            self.login()?;
            (code, v) = self.ubus(&self.session, objet, methode, &p)?;
        }
        if code == 0 { Ok(v) } else if code == 6 { Err(f!("L'utilisateur « {} » n'a pas le droit de faire ça ({objet}.{methode})" => "User \"{}\" is not allowed to do this ({objet}.{methode})", self.nom)) } else { Err(f!("{objet}.{methode} : code ubus {code}" => "{objet}.{methode}: ubus code {code}")) }
    }

    /// Modifie la configuration avec le filet de sécurité d'OpenWrt : sans confirmation, il annule tout seul.
    fn modifier(&mut self, config: &str, etapes: Vec<(&str, Value)>) -> Res<()> {
        let en_attente = self.appel("uci", "changes", json!({}))?;
        if en_attente["changes"].as_object().is_some_and(|o| !o.is_empty()) {
            return Err(tr("Changements en attente dans LuCI : applique-les ou annule-les d'abord", "Changes pending in LuCI: apply or revert them first").into());
        }
        for (methode, mut p) in etapes {
            p["config"] = json!(config);
            if let Err(e) = self.appel("uci", methode, p) {
                // Rien n'est encore appliqué : on jette le brouillon.
                let _ = self.appel("uci", "revert", json!({"config": config}));
                return Err(e);
            }
        }
        self.appel("uci", "apply", json!({"rollback": true, "timeout": 60}))?;
        let mut derniere = String::new();
        for _ in 0..8 {
            sleep(PAUSE);
            match self.appel("uci", "confirm", json!({})) { Ok(_) => return Ok(()), Err(e) => derniere = e }
        }
        Err(f!("Changement non confirmé, OpenWrt revient à l'ancien réglage ({derniere})" => "Change not confirmed, OpenWrt is restoring the old setting ({derniere})"))
    }

    fn regler_radio(&mut self, radio: &str, valeurs: Value) -> Res<()> { self.modifier("wireless", vec![("set", json!({"section": radio, "values": valeurs}))]) }

    /// Change le réseau principal de chaque radio, en une seule fois.
    fn regler_reseaux(&mut self, radios: &[String], valeurs: Value) -> Res<()> {
        let c = self.config("wireless")?;
        let l = radios.iter().map(|r| reseau_de(&c, r).map(|(s, _)| ("set", json!({"section": s, "values": valeurs}))).ok_or(tr("Réseau Wi-Fi introuvable", "Wi-Fi network not found").to_string())).collect::<Res<Vec<_>>>()?;
        self.modifier("wireless", l)
    }

    fn config(&mut self, nom: &str) -> Res<Value> { Ok(self.appel("uci", "get", json!({"config": nom}))?["values"].take()) }

    fn place(&mut self) -> Res<Place> {
        let d = self.appel("network.interface", "dump", json!({}))?;
        let (dhcp, pare) = (self.config("dhcp")?, self.config("firewall").unwrap_or_default());
        Ok(situer(&d, &dhcp, &pare, &self.ip))
    }

    /// Place dans le réseau, exigée pour tout ce qui est du ressort du routeur principal.
    fn principal(&mut self) -> Res<Place> {
        let p = self.place()?;
        if p.principal { Ok(p) } else { Err(tr("Ce routeur est en réplique : ce réglage se fait sur la box principale", "This router is an access point: this is set on the main router").into()) }
    }
}

#[cfg(not(test))]
const PAUSE: Duration = Duration::from_secs(4);
#[cfg(test)]
const PAUSE: Duration = Duration::from_millis(5);

/// Rôle du routeur dans la maison, et noms de ses côtés maison et Internet.
#[derive(Debug, Default, PartialEq)]
struct Place { principal: bool, lan: String, wan: Option<String>, zone_lan: String, zone_wan: String, reseau: Option<(u32, u32)>, ip_wan: String }

fn situer(dump: &Value, dhcp: &Value, pare: &Value, ip: &str) -> Place {
    let itfs: Vec<&Value> = dump["interface"].as_array().into_iter().flatten().filter(|i| i["up"] == true).collect();
    let sortie = |i: &Value| i["route"].as_array().into_iter().flatten().any(|r| r["target"] == "0.0.0.0" && r["mask"] == 0);
    let adresse = |i: &Value| i["ipv4-address"].as_array().into_iter().flatten().find(|a| a["address"] == ip).cloned();
    let maison = itfs.iter().find(|i| adresse(i).is_some());
    let lan = maison.map_or("lan".into(), |i| txt(&i["interface"]));
    // Internet arrive par une autre carte que celle de la maison : c'est lui qui route.
    let wan = itfs.iter().find(|i| sortie(i) && maison.is_none_or(|m| m["l3_device"] != i["l3_device"]));
    let ip_wan = wan.map(|i| txt(&i["ipv4-address"][0]["address"])).unwrap_or_default();
    let wan = wan.map(|i| txt(&i["interface"]));
    let distribue = sections(dhcp, "dhcp").iter().any(|(_, s)| s["interface"] == lan.as_str() && s["ignore"] != "1");
    // Prise Internet débranchée : on se fie au serveur DHCP.
    let principal = wan.is_some() || (!itfs.iter().any(|i| sortie(i)) && distribue);
    let zone = |itf: &str| sections(pare, "zone").iter().find(|(_, z)| liste(&z["network"]).iter().any(|n| n == itf)).map(|(_, z)| txt(&z["name"]));
    let masquee = || sections(pare, "zone").iter().find(|(_, z)| z["masq"] == "1").map(|(_, z)| txt(&z["name"]));
    let reseau = maison.and_then(|i| adresse(i)).and_then(|a| Some((u32::from(ip.parse::<std::net::Ipv4Addr>().ok()?), u32::MAX.checked_shl(32 - nombre(&a["mask"])? as u32).unwrap_or(0))));
    Place { principal, zone_lan: zone(&lan).unwrap_or("lan".into()), zone_wan: wan.as_deref().and_then(zone).or_else(masquee).unwrap_or("wan".into()), lan, wan, reseau, ip_wan }
}

/// Sections d'un type, dans l'ordre du fichier.
fn sections<'a>(v: &'a Value, genre: &str) -> Vec<(&'a String, &'a Value)> {
    let mut l: Vec<_> = v.as_object().into_iter().flatten().filter(|(_, s)| s[".type"] == genre).collect();
    l.sort_by_key(|(_, s)| nombre(&s[".index"]));
    l
}

/// Réseau diffusé par une radio.
fn reseau_de<'a>(wireless: &'a Value, radio: &str) -> Option<(&'a String, &'a Value)> { sections(wireless, "wifi-iface").into_iter().find(|(_, w)| w["device"] == radio && w["mode"] == "ap" && w["disabled"] != "1") }

/// Une liste uci s'écrit en vraie liste ou en mots séparés par des espaces.
fn liste(v: &Value) -> Vec<String> {
    match v { Value::Array(a) => a.iter().map(txt).collect(), v => txt(v).split_whitespace().map(String::from).collect() }
}

fn active(s: &Value) -> bool { s["enabled"] != "0" }

fn a_mac(s: &Value, champ: &str, mac: &str) -> bool { liste(&s[champ]).iter().any(|m| m.eq_ignore_ascii_case(mac)) }

fn protocoles(s: &Value) -> String {
    let l = liste(&s["proto"]);
    if l.is_empty() || l.iter().any(|p| p == "tcpudp") { "TCP,UDP".into() } else { l.join(",").to_uppercase() }
}

/// Redirections venant d'Internet, avec le nom de leur section. Sans port externe, c'est une DMZ.
fn redirections(pare: &Value, p: &Place) -> (Vec<(String, Regle)>, Vec<(String, String)>) {
    let (mut regles, mut dmz) = (vec![], vec![]);
    for (n, s) in sections(pare, "redirect") {
        if s["src"] != p.zone_wan.as_str() || s["target"] == "SNAT" { continue; }
        let (ext, ip) = (txt(&s["src_dport"]).replace(':', "-"), txt(&s["dest_ip"]));
        if ext.is_empty() { if active(s) && !ip.is_empty() { dmz.push((n.clone(), ip)); } continue; }
        let int = txt(&s["dest_port"]).replace(':', "-");
        let (proto, nom) = (protocoles(s), txt(&s["name"]));
        // Les noms de section « cfg… » changent quand la liste bouge : l'identifiant décrit la règle elle-même.
        regles.push((n.clone(), Regle { id: f!("{} ({proto} {ext} vers {ip})" => "{} ({proto} {ext} to {ip})", if nom.is_empty() { tr("sans nom", "no name") } else { &nom }), description: nom, origine: "webui".into(),
            protocole: proto, dest: format!("{ip}:{}", if int.is_empty() { &ext } else { &int }), port_ext: ext, active: active(s) }));
    }
    (regles, dmz)
}

/// Règle qui laisse Internet pinguer le routeur en IPv4.
fn regle_ping<'a>(pare: &'a Value, p: &Place) -> Option<(&'a String, &'a Value)> {
    sections(pare, "rule").into_iter().find(|(_, s)| s["src"] == p.zone_wan.as_str() && txt(&s["dest"]).is_empty() && s["target"] == "ACCEPT" && s["family"] != "ipv6"
        && liste(&s["proto"]).iter().any(|x| x == "icmp") && liste(&s["icmp_type"]).iter().any(|x| x == "echo-request"))
}

/// Règles écrites à la main qui touchent Internet : ni celles d'usine, ni les blocages de l'app, ni le ping, réglés ailleurs.
fn filtres(pare: &Value, p: &Place) -> Vec<Filtre> {
    const USINE: [&str; 9] = ["Allow-DHCP-Renew", "Allow-Ping", "Allow-IGMP", "Allow-DHCPv6", "Allow-MLD", "Allow-ICMPv6-Input", "Allow-ICMPv6-Forward", "Allow-IPSec-ESP", "Allow-ISAKMP"];
    let ping = regle_ping(pare, p).map(|r| r.0);
    sections(pare, "rule").into_iter().filter(|(n, _)| Some(*n) != ping).filter_map(|(n, s)| {
        let (nom, src, dest, cible) = (txt(&s["name"]), txt(&s["src"]), txt(&s["dest"]), txt(&s["target"]));
        if USINE.contains(&nom.as_str()) || nom.starts_with("Blocage ") || !matches!(cible.as_str(), "ACCEPT" | "DROP" | "REJECT") { return None; }
        let sens = match (src.as_str(), dest.as_str()) {
            (a, b) if a == p.zone_lan && b == p.zone_wan => "sortie", (a, b) if a == p.zone_wan && b == p.zone_lan => "entree", (a, "") if a == p.zone_wan => "routeur",
            _ => return None,
        };
        let l = liste(&s["proto"]);
        let proto = if l.iter().any(|x| x == "all" || x == "any") { String::new() } else { protocoles(s) };
        let champ = |k: &str| liste(&s[k]).join(" ").replace(':', "-");
        let mut source = liste(&s["src_ip"]);
        source.extend(liste(&s["src_mac"]));
        Some(Filtre { id: n.clone(), nom: if nom.is_empty() { tr("sans nom", "no name").into() } else { nom }, active: active(s), autorise: cible == "ACCEPT", ip: match s["family"].as_str() { Some("ipv4") => 4, Some("ipv6") => 6, _ => 0 }, proto, sens: sens.into(),
            source: source.join(" "), port_source: champ("src_port"), dest: liste(&s["dest_ip"]).join(" "), port_dest: champ("dest_port") })
    }).collect()
}

fn blocages<'a>(pare: &'a Value, mac: &str) -> Vec<(&'a String, &'a Value)> {
    sections(pare, "rule").into_iter().filter(|(_, s)| a_mac(s, "src_mac", mac) && matches!(s["target"].as_str(), Some("REJECT" | "DROP")) && active(s)).collect()
}

fn nom_valide(n: &str) -> bool { !n.is_empty() && n.len() <= 63 && !n.starts_with('-') && !n.ends_with('-') && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') }

impl OpenWrt {
    /// Ce que seul le routeur principal connaît.
    fn lire_principal(&mut self, e: &mut Etat, p: &Place) -> Res<()> {
        let (dhcp, pare) = (self.config("dhcp")?, self.config("firewall")?);
        let (regles, dmz) = redirections(&pare, p);
        e.regles = regles.into_iter().map(|r| r.1).collect();
        e.filtres = Some(filtres(&pare, p));
        let upnp = self.config("upnpd").ok();
        e.parefeu = Some(Parefeu { ping4: regle_ping(&pare, p).is_some_and(|r| active(r.1)), upnp: upnp.as_ref().is_some_and(|u| u["config"]["enabled"] == "1"),
            sans_upnp: upnp.is_none(), dmz: dmz.first().map(|d| d.1.clone()), ..Default::default() });
        let hotes = sections(&dhcp, "host");
        e.reservations = hotes.iter().filter(|(_, h)| !txt(&h["ip"]).is_empty()).flat_map(|(_, h)| liste(&h["mac"]).into_iter().map(|m| Reservation { mac: m.to_uppercase(), ip: txt(&h["ip"]) })).collect();
        if let (Some((_, s)), Some((ip, masque))) = (sections(&dhcp, "dhcp").iter().find(|(_, s)| s["interface"] == p.lan.as_str() && s["ignore"] != "1"), p.reseau) {
            let debut = (ip & masque) + nombre(&s["start"]).unwrap_or(100) as u32;
            let adresse = |n: u32| std::net::Ipv4Addr::from(n);
            e.plage_dhcp = format!("{} à {}", adresse(debut), adresse(debut + (nombre(&s["limit"]).unwrap_or(150) as u32).saturating_sub(1)));
        }

        let baux = self.appel("luci-rpc", "getDHCPLeases", json!({})).unwrap_or_else(|x| { e.avertissements.push(x); Value::Null });
        for b in baux["dhcp_leases"].as_array().into_iter().flatten() {
            let mac = txt(&b["macaddr"]).to_uppercase();
            let c = client(e, &mac, "Bail DHCP", true);
            (c.nom, c.ip) = (txt(&b["hostname"]), txt(&b["ipaddr"]));
        }
        for (_, h) in &hotes { for m in liste(&h["mac"]) {
            let c = client(e, &m.to_uppercase(), "", false);
            if !txt(&h["name"]).is_empty() { c.nom = txt(&h["name"]); }
            if c.ip.is_empty() { c.ip = txt(&h["ip"]); }
        } }
        let voisins: HashMap<String, Value> = self.appel("luci-rpc", "getHostHints", json!({})).ok().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        for c in &mut e.clients {
            if let Some(v) = voisins.get(&c.mac) {
                if c.ip.is_empty() { c.ip = txt(&v["ipaddrs"][0]); }
                if c.nom.is_empty() { c.nom = txt(&v["name"]); }
                let ip6 = liste(&v["ip6addrs"]).join("\n");
                if !ip6.is_empty() { c.details.push(("Adresses IPv6".into(), ip6)); }
            }
            c.bloque = !blocages(&pare, &c.mac).is_empty();
        }
        Ok(())
    }

    fn agir_principal(&mut self, a: &Action) -> Res<()> {
        // Un nom ne touche pas au réseau : il s'écrit aussi sur une réplique.
        let p = if matches!(a, Action::Renommer(..)) { Place::default() } else { self.principal()? };
        let supprimer = |s: &str| ("delete", json!({"section": s}));
        let regler = |s: &str, v: Value| ("set", json!({"section": s, "values": v}));
        let dmz = |ip: &str| ("add", json!({"type": "redirect", "values": {"name": "DMZ", "src": p.zone_wan, "dest": p.zone_lan, "proto": ["all"], "dest_ip": ip, "target": "DNAT"}}));
        if let Action::Reserver(mac, _) | Action::Liberer(mac) | Action::Renommer(mac, _) = a {
            let dhcp = self.config("dhcp")?;
            let hote = sections(&dhcp, "host").into_iter().find(|(_, h)| a_mac(h, "mac", mac));
            if hote.is_some_and(|(_, h)| liste(&h["mac"]).len() > 1) { return Err(tr("Cette fiche regroupe plusieurs adresses MAC : modifie-la depuis LuCI", "This entry groups several MAC addresses: change it in LuCI").into()); }
            let etape = match (a, hote) {
                (Action::Reserver(_, ip), Some((s, _))) => regler(s, json!({"ip": ip})),
                (Action::Reserver(_, ip), None) => ("add", json!({"type": "host", "values": {"mac": mac, "ip": ip}})),
                // La fiche porte aussi un nom : on n'enlève que l'adresse.
                (Action::Liberer(_), Some((s, h))) if !txt(&h["name"]).is_empty() => ("delete", json!({"section": s, "option": "ip"})),
                (Action::Liberer(_), Some((s, _))) => supprimer(s),
                (Action::Renommer(_, n), _) if !nom_valide(n) => return Err(tr("OpenWrt n'accepte que des lettres sans accent, des chiffres et des tirets", "OpenWrt only accepts unaccented letters, digits and hyphens").into()),
                (Action::Renommer(_, n), Some((s, _))) => regler(s, json!({"name": n})),
                (Action::Renommer(_, n), None) => ("add", json!({"type": "host", "values": {"mac": mac, "name": n}})),
                _ => return Err(tr("Cette réservation n'existe plus", "This reservation no longer exists").into()),
            };
            return self.modifier("dhcp", vec![etape]);
        }
        if let Action::Plage(a, b) = a {
            let dhcp = self.config("dhcp")?;
            let n = |s: &str| s.parse::<std::net::Ipv4Addr>().map(u32::from).map_err(|_| tr("Adresse invalide", "Invalid address"));
            let ((s, _), (ip, masque)) = sections(&dhcp, "dhcp").into_iter().find(|(_, s)| s["interface"] == p.lan.as_str() && s["ignore"] != "1").zip(p.reseau).ok_or(tr("Ce routeur ne distribue pas d'adresses", "This router does not hand out addresses"))?;
            let (a, b) = (n(a)?, n(b)?);
            if a & masque != ip & masque || b & masque != ip & masque || a > b { return Err(tr("Adresse invalide", "Invalid address").into()); }
            return self.modifier("dhcp", vec![regler(s, json!({"start": (a - (ip & masque)).to_string(), "limit": (b - a + 1).to_string()}))]);
        }
        if let Action::Upnp(on) = a {
            if self.config("upnpd").is_err() { return Err(tr("Le paquet miniupnpd n'est pas installé sur ce routeur", "The miniupnpd package is not installed on this router").into()); }
            return self.modifier("upnpd", vec![regler("config", json!({"enabled": if *on { "1" } else { "0" }}))]);
        }
        let pare = self.config("firewall")?;
        let (regles, dmzs) = redirections(&pare, &p);
        let trouver = |id: &str| {
            let l: Vec<&String> = regles.iter().filter(|r| r.1.id == id).map(|r| &r.0).collect();
            match l[..] { [s] => Ok(s.clone()), [] => Err(tr("Cette règle n'existe plus", "This rule no longer exists")), _ => Err(tr("Plusieurs règles identiques : modifie-les depuis LuCI", "Several identical rules: change them in LuCI")) }
        };
        // Le nom d'une section change quand la liste bouge : la règle doit être restée la même en tout point.
        let filtre = |f: &Filtre| if filtres(&pare, &p).contains(f) { Ok(f.id.clone()) } else { Err(tr("Cette règle a changé entre-temps : relis la page", "This rule has changed meanwhile: reload the page")) };
        let etapes = match a {
            Action::FiltreActif(f, on) => vec![regler(&filtre(f)?, json!({"enabled": if *on { "1" } else { "0" }}))],
            Action::SupprimerFiltre(f) => vec![supprimer(&filtre(f)?)],
            Action::AjouterFiltre(f) => {
                let f = f.propre();
                if let Some(x) = f.verifier(&filtres(&pare, &p)) { return Err(x.into()); }
                let mut v = json!({"name": f.nom, "target": if f.autorise { "ACCEPT" } else { "REJECT" }, "proto": if f.proto.is_empty() { vec!["all".to_string()] } else { f.proto.split(',').map(str::to_lowercase).collect() }});
                (v["src"], v["dest"]) = match f.sens.as_str() { "sortie" => (json!(p.zone_lan), json!(p.zone_wan)), "entree" => (json!(p.zone_wan), json!(p.zone_lan)), "routeur" => (json!(p.zone_wan), Value::Null), _ => return Err(tr("Choisis un sens", "Choose a direction").into()) };
                // Depuis Internet, un refus muet n'annonce pas que le routeur est là.
                if !f.autorise && f.sens != "sortie" { v["target"] = json!("DROP"); }
                for (k, x) in [("src_ip", &f.source), ("src_port", &f.port_source), ("dest_ip", &f.dest), ("dest_port", &f.port_dest)] { if !x.is_empty() { v[k] = json!(x); } }
                if f.ip != 0 { v["family"] = json!(format!("ipv{}", f.ip)); }
                if let Some(o) = v.as_object_mut() { o.retain(|_, x| !x.is_null()); }
                vec![("add", json!({"type": "rule", "values": v}))]
            }
            Action::RegleActive(id, on) => vec![regler(&trouver(id)?, json!({"enabled": if *on { "1" } else { "0" }}))],
            Action::SupprimerRegle(id) => vec![supprimer(&trouver(id)?)],
            Action::AjouterRegle(n) => {
                let proto: Vec<String> = n.proto.split(',').map(str::to_lowercase).collect();
                let mut l = vec![("add", json!({"type": "redirect", "values": {"name": n.nom.trim(), "src": p.zone_wan, "dest": p.zone_lan, "proto": proto,
                    "src_dport": n.ext.trim(), "dest_ip": n.ip.trim(), "dest_port": n.int.trim(), "target": "DNAT"}}))];
                // La première règle qui correspond gagne : la DMZ doit rester la dernière.
                for (s, ip) in &dmzs { l.push(supprimer(s)); l.push(dmz(ip)); }
                l
            }
            Action::Dmz(ip) => dmzs.iter().map(|d| supprimer(&d.0)).chain(ip.iter().map(|i| dmz(i))).collect(),
            Action::Ping(on, _) => match regle_ping(&pare, &p) {
                Some((s, _)) => vec![regler(s, json!({"enabled": if *on { "1" } else { "0" }}))],
                None if *on => vec![("add", json!({"type": "rule", "values": {"name": "Allow-Ping", "src": p.zone_wan, "proto": "icmp", "icmp_type": "echo-request", "family": "ipv4", "target": "ACCEPT"}}))],
                None => vec![],
            },
            Action::Bloquer(mac, true) if blocages(&pare, mac).is_empty() => vec![("add", json!({"type": "rule", "values": {"name": format!("Blocage {mac}"), "src": p.zone_lan, "dest": p.zone_wan, "src_mac": mac, "proto": "all", "target": "REJECT"}}))],
            Action::Bloquer(_, true) => vec![],
            Action::Bloquer(mac, false) => {
                let l = blocages(&pare, mac);
                if l.iter().any(|(_, s)| !txt(&s["name"]).starts_with("Blocage ")) { return Err(tr("Ce blocage a été créé dans LuCI : enlève-le depuis LuCI", "This block was created in LuCI: remove it in LuCI").into()); }
                l.iter().map(|(s, _)| supprimer(s)).collect()
            }
            _ => return Err(tr("Non disponible sur cet appareil", "Not available on this device").into()),
        };
        if etapes.is_empty() { return Ok(()); }
        self.modifier("firewall", etapes)
    }
}

/// Avant OpenWrt 21, la bande se lisait dans « hwmode ».
fn bande(r: &Value) -> &'static str {
    match (txt(&r["band"]).as_str(), txt(&r["hwmode"]).as_str()) { ("2g", _) => "2.4GHz", ("5g", _) => "5GHz", ("6g", _) => "6GHz", (_, "11a") => "5GHz", (_, "11g" | "11b") => "2.4GHz", _ => "?" }
}

/// Appareil de cette adresse MAC, ajouté à la liste s'il n'y est pas.
fn client<'a>(e: &'a mut Etat, mac: &str, lien: &str, actif: bool) -> &'a mut Client {
    let i = e.clients.iter().position(|c| c.mac == mac).unwrap_or_else(|| {
        e.clients.push(Client { mac: mac.into(), lien: lien.into(), actif, ..Default::default() });
        e.clients.len() - 1
    });
    &mut e.clients[i]
}

impl OpenWrt {
    fn tout(&mut self) -> Res<Etat> {
        let mut e = Etat::default();
        let b = self.appel("system", "board", json!({}))?;
        let i = self.appel("system", "info", json!({}))?;
        e.infos = vec![
            ("Modèle".into(), txt(&b["model"])),
            ("Nom".into(), txt(&b["hostname"])),
            ("Logiciel".into(), txt(&b["release"]["description"])),
            ("Allumé depuis".into(), duree(nombre(&i["uptime"]).unwrap_or(0))),
            ("Mémoire disponible".into(), format!("{} / {} Mo", nombre(&i["memory"]["available"]).unwrap_or(0) >> 20, nombre(&i["memory"]["total"]).unwrap_or(0) >> 20)),
            ("Charge du processeur".into(), format!("{:.2}", i["load"][0].as_f64().unwrap_or(0.0) / 65536.0)),
        ];
        if let (Some(l), Some(t)) = (nombre(&i["root"]["avail"]), nombre(&i["root"]["total"])) { e.infos.push(("Stockage libre".into(), format!("{} / {} Mo", l >> 10, t >> 10))); }
        // Un OpenWrt sans Wi-Fi (mini PC, machine virtuelle) n'a pas cette configuration : le reste marche quand même.
        let conf = self.appel("uci", "get", json!({"config": "wireless", "type": "wifi-device"})).unwrap_or_default();
        let st = self.appel("network.wireless", "status", json!({})).unwrap_or_default();
        let reseaux = self.config("wireless").unwrap_or_default();
        for (id, r) in conf["values"].as_object().into_iter().flatten() {
            let bande = bande(r).to_string();
            let mut radio = Radio { id: id.clone(), auto: r["channel"] == "auto", largeur: txt(&r["htmode"]),
                puissance: r["txpower"].as_str().unwrap_or("auto").into(), reglage_largeur: txt(&r["htmode"]), active: st[id]["up"] == true, canal: nombre(&r["channel"]).unwrap_or(0) as u32, bande, ..Default::default() };
            // Le réseau diffusé par cette radio, avec sa clé.
            if let Some((_, w)) = reseau_de(&reseaux, id) {
                radio.ssid = txt(&w["ssid"]);
                radio.cachee = w["hidden"] == "1";
                radio.cle = match txt(&w["encryption"]).as_str() { "" | "none" | "owe" => Some(Secret::default()), _ => w["key"].as_str().filter(|k| !k.is_empty()).map(|k| Secret(k.into())) };
            }
            for itf in st[id]["interfaces"].as_array().into_iter().flatten() {
                let Some(dev) = itf["ifname"].as_str() else { continue };
                if let Ok(x) = self.appel("iwinfo", "info", json!({"device": dev})) {
                    if radio.ssid.is_empty() { radio.ssid = txt(&x["ssid"]); }
                    if let Some(c) = nombre(&x["channel"]) { radio.canal = c as u32; }
                    if radio.normes.is_empty() { radio.normes = liste(&x["hwmodes"]).join("/"); }
                    if radio.largeurs.is_empty() { radio.largeurs = liste(&x["htmodes"]); }
                }
                if radio.puissances.is_empty() {
                    if let Ok(x) = self.appel("iwinfo", "txpowerlist", json!({"device": dev})) {
                        radio.puissances = std::iter::once("auto".into()).chain(x["results"].as_array().into_iter().flatten().rev().filter_map(|p| nombre(&p["dbm"])).map(|p| p.to_string())).collect();
                    }
                }
                if radio.canaux.is_empty() {
                    if let Ok(x) = self.appel("iwinfo", "freqlist", json!({"device": dev})) {
                        radio.canaux = x["results"].as_array().into_iter().flatten()
                            .filter(|c| c["restricted"] != true).filter_map(|c| nombre(&c["channel"])).map(|c| c as u32).collect();
                    }
                }
                match self.appel("iwinfo", "assoclist", json!({"device": dev})) {
                    Ok(x) => e.clients.extend(x["results"].as_array().into_iter().flatten().map(|c| Client {
                        mac: txt(&c["mac"]).to_uppercase(), lien: format!("Wi-Fi {}", radio.bande.trim_end_matches("GHz")),
                        signal: nombre(&c["signal"]), actif: true, ..Default::default() })),
                    Err(x) => e.avertissements.push(x),
                }
            }
            // Radio éteinte : elle répond quand même par son propre nom.
            if radio.normes.is_empty() { if let Ok(x) = self.appel("iwinfo", "info", json!({"device": id})) { radio.normes = liste(&x["hwmodes"]).join("/"); } }
            e.radios.push(radio);
        }
        match self.place() {
            Ok(p) => {
                e.principal = p.principal;
                e.infos.insert(1, ("Rôle".into(), if p.principal { "Routeur principal" } else { "Réplique : la box principale gère Internet et les adresses" }.into()));
                if p.principal {
                    e.infos.push(("Internet".into(), if p.wan.is_some() { "Connecté" } else { "Coupé" }.into()));
                    if !p.ip_wan.is_empty() { e.infos.push(("Adresse IPv4".into(), p.ip_wan.clone())); }
                    if let Err(x) = self.lire_principal(&mut e, &p) { e.avertissements.push(x); }
                } else if let Ok(dhcp) = self.config("dhcp") {
                    self.lire_filtre(&mut e, &reseaux);
                    // En réplique il ne distribue pas d'adresses, mais garde les noms qu'on lui donne.
                    for c in &mut e.clients {
                        if let Some((_, h)) = sections(&dhcp, "host").into_iter().find(|(_, h)| a_mac(h, "mac", &c.mac)) { c.nom = txt(&h["name"]); }
                    }
                }
            }
            Err(x) => e.avertissements.push(x),
        }
        e.maj = Some(self.etat_maj(txt(&b["release"]["version"])));
        self.lire_plus(&mut e, &i);
        self.lire_reglages(&mut e, &i, &b, &reseaux);
        Ok(e)
    }
}

impl Routeur for OpenWrt {
    fn utilisateur(&mut self, nom: &str) { self.nom = nom.into(); }

    fn connecter(&mut self, mdp: &str) -> Res<()> { self.mdp = mdp.into(); self.login() }

    fn lire_etape(&mut self, _: usize, e: &mut Etat) -> Res<()> { *e = self.tout()?; Ok(()) }
    fn lire_prises(&mut self) -> Res<Vec<Prise>> { self.les_prises() }

    /// Une vraie modification : la règle garde sa place et son état, et OpenWrt revient seul en arrière si le routeur ne répond plus.
    fn modifier_regle(&mut self, avant: &Regle, n: &NouvelleRegle) -> Res<String> {
        let p = self.principal()?;
        let pare = self.config("firewall")?;
        let l: Vec<String> = redirections(&pare, &p).0.into_iter().filter(|r| r.1.id == avant.id).map(|r| r.0).collect();
        let [s] = &l[..] else { return Err(if l.is_empty() { tr("Cette règle n'existe plus", "This rule no longer exists") } else { tr("Plusieurs règles identiques : modifie-les depuis LuCI", "Several identical rules: change them in LuCI") }.into()) };
        let proto: Vec<String> = n.proto.split(',').map(str::to_lowercase).collect();
        self.modifier("firewall", vec![("set", json!({"section": s, "values": {"name": n.nom.trim(), "proto": proto, "src_dport": n.ext.trim(), "dest_ip": n.ip.trim(), "dest_port": n.int.trim()}}))])?;
        Ok(tr("Règle modifiée", "Rule changed").into())
    }

    fn agir(&mut self, a: &Action) -> Res<String> {
        match a {
            Action::ChercherMaj => return self.chercher_maj(),
            Action::MettreAJour(v) => return self.installer_maj(v),
            Action::Regler(id, _) if id == "sauvegarde_pc" => return self.sauvegarder_pc(),
            Action::Regler(id, v) => { self.regler(id, v)?; return Ok(tr("Changement appliqué et confirmé", "Change applied and confirmed").into()); }
            _ => {}
        }
        let replique = matches!(a, Action::Bloquer(..)) && !self.place()?.principal;
        if let Some(r) = self.agir_plus(a, replique) {
            r?;
            return Ok(match a { Action::Voisins | Action::Journal => tr("Lecture terminée", "Reading finished"), Action::Ejecter(_) => tr("Appareil coupé du Wi-Fi", "Device disconnected from the Wi-Fi"), _ => tr("Changement appliqué", "Change applied") }.into());
        }
        match a {
            Action::Canal(r, c) => self.regler_radio(r, json!({"channel": c.map_or("auto".into(), |c| c.to_string())}))?,
            Action::Radio(r, on) => self.regler_radio(r, json!({"disabled": if *on { "0" } else { "1" }}))?,
            Action::Reseau(radios, nom, cle) => {
                let mut v = json!({"ssid": nom});
                if let Some(k) = cle { v["key"] = json!(k.0); }
                self.regler_reseaux(radios, v)?;
            }
            Action::Cacher(r, oui) => self.regler_reseaux(std::slice::from_ref(r), json!({"hidden": if *oui { "1" } else { "0" }}))?,
            Action::Redemarrer => { self.appel("system", "reboot", json!({}))?; }
            Action::Reveiller(mac) => reveiller(mac)?,
            Action::Wifi(_) | Action::Invite(_) => return Err(tr("Non disponible sur cet appareil", "Not available on this device").into()),
            _ => self.agir_principal(a)?,
        }
        Ok(tr("Changement appliqué et confirmé", "Change applied and confirmed").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::essais::serveur;
    use std::sync::{Arc, Mutex};

    fn dump(principal: bool) -> Value {
        let route = json!([{"target": "0.0.0.0", "mask": 0, "nexthop": "x"}]);
        let mut l = vec![json!({"interface": "lan", "up": true, "l3_device": "br-lan", "ipv4-address": [{"address": "127.0.0.1", "mask": 24}], "route": if principal { json!([]) } else { route.clone() }})];
        if principal { l.push(json!({"interface": "wan", "up": true, "l3_device": "eth0", "ipv4-address": [{"address": "90.1.2.3", "mask": 24}], "route": route})); }
        json!({"interface": l})
    }

    /// Configuration d'usine d'OpenWrt, relevée sur un vrai routeur.
    fn usine(ignore: &str) -> Value {
        json!({"dhcp": {"lan": {".type": "dhcp", ".index": 1, "interface": "lan", "ignore": ignore, "start": "100", "limit": "150"}},
            "firewall": {
                "z1": {".type": "zone", ".index": 1, "name": "lan", "network": ["lan"]},
                "z2": {".type": "zone", ".index": 2, "name": "wan", "network": ["wan", "wan6"], "masq": "1"},
                "r1": {".type": "rule", ".index": 5, "name": "Allow-Ping", "src": "wan", "proto": "icmp", "icmp_type": "echo-request", "family": "ipv4", "target": "ACCEPT"},
                "r2": {".type": "rule", ".index": 9, "name": "Allow-ICMPv6-Input", "src": "wan", "proto": "icmp", "icmp_type": ["echo-request"], "family": "ipv6", "target": "ACCEPT"}},
            "wireless": {}})
    }

    /// Faux OpenWrt : ouvre une session et tient sa configuration uci en mémoire.
    fn faux(principal: bool) -> (OpenWrt, Arc<Mutex<Value>>) {
        let conf = Arc::new(Mutex::new(usine(if principal { "0" } else { "1" })));
        let (c, mut n) = (conf.clone(), 100);
        let port = serveur(move |_, _, corps| {
            let v: Value = serde_json::from_str(corps).unwrap();
            let (objet, methode, p) = (txt(&v["params"][1]), txt(&v["params"][2]), &v["params"][3]);
            let mut conf = c.lock().unwrap();
            let k = txt(&p["config"]);
            let (mut code, mut r) = (0, json!({}));
            match (objet.as_str(), methode.as_str()) {
                ("session", _) => if p["password"] == "bon" { r = json!({"ubus_rpc_session": "s"}) } else { code = 6 },
                ("network.interface", "dump") => r = dump(principal),
                ("uci", "get") => if conf[&k].is_null() { code = 4 } else { r = json!({"values": conf[&k]}) },
                ("uci", "add") => { n += 1; let mut s = p["values"].clone(); s[".type"] = p["type"].clone(); s[".index"] = json!(n); conf[&k][format!("cfg{n}")] = s; }
                ("uci", "set") => for (o, x) in p["values"].as_object().unwrap() { conf[&k][txt(&p["section"])][o] = x.clone(); },
                ("uci", "delete") => { let s = txt(&p["section"]); match p["option"].as_str() { Some(o) => { conf[&k][&s].as_object_mut().unwrap().remove(o); } None => { conf[&k].as_object_mut().unwrap().remove(&s); } } }
                ("file", "read") => if conf["cron"].is_null() { code = 4 } else { r = json!({"data": conf["cron"]}) },
                ("file", "write") => conf["cron"] = p["data"].clone(),
                ("rc", "list") => r = json!({"cron": {"enabled": true, "running": true}, "uhttpd": {"enabled": true, "running": true}, "sysctl": {"enabled": true}}),
                ("rc", "init") | ("hostapd.w0", "del_client") | ("network.interface", "down" | "up") | ("file", "exec") => { let mut l = conf["faits"].as_array().cloned().unwrap_or_default(); l.push(json!([objet, methode, p])); conf["faits"] = json!(l); }
                ("system", "info") => r = json!({"localtime": heure_locale() + conf["retard"].as_i64().unwrap_or(0), "load": [6553, 0, 0]}),
                ("network.wireless", _) => r = json!({"radio0": {"up": conf["eteint"].is_null(), "disabled": false, "interfaces": [{"ifname": "w0"}]}}),
                ("iwinfo", "info") => r = json!({"channel": 6, "htmodes": ["HT20", "HE40"]}),
                ("iwinfo", "txpowerlist") => r = json!({"results": [{"dbm": 10}, {"dbm": 20}]}),
                ("iwinfo", "assoclist") => r = json!({"results": [{"mac": "AA:BB:CC:DD:EE:02", "signal": -50}]}),
                ("iwinfo", "scan") => r = json!({"results": [{"ssid": "Voisin", "channel": 1, "signal": -70, "encryption": {"enabled": true}}, {"channel": 36, "signal": -80}]}),
                ("log", _) => r = json!({"log": [{"msg": "vieux", "time": 1000}, {"msg": "neuf", "time": 2000}]}),
                ("luci-rpc", "getDHCPLeases") => r = json!({"dhcp_leases": [{"macaddr": "aa:bb:cc:dd:ee:01", "ipaddr": "127.0.0.50", "hostname": "pc"}]}),
                _ => {}
            }
            (200, json!({"jsonrpc": "2.0", "id": 1, "result": [code, r]}).to_string())
        });
        let mut o = OpenWrt::new("127.0.0.1");
        o.url = format!("http://127.0.0.1:{port}/ubus");
        o.connecter("bon").unwrap();
        (o, conf)
    }

    #[test]
    fn bandes() {
        assert_eq!([json!({"band": "6g"}), json!({"hwmode": "11a"}), json!({"hwmode": "11g"}), json!({})].map(|r| bande(&r)), ["6GHz", "5GHz", "2.4GHz", "?"]);
    }
    #[test]
    fn sans_wifi() {
        let (mut o, conf) = faux(true);
        conf.lock().unwrap().as_object_mut().unwrap().remove("wireless");
        let e = o.lire().unwrap();
        assert!(e.principal && e.radios.is_empty() && e.clients.len() == 1);
    }
    #[test]
    fn replique_reste_simple() {
        let (mut o, conf) = faux(false);
        let e = o.lire().unwrap();
        assert!(!e.principal && e.regles.is_empty() && e.parefeu.is_none() && e.clients.is_empty() && e.avertissements.is_empty(), "{e:?}");
        assert!(o.agir(&Action::Dmz(Some("127.0.0.9".into()))).is_err());
        assert_eq!(*conf.lock().unwrap(), usine("1"));
    }

    #[test]
    fn regles_du_parefeu() {
        let (mut o, conf) = faux(true);
        // Une règle d'une autre zone n'est pas la nôtre.
        conf.lock().unwrap()["firewall"]["r3"] = json!({".type": "rule", ".index": 10, "name": "vpn", "src": "vpn", "dest": "lan", "target": "ACCEPT"});
        assert_eq!(o.lire().unwrap().filtres, Some(vec![]));
        let f = Filtre { nom: "camera".into(), sens: "sortie".into(), source: "192.168.1.30".into(), ..Default::default() };
        o.agir(&Action::AjouterFiltre(f.clone())).unwrap();
        o.agir(&Action::AjouterFiltre(Filtre { nom: "web".into(), sens: "entree".into(), autorise: true, ip: 6, proto: "TCP,UDP".into(), port_dest: "80".into(), ..Default::default() })).unwrap();
        assert!(o.agir(&Action::AjouterFiltre(f)).is_err());
        let l = o.lire().unwrap().filtres.unwrap();
        assert_eq!(l.iter().map(|f| (f.nom.as_str(), f.sens.as_str(), f.active, f.autorise, f.ip, f.proto.as_str(), f.source.as_str(), f.port_dest.as_str())).collect::<Vec<_>>(),
            [("camera", "sortie", true, false, 0, "", "192.168.1.30", ""), ("web", "entree", true, true, 6, "TCP,UDP", "", "80")]);
        {
            let c = conf.lock().unwrap();
            let r = &c["firewall"][&l[0].id];
            assert_eq!((&r["src"], &r["dest"], &r["target"], &r["proto"]), (&json!("lan"), &json!("wan"), &json!("REJECT"), &json!(["all"])));
        }
        o.agir(&Action::FiltreActif(l[0].clone(), false)).unwrap();
        // Lue avant le changement : l'app ne touche pas à une règle qui n'est plus la même.
        assert!(o.agir(&Action::SupprimerFiltre(l[0].clone())).is_err());
        o.agir(&Action::SupprimerFiltre(Filtre { active: false, ..l[0].clone() })).unwrap();
        assert_eq!(o.lire().unwrap().filtres.unwrap().len(), 1);
        assert_eq!(conf.lock().unwrap()["firewall"]["r1"]["name"], "Allow-Ping");
    }

    #[test]
    fn replique_garde_les_noms() {
        let (mut o, conf) = faux(false);
        assert_eq!(o.agir(&Action::Renommer("AA:BB:CC:DD:EE:01".into(), "salon".into())).map(|_| ()), Ok(()));
        let c = conf.lock().unwrap();
        let (_, h) = sections(&c["dhcp"], "host")[0];
        assert_eq!((txt(&h["name"]), txt(&h["mac"])), ("salon".into(), "AA:BB:CC:DD:EE:01".into()));
        assert_eq!(c["firewall"], usine("1")["firewall"]);
    }

    #[test]
    fn nom_du_wifi_et_plage() {
        let (mut o, conf) = faux(true);
        conf.lock().unwrap()["wireless"] = json!({"radio0": {".type": "wifi-device", ".index": 0, "band": "5g"}, "c1": {".type": "wifi-iface", ".index": 1, "device": "radio0", "mode": "sta", "ssid": "autre"}, "c2": {".type": "wifi-iface", ".index": 2, "device": "radio0", "mode": "ap", "ssid": "Vieux", "key": "vieille-cle", "encryption": "psk2"}});
        o.agir(&Action::Reseau(vec!["radio0".into()], "Maison".into(), Some(Secret("nouvelle-cle".into())))).unwrap();
        o.agir(&Action::Cacher("radio0".into(), true)).unwrap();
        o.agir(&Action::Plage("127.0.0.20".into(), "127.0.0.90".into())).unwrap();
        assert!(o.agir(&Action::Reseau(vec!["radio9".into()], "x".into(), None)).is_err());
        assert_eq!(o.lire().unwrap().plage_dhcp, "127.0.0.20 à 127.0.0.90");
        let c = conf.lock().unwrap();
        assert_eq!((txt(&c["wireless"]["c1"]["ssid"]), txt(&c["wireless"]["c2"]["ssid"]), txt(&c["wireless"]["c2"]["key"]), txt(&c["wireless"]["c2"]["hidden"])), ("autre".into(), "Maison".into(), "nouvelle-cle".into(), "1".into()));
    }

    fn avec_wifi(principal: bool) -> (OpenWrt, Arc<Mutex<Value>>) {
        let (o, conf) = faux(principal);
        { let mut c = conf.lock().unwrap();
        c["wireless"] = json!({"radio0": {".type": "wifi-device", ".index": 0, "band": "2g", "htmode": "HT20"}, "w": {".type": "wifi-iface", ".index": 1, "device": "radio0", "mode": "ap", "ssid": "Maison"}, "s": {".type": "wifi-iface", ".index": 2, "device": "radio0", "mode": "sta", "ssid": "x"}});
        c["system"] = json!({"c1": {".type": "system", ".index": 0, "hostname": "vieux"}}); }
        (o, conf)
    }

    #[test]
    fn puissance_nom_services_journal_voisins() {
        let (mut o, conf) = avec_wifi(false);
        o.agir(&Action::Puissance("radio0".into(), "10".into())).unwrap();
        o.agir(&Action::Largeur("radio0".into(), "HE40".into())).unwrap();
        o.agir(&Action::NommerRouteur("salon".into())).unwrap();
        o.agir(&Action::Fuseau("Europe/Paris".into(), "CET-1CEST".into())).unwrap();
        o.agir(&Action::Voisins).unwrap();
        o.agir(&Action::Journal).unwrap();
        o.agir(&Action::Service("cron".into(), "restart".into())).unwrap();
        o.agir(&Action::Ejecter("AA:BB:CC:DD:EE:02".into())).unwrap();
        assert!(o.agir(&Action::Ejecter("AA:BB:CC:DD:EE:03".into())).is_err());
        assert!(o.agir(&Action::Service("network".into(), "stop".into())).is_err() && o.agir(&Action::NommerRouteur("mon salon".into())).is_err() && o.agir(&Action::Reconnecter).is_err());
        let e = o.lire().unwrap();
        let r = &e.radios[0];
        assert_eq!((r.puissance.as_str(), &r.puissances[..], r.reglage_largeur.as_str(), &r.largeurs[..]), ("10", &["auto".to_string(), "20".into(), "10".into()][..], "HE40", &["HT20".to_string(), "HE40".into()][..]));
        assert_eq!((e.decalage, e.services.iter().map(|s| s.nom.as_str()).collect::<Vec<_>>()), (Some(0), vec!["cron"]));
        assert_eq!(e.voisins.iter().map(|v| (v.nom.as_str(), v.bande, v.protege)).collect::<Vec<_>>(), [("Voisin", 2, true), ("", 5, false)]);
        assert!(e.journal[0].ends_with("neuf") && e.journal.len() == 2);
        o.agir(&Action::Puissance("radio0".into(), "auto".into())).unwrap();
        o.agir(&Action::Puissance("radio0".into(), "auto".into())).unwrap();
        let c = conf.lock().unwrap();
        assert!(c["wireless"]["radio0"]["txpower"].is_null() && c["system"]["c1"]["hostname"] == "salon" && c["system"]["c1"]["zonename"] == "Europe/Paris");
        assert_eq!(c["faits"].as_array().unwrap().last().unwrap()[2]["addr"], "aa:bb:cc:dd:ee:02");
    }

    #[test]
    fn borne_qui_refuse_un_appareil() {
        const MAC: &str = "AA:BB:CC:DD:EE:02";
        let (mut o, conf) = avec_wifi(false);
        let avant = conf.lock().unwrap().clone();
        o.agir(&Action::Bloquer(MAC.into(), true)).unwrap();
        o.agir(&Action::Bloquer(MAC.into(), true)).unwrap();
        { let c = conf.lock().unwrap(); assert_eq!((&c["wireless"]["w"]["macfilter"], &c["wireless"]["w"]["maclist"]), (&json!("deny"), &json!([MAC]))); assert!(c["wireless"]["s"]["macfilter"].is_null()); assert_eq!(c["firewall"], avant["firewall"]); }
        assert!(o.lire().unwrap().clients.iter().any(|c| c.mac == MAC && c.bloque));
        o.agir(&Action::Bloquer(MAC.into(), false)).unwrap();
        assert_eq!(conf.lock().unwrap()["wireless"], avant["wireless"]);
        // Une liste d'appareils autorisés, faite dans LuCI, n'est jamais transformée en liste d'interdits.
        conf.lock().unwrap()["wireless"]["w"]["macfilter"] = json!("allow");
        assert!(o.agir(&Action::Bloquer(MAC.into(), true)).is_err());
    }

    #[test]
    fn horaires_du_wifi() {
        let (mut o, conf) = avec_wifi(true);
        conf.lock().unwrap()["cron"] = json!("5 4 * * * /root/a_moi.sh\n");
        let h = Horaires { actif: true, coupures: vec![Coupure { jour: 2, debut: 0, fin: 360 }] };
        conf.lock().unwrap()["retard"] = json!(-3600);
        assert!(o.agir(&Action::Horaires(h.clone())).is_err());
        assert_eq!(conf.lock().unwrap()["cron"], "5 4 * * * /root/a_moi.sh\n");
        conf.lock().unwrap()["retard"] = json!(0);
        o.agir(&Action::Horaires(h.clone())).unwrap();
        assert_eq!(o.lire().unwrap().horaires, Some(h.clone()));
        // Arrêté pendant une coupure : le Wi-Fi est rallumé, l'autre tâche reste.
        conf.lock().unwrap()["eteint"] = json!(1);
        o.agir(&Action::Horaires(Horaires { actif: false, ..h })).unwrap();
        o.agir(&Action::Reconnecter).unwrap();
        let c = conf.lock().unwrap();
        assert!(txt(&c["cron"]).starts_with("5 4 * * * /root/a_moi.sh\n#0 0"));
        let f: Vec<_> = c["faits"].as_array().unwrap().iter().map(|x| format!("{} {}", txt(&x[0]), txt(&x[1]))).collect();
        assert_eq!(f[2..], ["file exec", "network.interface down", "network.interface up"]);
    }

    #[test]
    fn mot_de_passe_refuse() { let (mut o, _) = faux(true); assert_eq!(o.connecter("faux").unwrap_err(), "Mot de passe refusé pour l'utilisateur « root »"); }

    #[test]
    fn routeur_principal_complet() {
        let (mut o, conf) = faux(true);
        const MAC: &str = "AA:BB:CC:DD:EE:01";
        let e = o.lire().unwrap();
        assert!(e.principal && e.avertissements.is_empty(), "{e:?}");
        assert_eq!((e.plage_dhcp.as_str(), e.clients[0].nom.as_str(), e.clients[0].mac.as_str()), ("127.0.0.100 à 127.0.0.249", "pc", MAC));
        assert!(e.parefeu.as_ref().is_some_and(|p| p.ping4 && p.sans_upnp && p.dmz.is_none()));

        o.agir(&Action::Dmz(Some("127.0.0.9".into()))).unwrap();
        o.agir(&Action::AjouterRegle(NouvelleRegle { nom: "web".into(), proto: "TCP,UDP".into(), ext: "8080".into(), int: "80".into(), ip: "127.0.0.50".into() })).unwrap();
        o.agir(&Action::Reserver(MAC.into(), "127.0.0.60".into())).unwrap();
        o.agir(&Action::Renommer(MAC.into(), "salon".into())).unwrap();
        o.agir(&Action::Bloquer(MAC.into(), true)).unwrap();
        o.agir(&Action::Ping(false, false)).unwrap();
        let e = o.lire().unwrap();
        let r = e.regles[0].clone();
        assert_eq!((e.regles.len(), r.protocole.as_str(), r.port_ext.as_str(), r.dest.as_str(), r.active), (1, "TCP,UDP", "8080", "127.0.0.50:80", true));
        assert_eq!((e.clients.len(), e.clients[0].nom.as_str(), e.clients[0].bloque, e.reservations[0].ip.as_str()), (1, "salon", true, "127.0.0.60"));
        assert!(e.parefeu.as_ref().is_some_and(|p| !p.ping4 && p.dmz.as_deref() == Some("127.0.0.9")));
        // La DMZ, ajoutée avant, passe quand même après la redirection. Le ping IPv6 indispensable n'est pas touché.
        { let c = conf.lock().unwrap(); let l = sections(&c["firewall"], "redirect"); assert_eq!((txt(&l[0].1["name"]), txt(&l[1].1["name"])), ("web".into(), "DMZ".into())); assert!(active(&c["firewall"]["r2"])); }

        o.agir(&Action::RegleActive(r.id.clone(), false)).unwrap();
        assert!(!o.lire().unwrap().regles[0].active);
        o.agir(&Action::SupprimerRegle(r.id.clone())).unwrap();
        assert!(o.agir(&Action::SupprimerRegle(r.id)).is_err());
        assert!(o.agir(&Action::Renommer(MAC.into(), "télé salon".into())).is_err());
        o.agir(&Action::Liberer(MAC.into())).unwrap();
        o.agir(&Action::Bloquer(MAC.into(), false)).unwrap();
        o.agir(&Action::Ping(true, false)).unwrap();
        o.agir(&Action::Dmz(None)).unwrap();
        let e = o.lire().unwrap();
        assert!(e.regles.is_empty() && e.reservations.is_empty() && !e.clients[0].bloque && e.clients[0].nom == "salon" && e.parefeu.is_some_and(|p| p.ping4 && p.dmz.is_none()));
    }
}
