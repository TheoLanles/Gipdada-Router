//! Pilote universel : n'importe quelle box dont l'UPnP est activé, sans mot de passe.
//! L'UPnP ne donne que l'adresse Internet et les ports ouverts, rien d'autre.
use crate::langue::{f, tr};
use crate::modele::*;
use std::{collections::BTreeMap, net::{Ipv4Addr, UdpSocket}, time::{Duration, Instant}};

/// Passerelles qui répondent sur le réseau : adresse → page de description. Attend 3 secondes.
pub fn chercher(seulement: Option<Ipv4Addr>) -> BTreeMap<Ipv4Addr, String> {
    let mut l = BTreeMap::new();
    let Ok(s) = UdpSocket::bind("0.0.0.0:0") else { return l };
    let _ = s.set_read_timeout(Some(Duration::from_millis(300)));
    let fin = Instant::now() + Duration::from_secs(3);
    let demander = || for v in [1, 2] {
        let _ = s.send_to(format!("M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: urn:schemas-upnp-org:device:InternetGatewayDevice:{v}\r\n\r\n").as_bytes(), "239.255.255.250:1900");
    };
    demander();
    let mut relance = false;
    let mut b = [0; 2048];
    while Instant::now() < fin {
        if !relance && fin - Instant::now() < Duration::from_secs(2) { demander(); relance = true; }
        let Ok((n, std::net::SocketAddr::V4(de))) = s.recv_from(&mut b) else { continue };
        let ip = *de.ip();
        let t = String::from_utf8_lossy(&b[..n]);
        let Some(url) = t.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("location")).map(|(_, v)| v.trim().to_string())) else { continue };
        // Une passerelle ne parle que pour elle-même : on n'ira pas ouvrir une adresse ailleurs.
        if hote(&url) != Some(ip) || !ip.is_private() { continue; }
        l.entry(ip).or_insert(url);
        if seulement == Some(ip) { break; }
    }
    l
}

fn hote(url: &str) -> Option<Ipv4Addr> { url.strip_prefix("http://")?.split(['/', ':']).next()?.parse().ok() }

/// Nom et modèle annoncés par la passerelle. Rien si l'appareil ne gère pas la connexion Internet :
/// certains, comme les ponts Philips Hue, répondent à toutes les recherches UPnP.
pub fn identite(url: &str) -> Option<(String, String)> {
    let x = lire_page(&agent(), url).ok()?;
    if services(&x, url, internet).is_empty() { return None; }
    let d = roxmltree::Document::parse(&x).ok()?;
    let t = |n: &str| d.descendants().find(|e| e.tag_name().name() == n).and_then(|e| e.text()).unwrap_or("").trim().to_string();
    let modele = [t("manufacturer"), t("modelName")].join(" ").trim().to_string();
    Some((if t("friendlyName").is_empty() { tr("Routeur", "Router").into() } else { t("friendlyName") }, modele))
}

fn lire_page(http: &ureq::Agent, url: &str) -> Res<String> {
    http.get(url).call().map_err(|e| f!("Routeur injoignable : {e}" => "Router unreachable: {e}"))?.into_string().map_err(|e| e.to_string())
}

/// (type, adresse de commande) des services que `garder` accepte.
pub fn services(xml: &str, base: &str, garder: impl Fn(&str) -> bool) -> Vec<(String, String)> {
    let Ok(d) = roxmltree::Document::parse(xml) else { return vec![] };
    let racine: String = base.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
    let hote_base = hote(base);
    d.descendants().filter(|n| n.tag_name().name() == "service").filter_map(|n| {
        let t = |k: &str| n.children().find(|c| c.tag_name().name() == k).and_then(|c| c.text()).unwrap_or("").trim().to_string();
        let (genre, u) = (t("serviceType"), t("controlURL"));
        if !garder(&genre) || u.is_empty() { return None; }
        let u = if u.starts_with("http://") { u } else { format!("{racine}/{}", u.trim_start_matches('/')) };
        (hote(&u) == hote_base).then_some((genre, u))
    }).collect()
}

/// Ce qui gère la connexion Internet.
fn internet(genre: &str) -> bool { ["WANIPConnection", "WANPPPConnection"].iter().any(|k| genre.contains(k)) }

pub fn enveloppe(service: &str, nom: &str, params: &[(&str, String)]) -> String {
    let p: String = params.iter().map(|(k, v)| format!("<{k}>{}</{k}>", proteger(v))).collect();
    format!("<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{nom} xmlns:u=\"{service}\">{p}</u:{nom}></s:Body></s:Envelope>")
}

/// Toutes les valeurs d'une réponse SOAP, par nom de balise.
pub fn champs(xml: &str) -> BTreeMap<String, String> {
    roxmltree::Document::parse(xml).map(|d| d.descendants().filter(|n| n.is_element()).map(|n| (n.tag_name().name().to_string(), n.text().unwrap_or("").trim().to_string())).collect()).unwrap_or_default()
}

fn proteger(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

pub struct Upnp { http: ureq::Agent, ip: String, page: Option<String>, service: Option<(String, String)> }

impl Upnp {
    pub fn new(ip: &str) -> Self { Self { http: agent(), ip: ip.into(), page: None, service: None } }

    /// Commande SOAP. L'erreur commence par le code UPnP quand la box en donne un.
    fn commande(&self, s: &(String, String), nom: &str, params: &[(&str, String)]) -> Res<BTreeMap<String, String>> {
        let corps = enveloppe(&s.0, nom, params);
        let r = match self.http.post(&s.1).set("Content-Type", "text/xml; charset=\"utf-8\"").set("SOAPAction", &format!("\"{}#{nom}\"", s.0)).send_string(&corps) {
            Ok(r) | Err(ureq::Error::Status(_, r)) => r,
            Err(e) => return Err(f!("Routeur injoignable : {e}" => "Router unreachable: {e}")),
        };
        let code = r.status();
        let x = r.into_string().map_err(|e| e.to_string())?;
        let champs = champs(&x);
        if let Some(c) = champs.get("errorCode") {
            return Err(format!("{c} : {}", match c.as_str() { "718" => tr("ce port est déjà pris par un autre appareil", "this port is already used by another device"), "606" => tr("la box refuse les changements par UPnP", "the router refuses changes through UPnP"), "725" => tr("la box n'accepte que des ouvertures permanentes", "the router only accepts permanent openings"),
                _ => champs.get("errorDescription").map_or(tr("refusé par la box", "refused by the router"), |s| s) }));
        }
        if code >= 400 { return Err(f!("{nom} : erreur HTTP {code}" => "{nom}: HTTP error {code}")); }
        Ok(champs)
    }

    fn service(&self) -> Res<&(String, String)> { self.service.as_ref().ok_or(tr("Non connecté", "Not connected").into()) }
}

impl Routeur for Upnp {
    fn sans_mdp(&self) -> bool { true }

    fn connecter(&mut self, _: &str) -> Res<()> {
        let ip: Ipv4Addr = self.ip.parse().map_err(|_| tr("Adresse invalide", "Invalid address"))?;
        // L'adresse de la description change souvent au redémarrage de la box.
        let url = match &self.page { Some(u) => u.clone(), None => chercher(Some(ip)).remove(&ip).ok_or(tr("Routeur injoignable, ou UPnP désactivé dessus", "Router unreachable, or UPnP disabled on it"))? };
        let l = services(&lire_page(&self.http, &url)?, &url, internet);
        let connecte = l.iter().find(|s| self.commande(s, "GetStatusInfo", &[]).is_ok_and(|r| r.get("NewConnectionStatus").is_some_and(|x| x == "Connected")));
        self.service = Some(connecte.or(l.first()).cloned().ok_or(tr("Cette box ne permet pas de gérer les ports par UPnP", "This router does not allow port management through UPnP"))?);
        Ok(())
    }

    fn lire_etape(&mut self, _: usize, e: &mut Etat) -> Res<()> {
        let s = self.service()?;
        let etat = self.commande(s, "GetStatusInfo", &[])?;
        let v = |m: &BTreeMap<String, String>, k: &str| m.get(k).cloned().unwrap_or_default();
        e.infos = vec![("Internet".into(), if v(&etat, "NewConnectionStatus") == "Connected" { "Connecté".into() } else { v(&etat, "NewConnectionStatus") })];
        if let Ok(r) = self.commande(s, "GetExternalIPAddress", &[]) { e.infos.push(("Adresse IPv4".into(), v(&r, "NewExternalIPAddress"))); }
        if let Ok(n) = v(&etat, "NewUptime").parse::<i64>() { e.infos.push(("Connecté depuis".into(), duree(n))); }
        for i in 0..300 {
            // La box répond par une erreur (713 le plus souvent) quand la liste est finie.
            let r = match self.commande(s, "GetGenericPortMappingEntry", &[("NewPortMappingIndex", i.to_string())]) {
                Ok(r) => r,
                Err(x) => { if x.starts_with(tr("Routeur injoignable", "Router unreachable")) { return Err(x); } if x.starts_with("606") { e.avertissements.push(tr("La box refuse de donner la liste des ports par UPnP", "The router refuses to list its ports through UPnP").into()); } break }
            };
            let (proto, ext) = (v(&r, "NewProtocol").to_uppercase(), v(&r, "NewExternalPort"));
            let nom = v(&r, "NewPortMappingDescription");
            e.regles.push(Regle { id: format!("{proto} {ext}"), description: if nom.is_empty() { format!("{proto} {ext}") } else { nom }, origine: "upnp".into(), dest: format!("{}:{}", v(&r, "NewInternalClient"), v(&r, "NewInternalPort")),
                protocole: proto, port_ext: ext, active: v(&r, "NewEnabled") != "0" });
        }
        Ok(())
    }

    fn relire(&mut self, _: &Action, e: &mut Etat) -> Res<()> { *e = self.lire()?; Ok(()) }

    fn agir(&mut self, a: &Action) -> Res<String> {
        let s = self.service()?;
        match a {
            Action::AjouterRegle(n) => {
                let ((e0, e1), (i0, _)) = (ports(&n.ext).ok_or(tr("Port externe invalide", "Invalid external port"))?, ports(&n.int).ok_or(tr("Port interne invalide", "Invalid internal port"))?);
                if e1 - e0 >= 20 { return Err(tr("20 ports à la fois au maximum par UPnP", "20 ports at a time at most through UPnP").into()); }
                for k in 0..=e1 - e0 { for p in n.proto.split(',') {
                    self.commande(s, "AddPortMapping", &[("NewRemoteHost", String::new()), ("NewExternalPort", (e0 + k).to_string()), ("NewProtocol", p.into()), ("NewInternalPort", (i0 + k).to_string()),
                        ("NewInternalClient", n.ip.trim().into()), ("NewEnabled", "1".into()), ("NewPortMappingDescription", n.nom.trim().into()), ("NewLeaseDuration", "0".into())])?;
                } }
            }
            Action::SupprimerRegle(id) => {
                let (p, port) = id.split_once(' ').ok_or(tr("Règle inconnue", "Unknown rule"))?;
                self.commande(s, "DeletePortMapping", &[("NewRemoteHost", String::new()), ("NewExternalPort", port.into()), ("NewProtocol", p.into())])?;
            }
            Action::Reveiller(mac) => reveiller(mac)?,
            _ => return Err(tr("Non disponible par UPnP", "Not available through UPnP").into()),
        }
        Ok(tr("Accepté par la box", "Accepted by the router").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::essais::serveur;

    #[test]
    fn commandes_hors_de_la_box_refusees() {
        let x = |u: &str| format!("<root><service><serviceType>urn:x:WANIPConnection:1</serviceType><controlURL>{u}</controlURL></service></root>");
        let b = "http://192.168.1.254:5000/a/desc.xml";
        assert_eq!(services(&x("/ctl"), b, internet)[0].1, "http://192.168.1.254:5000/ctl");
        assert_eq!(services(&x("http://192.168.1.254:80/c"), b, internet).len(), 1);
        assert!(services(&x("http://8.8.8.8/c"), b, internet).is_empty());
    }

    #[test]
    fn seulement_les_passerelles() {
        let vu = |genre: &'static str, service: &'static str| identite(&format!("http://127.0.0.1:{}/desc.xml", serveur(move |_, _, _| (200, format!("<root><device><deviceType>urn:schemas-upnp-org:device:{genre}:1</deviceType><friendlyName>Essai</friendlyName><manufacturer>Marque</manufacturer><modelName>M1</modelName>{service}</device></root>")))));
        assert_eq!(vu("InternetGatewayDevice", "<serviceList><service><serviceType>urn:schemas-upnp-org:service:WANIPConnection:1</serviceType><controlURL>/ctl</controlURL></service></serviceList>"), Some(("Essai".into(), "Marque M1".into())));
        // Un pont Philips Hue.
        assert_eq!(vu("Basic", ""), None);
    }

    #[test]
    fn ports_ouverts_puis_fermes() {
        let mut l: Vec<(String, String, String)> = vec![];
        let port = serveur(move |_, chemin, corps| {
            if chemin == "/d.xml" { return (200, "<root><service><serviceType>urn:x:WANIPConnection:1</serviceType><controlURL>/c</controlURL></service></root>".into()); }
            let d = roxmltree::Document::parse(corps).unwrap();
            let v = |k: &str| d.descendants().find(|n| n.tag_name().name() == k).and_then(|n| n.text()).unwrap_or("").to_string();
            let mut ok = (200, "<a><NewConnectionStatus>Connected</NewConnectionStatus><NewUptime>3700</NewUptime></a>".to_string());
            if corps.contains(":AddPortMapping") { l.push((v("NewProtocol"), v("NewExternalPort"), v("NewPortMappingDescription"))); }
            else if corps.contains(":DeletePortMapping") { l.retain(|r| (r.0.clone(), r.1.clone()) != (v("NewProtocol"), v("NewExternalPort"))); }
            else if corps.contains(":GetGeneric") {
                ok = match l.get(v("NewPortMappingIndex").parse::<usize>().unwrap()) {
                    Some(r) => (200, format!("<a><NewProtocol>{}</NewProtocol><NewExternalPort>{}</NewExternalPort><NewInternalClient>192.168.1.9</NewInternalClient><NewInternalPort>80</NewInternalPort><NewEnabled>1</NewEnabled><NewPortMappingDescription>{}</NewPortMappingDescription></a>", r.0, r.1, proteger(&r.2))),
                    None => (500, "<a><errorCode>713</errorCode></a>".into()),
                };
            }
            ok
        });
        let mut u = Upnp { page: Some(format!("http://127.0.0.1:{port}/d.xml")), ..Upnp::new("127.0.0.1") };
        u.connecter("").unwrap();
        u.agir(&Action::AjouterRegle(NouvelleRegle { nom: "a <b> & c".into(), proto: "TCP,UDP".into(), ext: "8080-8081".into(), int: "80-81".into(), ip: "192.168.1.9".into() })).unwrap();
        let e = u.lire().unwrap();
        assert_eq!((e.regles.len(), e.regles[0].id.as_str(), e.regles[0].description.as_str()), (4, "TCP 8080", "a <b> & c"));
        u.agir(&Action::SupprimerRegle("UDP 8080".into())).unwrap();
        assert_eq!(u.lire().unwrap().regles.len(), 3);
    }
}
