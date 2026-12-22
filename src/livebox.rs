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
        if v.is_null() || code >= 500 { return Err(f!("Livebox injoignable : elle a répondu sans rien dire d'utile (HTTP {code})" => "Livebox unreachable: it answered without anything useful (HTTP {code})")); }
        match v["data"]["contextID"].as_str() {
            Some(c) => { self.ctx = c.into(); self.cookie = cookie; Ok(()) }
            None => {
                // On oublie le mot de passe refusé : jamais de nouvel essai automatique.
                self.mdp.clear();
                Err(tr("Mot de passe refusé par la Livebox (attention, elle peut se verrouiller après plusieurs échecs)", "Password rejected by the Livebox (careful, it can lock itself after several failures)").into())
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
            return Ok(v);
        }
        Err(tr("Session refusée", "Session rejected").into())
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
        Ok(())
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
            }
            Err(x) => e.avertissements.push(x),
        }
    }

    fn lire_appareils(&mut self, e: &mut Etat) {
        let bloques = self.bloques(e);
        match self.appel("Devices", "get", json!({"expression": APPAREILS})) {
            Ok(v) => e.clients = lire_clients(&v, &bloques),
            Err(x) => e.avertissements.push(x),
        }
    }

    fn lire_wifi(&mut self, e: &mut Etat) {
        match self.appel("NeMo.Intf.lan", "getMIBs", json!({"mibs": "wlanradio || wlanvap"})) {
            Ok(v) => e.radios = lire_radios(&v["status"]),
            Err(x) => e.avertissements.push(x),
        }
        match self.appel("NMC.Wifi", "get", json!({})) {
            Ok(v) => e.wifi = v["status"]["Enable"].as_bool(),
            Err(x) => e.avertissements.push(x),
        }
        match self.appel("NMC.Guest", "get", json!({})) {
            Ok(v) => e.invite = v["status"]["Enable"].as_bool(),
            Err(x) => e.avertissements.push(x),
        }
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

    fn regle(&mut self, id: &str) -> Res<Value> {
        let v = self.appel("Firewall", "getPortForwarding", json!({}))?;
        v["status"].as_object().and_then(|o| o.values().find(|r| r["Id"] == id)).cloned()
            .ok_or_else(|| tr("Cette règle n'existe plus", "This rule no longer exists").into())
    }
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
fn reseau_de<'a>(vaps: &'a Value, bande: &str, rang: usize) -> &'a Value {
    let (connu, mot) = match bande.chars().next() { Some('2') => ("wl0", "2g"), Some('6') => ("wl2", "6g"), _ => ("eth4", "5g") };
    if !vaps[connu].is_null() { return &vaps[connu]; }
    let Some(l) = vaps.as_object() else { return &Value::Null };
    // Le Wi-Fi invité n'est pas « Primary ».
    let principaux: Vec<_> = l.iter().filter(|(k, v)| v["EssIdentifier"] == "Primary" || (v["EssIdentifier"].is_null() && !k.contains("guest"))).collect();
    principaux.iter().find(|(k, _)| k.to_lowercase().contains(mot)).or_else(|| principaux.get(rang)).map_or(&Value::Null, |x| x.1)
}

fn date(v: &Value) -> String {
    // « 2026-12-22T07:34:40Z » → « 22/12/2026 07:34 UTC »
    let s = txt(v);
    match (s.get(0..4), s.get(5..7), s.get(8..10), s.get(11..16)) {
        (Some(a), Some(m), Some(j), Some(h)) if a != "0001" => format!("{j}/{m}/{a} {h} UTC"),
        _ => String::new(),
    }
}

fn details(d: &Value) -> Vec<(String, String)> {
    let ips = |k: &str| d[k].as_array().into_iter().flatten().map(|a| txt(&a["Address"])).collect::<Vec<_>>().join("\n");
    let debit = |k: &str| nombre(&d[k]).filter(|n| *n > 0).map(|n| format!("{} Mbit/s", n / 1000)).unwrap_or_default();
    [("Type", txt(&d["DeviceType"])), ("Fabricant", txt(&d["MACVendor"])),
     ("Toutes les IPv4", ips("IPv4Address")), ("Adresses IPv6", ips("IPv6Address")),
     ("Première connexion", date(&d["FirstSeen"])), ("Dernière connexion", date(&d["LastConnection"])),
     ("Débit descendant", debit("LastDataDownlinkRate")), ("Débit montant", debit("LastDataUplinkRate"))]
        .into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v)).collect()
}

pub fn lire_radios(m: &Value) -> Vec<Radio> {
    m["wlanradio"].as_object().into_iter().flatten().enumerate().map(|(rang, (id, r))| {
        let bande = txt(&r["OperatingFrequencyBand"]);
        let vap = reseau_de(&m["wlanvap"], &bande, rang);
        Radio {
            cachee: vap["SSIDAdvertisementEnabled"] == false,
            cle: match vap["Security"]["ModeEnabled"].as_str() { Some("None") => Some(Secret::default()), Some(_) => vap["Security"]["KeyPassPhrase"].as_str().filter(|k| !k.is_empty()).map(|k| Secret(k.into())), None => None },
            id: id.clone(),
            ssid: txt(&vap["SSID"]),
            canal: nombre(&r["Channel"]).unwrap_or(0) as u32,
            auto: r["AutoChannelEnable"] == true,
            largeur: txt(&r["CurrentOperatingChannelBandwidth"]),
            canaux: txt(&r["PossibleChannels"]).split(',').filter_map(|c| c.trim().parse().ok()).collect(),
            active: r["RadioStatus"] == "Up",
            bande,
        }
    }).collect()
}

impl Routeur for Livebox {
    fn utilisateur(&mut self, nom: &str) { self.nom = nom.into(); }

    fn connecter(&mut self, mdp: &str) -> Res<()> {
        self.mdp = mdp.into();
        self.login()
    }

    fn etapes(&self) -> usize { 7 }

    /// Les deux lectures lentes (jusqu'à 20 s chacune) viennent en dernier.
    fn lire_etape(&mut self, n: usize, e: &mut Etat) -> Res<()> {
        match n {
            0 => return self.lire_infos(e),
            1 => self.lire_wifi(e),
            2 => self.lire_regles(e),
            3 => self.lire_parefeu(e),
            4 => self.lire_dhcp(e),
            5 => self.lire_internet(e),
            _ => self.lire_appareils(e),
        }
        Ok(())
    }

    fn relire(&mut self, a: &Action, e: &mut Etat) -> Res<()> {
        e.avertissements.clear();
        match a {
            Action::Wifi(_) | Action::Invite(_) | Action::Canal(..) | Action::Radio(..) => self.lire_wifi(e),
            Action::RegleActive(..) | Action::SupprimerRegle(_) | Action::AjouterRegle(_) => self.lire_regles(e),
            Action::Parefeu(..) | Action::Ping(..) | Action::Upnp(_) | Action::Dmz(_) => self.lire_parefeu(e),
            Action::Reserver(..) | Action::Liberer(_) => self.lire_dhcp(e),
            Action::Bloquer(..) => {
                let b = self.bloques(e);
                if e.avertissements.is_empty() { for c in &mut e.clients { c.bloque = b.contains(&c.mac); } }
            }
            Action::Renommer(mac, nom) => for c in e.clients.iter_mut().filter(|c| c.mac == *mac) { c.nom = nom.clone(); },
            Action::Reveiller(_) | Action::Redemarrer => {}
        }
        Ok(())
    }

    fn agir(&mut self, a: &Action) -> Res<String> {
        match a {
            Action::Wifi(on) => {
                self.appel("PowerManagement", "setProfiles", json!({"profiles": [{"profile": "WiFi", "enable": on}]}))?;
                self.appel("NMC.Wifi", "set", json!({"Enable": on, "Status": on}))?;
            }
            Action::Invite(on) => { self.appel("NMC.Guest", "set", json!({"Enable": on}))?; }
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
            Action::Radio(..) => return Err(tr("Non disponible sur la Livebox", "Not available on the Livebox").into()),
        }
        Ok(tr("Commande acceptée par la Livebox", "Command accepted by the Livebox").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn telephones_ignores() {
        let v = json!({"status": [{"Key": "FXS1", "Name": "FXS1"},
            {"PhysAddress": "aa:bb:cc:dd:ee:ff", "Name": "pc", "InterfaceName": "eth0", "IPAddress": "fe80::1",
             "IPv4Address": [{"Address": "192.168.1.9"}]}]});
        let c = lire_clients(&v, &["AA:BB:CC:DD:EE:FF".into()]);
        assert_eq!(c.len(), 1);
        assert_eq!((c[0].ip.as_str(), c[0].lien.as_str(), c[0].bloque), ("192.168.1.9", "Câble 1", true));
    }
}
