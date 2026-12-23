//! Box SFR (API locale 1.0). Elle ne donne que l'état, les appareils Wi-Fi, le Wi-Fi marche/arrêt et le redémarrage.
use crate::langue::{f, tr};
use crate::modele::*;
use std::time::{Duration, Instant};

pub struct Sfr { http: ureq::Agent, base: String, nom: String, mdp: String, jeton: Option<(String, Instant)> }

/// Attributs d'une balise.
type Attributs = Vec<(String, String)>;

fn valeur(a: &Attributs, k: &str) -> String { a.iter().find(|x| x.0 == k).map(|x| x.1.clone()).unwrap_or_default() }

/// (attributs de la réponse, attributs de ses enfants), ou (code d'erreur, message).
/// Certaines listes n'ont pas de balise autour : leurs éléments sont alors rendus tels quels.
fn decoder(xml: &str) -> Result<(Attributs, Vec<Attributs>), (u32, String)> {
    let d = roxmltree::Document::parse(xml).map_err(|_| (0, tr("réponse illisible", "unreadable answer").to_string()))?;
    let attributs = |n: roxmltree::Node| n.attributes().map(|a| (a.name().to_string(), a.value().to_string())).collect::<Attributs>();
    let premier = d.root_element().children().find(|n| n.is_element());
    if d.root_element().attribute("stat") != Some("ok") {
        let a = premier.map(attributs).unwrap_or_default();
        return Err((valeur(&a, "code").parse().unwrap_or(0), valeur(&a, "msg")));
    }
    let sous = |n: roxmltree::Node| n.children().filter(|c| c.is_element()).map(attributs).collect::<Vec<_>>();
    Ok(premier.map(|n| (attributs(n), Some(sous(n)).filter(|l| !l.is_empty()).unwrap_or_else(|| sous(d.root_element())))).unwrap_or_default())
}

fn empreinte(jeton: &str, v: &str) -> String { hex(&hmac::<sha2::Sha256>(jeton.as_bytes(), hex(&<sha2::Sha256 as sha2::Digest>::digest(v.as_bytes())).as_bytes())) }

impl Sfr {
    pub fn new(ip: &str) -> Self { Self { http: agent(), base: format!("http://{ip}/api/1.0/"), nom: "admin".into(), mdp: String::new(), jeton: None } }

    fn demande(&self, verbe: &str, methode: &str, params: &[(&str, &str)]) -> Result<(Attributs, Vec<Attributs>), (u32, String)> {
        let mut r = self.http.request(verbe, &self.base).query("method", methode);
        for (k, v) in params { r = r.query(k, v); }
        let x = match r.call() { Ok(x) | Err(ureq::Error::Status(_, x)) => x, Err(ureq::Error::Transport(t)) => return Err((0, f!("Routeur injoignable ({})" => "Router unreachable ({})", t.kind()))) };
        decoder(&x.into_string().map_err(|e| (0, e.to_string()))?)
    }

    fn login(&mut self) -> Res<()> {
        let (a, _) = self.demande("GET", "auth.getToken", &[]).map_err(|e| e.1)?;
        if !["all", "passwd"].contains(&valeur(&a, "method").as_str()) { return Err(tr("La box n'accepte pas la connexion par mot de passe : active-la sur sa page web", "The router does not accept password sign-in: enable it on its web page").into()); }
        let t = valeur(&a, "token");
        let h = empreinte(&t, &self.nom) + &empreinte(&t, &self.mdp);
        match self.demande("GET", "auth.checkToken", &[("token", &t), ("hash", &h)]) {
            Ok((a, _)) => { self.jeton = Some((valeur(&a, "token"), Instant::now())); Ok(()) }
            Err((115 | 204 | 901, _)) => { self.mdp.clear(); self.jeton = None; Err(tr("Mot de passe refusé par la box SFR", "Password rejected by the SFR Box").into()) }
            Err(e) => Err(e.1),
        }
    }

    fn prive(&mut self, verbe: &str, methode: &str) -> Res<(Attributs, Vec<Attributs>)> {
        for essai in 0..2 {
            if self.mdp.is_empty() { return Err(tr("Non connecté", "Not connected").into()); }
            // Le jeton dure une dizaine de minutes : on le renouvelle avant.
            if self.jeton.as_ref().is_none_or(|j| j.1.elapsed() > Duration::from_secs(300)) { self.login()?; }
            let t = self.jeton.as_ref().map(|j| j.0.clone()).unwrap_or_default();
            match self.demande(verbe, methode, &[("token", &t)]) {
                Err((115 | 204 | 901, _)) if essai == 0 => self.jeton = None,
                r => return r.map_err(|e| f!("{methode} : {}" => "{methode}: {}", e.1)),
            }
        }
        Err(tr("Session refusée", "Session rejected").into())
    }
}

impl Routeur for Sfr {
    fn utilisateur(&mut self, nom: &str) { self.nom = nom.into(); }

    fn connecter(&mut self, mdp: &str) -> Res<()> { self.mdp = mdp.into(); self.login() }

    fn lire_etape(&mut self, _: usize, e: &mut Etat) -> Res<()> {
        let (s, _) = self.demande("GET", "system.getInfo", &[]).map_err(|x| x.1)?;
        let depuis = |a: &Attributs| valeur(a, "uptime").parse().map(duree).unwrap_or_default();
        e.infos = vec![("Modèle".into(), valeur(&s, "product_id")), ("Logiciel".into(), valeur(&s, "version_mainfirmware")), ("Allumée depuis".into(), depuis(&s))];
        match self.demande("GET", "wan.getInfo", &[]) {
            Ok((w, _)) => e.infos.extend([("Internet".into(), if valeur(&w, "status") == "up" { "Connecté".into() } else { "Coupé".into() }), ("Adresse IPv4".into(), valeur(&w, "ip_addr")),
                ("Adresse IPv6".into(), valeur(&w, "ipv6_addr")), ("Connectée depuis".into(), depuis(&w))]),
            Err(x) => e.avertissements.push(x.1),
        }
        e.infos.retain(|i| !i.1.is_empty());
        match self.prive("GET", "wlan.getInfo") {
            Ok((w, reseaux)) => {
                let on = valeur(&w, "active") == "on";
                e.wifi = Some(on);
                // La réponse contient aussi la clé Wi-Fi : elle n'est ni gardée ni affichée.
                e.radios = vec![Radio { id: "wlan".into(), bande: "Wi-Fi".into(), ssid: reseaux.first().map(|r| valeur(r, "ssid")).unwrap_or_default(), canal: valeur(&w, "channel").parse().unwrap_or(0), active: on,
                    cle: reseaux.first().map(|r| valeur(r, "wpakey")).filter(|k| !k.is_empty()).map(Secret), ..Default::default() }];
            }
            Err(x) => e.avertissements.push(x),
        }
        match self.prive("GET", "wlan.getClientList") {
            Ok((_, l)) => e.clients = l.iter().filter(|c| !valeur(c, "mac_addr").is_empty()).map(|c| Client { mac: valeur(c, "mac_addr").to_uppercase(), ip: valeur(c, "ip_addr"), lien: "Wi-Fi".into(), actif: true, ..Default::default() }).collect(),
            Err(x) => e.avertissements.push(x),
        }
        // Liste complète, avec les noms et le câble ; les anciennes box ne donnent que le Wi-Fi.
        if let Ok((_, l)) = self.prive("GET", "lan.getHostsList") {
            for h in l.iter().filter(|h| !valeur(h, "mac").is_empty()) {
                let mac = valeur(h, "mac").to_uppercase();
                let i = e.clients.iter().position(|c| c.mac == mac).unwrap_or_else(|| { e.clients.push(Client { mac, ..Default::default() }); e.clients.len() - 1 });
                let c = &mut e.clients[i];
                (c.nom, c.ip) = (valeur(h, "name"), valeur(h, "ip"));
                c.actif |= valeur(h, "status") == "online";
                let prise = valeur(h, "iface");
                if c.lien.is_empty() { c.lien = if prise.starts_with("wlan") { "Wi-Fi".into() } else if let Some(n) = prise.strip_prefix("lan").filter(|n| !n.is_empty()) { format!("Câble {n}") } else { String::new() }; }
                c.ajouter("Type", valeur(h, "type"));
            }
        }
        Ok(())
    }

    fn agir(&mut self, a: &Action) -> Res<String> {
        match a {
            Action::Wifi(on) => { self.prive("POST", if *on { "wlan.enable" } else { "wlan.disable" })?; }
            Action::Redemarrer => { self.prive("POST", "system.reboot")?; }
            Action::Reveiller(mac) => reveiller(mac)?,
            _ => return Err(tr("L'API de la box SFR ne permet pas ce réglage", "The SFR Box API does not allow this").into()),
        }
        Ok(tr("Commande acceptée par la box", "Command accepted by the router").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::essais::serveur;

    #[test]
    fn connexion_et_lecture() {
        let mut on = true;
        let port = serveur(move |verbe, chemin, _| (200, {
            let ok = |x: &str| format!("<rsp stat=\"ok\" version=\"1.0\">{x}</rsp>");
            let bon = format!("hash={}{}", empreinte("jj", "admin"), empreinte("jj", "secret"));
            let refus = "<rsp stat=\"fail\" version=\"1.0\"><err code=\"204\" msg=\"Invalid\" /></rsp>".to_string();
            if chemin.contains("getToken") { ok("<auth token=\"jj\" method=\"all\" />") }
            else if chemin.contains("checkToken") { if chemin.contains(&bon) { ok("<auth token=\"kk\" />") } else { refus } }
            else if chemin.contains("system.getInfo") { ok("<system product_id=\"NB6VAC\" uptime=\"3600\" />") }
            else if chemin.contains("wan.getInfo") { ok("<wan status=\"up\" ip_addr=\"1.2.3.4\" />") }
            else if !chemin.contains("token=kk") { refus }
            else if chemin.contains("wlan.disable") && verbe == "POST" { on = false; ok("") }
            else if chemin.contains("wlan.getInfo") { ok(&format!("<wlan active=\"{}\" channel=\"11\"><wl0 ssid=\"maison\" wpakey=\"CLE\" /></wlan>", if on { "on" } else { "off" })) }
            else if chemin.contains("lan.getHostsList") { ok("<host type=\"stb\" name=\"Salon\" ip=\"192.168.1.30\" mac=\"01:02:03:04:05:0b\" iface=\"lan2\" status=\"online\" /><host type=\"pc\" name=\"portable\" ip=\"192.168.1.23\" mac=\"01:02:03:04:05:0a\" iface=\"wlan0\" status=\"online\" />") }
            else { ok("<wlan><client mac_addr=\"01:02:03:04:05:0a\" ip_addr=\"192.168.1.23\" /></wlan>") }
        }));
        let mut s = Sfr::new("127.0.0.1");
        s.base = format!("http://127.0.0.1:{port}/api/1.0/");
        assert_eq!(s.connecter("faux").unwrap_err(), "Mot de passe refusé par la box SFR");
        s.connecter("secret").unwrap();
        let e = s.lire().unwrap();
        assert_eq!((e.wifi, e.radios[0].ssid.as_str(), e.clients[0].mac.as_str(), e.avertissements.len()), (Some(true), "maison", "01:02:03:04:05:0A", 0));
        assert_eq!(e.clients.iter().map(|c| (c.nom.as_str(), c.lien.starts_with("Wi-Fi"), c.role())).collect::<Vec<_>>(), [("portable", true, Role::Appareil), ("Salon", false, Role::Decodeur)]);
        assert!(!format!("{e:?}").contains("CLE"));
        s.agir(&Action::Wifi(false)).unwrap();
        assert_eq!(s.lire().unwrap().wifi, Some(false));
    }
}
