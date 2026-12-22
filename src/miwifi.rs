//! Xiaomi Mi Router 4A, firmware d'origine (MiWiFi). Lecture et redémarrage seulement.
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

    fn json(&self, chemin: &str) -> Res<Value> {
        self.http.get(&format!("{}{chemin}", self.base)).call().map_err(|e| {
            // L'URL contient le jeton de session : on ne l'affiche pas.
            match e { ureq::Error::Status(c, _) => f!("Routeur : erreur HTTP {c}" => "Router: HTTP error {c}"), ureq::Error::Transport(t) => f!("Routeur injoignable ({})" => "Router unreachable ({})", t.kind()) }
        })?.into_json().map_err(|e| e.to_string())
    }

    fn login(&mut self) -> Res<()> {
        let page = self.http.get(&format!("{}/web", self.base)).call().map_err(|e| f!("Routeur injoignable : {e}" => "Router unreachable: {e}"))?
            .into_string().map_err(|e| e.to_string())?;
        let cle = extraire(&page, "key").ok_or(tr("Clé de connexion introuvable", "Sign-in key not found"))?;
        let id = extraire(&page, "deviceId").ok_or(tr("Identifiant introuvable", "Identifier not found"))?;
        let sha256 = self.json("/api/xqsystem/init_info")?["newEncryptMode"] == 1;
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

    fn appel(&mut self, chemin: &str) -> Res<Value> {
        if self.mdp.is_empty() { return Err(tr("Non connecté", "Not connected").into()); }
        let mut v = self.json(&format!("/;stok={}/api/{chemin}", self.jeton))?;
        if v["code"] == 401 {
            self.login()?;
            v = self.json(&format!("/;stok={}/api/{chemin}", self.jeton))?;
        }
        if v["code"] == 0 { Ok(v) } else { Err(f!("{chemin} : {} (code {})" => "{chemin}: {} (code {})", txt(&v["msg"]), txt(&v["code"]))) }
    }
}

impl MiWifi {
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
                canal: nombre(&r["channelInfo"]["channel"]).or_else(|| nombre(&r["channel"])).unwrap_or(0) as u32,
                auto: nombre(&r["channel"]) == Some(0),
                largeur: format!("{} MHz", txt(&r["channelInfo"]["bandwidth"])),
                active: txt(&r["status"]) == "1",
                canaux: vec![],
                cachee: nombre(&r["hidden"]) == Some(1),
                cle: if txt(&r["encryption"]) == "none" { Some(Secret::default()) } else { r["password"].as_str().filter(|k| !k.is_empty()).map(|k| Secret(k.into())) },
            }).collect(),
            Err(x) => e.avertissements.push(x),
        }
        match self.appel("misystem/devicelist") {
            Ok(v) => e.clients = v["list"].as_array().into_iter().flatten().map(|c| Client {
                nom: txt(&c["name"]), mac: txt(&c["mac"]).to_uppercase(), ip: txt(&c["ip"][0]["ip"]),
                lien: match nombre(&c["type"]) { Some(0) => "Câble", Some(1) => "Wi-Fi 2.4", Some(2) => "Wi-Fi 5", _ => "" }.into(),
                actif: true, ..Default::default() }).collect(),
            Err(x) => e.avertissements.push(x),
        }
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
            _ => Err(tr("Non disponible sur cet appareil", "Not available on this device").into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn page_de_login() {
        let p = "var a = {key: 'abc', iv: '12'}; var deviceId = 'aa:bb';";
        assert_eq!(extraire(p, "key").as_deref(), Some("abc"));
        assert_eq!(extraire(p, "deviceId").as_deref(), Some("aa:bb"));
    }
    #[test]
    fn empreinte_connue() {
        // sha1("abc") = a9993e36…, vérifié en deux étapes.
        assert_eq!(empreinte("ab", "c", "", false), hexa(&sha1::Sha1::digest(b"a9993e364706816aba3e25717850c26c9cd0d89d")));
    }
}
