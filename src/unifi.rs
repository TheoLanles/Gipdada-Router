//! Ubiquiti UniFi, par l'API de sa page web : consoles sous UniFi OS (Dream Machine, Dream Router, Cloud Gateway, Express, Cloud Key), UniFi OS Server installé sur un PC (port 11443) et ancien contrôleur seul (port 8443).
use crate::langue::{f, tr};
use crate::modele::*;
use serde_json::{json, Value};
use std::{sync::Arc, time::Duration};

pub struct UniFi { http: ureq::Agent, ip: String, base: String, /** UniFi OS : autre page de connexion, et API sous /proxy/network. */ os: bool, site: String, nom: String, mdp: String, cookie: String, csrf: String, /** Adresses MAC des bornes. */ bornes: Vec<String> }

/// Une console UniFi signe elle-même son certificat : aucun n'est refusé. L'échange reste chiffré, mais l'identité n'est pas prouvée, d'où l'usage réservé aux adresses de la maison.
#[derive(Debug)]
struct Maison(Arc<rustls::crypto::CryptoProvider>);

impl rustls::client::danger::ServerCertVerifier for Maison {
    fn verify_server_cert(&self, _: &rustls::pki_types::CertificateDer, _: &[rustls::pki_types::CertificateDer], _: &rustls::pki_types::ServerName, _: &[u8], _: rustls::pki_types::UnixTime) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> { Ok(rustls::client::danger::ServerCertVerified::assertion()) }
    fn verify_tls12_signature(&self, m: &[u8], c: &rustls::pki_types::CertificateDer, d: &rustls::DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> { rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms) }
    fn verify_tls13_signature(&self, m: &[u8], c: &rustls::pki_types::CertificateDer, d: &rustls::DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> { rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms) }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> { self.0.signature_verification_algorithms.supported_schemes() }
}

fn agent_https(attente: u64) -> ureq::Agent {
    // Le conseil de l'avertissement vise les échanges à garder secrets des années : ici, le réseau de la maison.
    #[allow(deprecated)]
    let p = Arc::new(rustls::crypto::ring::default_provider());
    let c = rustls::ClientConfig::builder_with_provider(p.clone()).with_safe_default_protocol_versions().expect("versions TLS").dangerous().with_custom_certificate_verifier(Arc::new(Maison(p))).with_no_client_auth();
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(4)).timeout(Duration::from_secs(attente)).redirects(0).tls_config(Arc::new(c)).build()
}

fn maison(ip: &str) -> bool { ip.parse::<std::net::Ipv4Addr>().is_ok_and(|i| i.is_private() || i.is_loopback()) }

/// Adresses où UniFi peut répondre, et si c'est sous UniFi OS.
fn adresses(ip: &str) -> [(String, bool); 3] { [(format!("https://{ip}"), true), (format!("https://{ip}:11443"), true), (format!("https://{ip}:8443"), false)] }

/// La première adresse qui est bien celle d'un UniFi : (adresse, UniFi OS, nom).
fn trouver(http: &ureq::Agent, adresses: &[(String, bool)]) -> Option<(String, bool, String)> {
    let page = |u: String| http.get(&u).call().ok().filter(|r| r.status() == 200).and_then(|r| r.into_string().ok());
    adresses.iter().find_map(|(base, os)| {
        let nom = if *os { page(format!("{base}/")).filter(|p| p.to_lowercase().contains("unifi")).map(|_| "UniFi OS".to_string()) } else {
            let v: Value = serde_json::from_str(&page(format!("{base}/status"))?).ok()?;
            v["meta"]["server_version"].as_str().map(|n| f!("Contrôleur UniFi {n}" => "UniFi controller {n}"))
        };
        Some((base.clone(), *os, nom?))
    })
}

/// Reconnaît une console ou un contrôleur UniFi, sans mot de passe.
pub fn identite(ip: &str) -> Option<String> {
    if !maison(ip) { return None; }
    trouver(&agent_https(6), &adresses(ip)).map(|t| t.2)
}

/// (en-tête du serveur, page d'accueil) d'un appareil de la maison qui ne parle qu'en HTTPS.
pub fn page_https(ip: &str) -> Option<(String, String)> {
    if !maison(ip) { return None; }
    let r = match agent_https(6).get(&format!("https://{ip}/")).call() { Ok(r) | Err(ureq::Error::Status(_, r)) => r, Err(_) => return None };
    let tete = format!("{}\n{}\n", r.header("server").unwrap_or(""), r.header("www-authenticate").unwrap_or(""));
    let mut b = vec![];
    let _ = std::io::Read::read_to_end(&mut std::io::Read::take(r.into_reader(), 60_000), &mut b);
    Some((tete, String::from_utf8_lossy(&b).into_owned()))
}

fn elements(v: &Value) -> impl Iterator<Item = &Value> { v.as_array().into_iter().flatten() }

/// Passerelle Internet : c'est elle qui a les ports, les adresses et le pare-feu.
fn est_passerelle(d: &Value) -> bool { matches!(d["type"].as_str(), Some("udm" | "ugw" | "uxg")) }

fn bande(r: &str) -> &'static str { match r { "ng" | "2g" => "2.4", "na" | "5g" => "5", "6e" | "6g" => "6", _ => "" } }

/// Ce que sait faire une prise, d'après son type.
fn prise_max(media: &str) -> u32 { match media { "FE" => 100, "GE" | "SFP" => 1000, "2P5GE" => 2500, "5GE" => 5000, "10GE" | "SFP+" => 10_000, "SFP28" => 25_000, _ => 0 } }

fn prises(appareils: &Value) -> Vec<Prise> {
    elements(appareils).flat_map(|d| {
        let seul = est_passerelle(d);
        let boitier = [txt(&d["name"]), txt(&d["model"])].into_iter().find(|n| !n.is_empty()).unwrap_or_default();
        // Une borne n'a que la prise qui l'alimente.
        elements(&d["port_table"]).filter(|_| d["type"] != "uap").map(|p| {
            let n = [txt(&p["name"]), format!("Port {}", txt(&p["port_idx"]))].into_iter().find(|n| !n.is_empty()).unwrap_or_default();
            let on = p["up"] == true;
            Prise { nom: if seul { n } else { format!("{boitier}, {n}") }, branchee: on, vitesse: if on { debit(nombre(&p["speed"]).unwrap_or(0) as u32) } else { String::new() }, max: prise_max(&txt(&p["media"])),
                recu: nombre(&p["rx_bytes"]).unwrap_or(0) as u64, envoye: nombre(&p["tx_bytes"]).unwrap_or(0) as u64, reglage: None }
        }).collect::<Vec<_>>()
    }).collect()
}

impl UniFi {
    pub fn new(ip: &str) -> Self { Self { http: agent_https(40), ip: ip.into(), base: String::new(), os: false, site: "default".into(), nom: "admin".into(), mdp: String::new(), cookie: String::new(), csrf: String::new(), bornes: vec![] } }

    fn demande(&mut self, verbe: &str, url: &str, corps: Option<&Value>) -> Res<(u16, Value)> {
        let mut r = self.http.request(verbe, url);
        if !self.cookie.is_empty() { r = r.set("Cookie", &self.cookie); }
        if !self.csrf.is_empty() { r = r.set("X-CSRF-Token", &self.csrf); }
        let r = match match corps { Some(c) => r.send_json(c), None => r.call() } { Ok(r) | Err(ureq::Error::Status(_, r)) => r, Err(ureq::Error::Transport(t)) => return Err(f!("Console UniFi injoignable ({})" => "UniFi console unreachable ({})", t.kind())) };
        if let Some(c) = r.header("x-updated-csrf-token").or(r.header("x-csrf-token")) { self.csrf = c.into(); }
        let biscuits: Vec<String> = r.all("set-cookie").into_iter().filter_map(|c| c.split(';').next().map(String::from)).collect();
        if let Some(c) = biscuits.iter().find_map(|c| c.strip_prefix("csrf_token=")) { self.csrf = c.into(); }
        if !biscuits.is_empty() { self.cookie = biscuits.join("; "); }
        let code = r.status();
        Ok((code, r.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()))
    }

    fn login(&mut self) -> Res<()> {
        (self.cookie, self.csrf) = Default::default();
        if self.base.is_empty() {
            if !maison(&self.ip) { return Err(tr("Adresse hors de la maison", "Address outside the home network").into()); }
            let t = trouver(&self.http, &adresses(&self.ip)).ok_or(tr("Aucun UniFi ne répond à cette adresse", "No UniFi answers at this address"))?;
            (self.base, self.os) = (t.0, t.1);
        }
        let url = format!("{}{}", self.base, if self.os { "/api/auth/login" } else { "/api/login" });
        let r = self.demande("POST", &url, Some(&json!({"username": self.nom, "password": self.mdp, "remember": false})));
        // Injoignable : à la prochaine fois, on cherche de nouveau où elle répond.
        let (code, v) = match r { Ok(r) => r, Err(x) => { self.base.clear(); return Err(x); } };
        let detail = format!("{} {}", txt(&v["code"]), txt(&v["meta"]["msg"])).to_lowercase();
        if code == 499 || detail.contains("mfa") || detail.contains("2fa") {
            self.mdp.clear();
            return Err(tr("Mot de passe refusé : ce compte demande une double vérification. Utilise un administrateur local, créé sur la console", "Password rejected: this account asks for two-factor authentication. Use a local administrator created on the console").into());
        }
        match code {
            200 => Ok(()),
            429 => { self.mdp.clear(); Err(tr("Trop d'essais : la console UniFi bloque les connexions, attends quelques minutes", "Too many attempts: the UniFi console blocks sign-ins, wait a few minutes").into()) }
            400 | 401 | 403 => { self.mdp.clear(); Err(f!("Mot de passe refusé pour l'utilisateur « {} »" => "Password rejected for user \"{}\"", self.nom)) }
            c => Err(f!("Console UniFi : erreur HTTP {c}" => "UniFi console: HTTP error {c}")),
        }
    }

    fn appel(&mut self, verbe: &str, chemin: &str, corps: Option<Value>) -> Res<Value> {
        for essai in 0..2 {
            if self.mdp.is_empty() { return Err(tr("Non connecté", "Not connected").into()); }
            let url = format!("{}{}/api/{chemin}", self.base, if self.os { "/proxy/network" } else { "" });
            let (code, mut v) = self.demande(verbe, &url, corps.as_ref())?;
            if code == 401 && essai == 0 { self.login()?; continue; }
            if v["meta"]["rc"] == "ok" { return Ok(v["data"].take()); }
            let m = txt(&v["meta"]["msg"]);
            return Err(if m == "api.err.NoPermission" || code == 403 { tr("Ce compte n'a pas le droit de faire cela : il faut un administrateur", "This account is not allowed to do this: an administrator is needed").into() }
                else { f!("Console UniFi : {}" => "UniFi console: {}", if m.is_empty() { format!("HTTP {code}") } else { m }) });
        }
        Err(tr("Session refusée", "Session rejected").into())
    }

    fn lire_site(&mut self, chemin: &str) -> Res<Value> { let c = format!("s/{}/{chemin}", self.site); self.appel("GET", &c, None) }
    fn ecrire(&mut self, verbe: &str, chemin: &str, v: Value) -> Res<Value> { let c = format!("s/{}/{chemin}", self.site); self.appel(verbe, &c, Some(v)) }

    fn tout(&mut self) -> Res<Etat> {
        let mut e = Etat::default();
        let appareils = self.lire_site("stat/device")?;
        let passerelle = elements(&appareils).find(|d| est_passerelle(d)).cloned();
        e.principal = passerelle.is_some();
        if let Some(p) = &passerelle {
            let s = &p["system-stats"];
            e.infos = vec![("Modèle".into(), format!("Ubiquiti {}", txt(&p["model"]))), ("Nom".into(), txt(&p["name"])), ("Logiciel".into(), txt(&p["version"])), ("Allumé depuis".into(), duree(nombre(&p["uptime"]).unwrap_or(0)))];
            for (n, k) in [("Processeur", "cpu"), ("Mémoire utilisée", "mem")] { let v = txt(&s[k]); if !v.is_empty() { e.infos.push((n.into(), format!("{v} %"))); } }
        } else {
            e.infos = vec![("Modèle".into(), "Ubiquiti UniFi".into())];
            // Sans passerelle UniFi, la durée est celle de la console.
            if let Some(n) = self.lire_site("stat/sysinfo").ok().and_then(|s| nombre(&s[0]["uptime"])).filter(|n| *n > 0) { e.infos.push(("Allumé depuis".into(), duree(n))); }
        }
        e.infos.push(("Rôle".into(), if e.principal { "Routeur principal" } else { "Réplique : la box principale gère Internet et les adresses" }.into()));
        if e.principal {
            if let Ok(s) = self.lire_site("stat/health") {
                if let Some(w) = elements(&s).find(|w| w["subsystem"] == "wan") { e.infos.extend([("Internet".into(), if w["status"] == "ok" { "Connecté" } else { "Coupé" }.into()), ("Adresse IPv4".into(), txt(&w["wan_ip"]))]); }
            }
        }
        for d in elements(&appareils).filter(|d| !est_passerelle(d)) {
            e.infos.push((if d["type"] == "uap" { "Borne Wi-Fi" } else { "Switch" }.into(), format!("{} ({}){}", txt(&d["name"]), txt(&d["model"]), if d["state"] == 1 { "" } else { tr(", hors ligne", ", offline") })));
        }
        e.infos.retain(|i| !i.1.is_empty());
        e.prises = prises(&appareils);
        e.geres = elements(&appareils).filter(|d| !est_passerelle(d) && d["adopted"] != false).map(|d| txt(&d["ip"])).filter(|i| !i.is_empty()).collect();

        let radios: Vec<&Value> = elements(&appareils).flat_map(|d| elements(&d["radio_table"])).collect();
        // Chaque réseau Wi-Fi est réglé une fois pour toutes les bornes.
        for w in elements(&self.lire_site("rest/wlanconf")?) {
            let mut l: Vec<&str> = elements(&w["wlan_bands"]).filter_map(|b| b.as_str()).map(bande).collect();
            if l.is_empty() { l = match w["wlan_band"].as_str() { Some("2g") => vec!["2.4"], Some("5g") => vec!["5"], _ => vec!["2.4", "5"] }; }
            l.sort_by_key(|b| b.parse::<f32>().map_or(0, |x| (x * 10.0) as u32));
            let normes = [("is_11ac", "ac"), ("is_11ax", "ax"), ("is_11be", "be")].into_iter().filter(|(k, _)| radios.iter().any(|r| r[*k] == true && l.contains(&bande(&txt(&r["radio"]))))).map(|x| x.1).collect::<Vec<_>>().join("/");
            let ouvert = w["security"] == "open";
            e.radios.push(Radio { id: txt(&w["_id"]), bande: l.iter().map(|b| format!("{b}GHz")).collect::<Vec<_>>().join(" + "), ssid: txt(&w["name"]), active: w["enabled"] == true, cachee: w["hide_ssid"] == true, normes,
                cle: if ouvert { Some(Secret::default()) } else { w["x_passphrase"].as_str().filter(|k| !k.is_empty()).map(|k| Secret(k.into())) }, ..Default::default() });
        }

        let bornes: Vec<(String, String)> = elements(&appareils).map(|d| (txt(&d["mac"]), txt(&d["name"]))).collect();
        let presents = self.lire_site("stat/sta")?;
        // Nom choisi, adresse réservée et blocage sont dans la fiche ; signal et liaison dans la liste des présents.
        let mut fiches: Vec<(bool, Value)> = elements(&self.lire_site("rest/user")?).map(|c| (false, c.clone())).collect();
        for p in elements(&presents) {
            match fiches.iter_mut().find(|f| f.1["mac"] == p["mac"]) {
                Some((actif, f)) => { *actif = true; for (k, v) in p.as_object().into_iter().flatten() { if f[k].is_null() || !matches!(k.as_str(), "name" | "use_fixedip" | "fixed_ip" | "blocked") { f[k] = v.clone(); } } }
                None => fiches.push((true, p.clone())),
            }
        }
        for (actif, c) in &fiches {
            let actif = *actif;
            let mac = txt(&c["mac"]).to_uppercase();
            if c["use_fixedip"] == true { e.reservations.push(Reservation { mac: mac.clone(), ip: txt(&c["fixed_ip"]) }); }
            let sans = c["is_wired"] == false && actif;
            let borne = bornes.iter().find(|b| b.0 == txt(&c["ap_mac"])).map(|b| b.1.clone()).unwrap_or_default();
            e.clients.push(Client { nom: [txt(&c["name"]), txt(&c["hostname"])].into_iter().find(|n| !n.is_empty()).unwrap_or_default(), ip: [txt(&c["ip"]), txt(&c["last_ip"]), txt(&c["fixed_ip"])].into_iter().find(|n| !n.is_empty()).unwrap_or_default(),
                lien: if sans { format!("Wi-Fi {}", bande(&txt(&c["radio"]))).trim_end().into() } else if actif { "Câble".into() } else { String::new() }, signal: nombre(&c["signal"]).filter(|s| sans && *s < 0), actif, bloque: c["blocked"] == true,
                details: [("Fabricant", txt(&c["oui"])), ("Borne Wi-Fi", borne), ("Réseau", txt(&c["network"]))].into_iter().filter(|d| !d.1.is_empty()).map(|(k, v)| (k.into(), v)).collect(), mac,
                ..Default::default() });
        }

        self.bornes = elements(&appareils).filter(|d| d["type"] == "uap" && !est_passerelle(d)).map(|d| txt(&d["mac"]).to_uppercase()).collect();
        for d in elements(&appareils).filter(|d| d["type"] == "uap" && !est_passerelle(d)) {
            let mac = txt(&d["mac"]).to_uppercase();
            let ondes = d["uplink"]["type"] == "wireless";
            e.clients.retain(|c| c.mac != mac);
            let mut c = Client { nom: txt(&d["name"]), ip: txt(&d["ip"]), mac: mac.clone(), actif: d["state"] == 1, lien: if ondes { "Wi-Fi" } else { "Câble" }.into(), signal: nombre(&d["uplink"]["signal"]).filter(|s| ondes && *s < 0), role: Role::Repeteur, ..Default::default() };
            c.ajouter("Modèle", txt(&d["model"]));
            c.ajouter("Logiciel", txt(&d["version"]));
            e.clients.push(c);
            let l: Vec<String> = fiches.iter().filter(|f| f.0 && f.1["is_wired"] == false && txt(&f.1["ap_mac"]).eq_ignore_ascii_case(&mac)).map(|f| txt(&f.1["mac"]).to_uppercase()).collect();
            crate::equipements::relier(&mut e.clients, &mac, &l);
        }

        if e.principal {
            for r in elements(&self.lire_site("rest/portforward")?) {
                let ext = txt(&r["dst_port"]);
                e.regles.push(Regle { id: txt(&r["_id"]), description: txt(&r["name"]), origine: "webui".into(), protocole: match txt(&r["proto"]).as_str() { "tcp_udp" => "TCP,UDP".into(), p => p.to_uppercase() },
                    dest: format!("{}:{}", txt(&r["fwd"]), [txt(&r["fwd_port"]), ext.clone()].into_iter().find(|n| !n.is_empty()).unwrap_or_default()), port_ext: ext, active: r["enabled"] == true });
            }
            if let Some(n) = elements(&self.lire_site("rest/networkconf")?).find(|n| n["purpose"] == "corporate" && n["dhcpd_enabled"] == true) { e.plage_dhcp = format!("{} à {}", txt(&n["dhcpd_start"]), txt(&n["dhcpd_stop"])); }
        }
        Ok(e)
    }

    /// Modifie la fiche d'un appareil, en la créant si la console ne le connaît pas encore.
    fn fiche(&mut self, mac: &str, mut v: Value) -> Res<()> {
        let l = self.lire_site("rest/user")?;
        match elements(&l).find(|c| c["mac"].as_str().is_some_and(|m| m.eq_ignore_ascii_case(mac))) {
            Some(c) => self.ecrire("PUT", &format!("rest/user/{}", txt(&c["_id"])), v)?,
            None => { v["mac"] = json!(mac.to_lowercase()); self.ecrire("POST", "rest/user", v)? }
        };
        Ok(())
    }

    /// Réseau dont l'adresse fait partie.
    fn reseau_de(&mut self, ip: &str) -> Res<String> {
        let cible: std::net::Ipv4Addr = ip.trim().parse().map_err(|_| tr("Adresse IP invalide", "Invalid IP address"))?;
        elements(&self.lire_site("rest/networkconf")?).find(|n| txt(&n["ip_subnet"]).split_once('/').and_then(|(a, m)| Some((a.parse::<std::net::Ipv4Addr>().ok()?, m.parse::<u32>().ok().filter(|m| (1..=32).contains(m))?)))
            .is_some_and(|(a, m)| (u32::from(a) ^ u32::from(cible)) >> (32 - m) == 0 && n["purpose"] != "wan")).map(|n| txt(&n["_id"])).ok_or(tr("Cette adresse n'est dans aucun réseau de la console", "This address is not in any of the console's networks").into())
    }

    fn cmd(&mut self, quoi: &str, cmd: &str, mac: &str) -> Res<()> { self.ecrire("POST", &format!("cmd/{quoi}"), json!({"cmd": cmd, "mac": mac.to_lowercase()})).map(|_| ()) }
}

impl Routeur for UniFi {
    fn utilisateur(&mut self, nom: &str) { self.nom = nom.into(); }

    fn connecter(&mut self, mdp: &str) -> Res<()> {
        self.mdp = mdp.into();
        self.login()?;
        // Le premier site s'appelle presque toujours « default ».
        let l = self.appel("GET", "self/sites", None)?;
        let noms: Vec<String> = elements(&l).map(|s| txt(&s["name"])).collect();
        if let Some(n) = noms.iter().find(|n| *n == "default").or(noms.first()) { self.site = n.clone(); }
        Ok(())
    }

    fn lire_etape(&mut self, _: usize, e: &mut Etat) -> Res<()> { *e = self.tout()?; Ok(()) }
    fn lire_prises(&mut self) -> Res<Vec<Prise>> { Ok(prises(&self.lire_site("stat/device")?)) }

    fn modifier_regle(&mut self, avant: &Regle, n: &NouvelleRegle) -> Res<String> {
        if ports(&n.ext).is_none() || ports(&n.int).is_none() { return Err(tr("Port invalide", "Invalid port").into()); }
        let proto = match n.proto.as_str() { "TCP" => "tcp", "UDP" => "udp", _ => "tcp_udp" };
        self.ecrire("PUT", &format!("rest/portforward/{}", avant.id), json!({"name": n.nom.trim(), "proto": proto, "dst_port": n.ext.trim(), "fwd": n.ip.trim(), "fwd_port": n.int.trim()}))?;
        Ok(tr("Règle modifiée", "Rule changed").into())
    }

    fn agir(&mut self, a: &Action) -> Res<String> {
        // Une borne n'est pas un appareil relié : la console créerait une fiche sans effet.
        if let Action::Renommer(m, _) | Action::Bloquer(m, _) | Action::Ejecter(m) | Action::Reserver(m, _) = a { if self.bornes.contains(&m.to_uppercase()) { return Err(tr("Une borne UniFi se règle sur la page UniFi", "A UniFi access point is managed from the UniFi page").into()); } }
        match a {
            Action::Radio(id, on) => { self.ecrire("PUT", &format!("rest/wlanconf/{id}"), json!({"enabled": on}))?; }
            Action::Cacher(id, oui) => { self.ecrire("PUT", &format!("rest/wlanconf/{id}"), json!({"hide_ssid": oui}))?; }
            Action::Reseau(ids, nom, cle) => for id in ids {
                let mut v = json!({"name": nom});
                if let Some(c) = cle {
                    let l = self.lire_site("rest/wlanconf")?;
                    if elements(&l).any(|w| w["_id"] == id.as_str() && w["x_passphrase"].is_null()) { return Err(tr("Ce réseau n'a pas de mot de passe simple : change sa sécurité sur la page UniFi", "This network has no simple password: change its security on the UniFi page").into()); }
                    v["x_passphrase"] = json!(c.0);
                }
                self.ecrire("PUT", &format!("rest/wlanconf/{id}"), v)?;
            },
            Action::Renommer(mac, nom) => self.fiche(mac, json!({"name": nom}))?,
            Action::Bloquer(mac, oui) => self.cmd("stamgr", if *oui { "block-sta" } else { "unblock-sta" }, mac)?,
            Action::Ejecter(mac) => self.cmd("stamgr", "kick-sta", mac)?,
            Action::Reserver(mac, ip) => { let n = self.reseau_de(ip)?; self.fiche(mac, json!({"use_fixedip": true, "fixed_ip": ip.trim(), "network_id": n}))?; }
            Action::Liberer(mac) => self.fiche(mac, json!({"use_fixedip": false}))?,
            Action::AjouterRegle(n) => {
                if ports(&n.ext).is_none() || ports(&n.int).is_none() { return Err(tr("Port invalide", "Invalid port").into()); }
                let proto = match n.proto.as_str() { "TCP" => "tcp", "UDP" => "udp", _ => "tcp_udp" };
                self.ecrire("POST", "rest/portforward", json!({"name": n.nom.trim(), "enabled": true, "src": "any", "pfwd_interface": "wan", "proto": proto, "dst_port": n.ext.trim(), "fwd": n.ip.trim(), "fwd_port": n.int.trim(), "log": false}))?;
            }
            Action::RegleActive(id, on) => { self.ecrire("PUT", &format!("rest/portforward/{id}"), json!({"enabled": on}))?; }
            Action::SupprimerRegle(id) => { let c = format!("s/{}/rest/portforward/{id}", self.site); self.appel("DELETE", &c, None)?; }
            Action::Reveiller(mac) => reveiller(mac)?,
            Action::Redemarrer => {
                let l = self.lire_site("stat/device")?;
                let mac = elements(&l).find(|d| est_passerelle(d)).map(|d| txt(&d["mac"])).ok_or(tr("Aucune passerelle UniFi à redémarrer : les bornes se redémarrent sur la page UniFi", "No UniFi gateway to restart: access points are restarted on the UniFi page"))?;
                self.cmd("devmgr", "restart", &mac)?;
            }
            _ => return Err(tr("Non disponible sur cet appareil", "Not available on this device").into()),
        }
        Ok(tr("Changement accepté par le routeur", "Change accepted by the router").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::essais::serveur;

    /// Fausse console : listes en mémoire. `os` change la page de connexion et le début des adresses.
    fn fausse(os: bool) -> UniFi {
        let mut t = json!({
            "stat/device": [{"type": "udm", "model": "UDR", "name": "Dream Router", "mac": "02:00:00:00:00:01", "version": "4.0", "uptime": 90000, "system-stats": {"cpu": "7.5", "mem": "60"}, "port_table": [{"port_idx": 1, "name": "Port 1", "up": true, "speed": 1000, "media": "GE", "rx_bytes": 5, "tx_bytes": 6}, {"port_idx": 5, "name": "SFP", "up": false, "media": "SFP+"}],
                "radio_table": [{"radio": "ng", "is_11ax": true}, {"radio": "na", "is_11ac": true, "is_11ax": true}]}, {"type": "uap", "model": "U6LR", "name": "Étage", "mac": "02:00:00:00:00:02", "state": 1, "port_table": [{"port_idx": 1}]}],
            "stat/health": [{"subsystem": "wan", "status": "ok", "wan_ip": "203.0.113.5"}],
            "rest/wlanconf": [{"_id": "w1", "name": "Maison", "enabled": true, "security": "wpapsk", "x_passphrase": "secret12", "wlan_bands": ["5g", "2g"]}, {"_id": "w2", "name": "Bureau", "enabled": true, "security": "wpaeap", "wlan_bands": ["5g"]}],
            "stat/sta": [{"mac": "aa:bb:cc:dd:ee:01", "hostname": "pc", "ip": "192.168.1.20", "is_wired": false, "radio": "na", "signal": -55, "ap_mac": "02:00:00:00:00:02"}],
            "rest/user": [{"_id": "u1", "mac": "aa:bb:cc:dd:ee:01"}, {"_id": "u2", "mac": "aa:bb:cc:dd:ee:02", "name": "Vieux", "blocked": true}],
            "rest/portforward": [], "rest/networkconf": [{"_id": "n1", "purpose": "corporate", "dhcpd_enabled": true, "dhcpd_start": "192.168.1.6", "dhcpd_stop": "192.168.1.254", "ip_subnet": "192.168.1.1/24"}]});
        let port = serveur(move |verbe, chemin, corps| {
            let ok = |d: Value| (200, json!({"meta": {"rc": "ok"}, "data": d}).to_string());
            if chemin == if os { "/api/auth/login" } else { "/api/login" } { return if corps.contains("\"bon\"") { ok(json!([])) } else if corps.contains("\"double\"") { (499, r#"{"code":"MFA_AUTH_REQUIRED"}"#.into()) } else { (401, "{}".into()) }; }
            let Some(c) = chemin.strip_prefix(if os { "/proxy/network/api/" } else { "/api/" }) else { return (404, "{}".into()) };
            if c == "self/sites" { return ok(json!([{"name": "default"}])); }
            let c = c.trim_start_matches("s/default/").to_string();
            let mut v: Value = serde_json::from_str(corps).unwrap_or_default();
            match verbe {
                "GET" => ok(t[&c].clone()),
                "POST" if c == "cmd/stamgr" => { for x in t["rest/user"].as_array_mut().unwrap() { if x["mac"] == v["mac"] { x["blocked"] = json!(v["cmd"] == "block-sta"); } } ok(json!([])) }
                "POST" => { v["_id"] = json!("neuf"); t[&c].as_array_mut().unwrap().push(v); ok(json!([])) }
                _ => {
                    let (table, id) = c.rsplit_once('/').unwrap();
                    let l = t[table].as_array_mut().unwrap();
                    let i = l.iter().position(|x| x["_id"] == id).unwrap();
                    if verbe == "DELETE" { l.remove(i); } else { for (k, x) in v.as_object().unwrap() { l[i][k] = x.clone(); } }
                    ok(json!([]))
                }
            }
        });
        UniFi { base: format!("http://127.0.0.1:{port}"), os, ..UniFi::new("127.0.0.1") }
    }

    #[test]
    fn lecture_et_reglages() {
        for os in [true, false] {
            let mut u = fausse(os);
            u.connecter("bon").unwrap();
            let mac = "AA:BB:CC:DD:EE:01".to_string();
            let e = Routeur::lire(&mut u).unwrap();
            assert!(e.principal && e.plage_dhcp == "192.168.1.6 à 192.168.1.254", "{e:?}");
            assert_eq!(e.prises.iter().map(|p| (p.nom.as_str(), p.branchee, p.max)).collect::<Vec<_>>(), [("Port 1", true, 1000), ("SFP", false, 10_000)]);
            assert_eq!(e.radios.iter().map(|r| (r.bande.as_str(), r.normes.as_str(), r.cle.is_some())).collect::<Vec<_>>(), [("2.4GHz + 5GHz", "ac/ax", true), ("5GHz", "ac/ax", false)]);
            let b = e.clients.iter().find(|c| c.role() == Role::Repeteur).unwrap();
            assert_eq!((b.mac.as_str(), b.nom.as_str(), b.actif, b.detail("Appareils connectés")), ("02:00:00:00:00:02", "Étage", true, "1"));
            assert!(u.agir(&Action::Renommer(b.mac.clone(), "x".into())).is_err());
            assert_eq!(e.clients.iter().find(|c| c.mac == mac).unwrap().borne, b.mac);
            let c = e.clients.iter().find(|c| c.mac == mac).unwrap();
            assert_eq!((c.nom.as_str(), c.lien.as_str(), c.signal, c.actif, e.clients.iter().filter(|c| c.bloque && !c.actif).count()), ("pc", "Wi-Fi 5", Some(-55), true, 1));
            u.agir(&Action::Renommer(mac.clone(), "Salon".into())).unwrap();
            u.agir(&Action::Bloquer(mac.clone(), true)).unwrap();
            u.agir(&Action::Reserver(mac.clone(), "192.168.1.30".into())).unwrap();
            assert!(u.agir(&Action::Reserver(mac.clone(), "10.0.0.3".into())).is_err());
            u.agir(&Action::AjouterRegle(NouvelleRegle { nom: "web".into(), proto: "TCP,UDP".into(), ext: "8080".into(), int: "80".into(), ip: "192.168.1.20".into() })).unwrap();
            u.agir(&Action::RegleActive("neuf".into(), false)).unwrap();
            u.agir(&Action::Reseau(vec!["w1".into()], "Chez nous".into(), None)).unwrap();
            assert!(u.agir(&Action::Reseau(vec!["w2".into()], "x".into(), Some(Secret("nouvelle1".into())))).is_err());
            u.agir(&Action::Radio("w2".into(), false)).unwrap();
            let e = Routeur::lire(&mut u).unwrap();
            let c = e.clients.iter().find(|c| c.mac == mac).unwrap();
            assert_eq!((c.nom.as_str(), c.bloque, e.reservations[0].ip.as_str(), e.regles[0].dest.as_str(), e.regles[0].active), ("Salon", true, "192.168.1.30", "192.168.1.20:80", false));
            // Changer le nom du réseau garde sa clé.
            assert_eq!((e.radios[0].ssid.as_str(), e.radios[0].cle.clone().unwrap().0.as_str(), e.radios[1].active), ("Chez nous", "secret12", false));
            u.modifier_regle(&e.regles[0], &NouvelleRegle { nom: "neuve".into(), proto: "TCP".into(), ext: "9090".into(), int: "90".into(), ip: "192.168.1.21".into() }).unwrap();
            let x = Routeur::lire(&mut u).unwrap().regles[0].clone();
            assert_eq!((x.description.as_str(), x.protocole.as_str(), x.port_ext.as_str(), x.dest.as_str(), x.active), ("neuve", "TCP", "9090", "192.168.1.21:90", false));
            u.agir(&Action::SupprimerRegle("neuf".into())).unwrap();
            u.agir(&Action::Liberer(mac)).unwrap();
            let e = Routeur::lire(&mut u).unwrap();
            assert!(e.regles.is_empty() && e.reservations.is_empty());
        }
    }

    /// Une console seule, derrière la box d'un opérateur.
    #[test]
    fn sans_passerelle() {
        let port = serveur(|_, c, _| (200, json!({"meta": {"rc": "ok"}, "data": match c.rsplit("default/").next().unwrap() {
            "stat/device" => json!([{"type": "usw", "model": "US8", "name": "Bureau", "mac": "02:00:00:00:00:03", "ip": "192.168.1.3", "state": 1, "adopted": true}, {"type": "usw", "model": "US8", "mac": "02:00:00:00:00:04", "ip": "192.168.1.4", "adopted": false}]),
            "stat/sysinfo" => json!([{"uptime": 93600, "version": "9.0.1"}]),
            _ => json!([]),
        }}).to_string()));
        let mut u = UniFi { base: format!("http://127.0.0.1:{port}"), os: true, ..UniFi::new("127.0.0.1") };
        u.connecter("bon").unwrap();
        let e = Routeur::lire(&mut u).unwrap();
        // Un switch pas encore adopté n'est pas réglé par la console.
        assert_eq!((e.principal, e.info("Allumé depuis"), e.geres.clone()), (false, duree(93600).as_str(), vec!["192.168.1.3".to_string()]));
    }

    /// Un UniFi OS Server répond sur un autre port qu'une console.
    #[test]
    fn adresse_trouvee() {
        let sert = |chemin: &'static str, page: &'static str| format!("http://127.0.0.1:{}", serveur(move |_, c, _| if c == chemin { (200, page.into()) } else { (404, String::new()) }));
        let (autre, os, seul) = (sert("/", "<title>NAS</title>"), sert("/", "<title>UniFi OS</title>"), sert("/status", r#"{"meta":{"rc":"ok","server_version":"9.0.1"}}"#));
        let vu = |l: &[(&String, bool)]| trouver(&ureq::agent(), &l.iter().map(|x| (x.0.clone(), x.1)).collect::<Vec<_>>()).map(|t| (t.0, t.1));
        assert_eq!(vu(&[(&autre, true), (&os, true), (&seul, false)]), Some((os.clone(), true)));
        assert_eq!(vu(&[(&autre, true), (&autre, true), (&seul, false)]), Some((seul.clone(), false)));
        assert_eq!(vu(&[(&autre, true), (&os, false)]), None);
        assert_eq!(adresses("192.168.1.2").map(|a| a.0), ["https://192.168.1.2", "https://192.168.1.2:11443", "https://192.168.1.2:8443"]);
    }

    #[test]
    fn connexions_refusees() {
        for m in ["mauvais", "double"] { assert!(fausse(true).connecter(m).unwrap_err().starts_with("Mot de passe refusé"), "{m}"); }
        assert!(UniFi::new("8.8.8.8").connecter("x").is_err() && identite("8.8.8.8").is_none());
    }
}
