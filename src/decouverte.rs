//! Cherche les box et routeurs du réseau local, sans mot de passe et sans rien modifier.
use crate::langue::{f, tr};
use crate::modele::{txt, Res};
use serde_json::{json, Value};
use std::{io::Read, net::{Ipv4Addr, SocketAddr, TcpStream}, sync::{atomic::{AtomicUsize, Ordering}, mpsc::*, Arc}, thread, time::Duration};

#[derive(Clone, Debug, PartialEq)]
pub struct Trouve {
    pub ip: String,
    /// Pilote à utiliser ; None = reconnu, mais l'app ne sait pas le régler.
    pub genre: Option<&'static str>,
    pub nom: String,
    pub detail: String,
}

enum Evt { Trouve(Trouve), Avance, Fini }

#[derive(Default)]
pub struct Recherche {
    rx: Option<Receiver<Evt>>,
    pub trouves: Vec<Trouve>,
    pub faits: usize,
    pub total: usize,
    pub faite: bool,
    pub erreur: Option<String>,
}

impl Recherche {
    pub fn encours(&self) -> bool { self.rx.is_some() }

    pub fn lancer(&mut self, reveiller: impl Fn() + Send + Clone + 'static) {
        if self.encours() { return; }
        let adresses = Arc::new(crate::reseau::a_chercher());
        *self = Self { faite: true, total: adresses.len(), ..Default::default() };
        if adresses.is_empty() { self.erreur = Some(tr("Ce PC n'est pas relié à un réseau local.", "This PC is not connected to a local network.").into()); return }
        let (tx, rx) = channel();
        self.rx = Some(rx);
        thread::spawn(move || {
            let upnp = { let tx = tx.clone(); thread::spawn(move || for (ip, url) in crate::upnp::chercher(None) { let _ = tx.send(Evt::Trouve(par_upnp(&ip.to_string(), &url))); }) };
            let suivant = Arc::new(AtomicUsize::new(0));
            let fils: Vec<_> = (0..64).map(|_| {
                let (tx, suivant, reveiller, adresses) = (tx.clone(), suivant.clone(), reveiller.clone(), adresses.clone());
                thread::spawn(move || loop {
                    let Some(&ip) = adresses.get(suivant.fetch_add(1, Ordering::Relaxed)) else { return };
                    // Un UniFi installé sur un PC n'a que 11443 ou 8443, un switch récent que 443. Ensemble, pour ne pas allonger la recherche.
                    let (ouvert, switch) = thread::scope(|s| { let snmp = s.spawn(move || crate::switch::identite(&ip.to_string())); ([80, 443, 11443, 8443].map(|p| s.spawn(move || TcpStream::connect_timeout(&SocketAddr::from((ip, p)), Duration::from_millis(900)).is_ok())).into_iter().any(|t| t.join().unwrap_or(false)), snmp.join().ok().flatten()) });
                    if let Some((nom, detail)) = switch { let _ = tx.send(Evt::Trouve(Trouve { ip: ip.to_string(), genre: Some("switch"), nom, detail })); }
                    if ouvert {
                        if let Some(t) = reconnaitre(&ip.to_string()) { let _ = tx.send(Evt::Trouve(t)); }
                    }
                    if tx.send(Evt::Avance).is_err() { return; }
                    reveiller();
                })
            }).collect();
            for f in fils { let _ = f.join(); }
            let _ = upnp.join();
            // Le routeur du réseau est toujours montré, même d'une marque inconnue. Un pilote déjà trouvé pour lui reste en place.
            if let Some(ip) = crate::reseau::passerelle() {
                let _ = tx.send(Evt::Trouve(Trouve { ip: ip.to_string(), genre: None, nom: tr("Ta box ou ton routeur", "Your router").into(), detail: tr("Marque non reconnue. Active son UPnP pour gérer ses ports.", "Brand not recognised. Enable its UPnP to manage its ports.").into() }));
            }
            let _ = tx.send(Evt::Fini);
            reveiller();
        });
    }

    pub fn suivre(&mut self) {
        while let Some(e) = self.rx.as_ref().and_then(|r| r.try_recv().ok()) {
            match e {
                Evt::Avance => self.faits += 1,
                Evt::Trouve(t) => {
                    // Vu deux fois : le pilote propre à la marque passe avant l'universel, qui passe avant rien.
                    let rang = |t: &Trouve| match t.genre { None => 0, Some("upnp" | "switch") => 1, _ => 2 };
                    match self.trouves.iter_mut().find(|x| x.ip == t.ip) { Some(x) => if rang(&t) > rang(x) { *x = t; }, None => self.trouves.push(t) }
                    self.trouves.sort_by_key(|t| (t.genre.is_none(), t.ip.parse::<Ipv4Addr>().ok()));
                }
                Evt::Fini => {
                    self.rx = None;
                    crate::journal::noter(crate::journal::Niveau::Info, tr("Découverte", "Discovery"), f!("{} box ou routeur(s) trouvé(s)" => "{} router(s) found", self.trouves.len()));
                }
            }
        }
    }
}

fn par_upnp(ip: &str, url: &str) -> Trouve {
    let (nom, modele) = crate::upnp::identite(url).unwrap_or((tr("Routeur", "Router").into(), String::new()));
    Trouve { ip: ip.into(), genre: Some("upnp"), nom, detail: f!("{}Réglage des ports seulement, par UPnP" => "{}Port management only, through UPnP", if modele.is_empty() { String::new() } else { format!("{modele}. ") }) }
}

/// Vérifie une adresse tapée à la main.
pub fn verifier(ip: &str) -> Res<Trouve> {
    let Some(adresse) = ip.parse::<Ipv4Addr>().ok().filter(|i| i.is_private()) else { return Err(tr("Tape une adresse de la maison, par exemple 192.168.1.1", "Type a home network address, for example 192.168.1.1").into()) };
    let vu = reconnaitre(ip).filter(|t| t.genre.is_some_and(|g| g != "switch")).or_else(|| crate::switch::identite(ip).map(|(nom, detail)| Trouve { ip: ip.into(), genre: Some("switch"), nom, detail })).or_else(|| reconnaitre(ip));
    if vu.as_ref().is_none_or(|t| t.genre.is_none()) {
        if let Some(u) = crate::upnp::chercher(Some(adresse)).get(&adresse) { return Ok(par_upnp(ip, u)); }
    }
    match vu {
        Some(t) if t.genre.is_some() => Ok(t),
        Some(t) => Err(f!("{} trouvé, mais pas réglable depuis l'app. Active son UPnP pour gérer ses ports" => "{} found, but the app cannot manage it. Enable its UPnP to manage its ports", t.nom)),
        None if https_seulement(ip) => Err(tr("Routeur en HTTPS, non pris en charge. Sous OpenWrt, décoche « Rediriger vers HTTPS » dans LuCI (Système, Administration, Accès HTTP(S))", "HTTPS-only router, not supported. On OpenWrt, untick \"Redirect to HTTPS\" in LuCI (System, Administration, HTTP(S) Access)").into()),
        None => Err(tr("Aucun routeur reconnu à cette adresse", "No router recognised at this address").into()),
    }
}

/// La page d'accueil renvoie vers sa version HTTPS.
fn https_seulement(ip: &str) -> bool {
    let http = ureq::AgentBuilder::new().timeout(Duration::from_secs(5)).redirects(0).build();
    matches!(http.get(&format!("http://{ip}/")).call(), Ok(r) | Err(ureq::Error::Status(_, r)) if r.header("location").is_some_and(|l| l.starts_with("https://")))
}

fn reconnaitre(ip: &str) -> Option<Trouve> {
    let http = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(4)).timeout(Duration::from_secs(10)).redirects(0).build();
    let base = format!("http://{ip}");
    // (en-têtes utiles, page), même quand la réponse est une erreur HTTP.
    let page = |chemin: &str| -> Option<(String, String)> {
        let r = match http.get(&format!("{base}{chemin}")).call() { Ok(r) | Err(ureq::Error::Status(_, r)) => r, Err(_) => return None };
        let entetes = ["server", "www-authenticate", "location", "set-cookie", "micgi-status"].iter().filter_map(|h| r.header(h).map(|v| format!("{h}: {v}\n"))).collect();
        let mut b = vec![];
        let _ = r.into_reader().take(60_000).read_to_end(&mut b);
        Some((entetes, String::from_utf8_lossy(&b).into_owned()))
    };
    // Une console UniFi ne parle qu'en HTTPS ; UniFi installé sur un PC n'a rien sur le port 80.
    let accueil = page("/");
    if accueil.as_ref().is_none_or(|p| p.0.contains("location: https://")) {
        if let Some(n) = crate::unifi::identite(ip) { return Some(Trouve { ip: ip.into(), genre: Some("unifi"), nom: "Ubiquiti UniFi".into(), detail: n }); }
    }
    let trouve_switch = |t: &str| crate::switch::par_page(t).map(|n| Trouve { ip: ip.into(), genre: Some("switch"), nom: n.into(), detail: tr("Reconnu à sa page web. Ports lisibles si SNMP y est activé.", "Recognised by its web page. Ports readable if SNMP is enabled there.").into() });
    // Page en HTTPS seulement : son titre suffit à reconnaître un switch.
    if accueil.as_ref().is_none_or(|p| p.0.contains("location: https://")) && !ip.contains(':') {
        if let Some(t) = crate::unifi::page_https(ip).and_then(|p| trouve_switch(&format!("{}{}", p.0, balise_titre(&p.1).unwrap_or_default()))) { return Some(t); }
    }
    let (entetes, corps) = accueil?;
    let tout = format!("{entetes}{corps}").to_lowercase();
    let trouve = |genre, nom: String, detail: String| Some(Trouve { ip: ip.into(), genre, nom, detail });

    if ["micgi", "miwifi", "xiaoqiang"].iter().any(|m| tout.contains(m)) {
        if let Some(v) = http.get(&format!("{base}/cgi-bin/luci/api/xqsystem/init_info")).call().ok().and_then(|r| r.into_json::<Value>().ok()) {
            if let Some(m) = v["hardware"].as_str() {
                let nom = match m { "R4A" | "R4AC" | "R4ACv2" => "Xiaomi Mi Router 4A".into(), _ => format!("Xiaomi {m}") };
                return trouve(Some("miwifi"), nom, f!("{m}, logiciel {}" => "{m}, software {}", txt(&v["romversion"])));
            }
        }
    }
    if tout.contains("cgi-bin/luci") {
        let r = http.post(&format!("{base}/ubus")).send_json(json!({"jsonrpc": "2.0", "id": 1, "method": "list", "params": []}));
        if r.ok().and_then(|r| r.into_json::<Value>().ok()).is_some_and(|v| v["jsonrpc"] == "2.0") {
            let nom = page("/cgi-bin/luci/").and_then(|(_, p)| balise_titre(&p)).and_then(|t| t.split(" - ").next().map(String::from)).filter(|n| !n.is_empty()).unwrap_or("OpenWrt".into());
            return trouve(Some("openwrt"), nom, tr("Routeur sous OpenWrt", "Router running OpenWrt").into());
        }
    }
    if tout.contains("livebox") || tout.contains("/accept-language=") {
        let r = http.post(&format!("{base}/ws")).set("Content-Type", "application/x-sah-ws-4-call+json")
            .send_string(r#"{"service":"DeviceInfo","method":"get","parameters":{}}"#);
        if let Some(v) = r.ok().and_then(|r| r.into_json::<Value>().ok()) {
            let m = txt(&v["status"]["ProductClass"]);
            if m.contains("Livebox") { return trouve(Some("livebox"), "Livebox".into(), f!("{m}, logiciel {}" => "{m}, software {}", txt(&v["status"]["SoftwareVersion"]))); }
        }
    }
    if tout.contains("freebox") {
        if let Some(v) = http.get(&format!("{base}/api_version")).call().ok().and_then(|r| r.into_json::<Value>().ok()).filter(|v| v["api_base_url"].is_string()) {
            return trouve(Some("freebox"), "Freebox".into(), txt(&v["device_name"]));
        }
    }
    if ["sfr", "neufbox"].iter().any(|m| tout.contains(m)) {
        if let Some((_, x)) = page("/api/1.0/?method=system.getInfo") {
            if let Some(m) = roxmltree::Document::parse(&x).ok().and_then(|d| d.descendants().find_map(|n| n.attribute("product_id").map(String::from))) { return trouve(Some("sfr"), "Box SFR".into(), m); }
        }
    }
    if let Some(t) = trouve_switch(&format!("{entetes}{}", balise_titre(&corps).unwrap_or_default())) { return Some(t); }
    let marque = marque(&format!("{entetes}{}", balise_titre(&corps).unwrap_or_default()));
    let essai = |url: String| match http.get(&url).call() { Ok(r) | Err(ureq::Error::Status(_, r)) => Some((r.status(), r.into_string().unwrap_or_default())), Err(_) => None };
    if marque == Some("Bbox") || tout.contains("mabbox.bytel.fr") { return trouve(Some("bbox"), "Bbox".into(), crate::bbox::identite(ip).map_or_else(String::new, |(m, v)| f!("{m}, logiciel {v}" => "{m}, software {v}"))); }
    if marque == Some("FRITZ!Box") {
        // Le port des applications ; les essais donnent déjà un port.
        let port = if ip.contains(':') { "" } else { ":49000" };
        if let Some((200, x)) = essai(format!("{base}{port}/tr64desc.xml")) {
            let modele = roxmltree::Document::parse(&x).ok().and_then(|d| d.descendants().find(|n| n.tag_name().name() == "modelName").and_then(|n| n.text()).map(String::from));
            return trouve(Some("fritz"), "FRITZ!Box".into(), modele.unwrap_or_default());
        }
        return trouve(None, "FRITZ!Box".into(), tr("Accès fermé aux applications : autorise-le sur fritz.box, Réseau local, Paramètres réseau", "Closed to applications: allow it on fritz.box, Home Network, Network Settings").into());
    }
    if marque == Some("MikroTik") || tout.contains("mikrotik") {
        // Sans mot de passe, l'API REST répond 401 ; avant RouterOS 7 elle n'existe pas.
        if essai(format!("{base}/rest/system/resource")).is_some_and(|r| r.0 == 401) { return trouve(Some("mikrotik"), "MikroTik".into(), "RouterOS 7".into()); }
        return trouve(None, "MikroTik".into(), tr("RouterOS 7 est nécessaire pour le régler depuis l'app", "RouterOS 7 is needed to manage it from the app").into());
    }
    // La page d'un ASUS renvoie vers sa connexion, dont le nom de fichier et le titre sont propres à la marque.
    if marque == Some("ASUS") || tout.contains("main_login.asp") {
        if let Some((_, p)) = page("/Main_Login.asp").filter(|p| p.1.to_lowercase().contains("asus")) {
            let modele = balise_titre(&p).unwrap_or_default().replace("ASUS Login", "").replace("ASUS Wireless Router", "").trim().to_string();
            return trouve(Some("asus"), if modele.is_empty() { "ASUS".into() } else { format!("ASUS {modele}") }, String::new());
        }
    }
    let marque = marque?;
    trouve(None, marque.into(), tr("Reconnu, mais pas réglable depuis l'app", "Recognised, but not manageable from the app").into())
}

fn balise_titre(page: &str) -> Option<String> {
    let bas = page.to_ascii_lowercase();
    let i = bas.find("<title")?;
    let i = i + bas[i..].find('>')? + 1;
    let f = i + bas[i..].find("</title")?;
    Some(page[i..f].trim().to_string())
}

/// Cherche seulement dans le titre et les en-têtes : le reste d'une page donne trop de fausses pistes.
fn marque(texte: &str) -> Option<&'static str> {
    let t = texte.to_lowercase();
    [("freebox", "Freebox"), ("bbox", "Bbox"), ("sfr box", "Box SFR"), ("neufbox", "Box SFR"), ("tp-link", "TP-Link"), ("tplink", "TP-Link"), ("archer", "TP-Link Archer"), ("fritz!box", "FRITZ!Box"),
     ("netgear", "Netgear"), ("asus rt", "ASUS"), ("asus wireless", "ASUS"), ("d-link", "D-Link"), ("linksys", "Linksys"), ("zyxel", "Zyxel"), ("unifi", "Ubiquiti UniFi"), ("routeros", "MikroTik"), ("keenetic", "Keenetic"), ("tenda", "Tenda")]
        .iter().find(|(m, _)| t.contains(m)).map(|(_, n)| *n)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn titres_et_marques() {
        assert_eq!(balise_titre("<html><TITLE lang=fr> Été - LuCI </title>").as_deref(), Some("Été - LuCI"));
        assert_eq!(balise_titre("<title>coupé"), None);
        assert_eq!(marque("server: Router\nArcher C50"), Some("TP-Link Archer"));
        assert_eq!(marque("openmediavault"), None);
    }
    /// Chaque marque est reconnue seule, sans rien savoir d'une autre.
    #[test]
    fn chaque_routeur_seul() {
        use crate::modele::essais::serveur;
        let vu = |f: fn(&str, &str) -> Option<String>| reconnaitre(&format!("127.0.0.1:{}", serveur(move |v, c, _| f(v, c).map_or((404, "rien".into()), |x| (200, x))))).and_then(|t| t.genre);
        assert_eq!(vu(|v, c| match (v, c) { ("GET", "/") => Some("<meta http-equiv=refresh content='0; URL=cgi-bin/luci/'>".into()), ("POST", "/ubus") => Some(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#.into()), _ => None }), Some("openwrt"));
        assert_eq!(vu(|_, c| match c { "/" => Some("<title>Freebox OS</title>".into()), "/api_version" => Some(r#"{"api_base_url":"/api/","device_name":"Freebox Server"}"#.into()), _ => None }), Some("freebox"));
        assert_eq!(vu(|v, c| match (v, c) { ("GET", "/") => Some("<title>Livebox</title>".into()), ("POST", "/ws") => Some(r#"{"status":{"ProductClass":"Livebox 6"}}"#.into()), _ => None }), Some("livebox"));
        assert_eq!(vu(|_, c| match c { "/" => Some("miwifi".into()), "/cgi-bin/luci/api/xqsystem/init_info" => Some(r#"{"hardware":"R4A"}"#.into()), _ => None }), Some("miwifi"));
        assert_eq!(vu(|_, c| match c { "/" => Some("<title>SFR Box</title>".into()), x if x.starts_with("/api/1.0/") => Some(r#"<rsp stat="ok"><system product_id="NB6VAC"/></rsp>"#.into()), _ => None }), Some("sfr"));
        assert_eq!(vu(|_, c| (c == "/").then(|| "<title>Bbox</title>".into())), Some("bbox"));
        assert_eq!(vu(|_, c| match c { "/" => Some("<title>FRITZ!Box</title>".into()), "/tr64desc.xml" => Some("<root><modelName>FRITZ!Box 7590</modelName></root>".into()), _ => None }), Some("fritz"));
        assert_eq!(vu(|_, c| match c { "/" => Some("<script>top.location.href='/Main_Login.asp'</script>".into()), "/Main_Login.asp" => Some("<title>ASUS Login</title>".into()), _ => None }), Some("asus"));
        let m = serveur(|_, c, _| if c == "/" { (200, "<title>RouterOS</title>".into()) } else { (401, "{}".into()) });
        assert_eq!(reconnaitre(&format!("127.0.0.1:{m}")).and_then(|t| t.genre), Some("mikrotik"));
        assert_eq!(vu(|_, c| (c == "/").then(|| "<title>3Com Baseline Switch 2928</title>".into())), Some("switch"));
        assert_eq!(vu(|_, _| Some("bonjour".into())), None);
    }
    #[test]
    fn adresses_refusees() { for ip in ["8.8.8.8", "bonjour", "::1"] { assert!(verifier(ip).is_err()); } }
}
