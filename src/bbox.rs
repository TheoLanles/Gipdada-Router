//! Bbox de Bouygues Telecom (API locale v1). Formats relevés sur une Bbox Wi-Fi 7 (F@st5696b) et dans les pages de la box.
//! La box n'accepte que HTTPS, avec un certificat au nom de mabbox.bytel.fr : on garde ce nom, mais on se connecte à l'adresse choisie.
use crate::langue::{f, tr};
use crate::modele::*;
use serde_json::Value;
use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

const HOTE: &str = "https://mabbox.bytel.fr";
const FORMULAIRE: &str = "application/x-www-form-urlencoded";

pub struct Bbox { http: ureq::Agent, base: String, ip: String, mdp: String, session: String, voisins: Vec<Voisin> }

/// Agent qui joint toujours `ip`, quel que soit le nom demandé. Le certificat reste vérifié.
fn agent_vers(ip: &str) -> ureq::Agent {
    let ip: Option<IpAddr> = ip.parse().ok();
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(5))
        .timeout(std::time::Duration::from_secs(40))
        .redirects(0)
        .resolver(move |hote: &str| -> std::io::Result<Vec<SocketAddr>> {
            let port = hote.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()).unwrap_or(443);
            ip.map(|i| vec![SocketAddr::new(i, port)]).ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidInput))
        })
        .build()
}

/// (modèle, logiciel), lus sans mot de passe.
pub fn identite(ip: &str) -> Option<(String, String)> {
    let v: Value = agent_vers(ip).get(&format!("{HOTE}/api/v1/device")).call().ok()?.into_json().ok()?;
    let d = &v[0]["device"];
    d["modelname"].is_string().then(|| (txt(&d["modelname"]), txt(&d["running"]["version"])))
}

/// (canal, largeurs en MHz), comme sur la page de la box : 1 à 11 en 2,4 GHz, et pas de canal étroit ailleurs si elle sait faire large.
fn canaux(w: &Value, bande: &str) -> Vec<(u32, Vec<i64>)> {
    if bande == "24" { return (1..=11).map(|c| (c, vec![20, 40])).collect(); }
    // Une largeur vide n'est pas permise sur ce canal.
    let mut l: Vec<(u32, Vec<i64>)> = liste(&w["capabilities"][bande])
        .filter_map(|c| Some((nombre(&c["channel"])? as u32, c["ht"].as_object()?.iter().filter(|h| !txt(h.1).is_empty()).filter_map(|h| h.0.parse().ok()).collect()))).collect();
    if l.iter().any(|c| c.1.iter().any(|m| *m >= 80)) { for c in &mut l { c.1.retain(|m| *m >= 80); } }
    l.retain(|c| !c.1.is_empty());
    l
}

/// Le répéteur voit mieux que la box les appareils qui passent par lui : leur vraie liaison, leur signal et leur débit.
fn par_repeteur(r: &Value, clients: &mut [Client]) {
    // -110 : pas de mesure.
    let signal = |v: &Value| nombre(v).filter(|s| (-109..0).contains(s));
    for r in liste(&r["list"]) {
        let mac = txt(&r["macaddress"]).to_uppercase();
        let Some(nom) = clients.iter().find(|c| c.actif && c.mac == mac).map(|c| if c.nom.is_empty() { mac.clone() } else { c.nom.clone() }) else { continue };
        let mut relies = 0;
        for c in clients.iter_mut().filter(|c| c.actif && c.mac != mac) {
            let vus: Vec<&Value> = liste(&r["stations"]).filter(|s| ["macaddress", "mldMacAddress"].iter().any(|k| txt(&s[*k]).eq_ignore_ascii_case(&c.mac))).collect();
            let Some(s) = vus.first() else { continue };
            relies += 1;
            c.borne = mac.clone();
            c.details.push(("Borne Wi-Fi".into(), nom.clone()));
            // En Wi-Fi 7, un appareil peut être vu une fois par bande : la liaison donnée par la box reste la bonne.
            if vus.len() > 1 { continue; }
            let lien = txt(&s["link"]);
            let cable = lien == "Ethernet";
            c.lien = liaison(&lien, "");
            c.signal = if cable { None } else { signal(&s["rssi"]) };
            // En Mb/s sur le câble, en kb/s en Wi-Fi.
            let vitesse = nombre(&s["rate"]).unwrap_or(0) / if cable { 1 } else { 1000 };
            if vitesse > 0 { c.details.push(("Débit de la liaison".into(), debit(vitesse as u32))); }
            let norme = txt(&s["standard"]);
            if !cable && !norme.is_empty() { c.details.push(("Norme Wi-Fi".into(), format!("802.11{norme}"))); }
        }
        if let Some(c) = clients.iter_mut().find(|c| c.mac == mac) {
            c.lien = liaison(&txt(&r["link"]), "");
            c.signal = signal(&r["mesh"][0]["rssi"]);
            let version = txt(&r["version"]);
            if !version.is_empty() { c.details.push(("Logiciel".into(), version)); }
            c.details.push(("Appareils connectés".into(), relies.to_string()));
            c.role = Role::Repeteur;
        }
    }
}

/// Entre deux questions pendant une recherche, et sa durée la plus longue : un PC relié en Wi-Fi peut être coupé deux minutes.
#[cfg(not(test))]
const PAUSE: Duration = Duration::from_secs(2);
#[cfg(test)]
const PAUSE: Duration = Duration::from_millis(5);
const RECHERCHE: Duration = Duration::from_secs(150);

/// « 22:30 » → 1350.
fn minutes(h: &str) -> Option<u16> {
    let (h, m) = h.trim().split_once(':')?;
    Some(h.parse::<u16>().ok().filter(|h| *h <= 24)? * 60 + m.parse::<u16>().ok().filter(|m| *m < 60)?)
}

/// Pauses Wi-Fi actives. Sur la box, 0 est dimanche.
fn coupures(regles: &Value) -> Vec<Coupure> {
    let mut l: Vec<Coupure> = liste(regles).filter(|r| vrai(&r["enable"])).filter_map(|r| {
        let t = txt(&r["intervals"]);
        let (debut, fin) = t.split_once(',')?;
        let (debut, fin) = (minutes(debut)?, minutes(fin)?);
        Some(txt(&r["occurency"]).split(',').filter_map(|j| j.trim().parse::<u8>().ok()).filter(|j| *j < 7).map(|j| Coupure { jour: if j == 0 { 7 } else { j }, debut, fin }).collect::<Vec<_>>())
    }).flatten().collect();
    l.sort_by_key(|c| (c.jour, c.debut));
    l
}

/// (jours, heures) à envoyer : une pause par horaire, avec tous ses jours.
fn pauses(l: &[Coupure]) -> Vec<(String, String)> {
    let mut p: Vec<(String, String)> = vec![];
    for c in l {
        let heures = format!("{:02}:{:02},{:02}:{:02}", c.debut / 60, c.debut % 60, c.fin / 60, c.fin % 60);
        let jour = (c.jour % 7).to_string();
        match p.iter_mut().find(|x| x.1 == heures) { Some(x) => x.0 += &format!(",{jour}"), None => p.push((jour, heures)) }
    }
    p
}

/// Réseaux voisins d'une bande. La box donne le signal en pour cent.
fn voisins(v: &Value, bande: u8) -> Vec<Voisin> {
    liste(&v["scan"]).map(|r| {
        let s = nombre(&r["rssi"]).unwrap_or(0);
        let mode = txt(&r["mode"]).to_lowercase();
        Voisin { nom: texte(&r["ssid"]), canal: nombre(&r["channel"]).unwrap_or(0) as u32, signal: if s < 0 { s } else { s.min(100) / 2 - 100 }, bande, protege: !["open", "none"].contains(&mode.as_str()) }
    }).collect()
}

/// Corps de formulaire. Il est aussi recopié dans un en-tête : rien d'autre que de l'ASCII.
fn formulaire(params: &[(&str, &str)]) -> String {
    let coder = |s: &str| s.bytes().map(|o| if o.is_ascii_alphanumeric() || b"-_.~".contains(&o) { (o as char).to_string() } else { format!("%{o:02X}") }).collect::<String>();
    params.iter().map(|(k, v)| format!("{}={}", coder(k), coder(v))).collect::<Vec<_>>().join("&")
}

/// La box encode parfois deux fois les accents : « TÃ©lÃ© » → « Télé ».
fn texte(v: &Value) -> String {
    let s = txt(v);
    if s.is_ascii() { return s; }
    let octets: Option<Vec<u8>> = s.chars().map(|c| u8::try_from(u32::from(c)).ok()).collect();
    octets.and_then(|o| String::from_utf8(o).ok()).unwrap_or(s)
}

fn un(on: bool) -> &'static str { if on { "1" } else { "0" } }
fn vrai(v: &Value) -> bool { nombre(v) == Some(1) }
fn liste(v: &Value) -> impl Iterator<Item = &Value> { v.as_array().into_iter().flatten() }

/// « 2025-12-15T13:57:48+0100 » → « 15/12/2025 13:57 »
fn date(v: &Value) -> String {
    let s = txt(v);
    match (s.get(0..4), s.get(5..7), s.get(8..10), s.get(11..16)) { (Some(a), Some(m), Some(j), Some(h)) => format!("{j}/{m}/{a} {h}"), _ => String::new() }
}

/// « Wifi 5Legacy » → « Wi-Fi 5 ». « BH » est la liaison d'un répéteur.
fn liaison(lien: &str, bande: &str) -> String {
    let wifi = |b: &str| match b { "2.4" => "Wi-Fi 2,4".to_string(), "5" | "6" => format!("Wi-Fi {b}"), _ => "Wi-Fi".into() };
    match lien {
        "Ethernet" => "Câble".into(),
        "Offline" => String::new(),
        "Wifi MLO" => "Wi-Fi MLO".into(),
        "Wifi BH" => wifi(bande),
        l => l.strip_prefix("Wifi ").map_or_else(|| l.to_string(), |b| wifi(b.trim_end_matches("Legacy"))),
    }
}

impl Bbox {
    pub fn new(ip: &str) -> Self { Self { http: agent_vers(ip), base: format!("{HOTE}/api/v1"), ip: ip.into(), mdp: String::new(), session: String::new(), voisins: vec![] } }

    /// Err((code HTTP, message)), code 0 si la box ne répond pas.
    fn demande(&self, verbe: &str, chemin: &str, corps: &str) -> Result<ureq::Response, (u16, String)> {
        let mut r = self.http.request(verbe, &format!("{}/{chemin}", self.base)).set("X-Requested-With", "XMLHttpRequest").set("Origin", HOTE);
        if !self.session.is_empty() { r = r.set("Cookie", &format!("BBOX_ID={}", self.session)); }
        // Les pages de la box recopient toujours le formulaire dans cet en-tête.
        let r = if verbe == "GET" { r.call() } else if corps.is_empty() { r.send_string("") } else { r.set("Content-Type", FORMULAIRE).set("ForceData", corps).send_string(corps) };
        match r {
            Ok(r) => Ok(r),
            Err(ureq::Error::Transport(t)) => Err((0, f!("Bbox injoignable ({})" => "Bbox unreachable ({})", t.kind()))),
            Err(ureq::Error::Status(code, r)) => {
                let v: Value = r.into_json().unwrap_or_default();
                let raisons: Vec<String> = liste(&v["exception"]["errors"]).map(|e| [txt(&e["name"]), txt(&e["reason"])].join(" ").trim().to_string()).filter(|x| !x.is_empty()).collect();
                let chemin = chemin.split('?').next().unwrap_or("");
                Err((code, if raisons.is_empty() { f!("{chemin} : erreur HTTP {code}" => "{chemin}: HTTP error {code}") } else { f!("{chemin} : {}" => "{chemin}: {}", raisons.join(", ")) }))
            }
        }
    }

    fn ouvrir(&mut self) -> Res<()> {
        if self.mdp.is_empty() { return Err(tr("Non connecté", "Not connected").into()); }
        self.session.clear();
        match self.demande("POST", "login", &formulaire(&[("password", &self.mdp), ("remember", "1")])) {
            Ok(r) => {
                self.session = r.all("set-cookie").iter().find_map(|c| c.split(';').next()?.trim().strip_prefix("BBOX_ID=")).unwrap_or("").into();
                if self.session.is_empty() { Err(tr("La Bbox n'a pas ouvert de session", "The Bbox did not open a session").into()) } else { Ok(()) }
            }
            // Chaque nouvel essai prolonge le verrouillage : on ne réessaie pas tout seul.
            Err((429, _)) => { self.mdp.clear(); Err(tr("Mot de passe refusé : Bbox verrouillée après trop d'essais, attends quelques minutes", "Password rejected: Bbox locked after too many attempts, wait a few minutes").into()) }
            Err((400 | 401 | 403, _)) => { self.mdp.clear(); Err(tr("Mot de passe refusé par la Bbox. Elle se verrouille après plusieurs échecs", "Password rejected by the Bbox. It locks after several failures").into()) }
            Err(e) => Err(e.1),
        }
    }

    /// Réponse sans son tableau à un élément ; vide pour la plupart des commandes.
    fn appel(&mut self, verbe: &str, chemin: &str, params: &[(&str, &str)]) -> Res<Value> {
        for essai in 0..2 {
            if self.session.is_empty() { self.ouvrir()?; }
            let r = self.essayer(verbe, chemin, &formulaire(params));
            match r {
                Err((401, _)) if essai == 0 => self.session.clear(),
                r => return r.map_err(|e| e.1),
            }
        }
        Err(tr("Session refusée", "Session rejected").into())
    }

    fn essayer(&self, verbe: &str, chemin: &str, corps: &str) -> Result<Value, (u16, String)> {
        let lire = |r: ureq::Response| -> Result<Value, (u16, String)> {
            let s = r.into_string().map_err(|e| (0, e.to_string()))?;
            if s.trim().is_empty() { return Ok(Value::Null); }
            let mut v: Value = serde_json::from_str(&s).map_err(|_| (0, f!("{chemin} : réponse illisible" => "{chemin}: unreadable answer")))?;
            Ok(if v[0].is_null() { v } else { v[0].take() })
        };
        // Seules les créations demandent un jeton, valable quelques minutes.
        let chemin_complet = if verbe == "POST" {
            let j = lire(self.demande("GET", "device/token", "")?)?;
            format!("{chemin}?{}", formulaire(&[("btoken", &txt(&j["device"]["token"]))]))
        } else { chemin.to_string() };
        lire(self.demande(verbe, &chemin_complet, corps)?)
    }

    fn lire(&mut self, chemin: &str) -> Res<Value> { self.appel("GET", chemin, &[]) }

    fn lire_infos(&mut self, e: &mut Etat) -> Res<()> {
        let d = self.lire("device")?["device"].take();
        e.infos = vec![("Modèle".into(), txt(&d["modelname"])), ("Logiciel".into(), txt(&d["running"]["version"])), ("Allumée depuis".into(), nombre(&d["uptime"]).map(duree).unwrap_or_default())];
        if let Ok(m) = self.lire("device/mem") {
            let m = &m["device"]["mem"];
            if let (Some(l), Some(t)) = (nombre(&m["free"]), nombre(&m["total"])) { e.infos.push(("Mémoire libre".into(), format!("{} / {} Mo", l / 1024, t / 1024))); }
        }
        match self.lire("wan/ip") {
            Ok(w) => {
                let w = &w["wan"];
                let etat = |v: &Value| if v == "Up" { "Connecté".to_string() } else { "Coupé".into() };
                e.infos.push(("Internet".into(), etat(&w["ip"]["state"])));
                if vrai(&d["using"]["ftth"]) { e.infos.push(("Fibre".into(), etat(&w["link"]["state"]))); }
                e.infos.extend([("Adresse IPv4".into(), txt(&w["ip"]["address"])), ("Adresse IPv6".into(), txt(&w["ip"]["ip6address"][0]["ipaddress"]))]);
            }
            Err(x) => e.avertissements.push(x),
        }
        if let Ok(s) = self.lire("wan/ip/stats") {
            let s = &s["wan"]["ip"]["stats"];
            for (nom, sens) in [("Débit descendant max", "rx"), ("Débit montant max", "tx")] {
                if let Some(n) = nombre(&s[sens]["maxBandwidth"]).filter(|n| *n > 0) { e.infos.push((nom.into(), format!("{} Mbit/s", n / 1000))); }
            }
        }
        e.infos.retain(|i| !i.1.is_empty());
        Ok(())
    }

    fn lire_wifi(&mut self, e: &mut Etat) -> Res<()> {
        e.principal = true;
        let w = self.lire("wireless")?["wireless"].take();
        for (id, bande) in [("24", "2.4GHz"), ("5", "5GHz"), ("6", "6GHz")] {
            let (r, s) = (&w["radio"][id], &w["ssid"][id]);
            if r.is_null() { continue; }
            e.radios.push(Radio { id: id.into(), bande: bande.into(), ssid: texte(&s["id"]), canal: nombre(&r["current_channel"]).unwrap_or(0) as u32, auto: nombre(&r["channel"]) == Some(0),
                normes: txt(&r["standard"]).trim_start_matches("11").into(), largeur: format!("{} MHz", txt(&r["current_bandwidth"])), canaux: canaux(&w, id).into_iter().map(|c| c.0).collect(), active: vrai(&r["enable"]) && vrai(&s["enable"]), cachee: vrai(&s["hidden"]),
                cle: Some(texte(&s["security"]["passphrase"])).filter(|k| !k.is_empty()).map(Secret), ..Default::default() });
        }
        e.wifi = Some(["24", "5", "6"].iter().any(|b| vrai(&w["radio"][*b]["enable"])));
        let invite = &w["ssid"]["guest"]["enable"];
        e.invite = (!invite.is_null()).then(|| vrai(invite));
        e.voisins = self.voisins.clone();
        // Facultatif, comme DynDNS et le téléphone : tous les modèles n'ont pas ces pages.
        let _ = self.lire_horaires(e);
        Ok(())
    }

    fn programme(&mut self) -> Res<Value> { Ok(self.lire("wireless/scheduler")?["wireless"]["scheduler"].take()) }

    fn lire_horaires(&mut self, e: &mut Etat) -> Res<()> {
        let p = self.programme()?;
        e.horaires = p["savedRules"].is_array().then(|| Horaires { actif: vrai(&p["enable"]), coupures: coupures(&p["savedRules"]) });
        Ok(())
    }

    /// Les nouvelles pauses sont créées avant d'effacer les anciennes : un refus de la box ne fait rien perdre.
    fn programmer(&mut self, h: &Horaires) -> Res<()> {
        if h.actif && h.coupures.is_empty() { return Err(tr("Aucune coupure à programmer", "No switch-off to schedule").into()); }
        let avant = self.programme()?["savedRules"].take();
        let mut voulues = h.coupures.clone();
        voulues.sort_by_key(|c| (c.jour, c.debut));
        if coupures(&avant) != voulues {
            let ids = |v: &Value| liste(v).map(|r| txt(&r["id"])).collect::<Vec<_>>();
            let pris: Vec<String> = liste(&avant).map(|r| texte(&r["name"])).collect();
            let mut noms = (1..).map(|n| format!("Pause {n}")).filter(|n| !pris.contains(n));
            for (jours, heures) in pauses(&voulues) {
                let nom = noms.next().unwrap_or_default();
                if let Err(x) = self.appel("POST", "wireless/scheduler/rule", &[("name", &nom), ("occurency", &jours), ("intervals", &heures), ("enable", "1")]) {
                    let anciennes = ids(&avant);
                    let apres = self.programme().unwrap_or_default();
                    for id in ids(&apres["savedRules"]).iter().filter(|i| !anciennes.contains(i)) { let _ = self.appel("DELETE", &format!("wireless/scheduler/rule/{id}"), &[]); }
                    return Err(x);
                }
            }
            // Une pause désactivée sur la page de la box y reste.
            for r in liste(&avant).filter(|r| vrai(&r["enable"])) { self.appel("DELETE", &format!("wireless/scheduler/rule/{}", txt(&r["id"])), &[])?; }
        }
        self.appel("PUT", "wireless/scheduler", &[("enable", un(h.actif))])?;
        Ok(())
    }

    /// Comme la page de la box : une bande après l'autre, en attendant que le Wi-Fi soit prêt.
    fn chercher_voisins(&mut self) -> Res<()> {
        let w = self.lire("wireless")?["wireless"].take();
        let bandes: Vec<(&str, u8)> = [("24", 2), ("5", 5), ("6", 6)].into_iter().filter(|b| vrai(&w["radio"][b.0]["enable"])).collect();
        if bandes.is_empty() { return Err(tr("Le Wi-Fi est éteint : allume-le pour chercher les réseaux voisins", "The Wi-Fi is off: turn it on to look for nearby networks").into()); }
        let trop_long = || tr("La Bbox n'a pas fini la recherche, réessaie dans quelques minutes", "The Bbox did not finish the search, try again in a few minutes").to_string();
        let limite = Instant::now() + RECHERCHE;
        let mut vus = vec![];
        for (id, bande) in bandes {
            let page = format!("wireless/{id}/neighborhood");
            loop {
                if self.lire("wireless").is_ok_and(|w| ["", "Configured"].contains(&txt(&w["wireless"]["status"]).as_str())) { break; }
                if Instant::now() > limite { return Err(trop_long()); }
                std::thread::sleep(PAUSE);
            }
            let avant = nombre(&self.lire(&page)?["lastscan"]).unwrap_or(0);
            self.appel("PUT", &page, &[])?;
            loop {
                std::thread::sleep(PAUSE);
                // Ce PC peut perdre le Wi-Fi pendant la recherche : une lecture ratée n'est pas une erreur.
                if let Ok(v) = self.lire(&page) {
                    match nombre(&v["lastscan"]) {
                        Some(-1) => return Err(tr("La Bbox change de canal Wi-Fi, réessaie dans une minute", "The Bbox is changing Wi-Fi channel, try again in a minute").into()),
                        Some(n) if n != 0 && n != avant => { vus.extend(voisins(&v, bande)); break; }
                        _ => {}
                    }
                }
                if Instant::now() > limite { return Err(trop_long()); }
            }
        }
        vus.sort_by_key(|v| (v.bande, -v.signal));
        self.voisins = vus;
        Ok(())
    }

    fn lire_dyndns(&mut self, e: &mut Etat) -> Res<()> {
        let d = self.lire("dyndns")?["dyndns"].take();
        if d.is_null() { return Ok(()); }
        e.dyndns = Some(DynDns { actif: vrai(&d["enable"]), services: liste(&d["servercapabilities"]).map(|s| txt(&s["name"])).filter(|n| !n.is_empty()).collect(),
            hotes: liste(&d["domain"]).map(|h| HoteDns { service: txt(&h["server"]), nom: txt(&h["host"]), utilisateur: txt(&h["username"]), etat: txt(&h["status"]["status"]), date: date(&h["status"]["date"]) }).collect() });
        Ok(())
    }

    /// Appels des lignes en place, sans les effacer ni les marquer comme lus.
    fn lire_telephone(&mut self, e: &mut Etat) -> Res<()> {
        let v = self.lire("voip")?;
        let mut t = Telephone::default();
        let mut appels = vec![];
        for l in liste(&v["voip"]) {
            // « +33123456789@domaine » ; vide si la ligne n'existe pas.
            let uri = txt(&l["uri"]);
            let numero = uri.split('@').next().unwrap_or("").trim_start_matches("sip:");
            if numero.is_empty() { continue; }
            t.lignes.push(Ligne { nom: "Ligne".into(), numero: numero.into(), marche: l["status"] == "Up" });
            if let Ok(j) = self.lire(&format!("voip/fullcalllog/{}", txt(&l["id"]))) { appels.extend(liste(&j["calllog"]).cloned()); }
        }
        appels.sort_by_key(|a| std::cmp::Reverse(nombre(&a["date"])));
        t.appels = appels.iter().map(|a| {
            let entrant = a["type"] != "out";
            Appel { entrant, manque: entrant && !vrai(&a["answered"]), nom: String::new(), numero: txt(&a["number"]), date: crate::livebox::date(&Value::String(iso(nombre(&a["date"]).unwrap_or(0)))), duree: nombre(&a["duree"]).unwrap_or(0) }
        }).collect();
        e.telephone = (!t.lignes.is_empty()).then_some(t);
        Ok(())
    }

    /// Remplace le nom et la clé. Réseaux unifiés : la box applique aux autres bandes ce qu'on règle sur le 2,4 GHz.
    fn changer_reseau(&mut self, bandes: &[String], nom: &str, cle: Option<&Secret>) -> Res<()> {
        if let Some(x) = verifier_reseau(nom, cle.map(|c| c.0.as_str())) { return Err(x.into()); }
        if nom.len() > 27 || !nom.is_ascii() { return Err(tr("La Bbox veut un nom de 27 caractères au plus, sans accent", "The Bbox needs a name of 27 characters at most, without accents").into()); }
        let w = self.lire("wireless")?["wireless"].take();
        let unifie = vrai(&w["unified"]);
        if unifie && ["24", "5", "6"].iter().any(|b| !txt(&w["ssid"][*b]["id"]).is_empty() && !bandes.iter().any(|x| x == b)) { return Err(tr("Les bandes de cette Bbox partagent un seul réseau : coche-les toutes", "This Bbox uses one network for all bands: select them all").into()); }
        let mut cibles: Vec<(&str, String)> = if unifie { vec![("24", nom.into())] } else { bandes.iter().map(|b| (b.as_str(), nom.into())).collect() };
        // Le réseau Wi-Fi 7 séparé porte le nom principal suivi de « -Plus ».
        if unifie && texte(&w["ssid"]["mlo"]["id"]) == format!("{}-Plus", texte(&w["ssid"]["24"]["id"])) { cibles.push(("mlo", format!("{nom}-Plus"))); }
        for (cible, nom) in &cibles {
            let mut p = vec![("ssid", nom.as_str())];
            if let Some(c) = cle { p.push(("passphrase", c.0.as_str())); }
            self.appel("PUT", &format!("wireless/{cible}"), &p)?;
        }
        Ok(())
    }

    fn cacher(&mut self, bande: &str, oui: bool) -> Res<()> {
        let w = self.lire("wireless")?["wireless"].take();
        let nom = |b: &str| texte(&w["ssid"][b]["id"]);
        // Un nom partagé par plusieurs bandes resterait visible sur les autres.
        for b in ["24", "5", "6", "mlo"] {
            if b == bande || vrai(&w["unified"]) && !nom(b).is_empty() && nom(b) == nom(bande) { self.appel("PUT", &format!("wireless/{b}"), &[("hidden", un(oui))])?; }
        }
        Ok(())
    }

    fn lire_regles(&mut self, e: &mut Etat) -> Res<()> {
        let sans_nom = |v: &Value| Some(texte(v)).filter(|n| !n.is_empty()).unwrap_or_else(|| tr("(sans nom)", "(no name)").into());
        // Une plage s'écrit « 5000:5010 » sur la box.
        let port = |v: &Value| txt(v).replace(':', "-");
        let n = self.lire("nat/rules")?["nat"].take();
        if nombre(&n["enable"]) == Some(0) && liste(&n["rules"]).next().is_some() { e.avertissements.push(tr("Les redirections de ports sont suspendues sur la page web de la Bbox", "Port forwards are suspended on the Bbox web page").into()); }
        for r in liste(&n["rules"]) {
            let proto = txt(&r["protocol"]).to_uppercase();
            e.regles.push(Regle { id: txt(&r["id"]), description: sans_nom(&r["description"]), origine: "webui".into(), protocole: if proto == "ALL" { "TCP,UDP".into() } else { proto }, port_ext: port(&r["externalport"]),
                dest: format!("{}:{}", txt(&r["internalip"]), port(&r["internalport"])), active: vrai(&r["enable"]) });
        }
        for r in liste(&self.lire("upnp/igd/rules").unwrap_or_default()["upnp"]["igd"]["rules"]) {
            let (proto, ext) = (txt(&r["protocol"]).to_uppercase(), txt(&r["externalport"]));
            e.regles.push(Regle { id: format!("upnp {proto} {ext}"), description: sans_nom(&r["description"]), origine: "upnp".into(), protocole: proto, port_ext: ext,
                dest: format!("{}:{}", txt(&r["internalip"]), txt(&r["internalport"])), active: vrai(&r["enable"]) });
        }
        Ok(())
    }

    fn lire_parefeu(&mut self, e: &mut Etat) -> Res<()> {
        let (p, u, d) = (self.lire("firewall/pingresponder")?, self.lire("upnp/igd")?, self.lire("nat/dmz")?);
        let d = &d["nat"]["dmz"];
        e.parefeu = Some(Parefeu { ping4: vrai(&p["firewall"]["pingresponder"]["enable"]), upnp: vrai(&u["upnp"]["igd"]["enable"]), dmz: vrai(&d["enable"]).then(|| txt(&d["ipaddress"])), ..Default::default() });
        Ok(())
    }

    fn reservations(&mut self) -> Res<Vec<Value>> { Ok(self.lire("dhcp/clients")?["dhcp"]["clients"].as_array().cloned().unwrap_or_default()) }

    fn lire_dhcp(&mut self, e: &mut Etat) -> Res<()> {
        e.reservations = self.reservations()?.iter().filter(|r| vrai(&r["enable"])).map(|r| Reservation { mac: txt(&r["macaddress"]).to_uppercase(), ip: txt(&r["ipaddress"]) }).collect();
        let d = self.lire("dhcp")?;
        let d = &d["dhcp"];
        if vrai(&d["enable"]) { e.plage_dhcp = format!("{} à {}", txt(&d["minaddress"]), txt(&d["maxaddress"])); }
        Ok(())
    }

    fn appareils(&mut self) -> Res<Vec<Value>> { Ok(self.lire("hosts")?["hosts"]["list"].as_array().cloned().unwrap_or_default()) }

    fn appareil(&mut self, mac: &str) -> Res<Option<Value>> { Ok(self.appareils()?.into_iter().find(|h| txt(&h["macaddress"]).eq_ignore_ascii_case(mac))) }

    fn numero(&mut self, mac: &str) -> Res<String> { Ok(txt(&self.appareil(mac)?.ok_or(tr("Appareil inconnu de la Bbox", "Device unknown to the Bbox"))?["id"])) }

    fn lire_appareils(&mut self, e: &mut Etat) -> Res<()> {
        // Un appareil retiré de la box laisse une ligne vide. Un appareil sans adresse est donné en 0.0.0.0.
        e.clients = self.appareils()?.iter().filter(|h| !txt(&h["macaddress"]).is_empty()).map(|h| {
            let actif = vrai(&h["active"]);
            let bail = nombre(&h["lease"]).filter(|s| *s > 0).map(duree).unwrap_or_default();
            let vu = if actif { String::new() } else { nombre(&h["lastseen"]).filter(|s| *s > 0).map(|s| f!("il y a {}" => "{} ago", duree(s))).unwrap_or_default() };
            let details = [("Type", texte(&h["informations"]["type"])), ("Fabricant", texte(&h["informations"]["manufacturer"])), ("Modèle", texte(&h["informations"]["model"])),
                ("Adresses IPv6", liste(&h["ip6address"]).map(|a| txt(&a["ipaddress"])).collect::<Vec<_>>().join("\n")), ("Première connexion", date(&h["firstseen"])), ("Dernière connexion", vu), ("Bail DHCP", bail)];
            Client {
                nom: texte(&h["hostname"]), ip: Some(txt(&h["ipaddress"])).filter(|i| i != "0.0.0.0").unwrap_or_default(), mac: txt(&h["macaddress"]).to_uppercase(), lien: liaison(&txt(&h["link"]), &txt(&h["wireless"]["band"])),
                signal: nombre(&h["wireless"]["rssi0"]).filter(|s| actif && *s < 0), actif, details: details.into_iter().filter(|d| !d.1.is_empty()).map(|(k, v)| (k.into(), v)).collect(), ..Default::default()
            }
        // Hors ligne, sans nom ni adresse : rien ne permet de savoir ce que c'est.
        }).filter(|c| c.actif || !c.nom.is_empty() || !c.ip.is_empty()).collect();
        // Facultatif : tous les modèles n'ont pas cette page.
        if let Ok(r) = self.lire("wireless/repeater") { par_repeteur(&r, &mut e.clients); }
        Ok(())
    }

    fn changer_canal(&mut self, bande: &str, canal: Option<u32>) -> Res<()> {
        let Some(c) = canal else { self.appel("PUT", &format!("wireless/{bande}"), &[("channel", "0"), ("htbw", "0")])?; return Ok(()) };
        let w = self.lire("wireless")?["wireless"].take();
        let r = &w["radio"][bande];
        let actuelle = nombre(&r["htbw"]).filter(|l| *l > 0).or(nombre(&r["current_bandwidth"])).unwrap_or(20);
        // Tous les canaux n'acceptent pas toutes les largeurs : la plus proche, sans dépasser l'actuelle.
        let largeurs = canaux(&w, bande).into_iter().find(|x| x.0 == c).ok_or(tr("Ce canal n'est pas proposé par la Bbox", "The Bbox does not offer this channel"))?.1;
        let largeur = largeurs.iter().copied().filter(|l| *l <= actuelle).max().or(largeurs.iter().copied().min()).unwrap_or(actuelle);
        self.appel("PUT", &format!("wireless/{bande}"), &[("channel", &c.to_string()), ("htbw", &largeur.to_string())])?;
        Ok(())
    }

    fn ajouter_regle(&mut self, n: &NouvelleRegle) -> Res<()> {
        let (ext, int) = (ports(&n.ext).ok_or(tr("Port externe invalide", "Invalid external port"))?, ports(&n.int).ok_or(tr("Port interne invalide", "Invalid internal port"))?);
        if ext.0 != ext.1 && ext != int { return Err(tr("Pour une plage, la Bbox demande les mêmes ports des deux côtés", "For a range, the Bbox requires the same ports on both sides").into()); }
        if (ext.0..=ext.1).contains(&55441) || (ext.0..=ext.1).contains(&55442) { return Err(tr("La Bbox se réserve les ports 55441 et 55442", "The Bbox keeps ports 55441 and 55442 for itself").into()); }
        let nom = n.nom.trim();
        if nom.chars().count() > 48 || nom.contains(['?', ';', '\\', '&', '/', '>']) { return Err(tr("Nom refusé par la Bbox : 48 caractères au plus, sans ? ; \\ & / >", "Name not accepted by the Bbox: 48 characters at most, without ? ; \\ & / >").into()); }
        let plage = |p: (u16, u16)| if p.0 == p.1 { p.0.to_string() } else { format!("{}:{}", p.0, p.1) };
        self.appel("POST", "nat/rules", &[("enable", "1"), ("description", nom), ("ipremote", ""), ("external_port", &plage(ext)), ("internal_port", &plage(int)), ("ipaddress", n.ip.trim()), ("protocol", &n.proto.to_lowercase())])?;
        Ok(())
    }

    fn reserver(&mut self, mac: &str, ip: &str) -> Res<()> {
        let ancienne = self.reservations()?.into_iter().find(|r| txt(&r["macaddress"]).eq_ignore_ascii_case(mac));
        // La box exige un nom de machine.
        let nom = match &ancienne { Some(r) => txt(&r["hostname"]), None => self.appareil(mac)?.map(|h| nom_machine(&texte(&h["hostname"]))).unwrap_or_default() };
        let nom = if nom.is_empty() { format!("appareil-{}", mac.replace(':', "").to_lowercase()) } else { nom };
        let mac = mac.to_lowercase();
        let params = [("enable", "1"), ("hostname", nom.as_str()), ("macaddress", mac.as_str()), ("ipaddress", ip)];
        match ancienne { Some(r) => self.appel("PUT", &format!("dhcp/clients/{}", txt(&r["id"])), &params)?, None => self.appel("POST", "dhcp/clients", &params)? };
        Ok(())
    }

    /// L'API ne sait pas fermer un port ouvert par UPnP : on passe par l'UPnP lui-même.
    fn fermer_upnp(&self, id: &str) -> Res<String> {
        let mut u = crate::upnp::Upnp::new(&self.ip);
        u.connecter("")?;
        u.agir(&Action::SupprimerRegle(id.into()))
    }
}

impl Routeur for Bbox {
    fn connecter(&mut self, mdp: &str) -> Res<()> { self.mdp = mdp.into(); self.ouvrir() }

    fn etapes(&self) -> usize { 7 }

    fn lire_etape(&mut self, n: usize, e: &mut Etat) -> Res<()> {
        let r = match n { 0 => return self.lire_infos(e), 1 => self.lire_wifi(e), 2 => self.lire_regles(e), 3 => self.lire_parefeu(e), 4 => self.lire_dhcp(e), 5 => { let _ = self.lire_dyndns(e); let _ = self.lire_telephone(e); Ok(()) } _ => self.lire_appareils(e) };
        if let Err(x) = r { e.avertissements.push(x); }
        Ok(())
    }

    fn relire(&mut self, a: &Action, e: &mut Etat) -> Res<()> {
        match a {
            Action::Voisins => { e.voisins = self.voisins.clone(); Ok(()) }
            Action::Horaires(_) => self.lire_horaires(e),
            Action::DynDns(_) | Action::AjouterDns(_) | Action::SupprimerDns(_) => self.lire_dyndns(e),
            Action::RegleActive(..) | Action::SupprimerRegle(_) | Action::AjouterRegle(_) => {
                let mut n = Etat::default();
                self.lire_regles(&mut n)?;
                e.regles = n.regles;
                Ok(())
            }
            Action::Ping(..) | Action::Dmz(_) => self.lire_parefeu(e),
            Action::Reserver(..) | Action::Liberer(_) | Action::Plage(..) => self.lire_dhcp(e),
            _ => { *e = Routeur::lire(self)?; Ok(()) }
        }
    }

    fn agir(&mut self, a: &Action) -> Res<String> {
        match a {
            Action::Horaires(h) => self.programmer(h)?,
            Action::Voisins => { self.chercher_voisins()?; return Ok(tr("Lecture terminée", "Reading finished").into()); }
            Action::DynDns(on) => { self.appel("PUT", "dyndns", &[("enable", un(*on))])?; }
            Action::AjouterDns(n) => { self.appel("POST", "dyndns", &[("enable", "1"), ("server", &n.service), ("record", "A"), ("host", n.nom.trim()), ("username", n.utilisateur.trim()), ("password", &n.mdp.0), ("device", "")])?; }
            Action::SupprimerDns(nom) => {
                let d = self.lire("dyndns")?;
                let id = liste(&d["dyndns"]["domain"]).find(|h| txt(&h["host"]) == *nom).map(|h| txt(&h["id"])).ok_or(tr("Ce nom n'est plus sur la Bbox", "This name is no longer on the Bbox"))?;
                self.appel("DELETE", &format!("dyndns/{id}"), &[])?;
            }
            Action::Wifi(on) => { self.appel("PUT", "wireless", &[("radio.enable", un(*on))])?; }
            Action::Invite(on) => { self.appel("PUT", "wireless/guestenable", &[("enable", un(*on))])?; }
            Action::Reseau(bandes, nom, cle) => self.changer_reseau(bandes, nom, cle.as_ref())?,
            Action::Cacher(bande, oui) => self.cacher(bande, *oui)?,
            Action::Canal(bande, c) => self.changer_canal(bande, *c)?,
            Action::RegleActive(id, on) => { self.appel("PUT", &format!("nat/rules/{id}"), &[("enable", un(*on))])?; }
            Action::SupprimerRegle(id) => match id.strip_prefix("upnp ") { Some(i) => return self.fermer_upnp(i), None => { self.appel("DELETE", &format!("nat/rules/{id}"), &[])?; } },
            Action::AjouterRegle(n) => self.ajouter_regle(n)?,
            Action::Ping(on, _) => { self.appel("PUT", "firewall/pingresponder", &[("enable", un(*on))])?; }
            Action::Upnp(on) => { self.appel("PUT", "upnp/igd", &[("enable", un(*on))])?; }
            Action::Dmz(ip) => { self.appel("PUT", "nat/dmz", &[("enable", un(ip.is_some())), ("ipaddress", ip.as_deref().unwrap_or(""))])?; }
            Action::Reserver(mac, ip) => self.reserver(mac, ip)?,
            Action::Liberer(mac) => {
                let r = self.reservations()?.into_iter().find(|r| txt(&r["macaddress"]).eq_ignore_ascii_case(mac)).ok_or(tr("Réservation introuvable sur la Bbox", "Reservation not found on the Bbox"))?;
                self.appel("DELETE", &format!("dhcp/clients/{}", txt(&r["id"])), &[])?;
            }
            Action::Plage(debut, fin) => {
                let d = self.lire("dhcp")?;
                self.appel("PUT", "dhcp", &[("enable", "1"), ("minaddress", debut), ("maxaddress", fin), ("leasetime", &txt(&d["dhcp"]["leasetime"]))])?;
            }
            Action::Reveiller(mac) => { let id = self.numero(mac)?; self.appel("POST", &format!("hosts/{id}"), &[("action", "wakeup")])?; }
            Action::Oublier(mac) => { let id = self.numero(mac)?; self.appel("DELETE", &format!("hosts/{id}"), &[])?; }
            Action::Redemarrer => { self.appel("POST", "device/reboot", &[])?; }
            _ => return Err(tr("Non disponible sur la Bbox", "Not available on the Bbox").into()),
        }
        Ok(tr("Commande acceptée par la Bbox", "Command accepted by the Bbox").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::sync::{Arc, Mutex};

    /// Fausse Bbox : elle vérifie le cookie, l'en-tête ForceData et le jeton, que le faux routeur commun ne voit pas.
    fn fausse(mut f: impl FnMut(&str, &str, &str) -> Option<Value> + Send + 'static) -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || for s in l.incoming() {
            let mut s = s.unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut ligne = String::new();
            r.read_line(&mut ligne).unwrap();
            let (mut n, mut cookie, mut copie) = (0, false, String::new());
            loop {
                let mut h = String::new();
                r.read_line(&mut h).unwrap();
                let h = h.trim();
                if h.is_empty() { break; }
                let (k, v) = h.split_once(':').unwrap();
                match k.to_lowercase().as_str() { "content-length" => n = v.trim().parse().unwrap(), "cookie" => cookie = v.trim() == "BBOX_ID=abc", "forcedata" => copie = v.trim().into(), _ => {} }
            }
            let mut b = vec![0; n];
            r.read_exact(&mut b).unwrap();
            let corps = String::from_utf8(b).unwrap();
            let mut m = ligne.split(' ');
            let (verbe, chemin) = (m.next().unwrap(), m.next().unwrap().trim_start_matches("/api/v1/").to_string());
            let refus = |raison: &str| json!({"exception": {"errors": [{"name": "", "reason": raison}]}}).to_string();
            let (code, entete, x) = if corps != copie { (400, "", refus("ForceData")) }
                else if chemin == "login" { if corps == "password=s%26cret&remember=1" { (200, "Set-Cookie: BBOX_ID=abc; Max-Age=900; HttpOnly; Secure\r\n", String::new()) } else { (401, "", refus("password")) } }
                else if !cookie { (401, "", refus("Operation requires authentication")) }
                else if chemin == "device/token" { (200, "", json!([{"device": {"token": "j/1"}}]).to_string()) }
                else if verbe == "POST" && !chemin.ends_with("?btoken=j%2F1") { (403, "", refus("btoken")) }
                else { match f(verbe, chemin.split('?').next().unwrap(), &corps) { Some(Value::Null) => (200, "", String::new()), Some(v) => (200, "", json!([v]).to_string()), None => (404, "", refus("Operation not found")) } };
            let _ = write!(s, "HTTP/1.1 {code} X\r\n{entete}Content-Length: {}\r\nConnection: close\r\n\r\n{x}", x.len());
        });
        port
    }

    fn vers(port: u16) -> Bbox { Bbox { base: format!("http://mabbox.bytel.fr:{port}/api/v1"), ..Bbox::new("127.0.0.1") } }

    fn reponse(chemin: &str) -> Option<Value> {
        let radio = |canal: u32, largeur: u32| json!({"enable": 1, "state": 1, "channel": 0, "current_channel": canal, "current_bandwidth": largeur, "htbw": 0, "standard": "11be"});
        let ssid = json!({"id": "maison", "enable": 1, "hidden": 0, "security": {"protocol": "WPA2", "passphrase": "CLE"}});
        Some(match chemin {
            "device" => json!({"device": {"modelname": "F@st5696b", "running": {"version": "26.0.16"}, "uptime": 979131, "using": {"ftth": 1}}}),
            "device/mem" => json!({"device": {"mem": {"total": 1882644, "free": 827280}}}),
            "wan/ip" => json!({"wan": {"ip": {"address": "203.0.113.5", "state": "Up", "ip6address": [{"ipaddress": "2001:db8::1"}]}, "link": {"state": "Up"}}}),
            "wan/ip/stats" => json!({"wan": {"ip": {"stats": {"rx": {"maxBandwidth": 8000000}, "tx": {"maxBandwidth": "1000000"}}}}}),
            "wireless" => json!({"wireless": {"unified": 1, "capabilities": {"5": [{"channel": 36, "ht": {"20": "36", "80": "36-48", "160": "36-64"}}, {"channel": 40, "ht": {"20": "40"}}, {"channel": 100, "ht": {"20": "100", "160": "100-128"}}], "6": [{"channel": "5", "ht": {"320": "5"}}, {"channel": "21", "ht": {"320": ""}}]}, "radio": {"24": radio(6, 20), "5": radio(36, 160), "6": radio(5, 320), "guest": {"enable": 0}}, "ssid": {"24": ssid.clone(), "5": ssid.clone(), "6": ssid, "mlo": {"id": "maison-Plus", "enable": 1, "hidden": 0}, "guest": {"enable": 0}}}}),
            "wireless/scheduler" => json!({"wireless": {"scheduler": {"now": "2026-12-23T14:00:00+0100", "enable": 1, "rules": [], "savedRules": [
                {"id": 4, "name": "nuit", "enable": 1, "occurency": "1,2,0", "intervals": "23:30,06:00"}, {"id": 5, "name": "Pause 1", "enable": 0, "occurency": "3", "intervals": "10:00,11:00"}]}}}),
            "wireless/24/neighborhood" | "wireless/5/neighborhood" | "wireless/6/neighborhood" => json!({"scan": [], "lastscan": 0}),
            "dyndns" => json!({"dyndns": {"enable": 0, "servercapabilities": [{"name": "no-ip", "support": ["IPv4"]}, {"name": "ovh", "support": ["IPv4"]}], "domaincount": 1, "domain": [{"id": 6, "enable": 1, "server": "no-ip", "record": "A", "host": "maison.ddns.net", "username": "moi", "status": {"status": "ok", "ip": "203.0.113.5", "date": "2026-12-20T10:00:00+0100"}}]}}),
            "voip" => json!({"voip": [{"id": 1, "status": "Up", "uri": "+33100000001@exemple.fr"}, {"id": 2, "status": "Down", "uri": ""}]}),
            "voip/fullcalllog/1" => json!({"calllog": [{"id": 1, "number": "0100000002", "date": 1766490000, "type": "in", "answered": 0, "duree": 0}, {"id": 3, "number": "0100000003", "date": 1766490200, "type": "out", "answered": 1, "duree": 65}, {"id": 2, "number": "", "date": 1766490100, "type": "in", "answered": 1, "duree": 12}]}),
            "nat/rules" => json!({"nat": {"enable": 1, "rules": [{"id": 3, "enable": 1, "description": "TÃ©lÃ©", "externalip": "", "externalport": "5000:5002", "internalport": "5000:5002", "internalip": "192.168.1.9", "protocol": "tcp,udp"}]}}),
            "upnp/igd/rules" => json!({"upnp": {"igd": {"rules": [{"id": 1, "enable": 1, "description": "jeu", "externalport": 51413, "internalport": 51413, "internalip": "192.168.1.8", "protocol": "tcp"}]}}}),
            "firewall/pingresponder" => json!({"firewall": {"pingresponder": {"enable": 1}}}),
            "upnp/igd" => json!({"upnp": {"igd": {"enable": 1}}}),
            "nat/dmz" => json!({"nat": {"dmz": {"enable": 0, "ipaddress": ""}}}),
            "dhcp" => json!({"dhcp": {"enable": 1, "minaddress": "192.168.1.10", "maxaddress": "192.168.1.200", "leasetime": 86400}}),
            "dhcp/clients" => json!({"dhcp": {"clients": [{"id": 2, "enable": 1, "hostname": "nas", "macaddress": "02:00:00:00:00:01", "ipaddress": "192.168.1.9"}]}}),
            "wireless/repeater" => json!({"stationscount": 1, "list": [{"id": 1, "macaddress": "02:00:00:00:00:10", "link": "Wifi 6", "version": "SG_1", "mesh": [{"rssi": "-66", "macaddress": "02:00:00:00:00:99"}], "stations": [
                {"rate": 650000, "macaddress": "02:00:00:00:00:02", "mldMacAddress": "00:00:00:00:00:00", "link": "Wifi 5", "rssi": "-71", "standard": "ac"},
                {"rate": 1000, "macaddress": "02:00:00:00:00:01", "mldMacAddress": "00:00:00:00:00:00", "link": "Ethernet", "rssi": "-110", "standard": ""}]}]}),
            "hosts" => json!({"hosts": {"list": [
                {"id": 7, "active": 1, "hostname": "nas", "ipaddress": "192.168.1.9", "macaddress": "02:00:00:00:00:01", "link": "Ethernet", "wireless": {"band": "", "rssi0": 0}, "informations": {"type": "Serveur NAS"}, "firstseen": "2025-12-15T13:57:48+0100", "lastseen": 0, "lease": 0},
                {"id": 8, "active": 1, "hostname": "Télé salon", "ipaddress": "192.168.1.8", "macaddress": "02:00:00:00:00:02", "link": "Wifi 5Legacy", "wireless": {"band": "5", "rssi0": "-61"}, "lease": 3700},
                {"id": 10, "active": 1, "hostname": "Répéteur", "ipaddress": "192.168.1.7", "macaddress": "02:00:00:00:00:10", "link": "Wifi BH", "wireless": {"band": 6, "rssi0": "-67"}, "informations": {"type": "Répéteur Wi-Fi"}},
                {"id": 11, "active": 0, "hostname": "", "ipaddress": "0.0.0.0", "macaddress": "02:00:00:00:00:11", "link": "Offline"},
                {"id": 12, "active": 0, "hostname": "imprimante", "ipaddress": "0.0.0.0", "macaddress": "02:00:00:00:00:12", "link": "Offline"},
                {"id": 9, "active": 0, "hostname": "", "ipaddress": "", "macaddress": "", "link": "Offline"}]}}),
            _ => return None,
        })
    }

    #[test]
    fn connexion_et_lecture() {
        let mut b = vers(fausse(|v, c, _| (v == "GET").then(|| reponse(c)).flatten()));
        assert!(b.connecter("faux").unwrap_err().contains("refusé"));
        b.connecter("s&cret").unwrap();
        // Une session expirée est rouverte toute seule.
        b.session = "vieille".into();
        let e = Routeur::lire(&mut b).unwrap();
        assert!(e.avertissements.is_empty(), "{:?}", e.avertissements);
        let info = |k: &str| e.infos.iter().find(|i| i.0 == k).map_or("", |i| i.1.as_str());
        assert_eq!((info("Modèle"), info("Internet"), info("Fibre"), info("Adresse IPv6")), ("F@st5696b", "Connecté", "Connecté", "2001:db8::1"));
        assert_eq!((info("Mémoire libre"), info("Débit descendant max"), info("Débit montant max")), ("807 / 1838 Mo", "8000 Mbit/s", "1000 Mbit/s"));
        assert_eq!((e.wifi, e.invite, e.radios.len(), e.radios[0].canaux.clone(), e.radios[2].canaux.clone()), (Some(true), Some(false), 3, (1..=11).collect::<Vec<_>>(), vec![5]));
        assert_eq!((e.radios[1].canal, e.radios[1].auto, e.radios[1].largeur.as_str()), (36, true, "160 MHz"));
        assert_eq!(generation(&normes(&e.radios[1].normes), "5GHz"), "Wi-Fi 7");
        assert!(e.radios[0].cle == Some(Secret("CLE".into())) && !format!("{e:?}").contains("CLE"));
        assert_eq!((e.regles[0].description.as_str(), e.regles[0].port_ext.as_str(), e.regles[0].dest.as_str(), e.regles[0].protocole.as_str()), ("Télé", "5000-5002", "192.168.1.9:5000-5002", "TCP,UDP"));
        assert_eq!((e.regles[1].id.as_str(), e.regles[1].origine.as_str()), ("upnp TCP 51413", "upnp"));
        assert!(e.parefeu.as_ref().is_some_and(|p| p.ping4 && p.upnp && p.dmz.is_none()));
        assert_eq!((e.plage_dhcp.as_str(), e.reservations[0].ip.as_str()), ("192.168.1.10 à 192.168.1.200", "192.168.1.9"));
        assert_eq!(e.clients.iter().filter(|c| c.actif).map(|c| (c.nom.as_str(), c.lien.as_str(), c.signal)).collect::<Vec<_>>(), [("nas", "Câble", None), ("Télé salon", "Wi-Fi 5", Some(-71)), ("Répéteur", "Wi-Fi 6", Some(-66))]);
        // Sans adresse : gardé s'il a un nom, sinon retiré.
        assert_eq!(e.clients.iter().filter(|c| !c.actif).map(|c| (c.nom.as_str(), c.ip.as_str())).collect::<Vec<_>>(), [("imprimante", "")]);
        let detail = |i: usize, k: &str| e.clients[i].details.iter().find(|d| d.0 == k).map_or("", |d| d.1.as_str());
        assert_eq!((detail(0, "Débit de la liaison"), detail(0, "Norme Wi-Fi"), detail(1, "Débit de la liaison"), detail(1, "Norme Wi-Fi"), detail(1, "Borne Wi-Fi")), ("1 Gb/s", "", "650 Mb/s", "802.11ac", "Répéteur"));
        assert_eq!((e.clients[1].borne.as_str(), e.clients[2].borne.as_str(), detail(2, "Appareils connectés"), detail(2, "Logiciel")), ("02:00:00:00:00:10", "", "2", "SG_1"));
    }

    #[test]
    fn commandes() {
        let vues: Arc<Mutex<Vec<String>>> = Arc::default();
        let journal = vues.clone();
        let mut b = vers(fausse(move |v, c, corps| if v == "GET" { reponse(c) } else { journal.lock().unwrap().push(format!("{v} {c} {corps}").trim().into()); Some(Value::Null) }));
        b.connecter("s&cret").unwrap();
        let regle = |ext: &str, int: &str| Action::AjouterRegle(NouvelleRegle { nom: "jeu".into(), proto: "TCP,UDP".into(), ext: ext.into(), int: int.into(), ip: "192.168.1.9".into() });
        for a in [Action::Wifi(false), Action::Reseau(vec!["24".into(), "5".into(), "6".into()], "Chez nous".into(), Some(Secret("motdepasse".into()))), Action::Cacher("24".into(), true), Action::Invite(true), Action::Canal("5".into(), Some(100)), Action::Canal("24".into(), Some(1)), Action::Canal("6".into(), None), regle("5000-5002", "5000-5002"), regle("8080", "80"),
            Action::RegleActive("3".into(), false), Action::SupprimerRegle("3".into()), Action::Ping(false, false), Action::Upnp(false), Action::Dmz(Some("192.168.1.9".into())), Action::Dmz(None),
            Action::Reserver("02:00:00:00:00:01".into(), "192.168.1.30".into()), Action::Reserver("02:00:00:00:00:02".into(), "192.168.1.31".into()), Action::Liberer("02:00:00:00:00:01".into()), Action::Plage("192.168.1.20".into(), "192.168.1.90".into()), Action::Oublier("02:00:00:00:00:02".into()),
            Action::Reveiller("02:00:00:00:00:01".into()), Action::Redemarrer] { b.agir(&a).unwrap(); }
        assert_eq!(*vues.lock().unwrap(), [
            "PUT wireless radio.enable=0", "PUT wireless/24 ssid=Chez%20nous&passphrase=motdepasse", "PUT wireless/mlo ssid=Chez%20nous-Plus&passphrase=motdepasse", "PUT wireless/24 hidden=1", "PUT wireless/5 hidden=1", "PUT wireless/6 hidden=1", "PUT wireless/guestenable enable=1", "PUT wireless/5 channel=100&htbw=160", "PUT wireless/24 channel=1&htbw=20", "PUT wireless/6 channel=0&htbw=0",
            "POST nat/rules enable=1&description=jeu&ipremote=&external_port=5000%3A5002&internal_port=5000%3A5002&ipaddress=192.168.1.9&protocol=tcp%2Cudp",
            "POST nat/rules enable=1&description=jeu&ipremote=&external_port=8080&internal_port=80&ipaddress=192.168.1.9&protocol=tcp%2Cudp",
            "PUT nat/rules/3 enable=0", "DELETE nat/rules/3", "PUT firewall/pingresponder enable=0", "PUT upnp/igd enable=0", "PUT nat/dmz enable=1&ipaddress=192.168.1.9", "PUT nat/dmz enable=0&ipaddress=",
            "PUT dhcp/clients/2 enable=1&hostname=nas&macaddress=02%3A00%3A00%3A00%3A00%3A01&ipaddress=192.168.1.30",
            "POST dhcp/clients enable=1&hostname=Tele-salon&macaddress=02%3A00%3A00%3A00%3A00%3A02&ipaddress=192.168.1.31",
            "DELETE dhcp/clients/2", "PUT dhcp enable=1&minaddress=192.168.1.20&maxaddress=192.168.1.90&leasetime=86400", "DELETE hosts/8", "POST hosts/7 action=wakeup", "POST device/reboot"]);
        // Refusées avant d'atteindre la box.
        for a in [regle("5000-5002", "6000-6002"), regle("55441", "80"), Action::Canal("5".into(), Some(40)), Action::Radio("5".into(), false), Action::Reseau(vec!["24".into()], "Été".into(), None), Action::Reseau(vec!["24".into()], "Maison".into(), None), Action::Bloquer("02:00:00:00:00:01".into(), true)] { assert!(b.agir(&a).is_err()); }
        assert_eq!(vues.lock().unwrap().len(), 25);
    }

    #[test]
    fn telephone_dyndns_et_horaires() {
        let vues: Arc<Mutex<Vec<String>>> = Arc::default();
        let journal = vues.clone();
        let mut b = vers(fausse(move |v, c, corps| {
            if v == "GET" { return reponse(c); }
            journal.lock().unwrap().push(format!("{v} {c} {corps}").trim().into());
            // Une plage refusée par la box.
            (!corps.contains("12%3A00")).then_some(Value::Null)
        }));
        b.connecter("s&cret").unwrap();
        let mut e = Routeur::lire(&mut b).unwrap();
        let t = e.telephone.as_ref().unwrap();
        assert_eq!(t.lignes.iter().map(|l| (l.numero.as_str(), l.marche)).collect::<Vec<_>>(), [("+33100000001", true)]);
        assert_eq!(t.appels.iter().map(|a| (a.numero.as_str(), a.entrant, a.manque, a.duree)).collect::<Vec<_>>(), [("0100000003", false, false, 65), ("", true, false, 12), ("0100000002", true, true, 0)]);
        let d = e.dyndns.as_ref().unwrap();
        assert_eq!((d.actif, d.services.join(" "), d.hotes[0].nom.as_str(), d.hotes[0].etat.as_str(), d.hotes[0].date.as_str()), (false, "no-ip ovh".into(), "maison.ddns.net", "ok", "20/12/2026 10:00"));
        let h = e.horaires.clone().unwrap();
        let c = |jour, debut, fin| Coupure { jour, debut, fin };
        assert_eq!(h, Horaires { actif: true, coupures: vec![c(1, 1410, 360), c(2, 1410, 360), c(7, 1410, 360)] });
        // Arrêter ou relancer le même programme ne touche pas aux pauses.
        b.agir(&Action::Horaires(Horaires { actif: false, ..h })).unwrap();
        b.agir(&Action::Horaires(Horaires { actif: true, coupures: vec![c(1, 0, 360), c(6, 60, 420), c(7, 0, 360)] })).unwrap();
        b.agir(&Action::DynDns(true)).unwrap();
        b.agir(&Action::AjouterDns(NouveauDns { service: "ovh".into(), nom: "a.exemple.fr".into(), utilisateur: "moi".into(), mdp: Secret("x&y".into()) })).unwrap();
        b.agir(&Action::SupprimerDns("maison.ddns.net".into())).unwrap();
        assert_eq!(std::mem::take(&mut *vues.lock().unwrap()), ["PUT wireless/scheduler enable=0",
            "POST wireless/scheduler/rule name=Pause%202&occurency=1%2C0&intervals=00%3A00%2C06%3A00&enable=1", "POST wireless/scheduler/rule name=Pause%203&occurency=6&intervals=01%3A00%2C07%3A00&enable=1",
            "DELETE wireless/scheduler/rule/4", "PUT wireless/scheduler enable=1", "PUT dyndns enable=1",
            "POST dyndns enable=1&server=ovh&record=A&host=a.exemple.fr&username=moi&password=x%26y&device=", "DELETE dyndns/6"]);
        // Pause refusée : les anciennes restent.
        assert!(b.agir(&Action::Horaires(Horaires { actif: true, coupures: vec![c(1, 720, 780)] })).is_err());
        assert!(b.agir(&Action::SupprimerDns("inconnu.fr".into())).is_err());
        assert_eq!(vues.lock().unwrap().len(), 1);
        // Relecture ciblée : rien n'est ajouté en double.
        let n = e.regles.len();
        b.relire(&Action::RegleActive("3".into(), true), &mut e).unwrap();
        assert_eq!(e.regles.len(), n);
    }

    #[test]
    fn reseaux_voisins() {
        let faites: Arc<Mutex<Vec<String>>> = Arc::default();
        let mut b = vers(fausse(move |v, c, _| {
            let mut f = faites.lock().unwrap();
            if v == "PUT" { f.push(c.into()); return Some(Value::Null); }
            if !f.iter().any(|x| x == c) { return reponse(c); }
            Some(match c {
                "wireless/24/neighborhood" => json!({"lastscan": 1766490000, "scan": [{"ssid": "loin", "rssi": 20, "channel": 11, "macaddress": "02:00:00:00:00:21", "mode": "WPA2"}, {"ssid": "prÃ¨s", "rssi": "90", "channel": 1, "mode": "WPA2"}]}),
                "wireless/5/neighborhood" => json!({"lastscan": 1766490010, "scan": [{"ssid": "", "rssi": -70, "channel": 36, "mode": "Open"}]}),
                _ => json!({"lastscan": 1766490020, "scan": []}),
            })
        }));
        b.connecter("s&cret").unwrap();
        b.agir(&Action::Voisins).unwrap();
        let mut e = Etat::default();
        b.relire(&Action::Voisins, &mut e).unwrap();
        assert_eq!(e.voisins.iter().map(|v| (v.nom.as_str(), v.bande, v.canal, v.signal, v.protege)).collect::<Vec<_>>(), [("près", 2, 1, -55, true), ("loin", 2, 11, -90, true), ("", 5, 36, -70, false)]);
    }

    #[test]
    fn textes_et_liaisons() {
        assert_eq!(["TÃ©lÃ©", "Télé", "nas", "日本"].map(|s| texte(&json!(s))), ["Télé", "Télé", "nas", "日本"]);
        assert_eq!([("Wifi 2.4", "2.4"), ("Wifi 6", "6"), ("Wifi MLO", "2.4"), ("Wifi BH", "6"), ("Wifi BH", ""), ("Offline", ""), ("PLC", "")].map(|(l, b)| liaison(l, b)), ["Wi-Fi 2,4", "Wi-Fi 6", "Wi-Fi MLO", "Wi-Fi 6", "Wi-Fi", "", "PLC"]);
        assert_eq!(date(&json!("2025-12-15T13:57:48Z")), "15/12/2025 13:57");
    }
}
