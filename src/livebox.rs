//! Livebox 5 : API « sysbus » (POST /ws). Aucun appel à la téléphonie ici.
use crate::langue::{f, tr};
use crate::modele::*;
use serde_json::{json, Value};

pub struct Livebox {
    http: ureq::Agent,
    url: String,
    ctx: String,
    cookie: String,
    nom: String,
    mdp: String,
}

const APPAREILS: &str = "not interface and not self";

impl Livebox {
    pub fn new(ip: &str) -> Self {
        Self { http: agent(), url: format!("http://{ip}/ws"), ctx: String::new(), cookie: String::new(), nom: "admin".into(), mdp: String::new() }
    }

    fn poster(&self, service: &str, methode: &str, params: &Value, auth: &str) -> Res<(u16, Value, String)> {
        let corps = json!({"service": service, "method": methode, "parameters": params}).to_string();
        let mut r = self.http.post(&self.url)
            .set("Content-Type", "application/x-sah-ws-4-call+json")
            .set("Authorization", auth);
        if !self.ctx.is_empty() { r = r.set("X-Context", &self.ctx); }
        if !self.cookie.is_empty() { r = r.set("Cookie", &self.cookie); }
        let rep = match r.send_string(&corps) {
            Ok(x) | Err(ureq::Error::Status(_, x)) => x,
            Err(e) => return Err(f!("Livebox injoignable : {e}" => "Livebox unreachable: {e}")),
        };
        let code = rep.status();
        let cookie = rep.all("set-cookie").iter()
            .filter_map(|c| c.split(';').next()).collect::<Vec<_>>().join("; ");
        let v = rep.into_json().unwrap_or(Value::Null);
        Ok((code, v, cookie))
    }

    fn login(&mut self) -> Res<()> {
        self.ctx.clear();
        self.cookie.clear();
        let p = json!({"applicationName": "webui", "username": self.nom, "password": self.mdp});
        let (code, v, cookie) = self.poster("sah.Device.Information", "createContext", &p, "X-Sah-Login")?;
        // Box qui démarre ou réseau qui revient de veille : réponse vide ou abîmée. Ce n'est pas un refus.
        if v.is_null() || code >= 500 { return Err(f!("Livebox injoignable : réponse inattendue (HTTP {code})" => "Livebox unreachable: unexpected answer (HTTP {code})")); }
        match v["data"]["contextID"].as_str() {
            Some(c) => { self.ctx = c.into(); self.cookie = cookie; Ok(()) }
            None => {
                // On oublie le mot de passe refusé : jamais de nouvel essai automatique.
                self.mdp.clear();
                Err(tr("Mot de passe refusé par la Livebox. Elle peut se verrouiller après plusieurs échecs", "Password rejected by the Livebox. It can lock after several failures").into())
            }
        }
    }

    fn appel(&mut self, service: &str, methode: &str, params: Value) -> Res<Value> {
        for essai in 0..2 {
            if self.ctx.is_empty() {
                if self.mdp.is_empty() { return Err(tr("Non connecté", "Not connected").into()); }
                self.login()?;
            }
            let (code, v, _) = self.poster(service, methode, &params, &format!("X-Sah {}", self.ctx))?;
            let err = v["errors"].as_array().or_else(|| v["result"]["errors"].as_array()).and_then(|a| a.first()).cloned();
            // 13 = « Permission denied » : session expirée, on se reconnecte une seule fois.
            let expire = code == 401 || err.as_ref().is_some_and(|e| e["error"] == 13);
            if expire && essai == 0 { self.ctx.clear(); continue; }
            if let Some(e) = err {
                return Err(f!("{service}.{methode} : {} {}" => "{service}.{methode}: {} {}", txt(&e["description"]), txt(&e["info"])));
            }
            if code >= 400 { return Err(f!("{service}.{methode} : erreur HTTP {code}" => "{service}.{methode}: HTTP error {code}")); }
            // Service absent de ce modèle : l'erreur est posée à la racine de la réponse.
            if v["error"].is_number() && v["description"].is_string() { return Err(f!("{service} : non disponible sur ce modèle" => "{service}: not available on this model")); }
            return Ok(v);
        }
        Err(tr("Session refusée", "Session rejected").into())
    }

    #[cfg(debug_assertions)]
    pub fn brut(&mut self, service: &str, methode: &str, params: &str) -> Res<String> {
        if methode != "topology" && !["get", "list"].iter().any(|m| methode.starts_with(m)) { return Err("lecture seule".into()); }
        Ok(self.appel(service, methode, serde_json::from_str(params).map_err(|e| e.to_string())?)?.to_string())
    }

    fn planning(&mut self) -> Res<Vec<Value>> {
        let v = self.appel("Scheduler", "getCompleteSchedules", json!({"type": "ToD"}))?;
        Ok(v["data"]["scheduleInfo"].as_array().cloned().unwrap_or_default())
    }

    fn parefeu(&mut self) -> Res<Parefeu> {
        let mut lire = |m: &str, p: Value| self.appel("Firewall", m, p).map(|v| v["status"].clone());
        let ping = lire("getRespondToPing", json!({"sourceInterface": "data"}))?;
        let dmz = lire("getDMZ", json!({}))?;
        Ok(Parefeu {
            sans_upnp: false,
            niveau4: txt(&lire("getFirewallLevel", json!({}))?),
            niveau6: txt(&lire("getFirewallIPv6Level", json!({}))?),
            ping4: ping["enableIPv4"] == true,
            ping6: ping["enableIPv6"] == true,
            dmz: dmz.as_object().and_then(|o| o.values().next()).map(|d| txt(&d["DestinationIPAddress"])),
            upnp: self.appel("UPnP-IGD", "get", json!({}))?["status"]["Enable"] == true,
        })
    }

    fn lire_infos(&mut self, e: &mut Etat) -> Res<()> {
        let d = self.appel("DeviceInfo", "get", json!({}))?["status"].clone();
        e.infos = vec![
            ("Modèle".into(), format!("{} ({})", txt(&d["ProductClass"]), txt(&d["ModelName"]))),
            ("Logiciel".into(), txt(&d["SoftwareVersion"])),
            ("Allumée depuis".into(), duree(nombre(&d["UpTime"]).unwrap_or(0))),
        ];
        // Le reste est facultatif : une erreur ne masque pas ce qui a été lu.
        match self.appel("DeviceInfo.MemoryStatus", "get", json!({})) {
            Ok(m) => {
                let s = &m["status"];
                if let (Some(t), Some(l)) = (nombre(&s["Total"]), nombre(&s["Free"])) {
                    e.infos.push(("Mémoire libre".into(), format!("{} / {} Mo", l / 1024, t / 1024)));
                }
            }
            Err(x) => e.avertissements.push(x),
        }
        // Présent seulement quand la fibre arrive dans la box elle-même.
        if let Ok(g) = self.appel("NeMo.Intf.veip0", "getMIBs", json!({"mibs": "gpon"})) { e.infos.extend(fibre(&g["status"]["gpon"]["veip0"])); }
        Ok(())
    }

    fn les_prises(&mut self) -> Res<Vec<Prise>> {
        let m = self.appel("NeMo.Intf.lan", "getMIBs", json!({"mibs": "eth || base"}))?;
        let mut l = lire_prises(&m["status"]);
        for (id, p) in &mut l {
            let s = self.appel(&format!("NeMo.Intf.{id}"), "getNetDevStats", json!({}))?;
            (p.recu, p.envoye) = (nombre(&s["status"]["RxBytes"]).unwrap_or(0) as u64, nombre(&s["status"]["TxBytes"]).unwrap_or(0) as u64);
        }
        Ok(l.into_iter().map(|x| x.1).collect())
    }

    /// Téléphone : des lectures seulement (« get… » et « list… »), rien qui décroche, sonne ou efface.
    fn lire_telephone(&mut self, e: &mut Etat) {
        let Ok(a) = self.appel("VoiceService.VoiceApplication", "getCallList", json!({})) else { return };
        let contacts = self.appel("Phonebook", "getAllContacts", json!({})).unwrap_or_default();
        let lignes = self.appel("VoiceService.VoiceApplication", "listTrunks", json!({})).unwrap_or_default();
        let prises = self.appel("VoiceService.VoiceApplication", "listHandsets", json!({})).unwrap_or_default();
        e.telephone = Some(telephone(&a["status"], &contacts["status"], &lignes["status"], &prises["status"]));
    }

    /// Réglages annexes : un modèle qui ne les a pas ne donne pas d'avertissement.
    fn lire_systeme(&mut self, e: &mut Etat) {
        e.prises = self.les_prises().unwrap_or_default();
        if let Ok(v) = self.appel("NMC.Reboot.Reboot", "get", json!({})) { e.redemarrages = redemarrages(&v["status"]); }
        if let Ok(v) = self.appel("NMC.NetworkConfig", "get", json!({})) { e.sauvegarde = v["status"]["Enable"].as_bool().map(|auto| Sauvegarde { auto, date: date(&v["status"]["ConfigDate"]) }); }
        if let (Ok(a), Ok(h), Ok(s)) = (self.appel("DynDNS", "getGlobalEnable", json!({})), self.appel("DynDNS", "getHosts", json!({})), self.appel("DynDNS", "getServices", json!({}))) {
            // La réponse contient aussi le mot de passe du service : il n'est ni gardé ni affiché.
            e.dyndns = a["status"].as_bool().map(|actif| DynDns { actif, services: s["status"].as_array().into_iter().flatten().map(txt).collect(),
                hotes: h["status"].as_array().into_iter().flatten().map(|h| HoteDns { service: txt(&h["service"]), nom: txt(&h["hostname"]), utilisateur: txt(&h["username"]), etat: txt(&h["status"]), date: date(&h["last_update"]) }).collect() });
        }
    }

    fn lire_internet(&mut self, e: &mut Etat) {
        match self.appel("NMC", "getWANStatus", json!({})) {
            Ok(v) => {
                let w = &v["data"];
                e.infos.extend([
                    ("Internet".into(), if w["WanState"] == "up" { "Connecté".into() } else { format!("Coupé ({})", txt(&w["LastConnectionError"])) }),
                    ("Fibre".into(), txt(&w["GponState"])),
                    ("Adresse IPv4".into(), txt(&w["IPAddress"])),
                    ("Adresse IPv6".into(), txt(&w["IPv6Address"])),
                ]);
                e.infos.extend([("Préfixe IPv6", "IPv6DelegatedPrefix"), ("Passerelle Internet", "RemoteGateway"), ("Serveurs DNS", "DNSServers")].into_iter().map(|(n, k)| (n.into(), txt(&w[k]).replace(',', "\n"))).filter(|x: &(String, String)| !x.1.is_empty()));
            }
            Err(x) => e.avertissements.push(x),
        }
        if let Ok(v) = self.appel("NMC.OrangeTV", "getIPTVStatus", json!({})) { e.infos.push(("Télévision".into(), if v["data"]["IPTVStatus"] == "Available" { "Disponible" } else { "Indisponible" }.into())); }
    }

    fn lire_appareils(&mut self, e: &mut Etat) {
        let bloques = self.bloques(e);
        match self.appel("Devices", "get", json!({"expression": APPAREILS})) {
            Ok(v) => e.clients = lire_clients(&v, &bloques),
            Err(x) => { e.avertissements.push(x); return; }
        }
        self.decodeurs_et_repeteurs(e);
    }

    /// Facultatif : sans réponse, les appareils restent dans la liste comme avant.
    fn decodeurs_et_repeteurs(&mut self, e: &mut Etat) {
        for c in e.clients.iter_mut().filter(|c| c.actif && c.role() == Role::Decodeur && !c.ip.is_empty()) {
            for (k, v) in crate::equipements::decodeur_orange(&c.ip) { c.ajouter(k, v); }
        }
        let bornes: Vec<String> = e.clients.iter().filter(|c| c.actif && c.role() == Role::Repeteur).map(|c| c.mac.clone()).collect();
        for b in bornes {
            let Ok(v) = self.appel(&format!("Devices.Device.{b}"), "topology", json!({"expression": "not logical", "flags": "no_actions"})) else { continue };
            let mut l = vec![];
            descendants(&v["status"], &mut l);
            crate::equipements::relier(&mut e.clients, &b, &l);
        }
    }

    fn lire_wifi(&mut self, e: &mut Etat) {
        match self.appel("NeMo.Intf.lan", "getMIBs", json!({"mibs": "wlanradio || wlanvap || base"})) {
            Ok(v) => e.radios = lire_radios(&v["status"]),
            Err(x) => e.avertissements.push(x),
        }
        match self.appel("NMC.Wifi", "get", json!({})) {
            Ok(v) => e.wifi = v["status"]["Enable"].as_bool(),
            Err(x) => e.avertissements.push(x),
        }
        match self.appel("NMC.Guest", "get", json!({})) {
            Ok(v) => { e.invite = v["status"]["Enable"].as_bool(); e.invite_fin = if e.invite == Some(true) && nombre(&v["status"]["ActivationTimeout"]).unwrap_or(0) > 0 { date(&v["status"]["ValidTime"]) } else { String::new() }; }
            Err(x) => e.avertissements.push(x),
        }
        if let Ok(p) = self.appel("PowerManagement", "getProfiles", json!({"profiles": ["WiFi"]})) { e.horaires = horaires(&p["status"]["WiFi"]); }
    }

    fn lire_regles(&mut self, e: &mut Etat) {
        match self.appel("Firewall", "getPortForwarding", json!({})) {
            Ok(v) => e.regles = v["status"].as_object().into_iter().flatten().map(|(_, r)| Regle {
                id: txt(&r["Id"]),
                description: txt(&r["Description"]),
                origine: txt(&r["Origin"]),
                protocole: txt(&r["Protocol"]).replace("17", "UDP").replace('6', "TCP"),
                port_ext: txt(&r["ExternalPort"]),
                dest: format!("{}:{}", txt(&r["DestinationIPAddress"]), txt(&r["InternalPort"])),
                active: r["Enable"] == true,
            }).collect(),
            Err(x) => e.avertissements.push(x),
        }
    }

    fn lire_parefeu(&mut self, e: &mut Etat) {
        match self.parefeu() {
            Ok(p) => e.parefeu = Some(p),
            Err(x) => e.avertissements.push(x),
        }
    }

    fn lire_dhcp(&mut self, e: &mut Etat) {
        match self.appel("DHCPv4.Server.Pool.default", "getStaticLeases", json!({})) {
            Ok(v) => e.reservations = v["status"].as_array().into_iter().flatten()
                .map(|r| Reservation { mac: txt(&r["MACAddress"]).to_uppercase(), ip: txt(&r["IPAddress"]) }).collect(),
            Err(x) => e.avertissements.push(x),
        }
        match self.appel("DHCPv4.Server.Pool.default", "get", json!({})) {
            Ok(v) => e.plage_dhcp = format!("{} à {}", txt(&v["status"]["MinAddress"]), txt(&v["status"]["MaxAddress"])),
            Err(x) => e.avertissements.push(x),
        }
    }

    fn bloques(&mut self, e: &mut Etat) -> Vec<String> {
        match self.planning() {
            Ok(p) => p.iter().filter(|s| s["override"] == "Disable").map(|s| txt(&s["ID"]).to_uppercase()).collect(),
            Err(x) => { e.avertissements.push(x); vec![] }
        }
    }

    /// Applique les mêmes réglages au réseau principal de chaque radio demandée.
    fn regler_reseaux(&mut self, ids: &[String], mib: &str, v: Value) -> Res<()> {
        let m = self.appel("NeMo.Intf.lan", "getMIBs", json!({"mibs": "wlanradio || wlanvap"}))?["status"].clone();
        let vaps: serde_json::Map<String, Value> = reseaux(&m).into_iter().filter(|r| ids.iter().any(|i| i == r.0) && !r.2.is_empty()).map(|r| (r.2.to_string(), v.clone())).collect();
        if vaps.is_empty() || vaps.len() != ids.len() { return Err(tr("Radio introuvable", "Radio not found").into()); }
        self.appel("NeMo.Intf.lan", "setWLANConfig", json!({"mibs": {mib: vaps}}))?;
        Ok(())
    }

    fn changer_reseau(&mut self, ids: &[String], nom: &str, cle: Option<&Secret>) -> Res<()> {
        if let Some(x) = verifier_reseau(nom, cle.map(|c| c.0.as_str())) { return Err(x.into()); }
        let m = self.appel("NeMo.Intf.lan", "getMIBs", json!({"mibs": "wlanradio || wlanvap"}))?["status"].clone();
        let l = reseaux(&m);
        let unique = |noms: Vec<String>| noms.windows(2).all(|n| n[0] == n[1]);
        let avant = unique(l.iter().map(|r| txt(&r.3["SSID"])).collect());
        let apres = unique(l.iter().map(|r| if ids.iter().any(|i| i == r.0) { nom.into() } else { txt(&r.3["SSID"]) }).collect());
        let mut v = json!({"SSID": nom});
        if let Some(c) = cle { v["Security"] = json!({"KeyPassPhrase": c.0}); }
        // La box doit savoir si toutes les bandes portent le même nom.
        if avant != apres { self.appel("NMC.Wifi", "set", json!({"ConfigurationMode": apres}))?; }
        let r = self.regler_reseaux(ids, "wlanvap", v);
        if r.is_err() && avant != apres { let _ = self.appel("NMC.Wifi", "set", json!({"ConfigurationMode": avant})); }
        r
    }

    fn programmer(&mut self, h: &Horaires) -> Res<()> {
        if h.actif && h.coupures.is_empty() { return Err(tr("Aucune coupure à programmer", "No switch-off to schedule").into()); }
        if !h.coupures.is_empty() { self.appel("PowerManagement", "setScheduledProfiles", json!({"profiles": [{"profile": "WiFi", "activate": true, "type": "Weekly", "schedules": programme(&h.coupures)}]}))?; }
        // « enable » doit rester vrai : à faux, cette commande éteindrait le Wi-Fi au lieu du programme.
        if !h.actif { self.appel("PowerManagement", "setProfiles", json!({"profiles": [{"profile": "WiFi", "enable": true}]}))?; }
        let s = self.appel("Scheduler", "getCompleteSchedules", json!({"type": "WLAN"}))?["data"]["scheduleInfo"][0].clone();
        if s.is_object() { self.appel("Scheduler", "addSchedule", json!({"type": "WLAN", "info": {"base": s["base"], "def": s["def"], "ID": s["ID"], "schedule": s["schedule"], "enable": h.actif, "override": ""}}))?; }
        Ok(())
    }

    fn regle(&mut self, id: &str) -> Res<Value> {
        let v = self.appel("Firewall", "getPortForwarding", json!({}))?;
        v["status"].as_object().and_then(|o| o.values().find(|r| r["Id"] == id)).cloned()
            .ok_or_else(|| tr("Cette règle n'existe plus", "This rule no longer exists").into())
    }
}

/// Signal de la fibre, donné en millièmes de dBm.
fn fibre(g: &Value) -> Vec<(String, String)> {
    let mut l = vec![];
    if let Some(r) = nombre(&g["SignalRxPower"]).filter(|r| *r < 0).map(|r| r as f64 / 1000.0) {
        // Limites de la norme GPON (classe B+) : de -27 à -8 dBm.
        l.push(("Signal fibre reçu".into(), format!("{r:.1} dBm{}", if (-25.0..=-8.0).contains(&r) { " (bon)" } else if (-27.0..=-8.0).contains(&r) { " (faible)" } else { " (hors limites)" })));
    }
    if let Some(t) = nombre(&g["Temperature"]).filter(|t| (1..150).contains(t)) { l.push(("Température du module fibre".into(), format!("{t} °C"))); }
    l
}

/// Le plus récent d'abord. Un démarrage ordinaire (« NMC ») s'explique par la raison de l'arrêt d'avant, quand la box l'a notée.
fn redemarrages(v: &Value) -> Vec<(String, String)> {
    let mut l: Vec<&Value> = v.as_object().into_iter().flatten().map(|x| x.1).filter(|r| !date(&r["BootDate"]).is_empty()).collect();
    l.sort_by_key(|r| txt(&r["BootDate"]));
    (0..l.len()).rev().map(|i| {
        let arret = if i > 0 && l[i]["BootReason"] == "NMC" { txt(&l[i - 1]["ShutdownReason"]) } else { String::new() };
        (date(&l[i]["BootDate"]), if arret.is_empty() { txt(&l[i]["BootReason"]) } else { arret })
    }).collect()
}

const SEMAINE: u32 = 7 * 1440;

/// Programme hebdomadaire de la box (« à telle heure, allume ou éteins ») vers des coupures.
fn horaires(p: &Value) -> Option<Horaires> {
    let actif = p["Type"].as_str()? == "Scheduled";
    let mut l: Vec<(u32, bool)> = p["Scheduler"]["Schedules"].as_object().into_iter().flatten().filter_map(|(_, s)| {
        let jour = nombre(&s["Day"]).filter(|j| (1..=7).contains(j))? as u32;
        Some(((jour - 1) * 1440 + nombre(&s["Hour"])? as u32 * 60 + nombre(&s["Minute"])? as u32, s["Enable"] == true))
    }).collect();
    l.sort();
    let mut coupures = vec![];
    for (i, (debut, _)) in l.iter().enumerate().filter(|(i, x)| !x.1 && l[(i + l.len() - 1) % l.len()].1) {
        let Some(fin) = (1..l.len()).map(|k| l[(i + k) % l.len()]).find(|x| x.1).map(|x| x.0) else { continue };
        // Plus d'un jour d'affilée : l'app ne sait pas le montrer, elle ne propose pas de le modifier.
        if (fin + SEMAINE - debut) % SEMAINE > 1440 { return None; }
        coupures.push(Coupure { jour: (debut / 1440 + 1) as u8, debut: (debut % 1440) as u16, fin: (fin % 1440) as u16 });
    }
    Some(Horaires { actif, coupures })
}

/// L'inverse : la liste attendue par « setScheduledProfiles ».
fn programme(l: &[Coupure]) -> Vec<Value> {
    let pas = |m: u32, on: bool| { let m = m % SEMAINE; json!({"Day": m / 1440 + 1, "Hour": m % 1440 / 60, "Minute": m % 60, "Second": 0, "enable": on}) };
    l.iter().flat_map(|c| {
        let jour = (c.jour as u32 - 1) * 1440;
        [pas(jour + c.debut as u32, false), pas(jour + c.fin as u32 + if c.fin <= c.debut { 1440 } else { 0 }, true)]
    }).collect()
}

/// « webui_npm80 » → « npm80 » : l'API d'écriture attend le nom sans l'origine.
fn nom_court<'a>(id: &'a str, origine: &str) -> &'a str {
    id.strip_prefix(origine).and_then(|s| s.strip_prefix('_')).unwrap_or(id)
}

pub fn lire_clients(v: &Value, bloques: &[String]) -> Vec<Client> {
    v["status"].as_array().into_iter().flatten()
        // Sans adresse MAC : services UPnP et lignes téléphoniques, volontairement ignorés.
        .filter(|d| d["PhysAddress"].as_str().is_some_and(|m| !m.is_empty()))
        .map(|d| {
            let mac = txt(&d["PhysAddress"]).to_uppercase();
            let itf = txt(&d["InterfaceName"]);
            let ipv4 = d["IPv4Address"].as_array().and_then(|a| a.first()).map(|a| txt(&a["Address"]));
            Client {
                nom: txt(&d["Name"]),
                ip: ipv4.filter(|s| !s.is_empty()).unwrap_or_else(|| txt(&d["IPAddress"])),
                bloque: bloques.contains(&mac),
                lien: liaison(&itf, &txt(&d["OperatingFrequencyBand"]), &txt(&d["Tags"])),
                signal: nombre(&d["SignalStrength"]).filter(|s| *s < 0),
                actif: d["Active"] == true,
                details: details(d),
                mac,
                ..Default::default()
            }
        }).collect()
}

/// Par où passe un appareil. Les noms d'interfaces changent d'une Livebox à l'autre ; `wl0` et `eth4` sont ceux de la Livebox 5.
fn liaison(itf: &str, bande: &str, etiquettes: &str) -> String {
    let i = itf.to_lowercase();
    let marque = |m: &str| etiquettes.split_whitespace().any(|t| t == m);
    let wifi = |b: &str| format!("Wi-Fi {b}");
    if bande.starts_with("2.4") { return wifi("2,4"); }
    if bande.starts_with('5') { return wifi("5"); }
    if bande.starts_with('6') { return wifi("6"); }
    if i == "wl0" || i.contains("2g") { return wifi("2,4"); }
    if (i == "eth4" && !(marque("eth") && !marque("wifi"))) || i.contains("5g") { return wifi("5"); }
    if i.contains("6g") { return wifi("6"); }
    if let Some(n) = i.strip_prefix("eth").and_then(|n| n.parse::<u32>().ok()) { return format!("Câble {}", n + 1); }
    if ["wl", "vap", "ath", "wifi"].iter().any(|m| i.starts_with(m)) { return "Wi-Fi".into(); }
    itf.into()
}

/// Réseau diffusé par une radio : nom connu, sinon nom qui dit la bande, sinon le réseau principal de même rang.
fn reseau_de<'a>(vaps: &'a Value, bande: &str, rang: usize) -> (&'a str, &'a Value) {
    let (connu, mot) = match bande.chars().next() { Some('2') => ("wl0", "2g"), Some('6') => ("wl2", "6g"), _ => ("eth4", "5g") };
    let Some(l) = vaps.as_object() else { return ("", &Value::Null) };
    if let Some((k, v)) = l.get_key_value(connu) { return (k, v); }
    // Le Wi-Fi invité n'est pas « Primary ».
    let principaux: Vec<_> = l.iter().filter(|(k, v)| v["EssIdentifier"] == "Primary" || (v["EssIdentifier"].is_null() && !k.contains("guest"))).collect();
    principaux.iter().find(|(k, _)| k.to_lowercase().contains(mot)).or_else(|| principaux.get(rang)).map_or(("", &Value::Null), |x| (x.0.as_str(), x.1))
}

/// (radio, bande, réseau diffusé, ses réglages)
fn reseaux(m: &Value) -> Vec<(&str, String, &str, &Value)> {
    m["wlanradio"].as_object().into_iter().flatten().enumerate().map(|(rang, (id, r))| {
        let bande = txt(&r["OperatingFrequencyBand"]);
        let (cle, vap) = reseau_de(&m["wlanvap"], &bande, rang);
        (id.as_str(), bande, cle, vap)
    }).collect()
}

#[link(name = "kernel32")]
extern "system" { fn SystemTimeToTzSpecificLocalTime(zone: *const u8, utc: *const [u16; 8], locale: *mut [u16; 8]) -> i32; }

/// « 2026-12-22T07:34:40Z » → « 22/12/2026 08:34 », à l'heure de ce PC.
pub(crate) fn date(v: &Value) -> String {
    let s = txt(v);
    let n = |a: usize, b: usize| s.get(a..b).and_then(|x| x.parse::<u16>().ok());
    // Année, mois, jour de la semaine (ignoré), jour, heure, minute, seconde, milliseconde.
    let (Some(a), Some(m), Some(j), Some(h), Some(min)) = (n(0, 4).filter(|a| *a > 1970), n(5, 7), n(8, 10), n(11, 13), n(14, 16)) else { return String::new() };
    let utc = [a, m, 0, j, h, min, 0, 0];
    let mut t = utc;
    if s.ends_with('Z') && unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut t) } == 0 { t = utc; }
    format!("{:02}/{:02}/{} {:02}:{:02}", t[3], t[1], t[0], t[4], t[5])
}

/// Adresses MAC de tout ce qui est sous un appareil, dans l'arbre donné par la box.
fn descendants(v: &Value, l: &mut Vec<String>) {
    for n in v.as_array().into_iter().flatten() {
        if let Some(m) = n["PhysAddress"].as_str().filter(|m| !m.is_empty()) { l.push(m.to_uppercase()); }
        descendants(&n["Children"], l);
    }
}

fn details(d: &Value) -> Vec<(String, String)> {
    let ips = |k: &str| d[k].as_array().into_iter().flatten().map(|a| txt(&a["Address"])).collect::<Vec<_>>().join("\n");
    let debit = |k: &str| nombre(&d[k]).filter(|n| *n > 0).map(|n| format!("{} Mbit/s", n / 1000)).unwrap_or_default();
    // « PC_MLTV_WHD94 » : la référence du décodeur est à la fin.
    let decodeur = txt(&d["Tags"]).split_whitespace().any(|t| t == "stb");
    let modele = if decodeur { txt(&d["UserClassID"]).rsplit('_').next().unwrap_or("").to_string() } else { txt(&d["ModelName"]) };
    let norme = Some(txt(&d["OperatingStandard"])).filter(|n| !n.is_empty()).map(|n| format!("802.11{n}")).unwrap_or_default();
    [("Type", txt(&d["DeviceType"])), ("Modèle", modele), ("Fabricant", txt(&d["MACVendor"])), ("Logiciel", txt(&d["SoftwareVersion"])), ("Norme Wi-Fi", norme),
     ("Toutes les IPv4", ips("IPv4Address")), ("Adresses IPv6", ips("IPv6Address")),
     ("Première connexion", date(&d["FirstSeen"])), ("Dernière connexion", date(&d["LastConnection"])),
     ("Débit descendant", debit("LastDataDownlinkRate")), ("Débit montant", debit("LastDataUplinkRate"))]
        .into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v)).collect()
}

/// Fin d'un numéro, la même avec « 0 » ou « +33 » devant.
fn fin(n: &str) -> String { let c: Vec<char> = n.chars().filter(|c| c.is_ascii_digit()).collect(); c[c.len().saturating_sub(9)..].iter().collect() }

fn telephone(appels: &Value, contacts: &Value, lignes: &Value, prises: &Value) -> Telephone {
    let liste = |v: &Value| v.as_array().cloned().unwrap_or_default();
    // Dans son carnet, la box range le numéro dans « name ».
    let noms: Vec<(String, String)> = liste(contacts).iter().flat_map(|c| {
        let nom = txt(&c["name"]).trim_start_matches("N:").split(';').filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
        let nom = Some(txt(&c["formattedName"])).filter(|n| !n.is_empty()).unwrap_or(nom);
        liste(&c["telephoneNumbers"]).iter().map(|t| (fin(&txt(&t["name"])), nom.clone())).collect::<Vec<_>>()
    }).filter(|x| x.0.len() == 9).collect();
    let mut l = liste(appels);
    l.sort_by_key(|a| std::cmp::Reverse(txt(&a["startTime"])));
    Telephone {
        appels: l.iter().map(|a| {
            let (numero, nom) = (txt(&a["remoteNumber"]), txt(&a["remoteName"]));
            let connu = noms.iter().find(|n| n.0 == fin(&numero)).map(|n| n.1.clone());
            Appel { entrant: a["callOrigin"] != "local", manque: a["callOrigin"] != "local" && a["callType"] == "missed", nom: connu.unwrap_or(nom), numero, date: date(&a["startTime"]), duree: nombre(&a["duration"]).unwrap_or(0) }
        }).collect(),
        lignes: liste(lignes).iter().flat_map(|t| liste(&t["trunk_lines"])).filter(|t| t["enable"] == "Enabled").map(|t| Ligne { nom: "Ligne".into(), numero: txt(&t["directoryNumber"]), marche: t["status"] == "Up" })
            .chain(liste(prises).iter().filter(|p| p["enable"] == "Enabled").map(|p| Ligne { nom: format!("Prise {}", txt(&p["name"]).trim_start_matches("FXS")), numero: String::new(), marche: p["status"] == "Up" })).collect(),
    }
}

/// Prises du switch, sans les liens internes vers les puces Wi-Fi, qui portent aussi un nom de prise.
fn lire_prises(m: &Value) -> Vec<(String, Prise)> {
    let mut l: Vec<(String, Prise)> = m["eth"].as_object().into_iter().flatten().filter(|(id, _)| !txt(&m["base"][id]["Flags"]).contains("wlanvap")).map(|(id, p)| {
        let v = |k: &str| nombre(&p[k]).filter(|n| *n > 0).unwrap_or(0) as u32;
        let nom = id.to_lowercase().strip_prefix("eth").and_then(|n| n.parse::<u32>().ok()).map_or(id.clone(), |n| format!("Port {}", n + 1));
        (id.clone(), Prise { nom, branchee: v("CurrentBitRate") > 0, vitesse: debit(v("CurrentBitRate")), max: v("MaxBitRateSupported"), ..Default::default() })
    }).collect();
    l.sort_by(|a, b| a.1.nom.cmp(&b.1.nom));
    l
}

pub fn lire_radios(m: &Value) -> Vec<Radio> {
    reseaux(m).into_iter().map(|(id, bande, cle_vap, vap)| {
        let r = &m["wlanradio"][id];
        Radio {
            cachee: vap["SSIDAdvertisementEnabled"] == false,
            cle: match vap["Security"]["ModeEnabled"].as_str() { Some("None") => Some(Secret::default()), Some(_) => vap["Security"]["KeyPassPhrase"].as_str().filter(|k| !k.is_empty()).map(|k| Secret(k.into())), None => None },
            id: id.into(),
            ssid: txt(&vap["SSID"]),
            canal: nombre(&r["Channel"]).unwrap_or(0) as u32,
            normes: txt(&r["OperatingStandards"]),
            debit: nombre(&r["MaxBitRate"]).filter(|n| *n > 0).unwrap_or(0) as u32,
            auto: r["AutoChannelEnable"] == true,
            largeur: txt(&r["CurrentOperatingChannelBandwidth"]),
            canaux: txt(&r["PossibleChannels"]).split(',').filter_map(|c| c.trim().parse().ok()).collect(),
            active: r["RadioStatus"] == "Up" && m["base"][cle_vap]["Enable"] != false,
            bande,
            ..Default::default()
        }
    }).collect()
}

impl Routeur for Livebox {
    fn utilisateur(&mut self, nom: &str) { self.nom = nom.into(); }

    fn connecter(&mut self, mdp: &str) -> Res<()> {
        self.mdp = mdp.into();
        self.login()
    }

    fn etapes(&self) -> usize { 9 }
    fn lire_prises(&mut self) -> Res<Vec<Prise>> { self.les_prises() }

    /// Les deux lectures lentes (jusqu'à 20 s chacune) viennent en dernier.
    fn lire_etape(&mut self, n: usize, e: &mut Etat) -> Res<()> {
        match n {
            0 => return self.lire_infos(e),
            1 => self.lire_wifi(e),
            2 => self.lire_regles(e),
            3 => self.lire_parefeu(e),
            4 => self.lire_dhcp(e),
            5 => self.lire_systeme(e),
            6 => self.lire_internet(e),
            7 => self.lire_telephone(e),
            _ => self.lire_appareils(e),
        }
        Ok(())
    }

    fn relire(&mut self, a: &Action, e: &mut Etat) -> Res<()> {
        e.avertissements.clear();
        match a {
            Action::Wifi(_) | Action::Invite(_) | Action::InviteDuree(_) | Action::Canal(..) | Action::Radio(..) | Action::Reseau(..) | Action::Cacher(..) | Action::Horaires(_) => self.lire_wifi(e),
            Action::RegleActive(..) | Action::SupprimerRegle(_) | Action::AjouterRegle(_) => self.lire_regles(e),
            Action::Parefeu(..) | Action::Ping(..) | Action::Upnp(_) | Action::Dmz(_) => self.lire_parefeu(e),
            Action::Reserver(..) | Action::Liberer(_) | Action::Plage(..) => self.lire_dhcp(e),
            Action::DynDns(_) | Action::AjouterDns(_) | Action::SupprimerDns(_) | Action::Sauvegarder => self.lire_systeme(e),
            Action::Oublier(mac) => e.clients.retain(|c| c.mac != *mac),
            Action::Bloquer(..) => {
                let b = self.bloques(e);
                if e.avertissements.is_empty() { for c in &mut e.clients { c.bloque = b.contains(&c.mac); } }
            }
            Action::Renommer(mac, nom) => for c in e.clients.iter_mut().filter(|c| c.mac == *mac) { c.nom = nom.clone(); },
            _ => {}
        }
        Ok(())
    }

    fn agir(&mut self, a: &Action) -> Res<String> {
        match a {
            Action::Wifi(on) => {
                self.appel("PowerManagement", "setProfiles", json!({"profiles": [{"profile": "WiFi", "enable": on}]}))?;
                self.appel("NMC.Wifi", "set", json!({"Enable": on, "Status": on}))?;
            }
            Action::Invite(on) => {
                self.appel("NMC.Guest", "set", json!({"Enable": on}))?;
                // Une minuterie d'avant l'éteindrait plus tard sans prévenir. Son absence n'est pas une erreur.
                let _ = self.appel("NMC.WlanTimer", "disableActivationTimer", json!({"InterfaceName": "guest"}));
            }
            Action::InviteDuree(h) => {
                self.appel("NMC.Guest", "set", json!({"Enable": true}))?;
                self.appel("NMC.WlanTimer", "setActivationTimer", json!({"Timeout": h, "InterfaceName": "guest"}))?;
            }
            Action::Radio(id, on) => self.regler_reseaux(std::slice::from_ref(id), "penable", json!({"Enable": on, "PersistentEnable": on, "Status": on}))?,
            Action::Cacher(id, oui) => self.regler_reseaux(std::slice::from_ref(id), "wlanvap", json!({"SSIDAdvertisementEnabled": !oui}))?,
            Action::Reseau(ids, nom, cle) => self.changer_reseau(ids, nom, cle.as_ref())?,
            Action::Horaires(h) => self.programmer(h)?,
            Action::Plage(a, b) => {
                let v = self.appel("NMC", "getLANIP", json!({}))?["data"].clone();
                let masque: std::net::Ipv4Addr = txt(&v["Netmask"]).parse().map_err(|_| tr("Réglages du réseau illisibles", "Unreadable network settings"))?;
                if let Some(x) = verifier_plage(a, b, &txt(&v["Address"])) { return Err(x.into()); }
                // L'adresse de la box et le masque sont renvoyés tels quels.
                self.appel("NetMaster.LAN.default.Bridge.lan", "setIPv4", json!({"Address": v["Address"], "Netmask": v["Netmask"], "PrefixLength": u32::from(masque).count_ones(),
                    "DHCPEnable": v["DHCPEnable"], "DHCPMinAddress": a, "DHCPMaxAddress": b}))?;
                let n = self.appel("NMC", "getLANIP", json!({}))?["data"].clone();
                if n["DHCPMinAddress"] != a.as_str() || n["DHCPMaxAddress"] != b.as_str() { return Err(tr("La Livebox n'a pas pris en compte la plage", "The Livebox did not apply the range").into()); }
            }
            Action::DynDns(on) => { self.appel("DynDNS", "setGlobalEnable", json!({"enable": on}))?; }
            Action::AjouterDns(n) => { self.appel("DynDNS", "addHost", json!({"service": n.service, "username": n.utilisateur, "hostname": n.nom, "password": n.mdp.0}))?; }
            Action::SupprimerDns(n) => { self.appel("DynDNS", "delHost", json!({"hostname": n}))?; }
            Action::Sauvegarder => { self.appel("NMC.NetworkConfig", "launchNetworkBackup", json!({"delay": true}))?; }
            Action::Oublier(mac) => { self.appel("Devices", "destroyDevice", json!({"key": mac}))?; }
            Action::Canal(id, canal) => {
                // On renvoie le mode et la largeur actuels pour ne changer que le canal.
                let m = self.appel("NeMo.Intf.lan", "getMIBs", json!({"mibs": "wlanradio"}))?;
                let r = &m["status"]["wlanradio"][id];
                if r.is_null() { return Err(tr("Radio introuvable", "Radio not found").into()); }
                let mut n = json!({"AutoChannelEnable": canal.is_none(),
                    "OperatingStandards": r["OperatingStandards"],
                    "OperatingChannelBandwidth": r["OperatingChannelBandwidth"]});
                if let Some(c) = canal { n["Channel"] = json!(c); }
                self.appel("NeMo.Intf.lan", "setWLANConfig", json!({"mibs": {"wlanradio": {id: n}}}))?;
            }
            Action::RegleActive(id, on) => {
                let r = self.regle(id)?;
                let origine = txt(&r["Origin"]);
                if origine != "webui" { return Err(tr("Seules les règles créées à la main se désactivent ; une règle UPnP se supprime", "Only rules created by hand can be disabled; a UPnP rule has to be deleted").into()); }
                let mut n = json!({"id": nom_court(id, &origine), "origin": origine, "enable": on, "persistent": true,
                    "internalPort": r["InternalPort"], "externalPort": r["ExternalPort"],
                    "destinationIPAddress": r["DestinationIPAddress"], "protocol": r["Protocol"],
                    "description": r["Description"], "sourceInterface": "data",
                    "destinationMACAddress": r["DestinationMACAddress"]});
                if !txt(&r["SourcePrefix"]).is_empty() { n["sourcePrefix"] = r["SourcePrefix"].clone(); }
                self.appel("Firewall", "setPortForwarding", n)?;
                if (self.regle(id)?["Enable"] == true) != *on { return Err(tr("La Livebox n'a pas pris en compte le changement", "The Livebox did not apply the change").into()); }
            }
            Action::SupprimerRegle(id) => {
                let r = self.regle(id)?;
                self.appel("Firewall", "deletePortForwarding", json!({"id": id,
                    "destinationIPAddress": r["DestinationIPAddress"], "origin": r["Origin"]}))?;
            }
            Action::AjouterRegle(r) => {
                let proto = r.proto.replace("TCP", "6").replace("UDP", "17");
                self.appel("Firewall", "setPortForwarding", json!({"id": r.nom.trim(), "origin": "webui", "enable": true, "persistent": true,
                    "internalPort": r.int.trim(), "externalPort": r.ext.trim(), "destinationIPAddress": r.ip.trim(), "protocol": proto,
                    "description": r.nom.trim(), "sourceInterface": "data", "destinationMACAddress": ""}))?;
                self.regle(&format!("webui_{}", r.nom.trim())).map_err(|_| tr("La Livebox n'a pas créé la règle", "The Livebox did not create the rule"))?;
            }
            Action::Parefeu(v6, niveau) => {
                let (ecrire, lire) = if *v6 { ("setFirewallIPv6Level", "getFirewallIPv6Level") } else { ("setFirewallLevel", "getFirewallLevel") };
                self.appel("Firewall", ecrire, json!({"level": niveau}))?;
                if self.appel("Firewall", lire, json!({}))?["status"] != niveau.as_str() { return Err(tr("La Livebox n'a pas pris en compte le niveau", "The Livebox did not apply the level").into()); }
            }
            Action::Ping(v4, v6) => { self.appel("Firewall", "setRespondToPing", json!({"sourceInterface": "data", "service_enable": {"enableIPv4": v4, "enableIPv6": v6}}))?; }
            Action::Upnp(on) => { self.appel("UPnP-IGD", "set", json!({"Enable": on}))?; }
            Action::Dmz(Some(ip)) => { self.appel("Firewall", "setDMZ", json!({"id": "webui", "sourceInterface": "data", "destinationIPAddress": ip, "enable": true}))?; }
            Action::Dmz(None) => {
                let v = self.appel("Firewall", "getDMZ", json!({}))?;
                let ids: Vec<String> = v["status"].as_object().into_iter().flatten().map(|(id, _)| id.clone()).collect();
                for id in ids { self.appel("Firewall", "deleteDMZ", json!({"id": id}))?; }
            }
            Action::Reserver(mac, ip) => {
                let v = self.appel("DHCPv4.Server.Pool.default", "getStaticLeases", json!({}))?;
                let ancienne = v["status"].as_array().into_iter().flatten().find(|r| txt(&r["MACAddress"]).eq_ignore_ascii_case(mac)).map(|r| txt(&r["IPAddress"]));
                if ancienne.is_some() { self.appel("DHCPv4.Server.Pool.default", "deleteStaticLease", json!({"MACAddress": mac}))?; }
                if let Err(e) = self.appel("DHCPv4.Server.Pool.default", "addStaticLease", json!({"MACAddress": mac, "IPAddress": ip})) {
                    // On remet l'ancienne réservation plutôt que de laisser l'appareil sans rien.
                    if let Some(a) = ancienne { let _ = self.appel("DHCPv4.Server.Pool.default", "addStaticLease", json!({"MACAddress": mac, "IPAddress": a})); }
                    return Err(e);
                }
            }
            Action::Liberer(mac) => { self.appel("DHCPv4.Server.Pool.default", "deleteStaticLease", json!({"MACAddress": mac}))?; }
            Action::Reveiller(mac) => { self.appel("WOL", "sendWakeOnLan", json!({"hostID": mac, "broadcast": true}))?; }
            Action::Renommer(mac, nom) => { self.appel(&format!("Devices.Device.{mac}"), "setName", json!({"name": nom}))?; }
            Action::Bloquer(mac, bloquer) => {
                let existe = self.planning()?.iter().any(|s| txt(&s["ID"]).eq_ignore_ascii_case(mac));
                if existe {
                    self.appel("Scheduler", "overrideSchedule", json!({"type": "ToD", "ID": mac, "override": if *bloquer { "Disable" } else { "Enable" }}))?;
                } else if *bloquer {
                    self.appel("Scheduler", "addSchedule", json!({"type": "ToD", "info": {"ID": mac, "base": "Weekly",
                        "def": "Enable", "schedule": [], "enable": true, "override": "Disable"}}))?;
                }
            }
            Action::Redemarrer => { self.appel("NMC", "reboot", json!({"reason": "GUI_Reboot"}))?; }
            _ => return Err(tr("Non disponible sur cet appareil", "Not available on this device").into()),
        }
        Ok(tr("Commande acceptée par la Livebox", "Command accepted by the Livebox").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_appels_et_les_prises() {
        let a = json!([{"callOrigin": "local", "callType": "succeeded", "duration": 70, "remoteNumber": "0611111111", "startTime": "2026-01-01T10:00:00Z"}, {"callOrigin": "SIP", "callType": "missed", "duration": 0, "remoteNumber": "0622222222", "startTime": "2026-01-02T10:00:00Z"}]);
        let c = json!([{"formattedName": "Léa", "telephoneNumbers": [{"name": "+33622222222"}]}]);
        let t = telephone(&a, &c, &json!([{"trunk_lines": [{"enable": "Enabled", "status": "Up", "directoryNumber": "+33900000000"}, {"enable": "Disabled"}]}]), &json!([{"enable": "Enabled", "name": "FXS1", "status": "Up"}]));
        assert_eq!(t.appels.iter().map(|a| (a.nom.as_str(), a.entrant, a.manque, a.duree)).collect::<Vec<_>>(), [("Léa", true, true, 0), ("", false, false, 70)]);
        assert_eq!(t.lignes.iter().map(|l| (l.nom.as_str(), l.marche)).collect::<Vec<_>>(), [("Ligne", true), ("Prise 1", true)]);
        // eth4 est le lien interne vers la puce Wi-Fi.
        let m = json!({"eth": {"eth0": {"CurrentBitRate": 1000, "MaxBitRateSupported": 2500}, "eth1": {"CurrentBitRate": -1, "MaxBitRateSupported": 1000}, "eth4": {"CurrentBitRate": -1}}, "base": {"eth0": {"Flags": "eth up"}, "eth4": {"Flags": "eth wlanvap up"}}});
        assert_eq!(lire_prises(&m).into_iter().map(|(i, p)| (i, p.nom, p.branchee, p.max)).collect::<Vec<_>>(), [("eth0".into(), "Port 1".into(), true, 2500), ("eth1".to_string(), "Port 2".to_string(), false, 1000)]);
    }
    #[test]
    fn decodeur_et_repeteur() {
        let v = json!([{"PhysAddress": "02:00:00:00:00:02", "Children": [{"Children": [{"PhysAddress": "02:00:00:00:00:0a"}]}]}]);
        let mut l = vec![];
        descendants(&v, &mut l);
        assert_eq!(l, ["02:00:00:00:00:02", "02:00:00:00:00:0A"]);
        let d = Client { details: details(&json!({"DeviceType": "Set-top Box", "Tags": "lan stb wifi", "UserClassID": "PC_MLTV_WHD94", "OperatingStandard": "ac"})), ..Default::default() };
        assert_eq!((d.role(), d.detail("Modèle"), d.detail("Norme Wi-Fi")), (Role::Decodeur, "WHD94", "802.11ac"));
    }
    #[test]
    fn noms_de_regles() {
        assert_eq!(nom_court("webui_npm80", "webui"), "npm80");
        assert_eq!(nom_court("webui_mc voice chat", "webui"), "mc voice chat");
        assert_eq!(nom_court("upnp_3750", "webui"), "upnp_3750");
    }
    #[test]
    fn reponse_vide_n_est_pas_un_refus() {
        for (code, corps, refus) in [(200, "", false), (503, "{}", false), (200, "{\"data\":{}}", true)] {
            let mut l = Livebox::new("x");
            l.url = format!("http://127.0.0.1:{}/ws", crate::modele::essais::serveur(move |_, _, _| (code, corps.into())));
            assert_eq!(l.connecter("x").unwrap_err().starts_with("Mot de passe"), refus);
        }
    }
    #[test]
    fn autres_livebox() {
        assert_eq!(["wl0", "eth4", "eth0", "vap5g0priv", "wlguest2g", "wl7"].map(|i| liaison(i, "", "")), ["Wi-Fi 2,4", "Wi-Fi 5", "Câble 1", "Wi-Fi 5", "Wi-Fi 2,4", "Wi-Fi"]);
        assert_eq!((liaison("eth4", "", "lan eth"), liaison("x", "6GHz", "")), ("Câble 5".into(), "Wi-Fi 6".into()));
        let v = json!({"wlanradio": {"a": {"OperatingFrequencyBand": "2.4GHz"}, "b": {"OperatingFrequencyBand": "5GHz"}},
            "wlanvap": {"vap2g0guest": {"SSID": "invite", "EssIdentifier": "Guest"}, "vap2g0priv": {"SSID": "deux", "EssIdentifier": "Primary"}, "vap5g0priv": {"SSID": "cinq", "EssIdentifier": "Primary"}}});
        assert_eq!(lire_radios(&v).iter().map(|r| r.ssid.clone()).collect::<Vec<_>>(), ["deux", "cinq"]);
    }
    #[test]
    fn programme_du_wifi() {
        let e = |j: u32, h: u32, on: bool| json!({"Day": j, "Hour": h, "Minute": 30, "Second": 0, "Enable": on});
        let p = json!({"Type": "Scheduled", "Scheduler": {"Schedules": {"1": e(1, 1, false), "2": e(1, 4, true), "3": e(7, 23, false), "4": e(5, 22, false), "5": e(6, 6, true)}}});
        // Dimanche 23 h 30 : rien ne rallume avant lundi 4 h 30, et la coupure du lundi est déjà dedans.
        let h = horaires(&p).unwrap();
        assert!(h.actif);
        assert_eq!(h.coupures, [Coupure { jour: 5, debut: 1350, fin: 390 }, Coupure { jour: 7, debut: 1410, fin: 270 }]);
        // Aller et retour : le programme écrit se relit à l'identique.
        let relu: serde_json::Map<String, Value> = programme(&h.coupures).into_iter().enumerate().map(|(i, mut v)| { v["Enable"] = v["enable"].take(); (i.to_string(), v) }).collect();
        assert_eq!(horaires(&json!({"Type": "Scheduled", "Scheduler": {"Schedules": relu}})).unwrap(), h);
        assert_eq!(horaires(&json!({"Type": "Permanent"})).unwrap(), Horaires::default());
        assert!(horaires(&json!({"Type": "Permanent", "Scheduler": {"Schedules": {"1": e(1, 1, false), "2": e(4, 1, true)}}})).is_none());
    }
    #[test]
    fn fibre_et_redemarrages() {
        assert_eq!(fibre(&json!({"SignalRxPower": -21870, "Temperature": 48})), [("Signal fibre reçu".into(), "-21.9 dBm (bon)".into()), ("Température du module fibre".into(), "48 °C".into())]);
        assert!(fibre(&Value::Null).is_empty());
        let r = redemarrages(&json!({"1": {"BootDate": "2026-10-12T00:49:35Z", "BootReason": "Oops", "ShutdownReason": "TR069 reboot"}, "2": {"BootDate": "2026-12-23T02:41:48Z", "BootReason": "NMC"}, "3": {"BootDate": "0001-01-01T00:00:00Z"}}));
        let d = |t: &str| date(&json!(t));
        assert_eq!(r, [(d("2026-12-23T02:41:48Z"), "TR069 reboot".into()), (d("2026-10-12T00:49:35Z"), "Oops".to_string())]);
        assert_eq!((d("2026-12-22T07:34:40"), d("0001-01-01T00:00:00Z"), d("")), ("22/12/2026 07:34".into(), String::new(), String::new()));
    }
    /// Fausse Livebox : ce qui part vraiment vers la box pour le Wi-Fi.
    #[test]
    fn reseau_wifi_ecrit() {
        let vus = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let v2 = vus.clone();
        let port = crate::modele::essais::serveur(move |_, _, corps| {
            let c: Value = serde_json::from_str(corps).unwrap();
            (200, match c["method"].as_str().unwrap() {
                "createContext" => json!({"data": {"contextID": "x"}}),
                "getMIBs" => json!({"status": {"wlanradio": {"r2": {"OperatingFrequencyBand": "2.4GHz"}, "r5": {"OperatingFrequencyBand": "5GHz"}}, "wlanvap": {"wl0": {"SSID": "a"}, "eth4": {"SSID": "a"}}}}),
                "get" => json!({"error": 196618, "description": "Object or parameter not found", "info": "x"}),
                _ => { v2.lock().unwrap().push(c); json!({"status": true}) }
            }.to_string())
        });
        let mut l = Livebox::new("x");
        l.url = format!("http://127.0.0.1:{port}/ws");
        l.connecter("x").unwrap();
        l.agir(&Action::Reseau(vec!["r2".into()], "b".into(), Some(Secret("12345678".into())))).unwrap();
        l.agir(&Action::Radio("r5".into(), false)).unwrap();
        assert!(l.agir(&Action::Radio("absente".into(), false)).is_err());
        assert!(l.agir(&Action::Reseau(vec!["r2".into()], "b".into(), Some(Secret("court".into())))).is_err());
        let v = vus.lock().unwrap();
        assert_eq!(v.iter().map(|c| c["parameters"].clone()).collect::<Vec<_>>(), [json!({"ConfigurationMode": false}),
            json!({"mibs": {"wlanvap": {"wl0": {"SSID": "b", "Security": {"KeyPassPhrase": "12345678"}}}}}), json!({"mibs": {"penable": {"eth4": {"Enable": false, "PersistentEnable": false, "Status": false}}}})]);
        drop(v);
        assert!(l.appel("LEDs", "get", json!({})).is_err());
    }
    #[test]
    fn telephones_ignores() {
        let v = json!({"status": [{"Key": "FXS1", "Name": "FXS1"},
            {"PhysAddress": "aa:bb:cc:dd:ee:ff", "Name": "pc", "InterfaceName": "eth0", "IPAddress": "fe80::1",
             "IPv4Address": [{"Address": "192.168.1.9"}]}]});
        let c = lire_clients(&v, &["AA:BB:CC:DD:EE:FF".into()]);
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].ip.as_str(), c[0].lien.as_str(), c[0].bloque), ("192.168.1.9", "Câble 1", true));
    }
}
