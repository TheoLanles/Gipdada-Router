//! ASUS (ASUSWRT et Merlin), par la même porte que l'application du fabricant : appGet.cgi pour lire, applyapp.cgi pour écrire.
use crate::langue::{f, tr};
use crate::modele::*;
use serde_json::{json, Value};

pub struct Asus { http: ureq::Agent, base: String, jeton: String, nom: String, mdp: String }

const AGENT: &str = "asusrouter-Android-DUTUtil-1.0.0.245";
/// Plage horaire que la page ASUS donne à un blocage permanent.
const HORAIRE: &str = "W03E21000700<W04122000800";

pub fn base64(b: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    b.chunks(3).flat_map(|c| {
        let n = c.iter().fold(0u32, |n, o| n << 8 | *o as u32) << (8 * (3 - c.len()));
        (0..4).map(move |i| if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' })
    }).collect()
}

/// Texte d'une valeur nvram : les séparateurs « < » et « > » arrivent souvent codés.
fn clair(v: &Value) -> String { txt(v).replace("&#60;", "<").replace("&#62;", ">").replace("&#60", "<").replace("&#62", ">") }

/// Liste nvram « <a>b>c<d>e>f ». Les cases inconnues sont gardées telles quelles.
fn lignes(s: &str) -> Vec<Vec<String>> { s.split('<').filter(|l| !l.is_empty()).map(|l| l.split('>').map(String::from).collect()).collect() }
fn relier(l: &[Vec<String>]) -> String { l.iter().map(|r| format!("<{}", r.join(">"))).collect() }

/// Règles de port, une seule fois chacune, avec leur position dans la liste du routeur.
fn regles(liste: &str) -> Vec<(usize, Regle)> {
    lignes(liste).into_iter().enumerate().filter(|(_, r)| r.len() >= 5).map(|(i, r)| {
        let ext = r[1].replace(':', "-");
        let proto = if r[4] == "BOTH" { "TCP,UDP".into() } else { r[4].clone() };
        let int = if r[3].is_empty() { ext.clone() } else { r[3].replace(':', "-") };
        (i, Regle { id: f!("{} ({proto} {ext} vers {})" => "{} ({proto} {ext} to {})", if r[0].is_empty() { tr("sans nom", "no name") } else { &r[0] }, r[2]), description: r[0].clone(), origine: "webui".into(), protocole: proto, port_ext: ext, dest: format!("{}:{int}", r[2]), active: true })
    }).collect()
}

/// Bornes AiMesh : le premier de la liste est le routeur lui-même.
fn aimesh(noeuds: &Value, liste: &Value, clients: &mut Vec<Client>) {
    for n in noeuds.as_array().into_iter().flatten().skip(1) {
        let mac = txt(&n["mac"]).to_uppercase();
        if mac.is_empty() { continue; }
        if !clients.iter().any(|c| c.mac == mac) { clients.push(Client { mac: mac.clone(), ip: txt(&n["ip"]), ..Default::default() }); }
        let Some(c) = clients.iter_mut().find(|c| c.mac == mac) else { continue };
        (c.actif, c.role) = (nombre(&n["online"]) == Some(1), Role::Repeteur);
        let modele = [txt(&n["ui_model_name"]), txt(&n["model_name"]), txt(&n["product_id"])].into_iter().find(|m| !m.is_empty()).unwrap_or_default();
        if c.nom.is_empty() { c.nom = Some(txt(&n["alias"])).filter(|a| !a.is_empty() && !a.eq_ignore_ascii_case(&mac)).unwrap_or_else(|| modele.clone()); }
        c.ajouter("Modèle", modele);
        c.ajouter("Logiciel", txt(&n["fwver"]));
        // Une borne a une adresse par bande : l'appareil donne celle à laquelle il est relié.
        let siennes: Vec<String> = n.as_object().into_iter().flatten().filter(|(k, _)| *k == "mac" || (k.starts_with("ap") && !k.contains("ssid"))).map(|x| txt(x.1).to_uppercase()).filter(|m| !m.is_empty()).collect();
        let enfants: Vec<String> = liste.as_object().into_iter().flatten().filter(|(_, c)| siennes.contains(&txt(&c["amesh_papMac"]).to_uppercase())).map(|x| x.0.to_uppercase()).collect();
        crate::equipements::relier(clients, &mac, &enfants);
    }
}

impl Asus {
    pub fn new(ip: &str) -> Self { Self { http: agent(), base: format!("http://{ip}"), jeton: String::new(), nom: "admin".into(), mdp: String::new() } }

    fn poster(&self, page: &str, corps: &str) -> Res<Value> {
        let r = self.http.post(&format!("{}/{page}", self.base)).set("User-Agent", AGENT).set("Cookie", &format!("asus_token={}", self.jeton)).set("Content-Type", "application/x-www-form-urlencoded").send_string(corps);
        let t = match r {
            Ok(r) => r.into_string().map_err(|e| e.to_string())?,
            Err(ureq::Error::Status(c, _)) => return Err(f!("Routeur : erreur HTTP {c}" => "Router: HTTP error {c}")),
            Err(ureq::Error::Transport(t)) => return Err(f!("Routeur injoignable ({})" => "Router unreachable ({})", t.kind())),
        };
        Ok(serde_json::from_str(&t).unwrap_or(Value::Null))
    }

    fn login(&mut self) -> Res<()> {
        self.jeton.clear();
        let c = base64(format!("{}:{}", self.nom, self.mdp).as_bytes()).replace('+', "%2B").replace('/', "%2F").replace('=', "%3D");
        let v = self.poster("login.cgi", &format!("login_authorization={c}"))?;
        if let Some(j) = v["asus_token"].as_str() { self.jeton = j.into(); return Ok(()); }
        match nombre(&v["error_status"]) {
            Some(3) => { self.mdp.clear(); Err(f!("Mot de passe refusé pour l'utilisateur « {} »" => "Password rejected for user \"{}\"", self.nom)) }
            Some(7) => { self.mdp.clear(); Err(tr("Trop d'essais : le routeur bloque les connexions quelques minutes", "Too many attempts: the router blocks sign-ins for a few minutes").into()) }
            Some(9) => Err(tr("La page du routeur est ouverte ailleurs : ferme-la, puis réessaie", "The router's page is open elsewhere: close it, then try again").into()),
            Some(10) => Err(tr("Le routeur demande de recopier une image : connecte-toi une fois sur sa page web, puis réessaie", "The router asks for a captcha: sign in once on its web page, then try again").into()),
            c => Err(f!("Connexion refusée par le routeur (code {})" => "Sign-in refused by the router (code {})", c.unwrap_or(0))),
        }
    }

    fn appel(&mut self, page: &str, corps: &str) -> Res<Value> {
        if self.mdp.is_empty() { return Err(tr("Non connecté", "Not connected").into()); }
        for essai in 0..2 {
            let v = self.poster(page, corps)?;
            // Session finie : une réponse d'erreur, ou la page de connexion à la place des données.
            if v.is_object() && v["error_status"].is_null() { return Ok(v); }
            if essai == 0 { self.login()?; }
        }
        Err(tr("Le routeur ne donne pas la réponse attendue", "The router does not give the expected answer").into())
    }

    fn nvram(&mut self, cles: &[&str]) -> Res<Value> { self.appel("appGet.cgi", &format!("hook={}", cles.iter().map(|c| format!("nvram_get({c})")).collect::<Vec<_>>().join("%3B"))) }

    fn ecrire(&mut self, service: &str, mut v: Value) -> Res<()> {
        v["action_mode"] = json!("apply");
        v["rc_service"] = json!(service);
        // Comme dans l'application du fabricant, le corps est du JSON brut.
        let r = self.appel("applyapp.cgi", &v.to_string())?;
        if r["modify"].is_null() && r["run_service"].is_null() && r["restart_needed_time"].is_null() { return Err(tr("Le routeur n'a pas confirmé le changement", "The router did not confirm the change").into()); }
        Ok(())
    }

    fn tout(&mut self) -> Res<Etat> {
        let mut e = Etat::default();
        let v = self.nvram(&["productid", "firmver", "buildno", "extendno", "sw_mode", "wan0_ipaddr", "wan0_state_t", "vts_enable_x", "vts_rulelist", "misc_ping_x", "wan_upnp_enable", "wan0_upnp_enable", "dmz_ip", "dhcp_enable_x", "dhcp_start", "dhcp_end", "dhcp_static_x", "dhcp_staticlist", "MULTIFILTER_ALL", "MULTIFILTER_MAC", "MULTIFILTER_ENABLE", "rc_support",
            "wl0_radio", "wl0_ssid", "wl0_wpa_psk", "wl0_closed", "wl0_nband", "wl0_chanspec", "wl0_auth_mode_x", "wl1_radio", "wl1_ssid", "wl1_wpa_psk", "wl1_closed", "wl1_nband", "wl1_chanspec", "wl1_auth_mode_x", "wl2_radio", "wl2_ssid", "wl2_wpa_psk", "wl2_closed", "wl2_nband", "wl2_chanspec", "wl2_auth_mode_x"])?;
        let t = |k: &str| clair(&v[k]);
        e.principal = t("sw_mode") == "1";
        e.infos = vec![("Modèle".into(), format!("ASUS {}", t("productid"))), ("Logiciel".into(), [t("firmver"), t("buildno"), t("extendno")].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join("."))];
        e.infos.push(("Rôle".into(), if e.principal { "Routeur principal" } else { "Réplique : la box principale gère Internet et les adresses" }.into()));
        if e.principal {
            e.infos.push(("Internet".into(), if t("wan0_state_t") == "2" { "Connecté" } else { "Coupé" }.into()));
            if !t("wan0_ipaddr").is_empty() { e.infos.push(("Adresse IPv4".into(), t("wan0_ipaddr"))); }
            e.regles = regles(&t("vts_rulelist")).into_iter().map(|r| Regle { active: t("vts_enable_x") == "1", ..r.1 }).collect();
            let dmz = t("dmz_ip");
            e.parefeu = Some(Parefeu { ping4: t("misc_ping_x") == "1", upnp: t("wan_upnp_enable") == "1" || (t("wan_upnp_enable").is_empty() && t("wan0_upnp_enable") == "1"), dmz: (!dmz.is_empty()).then_some(dmz), ..Default::default() });
            if t("dhcp_enable_x") == "1" { e.plage_dhcp = format!("{} à {}", t("dhcp_start"), t("dhcp_end")); }
            if t("dhcp_static_x") == "1" { e.reservations = lignes(&t("dhcp_staticlist")).into_iter().filter(|r| r.len() >= 2).map(|r| Reservation { mac: r[0].to_uppercase(), ip: r[1].clone() }).collect(); }
        }
        let canaux = self.appel("appGet.cgi", "hook=wl_control_channel()").unwrap_or_default();
        for i in 0..3 {
            let k = |n: &str| t(&format!("wl{i}_{n}"));
            if k("ssid").is_empty() { continue; }
            let sait = |n: &str| t("rc_support").split_whitespace().any(|x| x.eq_ignore_ascii_case(n));
            let normes = if sait("11BE") { "be" } else if sait("11AX") { "ax" } else if sait("11AC") && i > 0 { "ac" } else { "" };
            let ouvert = k("auth_mode_x") == "open";
            e.radios.push(Radio { normes: normes.into(), id: i.to_string(), bande: match (k("nband").as_str(), i) { ("4", _) => "6GHz", ("2", _) | (_, 0) => "2.4GHz", _ => "5GHz" }.into(), ssid: k("ssid"), canal: nombre(&canaux["wl_control_channel"][i]).unwrap_or(0) as u32,
                auto: matches!(k("chanspec").as_str(), "0" | "auto"), active: k("radio") == "1", cachee: k("closed") == "1", cle: if ouvert { Some(Secret::default()) } else { Some(Secret(k("wpa_psk"))).filter(|c| !c.0.is_empty()) }, ..Default::default() });
        }
        let bloques: Vec<String> = if t("MULTIFILTER_ALL") == "1" { t("MULTIFILTER_MAC").split('>').zip(t("MULTIFILTER_ENABLE").split('>')).filter(|x| x.1 == "2").map(|x| x.0.to_uppercase()).collect() } else { vec![] };
        match self.appel("appGet.cgi", "hook=get_clientlist()") {
            Ok(l) => for (mac, c) in l["get_clientlist"].as_object().into_iter().flatten().filter(|(k, _)| k.split(':').count() == 6) {
                let (mac, voie) = (mac.to_uppercase(), nombre(&c["isWL"]).unwrap_or(0));
                e.clients.push(Client { nom: [txt(&c["nickName"]), txt(&c["name"])].into_iter().find(|n| !n.is_empty()).unwrap_or_default(), ip: txt(&c["ip"]), lien: match voie { 0 => "Câble", 1 => "Wi-Fi 2.4", 4 => "Wi-Fi 6", _ => "Wi-Fi 5" }.into(),
                    signal: nombre(&c["rssi"]).filter(|s| *s < 0 && voie > 0), actif: txt(&c["isOnline"]) == "1", bloque: bloques.contains(&mac), details: Some(txt(&c["vendor"])).filter(|x| !x.is_empty()).map(|x| ("Fabricant".into(), x)).into_iter().collect(), mac,
                    ..Default::default() });
            },
            Err(x) => e.avertissements.push(x),
        }
        if let (Ok(n), Ok(l)) = (self.appel("appGet.cgi", "hook=get_cfg_clientlist()"), self.appel("appGet.cgi", "hook=get_clientlist()")) { aimesh(&n["get_cfg_clientlist"], &l["get_clientlist"], &mut e.clients); }
        Ok(e)
    }

    /// Le blocage tient dans quatre listes parallèles : elles avancent ensemble.
    fn bloquer(&mut self, mac: &str, oui: bool) -> Res<()> {
        const L: [&str; 4] = ["MULTIFILTER_MAC", "MULTIFILTER_ENABLE", "MULTIFILTER_DEVICENAME", "MULTIFILTER_MACFILTER_DAYTIME_V2"];
        let v = self.nvram(&L)?;
        let mut l = L.map(|k| { let t = clair(&v[k]); if t.is_empty() { vec![] } else { t.split('>').map(String::from).collect::<Vec<_>>() } });
        let n = l[0].len();
        if l.iter().any(|x| x.len() != n) { return Err(tr("Contrôle parental à modifier sur la page web du routeur", "Change this parental control on the router's web page").into()); }
        match (l[0].iter().position(|m| m.eq_ignore_ascii_case(mac)), oui) {
            (Some(i), _) if l[1][i] == "1" => return Err(tr("Cet appareil a déjà des horaires de contrôle parental : change-les sur la page du routeur", "This device already has a parental control schedule: change it on the router's page").into()),
            (Some(i), true) => l[1][i] = "2".into(),
            (Some(i), false) => for x in &mut l { x.remove(i); },
            (None, true) => for (x, n) in l.iter_mut().zip([mac, "2", mac, HORAIRE]) { x.push(n.into()); },
            (None, false) => return Ok(()),
        }
        let mut o = json!({"MULTIFILTER_ALL": "1"});
        for (k, x) in L.iter().zip(&l) { o[*k] = json!(x.join(">")); }
        self.ecrire("restart_firewall", o)
    }
}

impl Routeur for Asus {
    fn utilisateur(&mut self, nom: &str) { self.nom = nom.into(); }
    fn connecter(&mut self, mdp: &str) -> Res<()> { self.mdp = mdp.into(); self.login() }
    fn lire_etape(&mut self, _: usize, e: &mut Etat) -> Res<()> { *e = self.tout()?; Ok(()) }

    fn agir(&mut self, a: &Action) -> Res<String> {
        let bit = |on: &bool| if *on { "1" } else { "0" };
        match a {
            Action::Radio(id, on) => self.ecrire("restart_wireless", json!({format!("wl{id}_radio"): bit(on)}))?,
            Action::AjouterRegle(n) => {
                let mut l = lignes(&clair(&self.nvram(&["vts_rulelist"])?["vts_rulelist"]));
                let c = |s: &str| s.trim().replace(['<', '>'], " ");
                let (ext, int) = (n.ext.trim().replace('-', ":"), n.int.trim().replace('-', ":"));
                // Port interne vide : le routeur garde les mêmes ports qu'à l'extérieur, seule façon pour une plage.
                if ext.contains(':') && ext != int { return Err(tr("Sur un ASUS, une plage de ports garde les mêmes numéros à l'intérieur", "On an ASUS router, a port range keeps the same numbers inside").into()); }
                l.push(vec![c(&n.nom), ext.clone(), n.ip.trim().into(), if ext == int { String::new() } else { int }, if n.proto.contains(',') { "BOTH".into() } else { n.proto.clone() }, String::new()]);
                self.ecrire("restart_firewall", json!({"vts_enable_x": "1", "vts_rulelist": relier(&l)}))?;
            }
            Action::SupprimerRegle(id) => {
                let t = clair(&self.nvram(&["vts_rulelist"])?["vts_rulelist"]);
                let i = regles(&t).iter().find(|r| r.1.id == *id).map(|r| r.0).ok_or(tr("Cette règle n'existe plus", "This rule no longer exists"))?;
                let mut l = lignes(&t);
                l.remove(i);
                self.ecrire("restart_firewall", json!({"vts_rulelist": relier(&l)}))?;
            }
            Action::Ping(on, _) => self.ecrire("restart_firewall", json!({"misc_ping_x": bit(on)}))?,
            Action::Upnp(on) => self.ecrire("restart_upnp", json!({"wan_upnp_enable": bit(on), "wan0_upnp_enable": bit(on)}))?,
            Action::Dmz(ip) => self.ecrire("restart_firewall", json!({"dmz_ip": ip.clone().unwrap_or_default()}))?,
            Action::Reserver(mac, ip) => {
                let mut l = lignes(&clair(&self.nvram(&["dhcp_staticlist"])?["dhcp_staticlist"]));
                match l.iter_mut().find(|r| r[0].eq_ignore_ascii_case(mac) && r.len() > 1) { Some(r) => r[1] = ip.clone(), None => l.push(vec![mac.clone(), ip.clone(), String::new(), String::new()]) }
                self.ecrire("restart_dnsmasq", json!({"dhcp_static_x": "1", "dhcp_staticlist": relier(&l)}))?;
            }
            Action::Liberer(mac) => {
                let mut l = lignes(&clair(&self.nvram(&["dhcp_staticlist"])?["dhcp_staticlist"]));
                l.retain(|r| !r[0].eq_ignore_ascii_case(mac));
                self.ecrire("restart_dnsmasq", json!({"dhcp_staticlist": relier(&l)}))?;
            }
            Action::Bloquer(mac, oui) => self.bloquer(mac, *oui)?,
            Action::Reveiller(mac) => reveiller(mac)?,
            Action::Redemarrer => self.ecrire("reboot", json!({}))?,
            _ => return Err(tr("Non disponible sur cet appareil", "Not available on this device").into()),
        }
        Ok(tr("Changement accepté par le routeur", "Change accepted by the router").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bornes_aimesh() {
        let n = serde_json::json!([{"mac": "02:00:00:00:00:01"}, {"mac": "02:00:00:00:00:02", "alias": "Étage", "ui_model_name": "RT-AX58U", "fwver": "3.0", "online": "1", "ap5g": "02:00:00:00:00:F2"}]);
        let l = serde_json::json!({"02:00:00:00:00:03": {"amesh_papMac": "02:00:00:00:00:f2"}, "maclist": []});
        let mut c = vec![Client { mac: "02:00:00:00:00:03".into(), actif: true, ..Default::default() }];
        aimesh(&n, &l, &mut c);
        assert_eq!((c.len(), c[0].borne.as_str(), c[1].nom.as_str(), c[1].role(), c[1].detail("Modèle"), c[1].detail("Appareils connectés")), (2, "02:00:00:00:00:02", "Étage", Role::Repeteur, "RT-AX58U", "1"));
    }
    use crate::modele::essais::serveur;

    #[test]
    fn codage() { assert_eq!(["", "a", "ab", "admin:x"].map(|t| base64(t.as_bytes())), ["", "YQ==", "YWI=", "YWRtaW46eA=="]); }

    #[test]
    fn lecture_et_reglages() {
        let mut n = json!({"productid": "RT-AX58U", "firmver": "3.0.0.4", "buildno": "388", "sw_mode": "1", "wan0_state_t": "2", "vts_enable_x": "1", "vts_rulelist": "&#60web&#6280&#62192.168.1.9&#628080&#62TCP&#62",
            "dhcp_static_x": "1", "dhcp_staticlist": "<AA:BB:CC:DD:EE:02>192.168.1.7>1.1.1.1>nas", "wl0_ssid": "Maison", "wl0_radio": "1", "wl0_wpa_psk": "cle", "wl1_ssid": "Maison", "wl1_radio": "1",
            "MULTIFILTER_MAC": "", "MULTIFILTER_ENABLE": "", "MULTIFILTER_DEVICENAME": "", "MULTIFILTER_MACFILTER_DAYTIME_V2": ""});
        let port = serveur(move |_, page, corps| (200, match page {
            "/login.cgi" => if corps.ends_with("YWRtaW46Ym9u") { json!({"asus_token": "j"}) } else { json!({"error_status": "3"}) },
            "/applyapp.cgi" => { for (k, x) in serde_json::from_str::<Value>(corps).unwrap().as_object().unwrap() { n[k] = x.clone(); } json!({"modify": "1", "run_service": "x"}) }
            _ if corps.contains("get_clientlist") => json!({"get_clientlist": {"maclist": ["x"], "AA:BB:CC:DD:EE:01": {"name": "pc", "ip": "192.168.1.9", "isOnline": "1", "isWL": "2", "rssi": "-50"}}}),
            _ if corps.contains("wl_control") => json!({"wl_control_channel": ["6", "100"]}),
            _ => Value::Object(corps.trim_start_matches("hook=").split("%3B").map(|h| { let k = &h[10..h.len() - 1]; (k.to_string(), json!(txt(&n[k]))) }).collect()),
        }.to_string()));
        let mut a = Asus { base: format!("http://127.0.0.1:{port}"), ..Asus::new("x") };
        assert!(a.connecter("faux").unwrap_err().starts_with("Mot de passe refusé"));
        a.connecter("bon").unwrap();
        let mac = "AA:BB:CC:DD:EE:01".to_string();
        let e = a.lire().unwrap();
        assert!(e.principal && e.avertissements.is_empty(), "{e:?}");
        assert_eq!((e.regles.len(), e.regles[0].dest.as_str(), e.radios.len(), e.radios[1].canal, e.clients.len(), e.clients[0].lien.as_str()), (1, "192.168.1.9:8080", 2, 100, 1, "Wi-Fi 5"));
        a.agir(&Action::AjouterRegle(NouvelleRegle { nom: "jeu".into(), proto: "TCP,UDP".into(), ext: "5000-5005".into(), int: "5000-5005".into(), ip: "192.168.1.9".into() })).unwrap();
        a.agir(&Action::Reserver(mac.clone(), "192.168.1.50".into())).unwrap();
        a.agir(&Action::Bloquer(mac.clone(), true)).unwrap();
        a.agir(&Action::Radio("1".into(), false)).unwrap();
        let e = a.lire().unwrap();
        assert_eq!((e.regles.len(), e.regles[1].protocole.as_str(), e.regles[1].dest.as_str(), e.reservations.len(), e.clients[0].bloque, e.radios[1].active), (2, "TCP,UDP", "192.168.1.9:5000-5005", 2, true, false));
        a.agir(&Action::SupprimerRegle(e.regles[0].id.clone())).unwrap();
        a.agir(&Action::Liberer(mac.clone())).unwrap();
        a.agir(&Action::Bloquer(mac, false)).unwrap();
        let e = a.lire().unwrap();
        assert_eq!((e.regles.len(), e.regles[0].description.as_str(), e.reservations[0].ip.as_str(), e.clients[0].bloque), (1, "jeu", "192.168.1.7", false));
        // Le DNS et le nom d'une réservation faite sur la page du routeur sont gardés.
        assert_eq!(txt(&a.nvram(&["dhcp_staticlist"]).unwrap()["dhcp_staticlist"]), "<AA:BB:CC:DD:EE:02>192.168.1.7>1.1.1.1>nas");
    }
}
