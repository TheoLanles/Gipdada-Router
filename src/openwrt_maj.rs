//! OpenWrt : mise à jour du logiciel, sauvegarde sur ce PC, réglages simples et informations complètes.
//! La mise à jour passe par le service officiel d'OpenWrt, comme dans LuCI : il fabrique un logiciel avec les mêmes paquets que ce routeur.
use super::*;
use std::time::Instant;

pub const SERVICE: &str = "https://sysupgrade.openwrt.org";
const FICHIER: &str = "/tmp/firmware.bin";
const LIMITE: u64 = 200 << 20;
#[cfg(not(test))]
const TOUR: Duration = Duration::from_secs(5);
#[cfg(test)]
const TOUR: Duration = Duration::from_millis(5);

/// « 24.10.8 » → (24, 10, 8). None pour une version de développement.
fn version(v: &str) -> Option<(u32, u32, u32)> {
    let l: Vec<u32> = v.split('.').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    let [a, b, c] = l[..] else { return None };
    Some((a, b, c))
}

/// (plus récente de la même famille, plus récente d'une famille suivante)
fn plus_recentes(ici: &str, l: &[String]) -> Option<(String, String)> {
    let i = version(ici)?;
    let mieux = |garder: &dyn Fn((u32, u32, u32)) -> bool| l.iter().filter_map(|v| Some((version(v)?, v))).filter(|v| garder(v.0)).max().map_or(String::new(), |v| v.1.clone());
    Some((mieux(&|v| (v.0, v.1) == (i.0, i.1) && v > i), mieux(&|v| (v.0, v.1) > (i.0, i.1))))
}

/// Paquets choisis, d'après la liste d'opkg : sans ceux venus seulement avec un autre, et sans le numéro de version collé au nom des bibliothèques.
fn paquets_opkg(t: &str) -> Vec<String> {
    t.split("\n\n").filter_map(|b| {
        let v = |k: &str| b.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(": ")).map(str::trim);
        if v("Auto-Installed") == Some("yes") || !v("Status")?.ends_with(" installed") { return None; }
        let n = v("Package")?;
        Some(v("ABIVersion").and_then(|a| n.strip_suffix(a)).unwrap_or(n).to_string())
    }).collect()
}

fn hexa(b: &[u8]) -> String { hex(&<sha2::Sha256 as sha2::Digest>::digest(b)) }

/// Un logiciel pèse des dizaines de Mo : ces échanges ont droit à plusieurs minutes.
fn patient() -> ureq::Agent { ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout(Duration::from_secs(600)).redirects(3).build() }

fn octets(r: ureq::Response) -> Res<Vec<u8>> {
    let mut b = vec![];
    std::io::Read::read_to_end(&mut std::io::Read::take(r.into_reader(), LIMITE), &mut b).map_err(|e| f!("Téléchargement interrompu : {e}" => "Download interrupted: {e}"))?;
    Ok(b)
}

impl OpenWrt {
    fn page(&self, nom: &str) -> String { format!("{}/cgi-bin/{nom}", self.url.trim_end_matches("/ubus")) }

    /// Version installée, et ce que l'app a trouvé depuis son lancement.
    pub(super) fn etat_maj(&self, version: String) -> MajRouteur {
        let t = &self.maj;
        if t.version == version { t.clone() } else { MajRouteur { version, ..Default::default() } }
    }

    pub(super) fn chercher_maj(&mut self) -> Res<String> {
        let ici = txt(&self.appel("system", "board", json!({}))?["release"]["version"]);
        let v: Value = patient().get(&format!("{}/json/v1/latest.json", self.asu)).call().map_err(|e| f!("Service de mise à jour d'OpenWrt injoignable : {e}" => "OpenWrt update service unreachable: {e}"))?.into_json().map_err(|e| e.to_string())?;
        let (nouvelle, autre) = plus_recentes(&ici, &liste(&v["latest"])).ok_or(tr("Version de développement : elle se met à jour depuis LuCI", "Development version: update it from LuCI"))?;
        self.maj = MajRouteur { version: ici, nouvelle: nouvelle.clone(), autre, ..Default::default() };
        Ok(if nouvelle.is_empty() { tr("OpenWrt est à jour", "OpenWrt is up to date").into() } else { f!("OpenWrt {nouvelle} est disponible" => "OpenWrt {nouvelle} is available") })
    }

    fn paquets(&mut self) -> Res<Vec<String>> {
        let mut l: Vec<String> = match self.appel("rpc-sys", "packagelist", json!({})) {
            Ok(v) => v["packages"].as_object().into_iter().flatten().map(|x| x.0.clone()).collect(),
            Err(_) => ["/usr/libexec/package-manager-call", "/usr/libexec/opkg-call"].iter().find_map(|c| Some(paquets_opkg(&txt(&self.appel("file", "exec", json!({"command": c, "params": ["list-installed"]})).ok()?["stdout"]))).filter(|l| !l.is_empty())).unwrap_or_default(),
        };
        l.sort();
        // Sans cette liste, le nouveau logiciel perdrait les paquets ajoutés, parfois ceux du Wi-Fi.
        if l.len() < 10 { return Err(tr("Liste des paquets illisible : installe « luci-app-attendedsysupgrade » dans LuCI, puis réessaie", "Package list unreadable: install \"luci-app-attendedsysupgrade\" in LuCI, then try again").into()); }
        Ok(l)
    }

    /// Demande le logiciel, attend qu'il soit fabriqué, et renvoie son contenu vérifié avec son empreinte.
    fn fabriquer(&self, http: &ureq::Agent, b: &Value, version: &str, paquets: &[String]) -> Res<(Vec<u8>, String)> {
        let demande = json!({"client": "gipdada-router", "profile": b["board_name"], "target": b["release"]["target"], "version": version, "packages": paquets, "diff_packages": true, "filesystem": b["rootfs_type"]});
        let debut = Instant::now();
        let mut numero = String::new();
        let v = loop {
            let r = if numero.is_empty() { http.post(&format!("{}/api/v1/build", self.asu)).send_json(demande.clone()) } else { http.get(&format!("{}/api/v1/build/{numero}", self.asu)).call() };
            let r = match r { Ok(r) | Err(ureq::Error::Status(_, r)) => r, Err(e) => return Err(f!("Service de mise à jour d'OpenWrt injoignable : {e}" => "OpenWrt update service unreachable: {e}")) };
            let code = r.status();
            let v: Value = r.into_json().unwrap_or_default();
            match code {
                200 => break v,
                202 if debut.elapsed() < Duration::from_secs(900) => { if let Some(n) = v["request_hash"].as_str() { numero = n.into(); } sleep(TOUR); }
                202 => return Err(tr("Le service d'OpenWrt est trop chargé : réessaie plus tard", "The OpenWrt service is too busy: try again later").into()),
                _ => return Err(f!("Le service d'OpenWrt n'a pas pu fabriquer ce logiciel ({}). Rien n'a été changé" => "The OpenWrt service could not build this software ({}). Nothing was changed", [txt(&v["detail"]), code.to_string()].into_iter().find(|x| !x.is_empty() && x != "null").unwrap_or_default())),
            }
        };
        let image = v["images"].as_array().into_iter().flatten().filter(|i| i["type"] == "sysupgrade").find(|i| b["rootfs_type"].is_null() || i["filesystem"].is_null() || i["filesystem"] == b["rootfs_type"]).ok_or(tr("Aucun logiciel d'installation pour ce modèle", "No installable software for this model"))?;
        let (nom, attendue) = (txt(&image["name"]), txt(&image["sha256"]).to_lowercase());
        let o = octets(http.get(&format!("{}/store/{}/{nom}", self.asu, txt(&v["bin_dir"]))).call().map_err(|e| f!("Téléchargement impossible : {e}" => "Download failed: {e}"))?)?;
        if attendue.len() != 64 || hexa(&o) != attendue { return Err(tr("Le fichier téléchargé est abîmé. Rien n'a été changé", "The downloaded file is damaged. Nothing was changed").into()); }
        Ok((o, attendue))
    }

    pub(super) fn installer_maj(&mut self, voulue: &str) -> Res<String> {
        let b = self.appel("system", "board", json!({}))?;
        let ici = txt(&b["release"]["version"]);
        if plus_recentes(&ici, &[voulue.to_string()]).is_none_or(|v| v.0 != voulue) { return Err(tr("Cette version ne s'installe pas depuis l'app", "This version cannot be installed from the app").into()); }
        let paquets = self.paquets()?;
        let http = patient();
        let (image, empreinte) = self.fabriquer(&http, &b, voulue, &paquets)?;
        let i = self.appel("system", "info", json!({}))?;
        if nombre(&i["tmp"]["avail"]).is_some_and(|k| (k as u64) << 10 < image.len() as u64 + (4 << 20)) { return Err(tr("Pas assez de mémoire libre sur le routeur : redémarre-le, puis réessaie", "Not enough free memory on the router: restart it, then try again").into()); }

        const BORD: &str = "----gipdada-router-8f3a1c";
        let mut corps = vec![];
        for (k, v) in [("sessionid", self.session.as_str()), ("filename", FICHIER), ("filemode", "0600")] { corps.extend(format!("--{BORD}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").bytes()); }
        corps.extend(format!("--{BORD}\r\nContent-Disposition: form-data; name=\"filedata\"; filename=\"firmware.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n").bytes());
        corps.extend(&image);
        corps.extend(format!("\r\n--{BORD}--\r\n").bytes());
        let r: Value = http.post(&self.page("cgi-upload")).set("Content-Type", &format!("multipart/form-data; boundary={BORD}")).send_bytes(&corps)
            .map_err(|e| f!("Envoi vers le routeur impossible : {e}" => "Upload to the router failed: {e}"))?.into_json().map_err(|e| e.to_string())?;
        if txt(&r["sha256sum"]).to_lowercase() != empreinte { return Err(tr("Le fichier est arrivé abîmé sur le routeur. Rien n'a été installé", "The file arrived damaged on the router. Nothing was installed").into()); }
        // Le routeur vérifie lui-même que ce logiciel est fait pour lui.
        let t = self.appel("system", "validate_firmware_image", json!({"path": FICHIER}))?;
        if t["valid"] != true || t["allow_backup"] == false { return Err(tr("Le routeur refuse ce logiciel, ou ne pourrait pas garder ses réglages. Rien n'a été installé", "The router rejects this software, or could not keep its settings. Nothing was installed").into()); }
        // À partir d'ici, il s'éteint pendant qu'il répond : un silence est normal, un refus ne l'est pas.
        match self.ubus(&self.session, "file", "exec", &json!({"command": "/sbin/sysupgrade", "params": [FICHIER]})) {
            Ok((6, _)) => match self.ubus(&self.session, "rpc-sys", "upgrade_start", &json!({"keep": true})) { Ok((6 | 3 | 4, _)) => return Err(tr("Le routeur n'autorise pas l'installation depuis l'app : fais-la dans LuCI", "The router does not allow installing from the app: do it in LuCI").into()), _ => {} },
            Ok((0, v)) if nombre(&v["code"]).unwrap_or(0) != 0 => return Err(f!("Installation refusée : {}" => "Installation refused: {}", txt(&v["stderr"]).trim())),
            _ => {}
        }
        Ok(f!("OpenWrt {voulue} s'installe : le routeur redémarre d'ici quelques minutes. Ne le débranche pas" => "OpenWrt {voulue} is being installed: the router restarts within a few minutes. Do not unplug it"))
    }

    pub(super) fn sauvegarder_pc(&mut self) -> Res<String> {
        // Rouvre la session si elle a expiré.
        let nom = txt(&self.appel("system", "board", json!({}))?["hostname"]);
        let r = patient().post(&self.page("cgi-backup")).send_form(&[("sessionid", &self.session)]).map_err(|e| f!("Sauvegarde impossible : {e}" => "Backup failed: {e}"))?;
        let o = octets(r)?;
        if !o.starts_with(&[0x1f, 0x8b]) { return Err(tr("Le routeur n'a pas donné de sauvegarde", "The router did not return a backup").into()); }
        Ok(f!("Sauvegarde enregistrée : {}" => "Backup saved: {}", telecharger(&format!("{}.tar.gz", if nom.is_empty() { "openwrt" } else { &nom }), &o)?))
    }

    /// Ce que l'app sait régler en plus, et tout ce que le routeur dit de lui.
    pub(super) fn lire_reglages(&mut self, e: &mut Etat, info: &Value, board: &Value, wireless: &Value) {
        let mut l = vec![Reglage::new("sauvegarde_pc", Valeur::Bouton)];
        let sae = self.appel("luci", "getFeatures", json!({})).is_ok_and(|v| v["hostapd"]["sae"] == true);
        for (s, w) in sections(wireless, "wifi-iface").into_iter().filter(|(_, w)| w["mode"] == "ap" && w["disabled"] != "1") {
            let b = e.radios.iter().find(|r| w["device"] == r.id.as_str()).map(|r| r.bande.replace("GHz", " GHz").replace('.', ",")).unwrap_or_default();
            let c = txt(&w["encryption"]);
            let mut modes = vec!["psk2".to_string()];
            if sae { modes.extend(["sae-mixed", "sae"].map(String::from)); }
            // Un réseau ouvert ou d'entreprise ne se change pas d'ici : il n'a pas la même clé.
            if ["psk", "psk2", "psk-mixed", "sae", "sae-mixed"].contains(&c.split('+').next().unwrap_or("")) && modes.len() > 1 {
                if !modes.contains(&c) { modes.insert(0, c.clone()); }
                l.push(Reglage::new(format!("chiffrement:{s}"), Valeur::Choix(c, modes)).sur(&b));
            }
            l.push(Reglage::new(format!("isolation:{s}"), Valeur::Oui(w["isolate"] == "1")).sur(&b));
            l.push(Reglage::new(format!("itinerance:{s}"), Valeur::Oui(w["ieee80211k"] == "1" && w["bss_transition"] == "1")).sur(&b));
        }
        if e.principal {
            if let Ok(c) = self.config("firewall") { if let Some((_, d)) = sections(&c, "defaults").first() { l.push(Reglage::new("acceleration", Valeur::Oui(d["flow_offloading"] == "1"))); } }
            if let Ok(c) = self.config("dhcp") { if let Some((_, d)) = sections(&c, "dnsmasq").first() {
                // Une règle par domaine (« /maison/192.168.1.5 ») n'est pas un serveur : dans ce cas on n'y touche pas.
                let s = liste(&d["server"]);
                if s.iter().all(|x| x.parse::<std::net::IpAddr>().is_ok()) { l.push(Reglage::new("dns", Valeur::Texte(s.join(" ")))); }
            } }
        }
        if let Ok(c) = self.config("system") { if let Some(n) = c.get("ntp") { l.push(Reglage::new("ntp", Valeur::Oui(n["enabled"] != "0"))); } }
        e.reglages = l;

        let mut note = |n: &str, v: String| if !v.is_empty() { e.plus.push((n.into(), v)); };
        let r = &board["release"];
        note("Noyau", txt(&board["kernel"]));
        note("Processeur", txt(&board["system"]));
        note("Matériel", txt(&board["board_name"]));
        note("Plateforme", txt(&r["target"]));
        if let Some(d) = nombre(&r["builddate"]) { note("Logiciel construit le", jour(d)); }
        let c: Vec<String> = info["load"].as_array().into_iter().flatten().filter_map(|x| x.as_f64()).map(|x| format!("{:.2}", x / 65536.0)).collect();
        note("Charge sur 1, 5 et 15 min", c.join(" / "));
        let mo = |a: &Value, b: &Value| match (nombre(a), nombre(b)) { (Some(a), Some(b)) if b > 0 => format!("{} / {} Mo", a >> 10, b >> 10), _ => String::new() };
        note("Mémoire temporaire libre", mo(&info["tmp"]["avail"], &info["tmp"]["total"]));
        note("Mémoire d'échange libre", mo(&info["swap"]["free"], &info["swap"]["total"]));
        if let Ok(v) = self.appel("file", "read", json!({"path": "/proc/sys/net/netfilter/nf_conntrack_count"})) { note("Connexions en cours", txt(&v["data"]).trim().into()); }
        if let Ok(d) = self.appel("network.interface", "dump", json!({})) {
            for i in d["interface"].as_array().into_iter().flatten().filter(|i| i["up"] == true && i["interface"] != "loopback") {
                let n = txt(&i["interface"]);
                let mut ligne = |k: &str, v: String| note(&format!("{n}, {k}"), v);
                ligne("adresse", ["ipv4-address", "ipv6-address"].iter().flat_map(|k| i[*k].as_array().into_iter().flatten()).map(|a| format!("{}/{}", txt(&a["address"]), txt(&a["mask"]))).collect::<Vec<_>>().join("\n"));
                ligne("passerelle", i["route"].as_array().into_iter().flatten().filter(|r| r["mask"] == 0).map(|r| txt(&r["nexthop"])).collect::<Vec<_>>().join("\n"));
                ligne("DNS", liste(&i["dns-server"]).join("\n"));
                ligne("protocole", txt(&i["proto"]));
                if let Some(s) = nombre(&i["uptime"]) { ligne("depuis", duree(s)); }
            }
        }
        for (id, w) in sections(wireless, "wifi-device") { if let Some(p) = w["country"].as_str() { note(&format!("{id}, pays"), p.into()); } }
    }

    pub(super) fn regler(&mut self, id: &str, v: &Valeur) -> Res<()> {
        let (nom, cible) = id.split_once(':').unwrap_or((id, ""));
        let un = |on: bool| if on { "1" } else { "0" };
        let regler = |s: &str, v: Value| vec![("set", json!({"section": s, "values": v}))];
        let premiere = |c: &Value, genre: &str| sections(c, genre).first().map(|s| s.0.clone()).ok_or(tr("Réglage introuvable", "Setting not found").to_string());
        match (nom, v) {
            ("chiffrement", Valeur::Choix(m, _)) if ["psk2", "sae-mixed", "sae"].contains(&m.as_str()) => self.modifier("wireless", regler(cible, json!({"encryption": m}))),
            ("isolation", Valeur::Oui(on)) => self.modifier("wireless", regler(cible, json!({"isolate": un(*on)}))),
            ("itinerance", Valeur::Oui(on)) => self.modifier("wireless", regler(cible, json!({"ieee80211k": un(*on), "bss_transition": un(*on)}))),
            ("acceleration", Valeur::Oui(on)) => { self.principal()?; let c = self.config("firewall")?; let s = premiere(&c, "defaults")?; self.modifier("firewall", regler(&s, json!({"flow_offloading": un(*on)}))) }
            ("dns", Valeur::Texte(t)) => {
                self.principal()?;
                let l: Vec<&str> = t.split([' ', ',']).filter(|x| !x.is_empty()).collect();
                if l.iter().any(|x| x.parse::<std::net::IpAddr>().is_err()) { return Err(tr("Écris des adresses IP, par exemple 9.9.9.9 1.1.1.1", "Type IP addresses, for example 9.9.9.9 1.1.1.1").into()); }
                let c = self.config("dhcp")?;
                let s = premiere(&c, "dnsmasq")?;
                // Avec ses propres serveurs, il ne doit plus écouter ceux du fournisseur d'accès.
                if l.is_empty() {
                    let e = ["server", "noresolv"].iter().filter(|o| !c[&s][**o].is_null()).map(|o| ("delete", json!({"section": s, "option": o}))).collect::<Vec<_>>();
                    if e.is_empty() { Ok(()) } else { self.modifier("dhcp", e) }
                } else { self.modifier("dhcp", regler(&s, json!({"server": l, "noresolv": "1"}))) }
            }
            ("ntp", Valeur::Oui(on)) => { self.modifier("system", regler("ntp", json!({"enabled": un(*on)})))?; self.appel("rc", "init", json!({"name": "sysntpd", "action": if *on { "restart" } else { "stop" }})).map(|_| ()) }
            _ => Err(tr("Non disponible sur cet appareil", "Not available on this device").into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modele::essais::serveur;
    use std::sync::{Arc, Mutex};

    #[test]
    fn versions_et_paquets() {
        let l = ["25.12.7".to_string(), "24.10.8".into(), "25.12.0-rc5".into()];
        assert_eq!(plus_recentes("24.10.7", &l), Some(("24.10.8".into(), "25.12.7".into())));
        assert_eq!(plus_recentes("24.10.8", &l), Some((String::new(), "25.12.7".into())));
        assert_eq!(plus_recentes("25.12.7", &l), Some((String::new(), String::new())));
        assert_eq!(plus_recentes("SNAPSHOT", &l), None);
        let t = "Package: luci\nVersion: 1\nStatus: install user installed\n\nPackage: libubox20240329\nABIVersion: 20240329\nStatus: install user installed\n\nPackage: libx\nStatus: install ok installed\nAuto-Installed: yes\n\nPackage: vieux\nStatus: deinstall ok not-installed\n";
        assert_eq!(paquets_opkg(t), ["luci", "libubox"]);
    }

    /// Faux routeur et faux service d'OpenWrt ensemble. `abime` : ce qui ne va pas.
    fn installer(abime: &'static str) -> (Res<String>, Vec<String>, Vec<String>) {
        let image = b"un logiciel tout neuf";
        let (vus, demandes) = (Arc::new(Mutex::new(vec![])), Arc::new(Mutex::new(vec![])));
        let (v2, d2) = (vus.clone(), demandes.clone());
        let mut tours = 0;
        let asu = serveur(move |v, c, corps| {
            let c = c.trim_end_matches('/');
            d2.lock().unwrap().push(format!("{v} {c} {corps}").trim().to_string());
            match c {
                "/json/v1/latest.json" => (200, r#"{"latest":["25.12.7","24.10.8"]}"#.into()),
                "/api/v1/build" => if abime == "demande" { (400, r#"{"detail":"Unsupported profile"}"#.into()) } else { (202, r#"{"request_hash":"abc"}"#.into()) },
                "/api/v1/build/abc" => { tours += 1; if tours < 3 { (202, r#"{"request_hash":"abc"}"#.into()) } else { (200, json!({"bin_dir": "x/y", "images": [{"type": "factory", "name": "f"}, {"type": "sysupgrade", "filesystem": "squashfs", "name": "s.bin", "sha256": hexa(image)}]}).to_string()) } }
                "/store/x/y/s.bin" => (200, if abime == "fichier" { "coupe".into() } else { String::from_utf8(image.to_vec()).unwrap() }),
                _ => (404, String::new()),
            }
        });
        let port = serveur(move |_, c, corps| {
            if c == "/cgi-bin/cgi-upload" {
                assert!(corps.contains("name=\"sessionid\"\r\n\r\ns\r\n") && corps.contains("/tmp/firmware.bin") && corps.contains("\r\n\r\nun logiciel tout neuf\r\n--"));
                return (200, json!({"sha256sum": if abime == "envoi" { "0".into() } else { hexa(image) }}).to_string());
            }
            let v: Value = serde_json::from_str(corps).unwrap();
            let (o, m) = (txt(&v["params"][1]), txt(&v["params"][2]));
            let liste: String = (0..12).map(|i| format!("Package: p{i}\nStatus: install user installed\n\n")).collect();
            let (code, r) = match (o.as_str(), m.as_str()) {
                ("session", _) => (0, json!({"ubus_rpc_session": "s"})),
                ("system", "board") => (0, json!({"board_name": "marque,modele", "rootfs_type": "squashfs", "release": {"version": "24.10.7", "target": "a/b"}})),
                ("system", "info") => (0, json!({"tmp": {"avail": if abime == "memoire" { 100 } else { 100_000 }}})),
                ("system", "validate_firmware_image") => (0, json!({"valid": abime != "modele", "allow_backup": true})),
                ("file", "exec") if v["params"][3]["command"] == "/sbin/sysupgrade" => { v2.lock().unwrap().push(v["params"][3]["params"].to_string()); (0, json!({"code": 0})) }
                ("file", "exec") => (0, json!({"stdout": liste})),
                _ => (6, Value::Null),
            };
            (200, json!({"result": [code, r]}).to_string())
        });
        let mut o = OpenWrt::new("127.0.0.1");
        (o.url, o.asu) = (format!("http://127.0.0.1:{port}/ubus"), format!("http://127.0.0.1:{asu}"));
        o.connecter("bon").unwrap();
        assert_eq!(o.chercher_maj().unwrap(), "OpenWrt 24.10.8 est disponible");
        assert_eq!((o.maj.nouvelle.as_str(), o.maj.autre.as_str()), ("24.10.8", "25.12.7"));
        assert!(o.installer_maj("25.12.7").is_err() && o.installer_maj("24.10.7").is_err());
        let r = o.installer_maj("24.10.8");
        let (v, d) = (vus.lock().unwrap().clone(), demandes.lock().unwrap().clone());
        (r, v, d)
    }

    #[test]
    fn mise_a_jour_complete() {
        let (r, installes, d) = installer("");
        assert!(r.unwrap().contains("24.10.8"));
        assert_eq!(installes, [r#"["/tmp/firmware.bin"]"#]);
        let b: Value = serde_json::from_str(d[1].strip_prefix("POST /api/v1/build ").unwrap()).unwrap();
        assert_eq!((&b["profile"], &b["target"], &b["version"], b["packages"].as_array().unwrap().len(), &b["diff_packages"]), (&json!("marque,modele"), &json!("a/b"), &json!("24.10.8"), 12, &json!(true)));
        assert_eq!(d.len(), 6);
    }

    /// Au moindre doute, rien n'est installé.
    #[test]
    fn mise_a_jour_arretee() {
        for x in ["demande", "fichier", "envoi", "memoire", "modele"] { let (r, installes, _) = installer(x); assert!(r.is_err() && installes.is_empty(), "{x} : {r:?}"); }
    }
}
