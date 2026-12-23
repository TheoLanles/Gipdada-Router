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
        // Page de réglage d'origine : elle montre les adresses et paramètres exacts de ce firmware.
        if chemin.starts_with("web/") { return self.http.get(&format!("{}/;stok={}/{chemin}", self.base, self.jeton)).call().map_err(|_| "page absente".to_string())?.into_string().map_err(|e| e.to_string()); }
        if ["/set", "reboot", "del", "add", "reset", "upgrade", "flash", "edit", "kick", "stop", "start", "apply", "turn", "disconnect", "remove", "clear", "down", "up_"].iter().any(|m| chemin.to_lowercase().contains(m)) { return Err("lecture seule".into()); }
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

/// Horloge « Paris » du routeur : même règle que celle du PC, ou lue telle quelle.
fn heure(t: &Value) -> Option<i64> {
    let n = |k: &str| nombre(&t[k]);
    let (a, m, j) = (n("year")?, n("month")?, n("day")?);
    // Jours depuis 1970 (l'année commence en mars : le 29 février tombe à la fin).
    let (a, m) = if m <= 2 { (a - 1, m + 9) } else { (a, m - 3) };
    let ere = a.div_euclid(400);
    let an = a - ere * 400;
    let jours = ere * 146_097 + an * 365 + an / 4 - an / 100 + (153 * m + 2) / 5 + j - 1 - 719_468;
    Some(jours * 86_400 + n("hour")? * 3600 + n("min")? * 60 + n("sec").unwrap_or(0))
}

/// Notes de version : le routeur les donne en HTML ou en texte.
fn notes(t: &str) -> String {
    let (mut s, mut dans) = (String::new(), false);
    for c in t.replace("<br>", "\n").replace("<br/>", "\n").replace("</p>", "\n").chars() { match c { '<' => dans = true, '>' if dans => dans = false, c if !dans => s.push(c), _ => {} } }
    s.trim().into()
}

#[cfg(not(test))]
const TOUR: std::time::Duration = std::time::Duration::from_secs(3);
#[cfg(test)]
const TOUR: std::time::Duration = std::time::Duration::from_millis(3);

impl MiWifi {
    /// Fichier que le routeur vient de préparer. L'adresse qu'il donne n'est suivie que si elle mène à lui.
    fn fichier(&self, adresse: &str) -> Res<Vec<u8>> {
        let hote = self.base.trim_start_matches("http://").split('/').next().unwrap_or("");
        let a = adresse.trim_start_matches("http:").trim_start_matches("//");
        let chemin = a.split_once('/').map(|x| x.1).filter(|c| !c.is_empty()).ok_or(tr("Le routeur n'a pas donné de fichier", "The router did not return a file"))?;
        let r = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(120)).redirects(0).build().get(&format!("http://{hote}/{chemin}")).call().map_err(|_| tr("Téléchargement impossible", "Download failed"))?;
        let mut b = vec![];
        std::io::Read::read_to_end(&mut std::io::Read::take(r.into_reader(), 60 << 20), &mut b).map_err(|e| e.to_string())?;
        if b.is_empty() { return Err(tr("Le routeur n'a pas donné de fichier", "The router did not return a file").into()); }
        Ok(b)
    }

    fn sauvegarder_pc(&mut self) -> Res<String> {
        let v = self.avec("misystem/c_backup", &[("keys", "mi_basic_info,mi_network_info,mi_wifi_info,mi_lan_info,mi_arn_info".into())])?;
        let o = self.fichier(&txt(&v["url"]))?;
        Ok(f!("Sauvegarde enregistrée : {}" => "Backup saved: {}", telecharger("xiaomi.tar.gz", &o)?))
    }

    fn journal_pc(&mut self) -> Res<String> {
        let v = self.appel("misystem/sys_log")?;
        let o = self.fichier(&txt(&v["path"]))?;
        Ok(f!("Journal enregistré : {}" => "Log saved: {}", telecharger("journal-xiaomi.tar.gz", &o)?))
    }

    /// None : le routeur n'a pas pu demander à Xiaomi, par exemple sans Internet.
    fn lire_maj(&mut self, version: String) -> Option<MajRouteur> {
        let v = self.appel("xqsystem/check_rom_update").ok()?;
        let neuve = nombre(&v["needUpdate"]) == Some(1);
        Some(MajRouteur { version, nouvelle: if neuve { txt(&v["version"]) } else { String::new() }, notes: if neuve { notes(&txt(&v["changeLog"])) } else { String::new() }, ..Default::default() })
    }

    fn installer_maj(&mut self, voulue: &str) -> Res<String> {
        let v = self.appel("xqsystem/check_rom_update")?;
        if nombre(&v["needUpdate"]) != Some(1) { return Ok(tr("Le routeur a déjà le logiciel le plus récent", "The router already has the latest software").into()); }
        if txt(&v["version"]) != voulue { return Err(tr("Xiaomi propose maintenant une autre version : actualise, puis réessaie", "Xiaomi now offers another version: refresh, then try again").into()); }
        self.appel("xqsystem/upgrade_rom")?;
        let fini = || f!("La version {voulue} s'installe : le routeur redémarre dans quelques minutes. Ne le débranche pas" => "Version {voulue} is being installed: the router restarts in a few minutes. Do not unplug it");
        let mut parti = false;
        for _ in 0..300 {
            std::thread::sleep(TOUR);
            // Il se tait pendant qu'il écrit son nouveau logiciel.
            let Ok(v) = self.appel("xqsystem/upgrade_status") else { if parti { return Ok(fini()); } continue };
            match nombre(&v["status"]).unwrap_or(0) {
                5 | 11 | 12 => { let _ = self.appel("xqsystem/flash_permission"); return Ok(fini()); }
                6 | 8 => return Err(tr("Téléchargement raté. Rien n'a été installé", "Download failed. Nothing was installed").into()),
                7 => return Err(tr("Pas assez de place sur le routeur. Rien n'a été installé", "Not enough space on the router. Nothing was installed").into()),
                9 => return Err(tr("Le fichier reçu est abîmé. Rien n'a été installé", "The received file is damaged. Nothing was installed").into()),
                10 => return Err(tr("Le routeur n'a pas réussi à installer cette version", "The router could not install this version").into()),
                0 => {}
                _ => parti = true,
            }
        }
        Err(tr("Le routeur n'a pas fini après 15 minutes : regarde sa page web", "The router has not finished after 15 minutes: check its web page").into())
    }

    /// Appareils refusés sur le Wi-Fi.
    fn lire_filtre(&mut self, e: &mut Etat) {
        let Ok(v) = self.avec("xqnetwork/wifi_macfilter_info", &[("model", "0".into())]) else { return };
        if nombre(&v["enable"]) != Some(1) || nombre(&v["model"]).unwrap_or(0) != 0 { return; }
        for m in v["macfilter"].as_array().into_iter().flatten() {
            let mac = txt(&m["mac"]).to_uppercase();
            match e.clients.iter_mut().find(|c| c.mac == mac) { Some(c) => c.bloque = true, None => e.clients.push(Client { nom: txt(&m["name"]), mac, bloque: true, ..Default::default() }) }
        }
    }

    fn filtrer(&mut self, mac: &str, bloquer: bool) -> Res<()> {
        let v = self.avec("xqnetwork/wifi_macfilter_info", &[("model", "0".into())])?;
        let actif = nombre(&v["enable"]) == Some(1);
        if actif && nombre(&v["model"]) == Some(1) { return Err(tr("Ce Wi-Fi a déjà une liste d'appareils autorisés : modifie-la sur la page web du routeur", "This Wi-Fi already has a list of allowed devices: change it on the router's web page").into()); }
        let l: Vec<String> = v["macfilter"].as_array().into_iter().flatten().map(|m| txt(&m["mac"]).to_uppercase()).collect();
        if !bloquer {
            if l.iter().any(|m| m == mac) { self.avec("xqnetwork/edit_device", &[("mac", mac.into()), ("model", "0".into()), ("option", "1".into())])?; }
            return Ok(());
        }
        // Allumer le filtre réveillerait aussi une vieille liste oubliée.
        if !actif && l.iter().any(|m| m != mac) { return Err(tr("Une ancienne liste d'appareils refusés existe mais n'est pas active : vérifie-la d'abord sur la page web du routeur", "An old list of blocked devices exists but is not active: check it on the router's web page first").into()); }
        if !l.iter().any(|m| m == mac) { self.avec("xqnetwork/edit_device", &[("mac", mac.into()), ("model", "0".into()), ("option", "0".into())])?; }
        if !actif { self.poster("xqnetwork/set_wifi_macfilter", &[("model", "0".into()), ("enable", "1".into())])?; }
        Ok(())
    }

    /// Prises : ce firmware ne dit que « branché » ou non.
    fn les_prises(&mut self) -> Res<Vec<Prise>> {
        let v = self.appel("xqnetwork/lan_info")?;
        Ok(v["linkList"].as_array().into_iter().flatten().enumerate().map(|(i, x)| Prise { nom: format!("Port {}", i + 1), branchee: nombre(x) == Some(1), ..Default::default() }).collect())
    }

    /// Ce qu'il dit de plus, et ses réglages simples. Tout est facultatif.
    fn lire_plus(&mut self, e: &mut Etat, s: &Value) {
        let mut l = vec![Reglage::new("sauvegarde_pc", Valeur::Bouton), Reglage::new("journal_pc", Valeur::Bouton)];
        if let Ok(v) = self.appel("xqsystem/country_code") {
            let codes: Vec<String> = v["list"].as_array().into_iter().flatten().map(|c| txt(&c["code"])).collect();
            if codes.len() > 1 { l.push(Reglage::new("pays", Valeur::Choix(txt(&v["current"]), codes))); }
        }
        if e.principal {
            if let Ok(v) = self.appel("misystem/qos_info") {
                let on = nombre(&v["status"]["on"]) == Some(1);
                // Sans débit mesuré, le partage n'a rien à partager : la page web du routeur le mesure d'abord.
                if on || nombre(&v["band"]["download"]).unwrap_or(0) > 0 {
                    l.push(Reglage::new("qos", Valeur::Oui(on)));
                    let m = txt(&v["status"]["mode"]);
                    if on && ["3", "4", "5", "6"].contains(&m.as_str()) { l.push(Reglage::new("qos_mode", Valeur::Choix(m, ["3", "4", "5", "6"].map(String::from).into()))); }
                }
            }
        }
        e.reglages = l;
        if let Some(t) = self.appel("misystem/sys_time").ok().and_then(|v| heure(&v["time"])) { e.decalage = Some((t - heure_locale()) / 60); }
        e.prises = self.les_prises().unwrap_or_default();
        self.lire_filtre(e);
        let mut note = |n: &str, v: String| if !v.is_empty() && v != "null" { e.plus.push((n.into(), v)); };
        note("Processeur", match nombre(&s["cpu"]["core"]) { Some(n) => format!("{n} × {}", txt(&s["cpu"]["hz"])), None => String::new() });
        if let Some(c) = s["cpu"]["load"].as_f64() { note("Charge du processeur", format!("{:.0} %", c * 100.0)); }
        note("Mémoire", [txt(&s["mem"]["total"]), txt(&s["mem"]["type"]), txt(&s["mem"]["hz"])].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "));
        note("Canal des mises à jour", txt(&s["hardware"]["channel"]));
        let mo = |v: &Value| nombre(v).filter(|n| *n > 0).map_or(String::new(), |n| format!("{} Mo", n >> 20));
        note("Reçu d'Internet", mo(&s["wan"]["download"]));
        note("Envoyé à Internet", mo(&s["wan"]["upload"]));
        if let Ok(v) = self.appel("xqnetwork/lan_info") {
            let i = &v["info"];
            for (n, k) in [("Passerelle", "gateWay"), ("Serveurs DNS", "dnsAddrs"), ("Deuxième serveur DNS", "dnsAddrs1")] { note(n, txt(&i[k])); }
            note("Adresse IPv4", i["ipv4"].as_array().into_iter().flatten().map(|a| format!("{} / {}", txt(&a["ip"]), txt(&a["mask"]))).collect::<Vec<_>>().join("\n"));
            note("Adresse IPv6", i["ipv6"].as_array().into_iter().flatten().map(|a| txt(&a["ip"]).to_lowercase()).collect::<Vec<_>>().join("\n"));
            if let Some(n) = nombre(&i["uptime"]).filter(|n| *n > 0) { note("Réseau relié depuis", duree(n)); }
        }
        for a in s["dev"].as_array().into_iter().flatten() {
            let mac = txt(&a["mac"]).to_uppercase();
            let Some(c) = e.clients.iter_mut().find(|c| c.mac == mac) else { continue };
            if let Some(n) = nombre(&a["online"]).filter(|n| *n > 0) { c.ajouter("Connecté depuis", duree(n)); }
            for (n, k) in [("Reçu", "download"), ("Envoyé", "upload")] { let t = mo(&a[k]); if !t.is_empty() { c.ajouter(n, t); } }
        }
    }

    fn regler_simple(&mut self, id: &str, v: &Valeur) -> Res<String> {
        match (id, v) {
            ("sauvegarde_pc", _) => return self.sauvegarder_pc(),
            ("journal_pc", _) => return self.journal_pc(),
            ("pays", Valeur::Choix(p, _)) if p.len() == 2 => { self.poster("xqsystem/set_country_code", &[("country", p.clone())])?; }
            ("qos", Valeur::Oui(on)) => { self.avec("misystem/qos_switch", &[("on", (*on as u8).to_string())])?; }
            ("qos_mode", Valeur::Choix(m, _)) if ["3", "4", "5", "6"].contains(&m.as_str()) => { self.avec("misystem/qos_mode", &[("mode", m.clone())])?; }
            _ => return Err(tr("Non disponible sur cet appareil", "Not available on this device").into()),
        }
        Ok(tr("Changement appliqué", "Change applied").into())
    }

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
            Action::Plage(a, b) => {
                let i = self.appel("xqnetwork/lan_dhcp")?["info"].clone();
                if let Some(x) = verifier_plage(a, b, &txt(&i["lanIp"][0]["ip"])) { return Err(x.into()); }
                let fin = |x: &str| x.rsplit('.').next().unwrap_or("").to_string();
                // Il compte le bail en minutes, et veut tout en même temps.
                let bail = nombre(&i["leasetimeNum"]).unwrap_or(12) * match txt(&i["leasetimeUnit"]).as_str() { "m" => 1, "d" => 1440, _ => 60 };
                self.poster("xqnetwork/set_lan_dhcp", &[("start", fin(a)), ("end", fin(b)), ("leasetime", format!("{bail}m")), ("ignore", "0".into())])?;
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
        let version = txt(&s["hardware"]["version"]);
        let m = self.lire_maj(version.clone());
        if let Some(m) = &m { e.infos.push(("Mise à jour".into(), if m.nouvelle.is_empty() { "À jour".into() } else { format!("Version {} disponible", m.nouvelle) })); }
        e.maj = Some(m.unwrap_or(MajRouteur { version, ..Default::default() }));
        if let Some(m) = self.appel("xqnetwork/mode").ok().and_then(|v| nombre(&v["mode"])) {
            e.principal = m == 0;
            e.infos.insert(2.min(e.infos.len()), ("Rôle".into(), if m == 0 { "Routeur principal" } else { "Réplique : la box principale gère Internet et les adresses" }.into()));
        }
        if e.principal { if let Err(x) = self.lire_principal(&mut e) { e.avertissements.push(x); } }
        self.lire_plus(&mut e, &s);
        Ok(e)
    }
}

impl Routeur for MiWifi {
    fn utilisateur(&mut self, nom: &str) { self.nom = nom.into(); }

    fn connecter(&mut self, mdp: &str) -> Res<()> { self.mdp = mdp.into(); self.login() }

    fn lire_etape(&mut self, _: usize, e: &mut Etat) -> Res<()> { *e = self.tout()?; Ok(()) }
    fn lire_prises(&mut self) -> Res<Vec<Prise>> { self.les_prises() }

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
            Action::ChercherMaj => {
                let v = txt(&self.appel("misystem/status")?["hardware"]["version"]);
                let Some(m) = self.lire_maj(v) else { return Err(tr("Xiaomi ne répond pas : le routeur a-t-il Internet ?", "Xiaomi does not answer: does the router have Internet?").into()) };
                Ok(if m.nouvelle.is_empty() { tr("Le routeur a déjà le logiciel le plus récent", "The router already has the latest software").into() } else { f!("La version {} est disponible" => "Version {} is available", m.nouvelle) })
            }
            Action::MettreAJour(v) => self.installer_maj(v),
            Action::Regler(id, v) => self.regler_simple(id, v),
            Action::Bloquer(mac, oui) => { self.filtrer(mac, *oui)?; Ok(tr("Changement appliqué", "Change applied").into()) }
            Action::Fuseau(_, regle) => { self.poster("misystem/set_sys_time", &[("timezone", regle.clone())])?; Ok(tr("Fuseau horaire changé", "Time zone changed").into()) }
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
            if chemin == "/backup/a.tar.gz" { return (200, "contenu".into()); }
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
                "xqsystem/check_rom_update" => serde_json::json!({"code": 0, "needUpdate": 1, "version": "3.1.0", "changeLog": "Sécurité<br>Wi-Fi <b>plus</b> stable"}),
                "xqsystem/upgrade_status" => { let n = r.lock().unwrap().iter().filter(|x: &&String| x.contains("upgrade_status")).count(); r.lock().unwrap().push("upgrade_status".into()); serde_json::json!({"code": 0, "status": if n < 2 { 3 } else { 12 }}) }
                "misystem/sys_time" => serde_json::json!({"code": 0, "time": {"year": 2026, "month": 12, "day": 23, "hour": 18, "min": 14, "sec": 59}}),
                "xqnetwork/wifi_macfilter_info" => serde_json::json!({"code": 0, "enable": 0, "model": 0, "macfilter": []}),
                "xqsystem/country_code" => serde_json::json!({"code": 0, "current": "FR", "list": [{"code": "FR"}, {"code": "DE"}]}),
                "xqnetwork/lan_info" => serde_json::json!({"code": 0, "linkList": [1, 0], "info": {"gateWay": "192.168.31.254"}}),
                "misystem/c_backup" => serde_json::json!({"code": 0, "url": "192.168.31.1/backup/a.tar.gz"}),
                "xqnetwork/lan_dhcp" => serde_json::json!({"code": 0, "info": {"leasetimeNum": "12", "leasetimeUnit": "h", "ignore": "0", "start": "5", "limit": "250", "lanIp": [{"ip": "192.168.31.1"}]}}),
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
    fn mise_a_jour_filtre_et_plage() {
        let (mut m, recu) = faux(0);
        let e = m.lire().unwrap();
        let j = e.maj.unwrap();
        assert_eq!((j.nouvelle.as_str(), j.notes.as_str()), ("3.1.0", "Sécurité\nWi-Fi plus stable"));
        assert_eq!((e.prises.iter().map(|p| p.branchee).collect::<Vec<_>>(), e.reglages.len()), (vec![true, false], 3));
        recu.lock().unwrap().clear();
        assert!(m.agir(&Action::MettreAJour("3.0.9".into())).is_err() && recu.lock().unwrap().is_empty());
        assert!(m.agir(&Action::MettreAJour("3.1.0".into())).unwrap().contains("3.1.0"));
        assert_eq!(*recu.lock().unwrap(), ["GET xqsystem/upgrade_rom", "upgrade_status", "upgrade_status", "upgrade_status", "GET xqsystem/flash_permission"]);
        recu.lock().unwrap().clear();
        m.agir(&Action::Bloquer("AA:BB:CC:DD:EE:01".into(), true)).unwrap();
        m.agir(&Action::Bloquer("AA:BB:CC:DD:EE:01".into(), false)).unwrap();
        m.agir(&Action::Plage("192.168.31.20".into(), "192.168.31.90".into())).unwrap();
        assert!(m.agir(&Action::Plage("192.168.31.90".into(), "192.168.31.20".into())).is_err());
        m.agir(&Action::Regler("pays".into(), Valeur::Choix("DE".into(), vec![]))).unwrap();
        assert_eq!(*recu.lock().unwrap(), ["GET xqnetwork/edit_device?mac=AA%3ABB%3ACC%3ADD%3AEE%3A01&model=0&option=0", "POST xqnetwork/set_wifi_macfilter model=0&enable=1", "POST xqnetwork/set_lan_dhcp start=20&end=90&leasetime=720m&ignore=0", "POST xqsystem/set_country_code country=DE"]);
        // L'adresse donnée par le routeur n'est jamais suivie ailleurs que chez lui.
        assert_eq!(m.fichier("//exemple.com/backup/a.tar.gz").unwrap(), b"contenu");
        assert_eq!(heure(&serde_json::json!({"year": 2024, "month": 2, "day": 29, "hour": 1, "min": 0, "sec": 0})), Some(1_709_168_400));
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
