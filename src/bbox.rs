//! Bbox de Bouygues Telecom (/api/v1). Les ports passent par l'UPnP : l'API de la box pour eux n'est pas documentée.
use crate::langue::{f, tr};
use crate::modele::*;
use crate::upnp::Upnp;
use serde_json::Value;
use std::net::{IpAddr, ToSocketAddrs};

pub struct Bbox { http: ureq::Agent, ip: String, base: String, cookie: String, mdp: String, upnp: Upnp, ports: bool }

impl Bbox {
    pub fn new(ip: &str) -> Self { Self { http: agent(), ip: ip.into(), base: String::new(), cookie: String::new(), mdp: String::new(), upnp: Upnp::new(ip), ports: false } }

    fn demande(&self, base: &str, verbe: &str, chemin: &str, champs: &[(&str, &str)]) -> Result<(u16, ureq::Response), String> {
        let r = self.http.request(verbe, &format!("{base}/{chemin}")).set("Cookie", &self.cookie);
        match if champs.is_empty() { r.call() } else { r.send_form(champs) } {
            Ok(r) | Err(ureq::Error::Status(_, r)) => Ok((r.status(), r)),
            Err(ureq::Error::Transport(t)) => Err(f!("Bbox injoignable ({})" => "Bbox unreachable ({})", t.kind())),
        }
    }

    /// En direct, sinon par le nom officiel de la box, mais seulement s'il mène bien à elle.
    fn trouver_base(&self) -> Res<String> {
        let direct = format!("http://{}/api/v1", self.ip);
        let r = self.demande(&direct, "GET", "device", &[]);
        if r.as_ref().is_ok_and(|(c, _)| matches!(c, 200 | 401 | 403)) { return Ok(direct); }
        let ip: Option<IpAddr> = self.ip.parse().ok();
        if ("mabbox.bytel.fr", 443).to_socket_addrs().is_ok_and(|mut l| l.any(|a| Some(a.ip()) == ip)) { return Ok("https://mabbox.bytel.fr/api/v1".into()); }
        r.map(|_| ()).and(Err(tr("Cette box ne répond pas sur son interface de réglage", "This router does not answer on its settings interface").into()))
    }

    fn login(&mut self) -> Res<()> {
        if self.base.is_empty() { self.base = self.trouver_base()?; }
        self.cookie.clear();
        let (c, r) = self.demande(&self.base, "POST", "login", &[("password", &self.mdp), ("remember", "1")])?;
        if c == 401 { self.mdp.clear(); return Err(tr("Mot de passe refusé par la Bbox", "Password rejected by the Bbox").into()); }
        if c == 429 || c == 403 { self.mdp.clear(); return Err(tr("Trop d'essais : la Bbox bloque les connexions quelques minutes", "Too many attempts: the Bbox blocks sign-ins for a few minutes").into()); }
        self.cookie = r.all("set-cookie").iter().filter_map(|c| c.split(';').next()).collect::<Vec<_>>().join("; ");
        if c >= 400 || self.cookie.is_empty() { return Err(f!("Connexion refusée par la Bbox (code {c})" => "Sign-in refused by the Bbox (code {c})")); }
        Ok(())
    }

    fn appel(&mut self, verbe: &str, chemin: &str) -> Res<Value> {
        if self.mdp.is_empty() { return Err(tr("Non connecté", "Not connected").into()); }
        for essai in 0..2 {
            // Une écriture porte un jeton à usage court, demandé juste avant.
            let mut c = chemin.to_string();
            if verbe != "GET" {
                let (_, r) = self.demande(&self.base, "GET", "device/token", &[])?;
                let v: Value = r.into_json().unwrap_or_default();
                c += &format!("{}btoken={}", if c.contains('?') { "&" } else { "?" }, txt(&v[0]["device"]["token"]));
            }
            let (code, r) = self.demande(&self.base, verbe, &c, &[])?;
            if code == 401 && essai == 0 { self.login()?; continue; }
            if code >= 400 { return Err(f!("{chemin} : erreur HTTP {code}" => "{chemin}: HTTP error {code}")); }
            return Ok(r.into_json::<Value>().unwrap_or_default()[0].take());
        }
        Err(tr("Session refusée", "Session rejected").into())
    }

    fn lire_box(&mut self, e: &mut Etat) -> Res<()> {
        let d = self.appel("GET", "device")?["device"].take();
        e.principal = true;
        e.infos = vec![("Modèle".into(), format!("Bbox {}", txt(&d["modelname"]))), ("Logiciel".into(), txt(&d["running"]["version"])), ("Allumée depuis".into(), duree(nombre(&d["uptime"]).unwrap_or(0)))];
        if let Ok(w) = self.appel("GET", "wan/ip") {
            let w = &w["wan"]["ip"];
            if !txt(&w["state"]).is_empty() { e.infos.push(("Internet".into(), if w["state"] == "Up" { "Connecté" } else { "Coupé" }.into())); }
            e.infos.extend([("Adresse IPv4".into(), txt(&w["address"])), ("Adresse IPv6".into(), txt(&w["ip6address"][0]["ipaddress"]))].into_iter().filter(|x: &(String, String)| !x.1.is_empty()));
        }
        Ok(())
    }

    fn lire_wifi(&mut self, e: &mut Etat) -> Res<()> {
        let w = self.appel("GET", "wireless")?["wireless"].take();
        for (id, bande) in [("24", "2.4GHz"), ("5", "5GHz"), ("6", "6GHz")] {
            let (r, s) = (&w["radio"][id], &w["ssid"][id]);
            if r.is_null() { continue; }
            e.radios.push(Radio { id: id.into(), bande: bande.into(), ssid: txt(&s["id"]), canal: nombre(&r["current_channel"]).unwrap_or(0) as u32, auto: nombre(&r["channel"]) == Some(0), largeur: format!("{} MHz", txt(&r["current_bandwidth"])),
                active: nombre(&r["enable"]) == Some(1), cachee: nombre(&s["hidden"]) == Some(1), cle: Some(Secret(txt(&s["security"]["passphrase"]))).filter(|c| !c.0.is_empty()), ..Default::default() });
        }
        e.wifi = Some(e.radios.iter().any(|r| r.active));
        Ok(())
    }

    fn lire_appareils(&mut self, e: &mut Etat) -> Res<()> {
        for h in self.appel("GET", "hosts")?["hosts"]["list"].as_array().into_iter().flatten() {
            let sans = txt(&h["link"]).starts_with("Wifi");
            let ip6 = h["ip6address"].as_array().into_iter().flatten().map(|a| txt(&a["ipaddress"])).collect::<Vec<_>>().join("\n");
            e.clients.push(Client { nom: txt(&h["hostname"]), ip: txt(&h["ipaddress"]), mac: txt(&h["macaddress"]).to_uppercase(), lien: if sans { txt(&h["link"]).replace("Wifi", "Wi-Fi") } else { "Câble".into() }, signal: nombre(&h["wireless"]["rssi0"]).filter(|s| sans && *s < 0),
                actif: nombre(&h["active"]) == Some(1), bloque: false, details: if ip6.is_empty() { vec![] } else { vec![("Adresses IPv6".into(), ip6)] } });
        }
        Ok(())
    }

    fn lire_ports(&mut self, e: &mut Etat) -> Res<()> {
        if !self.ports { self.upnp.connecter("").map_err(|_| tr("Ports : active l'UPnP sur la Bbox pour les gérer ici", "Ports: enable UPnP on the Bbox to manage them here"))?; self.ports = true; }
        let mut u = Etat::default();
        if let Err(x) = self.upnp.lire_etape(0, &mut u) { self.ports = false; return Err(x); }
        e.regles = u.regles;
        e.avertissements.extend(u.avertissements);
        Ok(())
    }
}

impl Routeur for Bbox {
    fn connecter(&mut self, mdp: &str) -> Res<()> { self.mdp = mdp.into(); self.login() }
    fn etapes(&self) -> usize { 4 }

    fn lire_etape(&mut self, n: usize, e: &mut Etat) -> Res<()> {
        let r = match n { 0 => return self.lire_box(e), 1 => self.lire_wifi(e), 2 => self.lire_appareils(e), _ => self.lire_ports(e) };
        if let Err(x) = r { e.avertissements.push(x); }
        Ok(())
    }

    fn agir(&mut self, a: &Action) -> Res<String> {
        match a {
            Action::Wifi(on) => { self.appel("PUT", &format!("wireless?radio.enable={}", *on as u8))?; }
            Action::Radio(id, on) => { self.appel("PUT", &format!("wireless/{id}?radio.enable={}", *on as u8))?; }
            Action::Redemarrer => { self.appel("POST", "device/reboot")?; }
            Action::Reveiller(mac) => reveiller(mac)?,
            Action::AjouterRegle(_) | Action::SupprimerRegle(_) => {
                if !self.ports { self.upnp.connecter("")?; self.ports = true; }
                return self.upnp.agir(a);
            }
            _ => return Err(tr("Non disponible sur la Bbox", "Not available on the Bbox").into()),
        }
        Ok(tr("Commande acceptée par la Bbox", "Command accepted by the Bbox").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::essais::serveur;
    use serde_json::json;

    #[test]
    fn lecture_et_wifi() {
        let mut radio = json!({"24": {"enable": 1, "channel": 0, "current_channel": 6, "current_bandwidth": 20}, "5": {"enable": 1, "channel": 36, "current_channel": 36, "current_bandwidth": 80}});
        let mut jeton = false;
        let port = serveur(move |verbe, chemin, corps| {
            let v = match (verbe, chemin.trim_start_matches("/api/v1/")) {
                ("GET", "device") => json!({"device": {"modelname": "F@st5688b", "running": {"version": "24.0.12"}, "uptime": 234500}}),
                ("POST", "login") => return if corps == "password=bon&remember=1" { (200, String::new()) } else { (401, "{}".into()) },
                ("GET", "device/token") => { jeton = true; json!({"device": {"token": "abc"}}) }
                ("GET", "wireless") => json!({"wireless": {"radio": radio, "ssid": {"24": {"id": "Bbox-1", "security": {"passphrase": "cle"}}}}}),
                ("PUT", "wireless/5?radio.enable=0&btoken=abc") if jeton => { radio["5"]["enable"] = json!(0); json!({}) }
                ("GET", "hosts") => json!({"hosts": {"list": [{"hostname": "tel", "macaddress": "aa:bb:cc:dd:ee:01", "ipaddress": "192.168.1.186", "link": "Wifi 5", "active": 1, "wireless": {"rssi0": "-74"}}]}}),
                ("GET", "wan/ip") => json!({"wan": {"ip": {"state": "Up", "address": "90.1.2.3"}}}),
                _ => return (404, "{}".into()),
            };
            (200, json!([v]).to_string())
        });
        let mut b = Bbox::new(&format!("127.0.0.1:{port}"));
        assert!(b.connecter("faux").unwrap_err().starts_with("Mot de passe refusé"));
        // Le faux serveur ne sait pas envoyer de cookie.
        assert!(b.connecter("bon").is_err());
        b.cookie = "BBOX_ID=x".into();
        let lire = |b: &mut Bbox| { let mut e = Etat::default(); for n in 0..3 { b.lire_etape(n, &mut e).unwrap(); } e };
        let e = lire(&mut b);
        assert!(e.avertissements.is_empty(), "{:?}", e.avertissements);
        assert_eq!((e.radios.len(), e.radios[0].ssid.as_str(), e.radios[0].auto, e.radios[1].auto, e.clients[0].lien.as_str(), e.clients[0].signal), (2, "Bbox-1", true, false, "Wi-Fi 5", Some(-74)));
        b.agir(&Action::Radio("5".into(), false)).unwrap();
        assert!(!lire(&mut b).radios[1].active);
    }
}
