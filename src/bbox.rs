//! Bbox de Bouygues Telecom (API locale v1). Formats relevés sur une Bbox Wi-Fi 7 (F@st5696b) et dans les pages de la box.
//! La box n'accepte que HTTPS, avec un certificat au nom de mabbox.bytel.fr : on garde ce nom, mais on se connecte à l'adresse choisie.
use crate::langue::{f, tr};
use crate::modele::*;
use serde_json::Value;
use std::net::{IpAddr, SocketAddr};

const HOTE: &str = "https://mabbox.bytel.fr";
const FORMULAIRE: &str = "application/x-www-form-urlencoded";

pub struct Bbox { http: ureq::Agent, base: String, ip: String, mdp: String, session: String }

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
        }
    }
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
    pub fn new(ip: &str) -> Self { Self { http: agent_vers(ip), base: format!("{HOTE}/api/v1"), ip: ip.into(), mdp: String::new(), session: String::new() } }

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
            Err((429, _)) => { self.mdp.clear(); Err(tr("Mot de passe refusé : la Bbox s'est verrouillée après plusieurs échecs, attends quelques minutes", "Password rejected: the Bbox locked itself after several failures, wait a few minutes").into()) }
            Err((400 | 401 | 403, _)) => { self.mdp.clear(); Err(tr("Mot de passe refusé par la Bbox (attention, elle se verrouille après plusieurs échecs)", "Password rejected by the Bbox (careful, it locks itself after several failures)").into()) }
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
        // Un appareil retiré de la box laisse une ligne vide.
        e.clients = self.appareils()?.iter().filter(|h| !txt(&h["macaddress"]).is_empty()).map(|h| {
            let actif = vrai(&h["active"]);
            let bail = nombre(&h["lease"]).filter(|s| *s > 0).map(duree).unwrap_or_default();
            let vu = if actif { String::new() } else { nombre(&h["lastseen"]).filter(|s| *s > 0).map(|s| f!("il y a {}" => "{} ago", duree(s))).unwrap_or_default() };
            let details = [("Type", texte(&h["informations"]["type"])), ("Fabricant", texte(&h["informations"]["manufacturer"])), ("Modèle", texte(&h["informations"]["model"])),
                ("Adresses IPv6", liste(&h["ip6address"]).map(|a| txt(&a["ipaddress"])).collect::<Vec<_>>().join("\n")), ("Première connexion", date(&h["firstseen"])), ("Dernière connexion", vu), ("Bail DHCP", bail)];
            Client {
                nom: texte(&h["hostname"]), ip: txt(&h["ipaddress"]), mac: txt(&h["macaddress"]).to_uppercase(), lien: liaison(&txt(&h["link"]), &txt(&h["wireless"]["band"])),
                signal: nombre(&h["wireless"]["rssi0"]).filter(|s| actif && *s < 0), actif, details: details.into_iter().filter(|d| !d.1.is_empty()).map(|(k, v)| (k.into(), v)).collect(), ..Default::default()
            }
        }).collect();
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

    fn etapes(&self) -> usize { 6 }

    fn lire_etape(&mut self, n: usize, e: &mut Etat) -> Res<()> {
        let r = match n { 0 => return self.lire_infos(e), 1 => self.lire_wifi(e), 2 => self.lire_regles(e), 3 => self.lire_parefeu(e), 4 => self.lire_dhcp(e), _ => self.lire_appareils(e) };
        if let Err(x) = r { e.avertissements.push(x); }
        Ok(())
    }

    fn agir(&mut self, a: &Action) -> Res<String> {
        match a {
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
        assert_eq!(e.clients.iter().map(|c| (c.nom.as_str(), c.lien.as_str(), c.signal)).collect::<Vec<_>>(), [("nas", "Câble", None), ("Télé salon", "Wi-Fi 5", Some(-71)), ("Répéteur", "Wi-Fi 6", Some(-66))]);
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
    fn textes_et_liaisons() {
        assert_eq!(["TÃ©lÃ©", "Télé", "nas", "日本"].map(|s| texte(&json!(s))), ["Télé", "Télé", "nas", "日本"]);
        assert_eq!([("Wifi 2.4", "2.4"), ("Wifi 6", "6"), ("Wifi MLO", "2.4"), ("Wifi BH", "6"), ("Wifi BH", ""), ("Offline", ""), ("PLC", "")].map(|(l, b)| liaison(l, b)), ["Wi-Fi 2,4", "Wi-Fi 6", "Wi-Fi MLO", "Wi-Fi 6", "Wi-Fi", "", "PLC"]);
        assert_eq!(date(&json!("2025-12-15T13:57:48Z")), "15/12/2025 13:57");
    }
}
