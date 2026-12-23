//! Xiaomi, firmware d'origine (MiWiFi).
use crate::langue::{f, tr};
use crate::modele::*;
use serde_json::Value;
use sha1::Digest;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct MiWifi { http: ureq::Agent, base: String, jeton: String, nom: String, mdp: String }

fn hexa(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

/// hash(nonce + hash(mdp + clé)), en SHA-1 ou SHA-256 selon le firmware.
fn empreinte(mdp: &str, cle: &str, nonce: &str, sha256: bool) -> String {
    let h = |s: String| if sha256 { hexa(&sha2::Sha256::digest(s.as_bytes())) } else { hexa(&sha1::Sha1::digest(s.as_bytes())) };
    h(format!("{nonce}{}", h(format!("{mdp}{cle}"))))
}

/// Valeur entre apostrophes qui suit `nom` puis `:` ou `=` dans la page de login.
fn extraire(page: &str, nom: &str) -> Option<String> {
    page.match_indices(nom).find_map(|(i, _)| {
        let r = page[i + nom.len()..].trim_start();
        let r = r.strip_prefix([':', '='])?.trim_start().strip_prefix('\'')?;
        Some(r[..r.find('\'')?].to_string())
    })
}

impl MiWifi {
    pub fn new(ip: &str) -> Self {
        Self { http: agent(), base: format!("http://{ip}/cgi-bin/luci"), jeton: String::new(), nom: "admin".into(), mdp: String::new() }
    }

    fn json(&self, chemin: &str, params: &[(&str, String)]) -> Res<Value> {
        Self::reponse(params.iter().fold(self.http.get(&format!("{}{chemin}", self.base)), |r, (k, v)| r.query(k, v)).call())
    }

    fn formulaire(&self, chemin: &str, params: &[(&str, String)]) -> Res<Value> {
        let p: Vec<(&str, &str)> = params.iter().map(|(k, v)| (*k, v.as_str())).collect();
        Self::reponse(self.http.post(&format!("{}{chemin}", self.base)).send_form(&p))
    }

    fn reponse(r: Result<ureq::Response, ureq::Error>) -> Res<Value> {
        r.map_err(|e| {
            // L'URL contient le jeton de session : on ne l'affiche pas.
            match e { ureq::Error::Status(c, _) => f!("Routeur : erreur HTTP {c}" => "Router: HTTP error {c}"), ureq::Error::Transport(t) => f!("Routeur injoignable ({})" => "Router unreachable ({})", t.kind()) }
        })?.into_json().map_err(|e| e.to_string())
    }

    fn login(&mut self) -> Res<()> {
        let page = self.http.get(&format!("{}/web", self.base)).call().map_err(|e| f!("Routeur injoignable : {e}" => "Router unreachable: {e}"))?
            .into_string().map_err(|e| e.to_string())?;
        let cle = extraire(&page, "key").ok_or(tr("Clé de connexion introuvable", "Sign-in key not found"))?;
        let id = extraire(&page, "deviceId").ok_or(tr("Identifiant introuvable", "Identifier not found"))?;
        let sha256 = self.json("/api/xqsystem/init_info", &[])?["newEncryptMode"] == 1;
        // « Invalid nonce » : une autre connexion est passée au même moment. Ce n'est pas le mot de passe, on réessaie.
        for essai in 0.. {
        let depuis = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let nonce = format!("0_{id}_{}_{}", depuis.as_secs(), depuis.subsec_nanos() % 10000);
        let v: Value = self.http.post(&format!("{}/api/xqsystem/login", self.base))
            .send_form(&[("username", &self.nom), ("password", &empreinte(&self.mdp, &cle, &nonce, sha256)), ("logtype", "2"), ("nonce", &nonce)])
            .map_err(|e| e.to_string())?.into_json().map_err(|e| e.to_string())?;
        match v["token"].as_str() {
            Some(j) => { self.jeton = j.into(); return Ok(()); }
            None if txt(&v["msg"]).to_lowercase().contains("nonce") => {
                if essai == 3 { self.mdp.clear(); return Err(tr("Le routeur est occupé par une autre connexion, réessaie dans un instant", "The router is busy with another connection, try again in a moment").into()); }
                std::thread::sleep(std::time::Duration::from_millis(1200));
            }
            None => { self.mdp.clear(); self.jeton.clear(); return Err(f!("Mot de passe refusé ({})" => "Password rejected ({})", txt(&v["msg"]))); }
        }
        }
        unreachable!()
    }

    #[cfg(debug_assertions)]
    pub fn brut(&mut self, chemin: &str) -> Res<String> {
        if ["/set", "reboot", "del", "add", "reset", "upgrade", "flash", "edit", "kick", "stop", "start", "apply", "turn", "disconnect", "remove", "clear", "down", "up_"].iter().any(|m| chemin.to_lowercase().contains(m)) { return Err("lecture seule".into()); }
        // Page de réglage d'origine : elle montre les adresses et paramètres exacts de ce firmware.
        if chemin.starts_with("web/") { return self.http.get(&format!("{}/;stok={}/{chemin}", self.base, self.jeton)).call().map_err(|_| "page absente".to_string())?.into_string().map_err(|e| e.to_string()); }
        self.appel(chemin).map(|v| v.to_string())
    }

    fn appel(&mut self, chemin: &str) -> Res<Value> { self.avec(chemin, &[]) }

    fn avec(&mut self, chemin: &str, params: &[(&str, String)]) -> Res<Value> { self.requete(chemin, params, false) }

    /// Comme sa page web : ce qui change un réglage part en formulaire.
    fn poster(&mut self, chemin: &str, params: &[(&str, String)]) -> Res<Value> { self.requete(chemin, params, true) }

    fn requete(&mut self, chemin: &str, params: &[(&str, String)], poster: bool) -> Res<Value> {
        if self.mdp.is_empty() { return Err(tr("Non connecté", "Not connected").into()); }
        let envoi = |s: &Self| { let u = format!("/;stok={}/api/{chemin}", s.jeton); if poster { s.formulaire(&u, params) } else { s.json(&u, params) } };
        let mut v = envoi(self)?;
        if v["code"] == 401 {
            self.login()?;
            v = envoi(self)?;
        }
        if v["code"] == 0 { Ok(v) } else { Err(f!("{chemin} : {} (code {})" => "{chemin}: {} (code {})", txt(&v["msg"]), txt(&v["code"]))) }
    }
}

/// Redirection telle que la donne le routeur : un port, ou une plage { f, t }.
fn regle(r: &Value) -> Regle {
    let ext = if r["srcport"].is_object() { format!("{}-{}", txt(&r["srcport"]["f"]), txt(&r["srcport"]["t"])) } else { txt(&r["srcport"]) };
    let proto = match nombre(&r["proto"]) { Some(1) => "TCP", Some(2) => "UDP", _ => "TCP,UDP" };
    let int = if ext.contains('-') { ext.clone() } else { txt(&r["destport"]) };
    // Le routeur supprime par port externe : il est en tête de l'identifiant.
    Regle { id: format!("{ext} {proto}"), description: txt(&r["name"]), origine: "webui".into(), protocole: proto.into(), dest: format!("{}:{int}", txt(&r["destip"])), port_ext: ext, active: true }
}

/// Ce firmware ne donne pas les normes : elles viennent du champ « ax » des modèles récents, sinon de la puce. Puce inconnue : on ne dit rien.
fn normes_puce(r: &Value) -> &'static str {
    let puce = txt(&r["device"]);
    let est = |l: &[&str]| l.iter().any(|p| puce.starts_with(p));
    if !r["ax"].is_null() { "ax" } else if est(&["mt7628", "mt7603"]) { "b/g/n" } else if est(&["mt7612", "mt7613"]) { "a/n/ac" } else { "" }
}

/// Tous les réglages d'une radio : ce firmware les veut ensemble, même pour n'en changer qu'un.
fn reglages(r: &Value, change: &[(&'static str, String)]) -> Vec<(&'static str, String)> {
    let mut l: Vec<(&str, String)> = [("ssid", "ssid"), ("password", "pwd"), ("encryption", "encryption"), ("channel", "channel"), ("bandwidth", "bandwidth"), ("txpwr", "txpwr"), ("hidden", "hidden"), ("status", "on"), ("txbf", "txbf")]
        .into_iter().filter(|(k, _)| !r[*k].is_null()).map(|(k, n)| (n, txt(&r[k]))).collect();
    for (k, v) in change { match l.iter_mut().find(|x| x.0 == *k) { Some(x) => x.1 = v.clone(), None => l.push((k, v.clone())) } }
    l
}

impl MiWifi {
    /// `id` : place de la radio dans la liste du routeur, qui les numérote à partir de 1.
    fn regler(&mut self, id: &str, change: &[(&'static str, String)]) -> Res<()> {
        let i: usize = id.parse().map_err(|_| tr("Radio introuvable", "Radio not found"))?;
        let v = self.appel("xqnetwork/wifi_detail_all")?;
        let r = v["info"].get(i).ok_or(tr("Radio introuvable", "Radio not found"))?;
        let mut p = reglages(r, change);
        p.push(("wifiIndex", (i + 1).to_string()));
        self.poster("xqnetwork/set_wifi", &p).map(|_| ())
    }

    /// Ce qui n'a de sens que s'il gère Internet lui-même. En point d'accès, ces pages n'existent pas.
    fn lire_principal(&mut self, e: &mut Etat) -> Res<()> {
        let v = self.appel("xqnetwork/portforward?ftype=0")?;
        e.regles = v["list"].as_array().into_iter().flatten().map(regle).collect();
        let (d, u) = (self.appel("xqnetwork/dmz")?, self.appel("xqsystem/upnp")?);
        e.parefeu = Some(Parefeu { upnp: nombre(&u["status"]) == Some(1), dmz: (nombre(&d["status"]) == Some(1)).then(|| txt(&d["ip"])), ..Default::default() });
        let b = self.appel("xqnetwork/macbind_info")?;
        e.reservations = b["list"].as_array().into_iter().flatten().map(|r| Reservation { mac: txt(&r["mac"]).to_uppercase(), ip: txt(&r["ip"]) }).collect();
        let v = self.appel("xqnetwork/lan_dhcp")?;
        let i = &v["info"];
        if let (true, Some((reseau, _)), Some(d), Some(n)) = (txt(&i["ignore"]) != "1", txt(&i["lanIp"][0]["ip"]).rsplit_once('.'), nombre(&i["start"]), nombre(&i["limit"])) {
            e.plage_dhcp = format!("{reseau}.{d} à {reseau}.{}", (d + n - 1).min(254));
        }
        Ok(())
    }

    fn agir_principal(&mut self, a: &Action) -> Res<()> {
        if nombre(&self.appel("xqnetwork/mode")?["mode"]) != Some(0) { return Err(tr("Ce routeur est en point d'accès : ce réglage se fait sur la box principale", "This router is an access point: this is set on the main router").into()); }
        match a {
            Action::AjouterRegle(n) => {
                let proto = match n.proto.as_str() { "TCP" => "1", "UDP" => "2", _ => "3" }.to_string();
                let (nom, ip, ext) = (n.nom.trim().to_string(), n.ip.trim().to_string(), n.ext.trim().to_string());
                match ext.split_once('-') {
                    // Ce firmware garde les mêmes numéros de l'autre côté.
                    Some(_) if n.int.trim() != ext => return Err(tr("Ce routeur ne décale pas une plage de ports : mets la même plage des deux côtés", "This router cannot shift a range of ports: use the same range on both sides").into()),
                    Some((d, f)) => self.poster("xqnetwork/add_range_redirect", &[("name", nom), ("proto", proto), ("fport", d.into()), ("tport", f.into()), ("ip", ip)])?,
                    None => self.poster("xqnetwork/add_redirect", &[("name", nom), ("proto", proto), ("sport", ext), ("ip", ip), ("dport", n.int.trim().into())])?,
                };
                self.appel("xqnetwork/redirect_apply")?;
            }
            Action::SupprimerRegle(id) => {
                let port = id.split([' ', '-']).next().unwrap_or("").to_string();
                self.poster("xqnetwork/delete_redirect", &[("port", port)])?;
                self.appel("xqnetwork/redirect_apply")?;
            }
            Action::Dmz(Some(ip)) => { self.poster("xqnetwork/set_dmz", &[("ip", ip.clone())])?; }
            Action::Dmz(None) => { self.appel("xqnetwork/dmz_off")?; self.appel("xqnetwork/dmz_reload")?; }
            Action::Upnp(on) => { self.avec("xqsystem/upnp_switch", &[("switch", (*on as u8).to_string())])?; }
            Action::Reserver(mac, ip) => { self.poster("xqnetwork/mac_bind", &[("data", serde_json::json!([{"ip": ip, "mac": mac, "name": mac}]).to_string())])?; }
            Action::Liberer(mac) => { self.poster("xqnetwork/mac_unbind", &[("mac", mac.clone())])?; }
            _ => return Err(tr("Non disponible sur cet appareil", "Not available on this device").into()),
        }
        Ok(())
    }

    fn tout(&mut self) -> Res<Etat> {
        let mut e = Etat::default();
        let s = self.appel("misystem/status")?;
        e.infos = vec![
            ("Modèle".into(), format!("Xiaomi {}", txt(&s["hardware"]["platform"]))),
            ("Logiciel".into(), txt(&s["hardware"]["version"])),
            ("Allumé depuis".into(), duree(nombre(&s["upTime"]).unwrap_or(0))),
            ("Mémoire utilisée".into(), format!("{:.0} %", s["mem"]["usage"].as_f64().unwrap_or(0.0) * 100.0)),
        ];
        match self.appel("xqnetwork/wifi_detail_all") {
            Ok(v) => e.radios = v["info"].as_array().into_iter().flatten().enumerate().map(|(i, r)| Radio {
                id: i.to_string(),
                bande: if i == 0 { "2.4GHz" } else { "5GHz" }.into(),
                ssid: txt(&r["ssid"]),
                normes: normes_puce(r).into(),
                canal: nombre(&r["channelInfo"]["channel"]).or_else(|| nombre(&r["channel"])).unwrap_or(0) as u32,
                auto: nombre(&r["channel"]) == Some(0),
                largeur: format!("{} MHz", txt(&r["channelInfo"]["bandwidth"])),
                active: txt(&r["status"]) == "1",
                canaux: vec![], debit: 0,
                puissance: txt(&r["txpwr"]),
                puissances: if r["txpwr"].is_null() { vec![] } else { ["max", "mid", "min"].map(String::from).into() },
                reglage_largeur: txt(&r["bandwidth"]),
                // Comme sur sa page web : en canal automatique, la largeur l'est aussi.
                largeurs: if nombre(&r["channel"]) == Some(0) { vec![] } else { r["channelInfo"]["bandList"].as_array().filter(|l| !l.is_empty()).map(|l| std::iter::once("0".to_string()).chain(l.iter().map(txt)).collect()).unwrap_or_default() },
                cachee: nombre(&r["hidden"]) == Some(1),
                cle: if txt(&r["encryption"]) == "none" { Some(Secret::default()) } else { r["password"].as_str().filter(|k| !k.is_empty()).map(|k| Secret(k.into())) },
            }).collect(),
            Err(x) => e.avertissements.push(x),
        }
        for i in 0..e.radios.len() {
            if let Ok(v) = self.avec("xqnetwork/avaliable_channels", &[("wifiIndex", (i + 1).to_string())]) { e.radios[i].canaux = v["list"].as_array().into_iter().flatten().filter_map(|c| nombre(&c["c"])).filter(|c| *c > 0).map(|c| c as u32).collect(); }
        }
        match self.appel("misystem/devicelist") {
            Ok(v) => { e.clients = v["list"].as_array().into_iter().flatten().map(|c| Client {
                nom: txt(&c["name"]), mac: txt(&c["mac"]).to_uppercase(), ip: txt(&c["ip"][0]["ip"]),
                lien: match nombre(&c["type"]) { Some(0) => "Câble", Some(1) => "Wi-Fi 2.4", Some(2) => "Wi-Fi 5", _ => "" }.into(),
                actif: true, role: if nombre(&c["isap"]).unwrap_or(0) != 0 { Role::Repeteur } else { Role::Appareil }, ..Default::default() }).collect();
                // Chaque appareil donne l'adresse de la borne maillée par laquelle il passe.
                let bornes: Vec<String> = e.clients.iter().filter(|c| c.role == Role::Repeteur).map(|c| c.mac.clone()).collect();
                for b in bornes {
                    let l: Vec<String> = v["list"].as_array().into_iter().flatten().filter(|c| txt(&c["parent"]).eq_ignore_ascii_case(&b)).map(|c| txt(&c["mac"]).to_uppercase()).collect();
                    crate::equipements::relier(&mut e.clients, &b, &l);
                }
            }
            Err(x) => e.avertissements.push(x),
        }
        if let Ok(v) = self.appel("misystem/router_name") { e.infos.insert(1, ("Nom".into(), txt(&v["name"]))); }
        if let Ok(v) = self.appel("misystem/led") { e.voyants = nombre(&v["status"]).map(|s| s == 1); }
        if let Some(t) = nombre(&s["temperature"]).filter(|t| *t > 0) { e.infos.push(("Température".into(), format!("{t} °C"))); }
        // Le routeur demande à Xiaomi : sans Internet, on s'en passe.
        if let Ok(v) = self.appel("xqsystem/check_rom_update") { e.infos.push(("Mise à jour".into(), if nombre(&v["needUpdate"]) == Some(1) { format!("Version {} disponible", txt(&v["version"])) } else { "À jour".into() })); }
        if let Some(m) = self.appel("xqnetwork/mode").ok().and_then(|v| nombre(&v["mode"])) {
            e.principal = m == 0;
            e.infos.insert(2.min(e.infos.len()), ("Rôle".into(), if m == 0 { "Routeur principal" } else { "Réplique : la box principale gère Internet et les adresses" }.into()));
        }
        if e.principal { if let Err(x) = self.lire_principal(&mut e) { e.avertissements.push(x); } }
        Ok(e)
    }
}

impl Routeur for MiWifi {
    fn utilisateur(&mut self, nom: &str) { self.nom = nom.into(); }

    fn connecter(&mut self, mdp: &str) -> Res<()> { self.mdp = mdp.into(); self.login() }

    fn lire_etape(&mut self, _: usize, e: &mut Etat) -> Res<()> { *e = self.tout()?; Ok(()) }

    fn agir(&mut self, a: &Action) -> Res<String> {
        match a {
            Action::Redemarrer => { self.appel("xqsystem/reboot?client=web")?; Ok(tr("Redémarrage demandé", "Restart requested").into()) }
            Action::Canal(id, c) => { self.regler(id, &[("channel", c.unwrap_or(0).to_string())])?; Ok(tr("Canal changé", "Channel changed").into()) }
            Action::Radio(id, on) => { self.regler(id, &[("on", (*on as u8).to_string())])?; Ok(tr("Wi-Fi modifié", "Wi-Fi changed").into()) }
            Action::Reseau(ids, nom, cle) => {
                for id in ids {
                    let mut c = vec![("ssid", nom.clone())];
                    if let Some(k) = cle { c.push(("pwd", k.0.clone())); }
                    self.regler(id, &c)?;
                }
                Ok(tr("Wi-Fi modifié", "Wi-Fi changed").into())
            }
            Action::Cacher(id, oui) => { self.regler(id, &[("hidden", (*oui as u8).to_string())])?; Ok(tr("Wi-Fi modifié", "Wi-Fi changed").into()) }
            Action::Puissance(id, v) => { self.regler(id, &[("txpwr", v.clone())])?; Ok(tr("Wi-Fi modifié", "Wi-Fi changed").into()) }
            Action::Largeur(id, v) => { self.regler(id, &[("bandwidth", v.clone())])?; Ok(tr("Wi-Fi modifié", "Wi-Fi changed").into()) }
            Action::Voyants(on) => { self.avec("misystem/led", &[("on", (*on as u8).to_string())])?; Ok(tr("Voyants changés", "Lights changed").into()) }
            Action::NommerRouteur(n) => {
                // Le lieu (« Maison », « Bureau »…) part avec le nom : on garde l'actuel.
                let lieu = txt(&self.appel("misystem/router_name")?["locale"]);
                self.avec("misystem/set_router_name", &[("name", n.clone()), ("locale", lieu)])?;
                Ok(tr("Nom changé", "Name changed").into())
            }
            Action::Reveiller(mac) => { reveiller(mac)?; Ok(tr("Réveil envoyé", "Wake-up sent").into()) }
            _ => { self.agir_principal(a)?; Ok(tr("Changement appliqué", "Change applied").into()) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::essais::serveur;
    use std::sync::{Arc, Mutex};

    /// Faux Xiaomi : note chaque commande reçue. `mode` 0 : routeur principal.
    fn faux(mode: u8) -> (MiWifi, Arc<Mutex<Vec<String>>>) {
        let recu = Arc::new(Mutex::new(vec![]));
        let r = recu.clone();
        let port = serveur(move |methode, chemin, corps| {
            if chemin.ends_with("/web") { return (200, "key: 'k', deviceId = 'id'".into()); }
            let c = chemin.split("/api/").nth(1).unwrap_or("");
            let v = match c.split('?').next().unwrap() {
                "xqsystem/init_info" => serde_json::json!({"newEncryptMode": 0}),
                "xqsystem/login" => serde_json::json!({"code": 0, "token": "j"}),
                "xqnetwork/mode" => serde_json::json!({"code": 0, "mode": mode}),
                "misystem/led" if !c.contains('?') => serde_json::json!({"code": 0, "status": 1}),
                "misystem/router_name" => serde_json::json!({"code": 0, "name": "Mi", "locale": "Bureau"}),
                "xqnetwork/wifi_detail_all" => serde_json::json!({"code": 0, "info": [{"ssid": "A", "password": "motdepasse", "channel": "0", "txpwr": "max", "bandwidth": "0", "hidden": "0", "status": "1", "channelInfo": {"channel": 3, "bandList": ["20", "40"]}}, {"ssid": "A", "channel": "36", "txpwr": "mid", "bandwidth": "80", "status": "1", "channelInfo": {"channel": 36, "bandList": ["20", "40", "80"]}}]}),
                "xqnetwork/portforward" => serde_json::json!({"code": 0, "list": [{"name": "web", "proto": 1, "srcport": 8080, "destip": "192.168.31.5", "destport": 80}, {"name": "jeu", "proto": 3, "srcport": {"f": 100, "t": 110}, "destip": "192.168.31.6"}]}),
                "misystem/devicelist" => serde_json::json!({"code": 0, "list": [{"mac": "02:00:00:00:00:02", "name": "Étage", "isap": 8, "parent": ""}, {"mac": "02:00:00:00:00:03", "name": "pc", "isap": 0, "parent": "02:00:00:00:00:02"}]}),
                "xqnetwork/dmz" => serde_json::json!({"code": 0, "status": 1, "ip": "192.168.31.9"}),
                "xqsystem/upnp" => serde_json::json!({"code": 0, "status": 1}),
                "xqnetwork/macbind_info" => serde_json::json!({"code": 0, "list": [{"mac": "aa:bb:cc:dd:ee:01", "ip": "192.168.31.20"}]}),
                "xqnetwork/lan_dhcp" => serde_json::json!({"code": 0, "info": {"ignore": "0", "start": "5", "limit": "250", "lanIp": [{"ip": "192.168.31.1"}]}}),
                _ => { r.lock().unwrap().push(format!("{methode} {c} {corps}").trim().to_string()); serde_json::json!({"code": 0}) }
            };
            (200, v.to_string())
        });
        let mut m = MiWifi::new("x");
        m.base = format!("http://127.0.0.1:{port}/cgi-bin/luci");
        m.connecter("x").unwrap();
        (m, recu)
    }

    #[test]
    fn xiaomi_principal() {
        let (mut m, recu) = faux(0);
        let e = m.lire().unwrap();
        assert!(e.principal && e.avertissements.is_empty(), "{:?}", e.avertissements);
        assert_eq!((e.voyants, e.plage_dhcp.as_str(), e.reservations[0].mac.as_str()), (Some(true), "192.168.31.5 à 192.168.31.254", "AA:BB:CC:DD:EE:01"));
        assert_eq!(e.regles.iter().map(|r| (r.id.as_str(), r.dest.as_str())).collect::<Vec<_>>(), [("8080 TCP", "192.168.31.5:80"), ("100-110 TCP,UDP", "192.168.31.6:100-110")]);
        assert!(e.parefeu.is_some_and(|p| p.upnp && p.dmz.as_deref() == Some("192.168.31.9")));
        assert_eq!(e.clients.iter().map(|c| (c.role(), c.borne.as_str())).collect::<Vec<_>>(), [(Role::Repeteur, ""), (Role::Appareil, "02:00:00:00:00:02")]);
        assert!(e.radios[0].largeurs.is_empty() && e.radios[1].largeurs == ["0", "20", "40", "80"]);
        recu.lock().unwrap().clear();
        let n = |ext: &str, int: &str| Action::AjouterRegle(NouvelleRegle { nom: "n".into(), proto: "UDP".into(), ext: ext.into(), int: int.into(), ip: "192.168.31.7".into() });
        m.agir(&n("81", "82")).unwrap();
        m.agir(&n("90-95", "90-95")).unwrap();
        assert!(m.agir(&n("90-95", "80")).is_err());
        m.agir(&Action::SupprimerRegle("100-110 TCP,UDP".into())).unwrap();
        m.agir(&Action::Dmz(None)).unwrap();
        m.agir(&Action::Voyants(false)).unwrap();
        m.agir(&Action::Liberer("AA".into())).unwrap();
        assert_eq!(*recu.lock().unwrap(), ["POST xqnetwork/add_redirect name=n&proto=2&sport=81&ip=192.168.31.7&dport=82", "GET xqnetwork/redirect_apply", "POST xqnetwork/add_range_redirect name=n&proto=2&fport=90&tport=95&ip=192.168.31.7", "GET xqnetwork/redirect_apply",
            "POST xqnetwork/delete_redirect port=100", "GET xqnetwork/redirect_apply", "GET xqnetwork/dmz_off", "GET xqnetwork/dmz_reload", "GET misystem/led?on=0", "POST xqnetwork/mac_unbind mac=AA"]);
    }

    #[test]
    fn xiaomi_en_borne() {
        let (mut m, recu) = faux(2);
        let e = m.lire().unwrap();
        assert!(!e.principal && e.regles.is_empty() && e.parefeu.is_none());
        recu.lock().unwrap().clear();
        assert!(m.agir(&Action::Upnp(false)).is_err() && recu.lock().unwrap().is_empty());
        m.agir(&Action::Puissance("0".into(), "min".into())).unwrap();
        // Le reste de la radio part inchangé, et le mot de passe n'est pas dans l'adresse.
        assert_eq!(*recu.lock().unwrap(), ["POST xqnetwork/set_wifi ssid=A&pwd=motdepasse&channel=0&bandwidth=0&txpwr=min&hidden=0&on=1&wifiIndex=1"]);
    }

    #[test]
    fn page_de_login() {
        let p = "var a = {key: 'abc', iv: '12'}; var deviceId = 'aa:bb';";
        assert_eq!(extraire(p, "key").as_deref(), Some("abc"));
        assert_eq!(extraire(p, "deviceId").as_deref(), Some("aa:bb"));
    }
    #[test]
    fn un_reglage_garde_les_autres() {
        let r = serde_json::json!({"ssid": "Maison", "password": "cle", "encryption": "mixed-psk", "channel": "0", "channelInfo": {"channel": 6}, "hidden": "0", "status": "1"});
        let l = reglages(&r, &[("channel", "11".into())]);
        assert_eq!(l, [("ssid", "Maison"), ("pwd", "cle"), ("encryption", "mixed-psk"), ("channel", "11"), ("hidden", "0"), ("on", "1")].map(|(k, v)| (k, v.to_string())));
        // Le canal automatique reste automatique, même si la radio en occupe un.
        assert!(reglages(&r, &[]).contains(&("channel", "0".into())));
    }
    #[test]
    fn empreinte_connue() {
        // sha1("abc") = a9993e36…, vérifié en deux étapes.
        assert_eq!(empreinte("ab", "c", "", false), hexa(&sha1::Sha1::digest(b"a9993e364706816aba3e25717850c26c9cd0d89d")));
    }
}
