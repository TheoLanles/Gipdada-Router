//! Réglages d'OpenWrt en plus du Wi-Fi et du pare-feu : prises, services, journal, horloge, horaires, réseaux voisins.
use super::*;

/// Sans eux l'app ou le réseau ne répondent plus, ou bien ils ne servent qu'au démarrage : jamais proposés.
const CACHES: [&str; 31] = ["odhcpd", "network", "uhttpd", "rpcd", "ubus", "wpad", "boot", "done", "system", "sysctl", "sysfixtime", "umount", "led", "urandom_seed", "urngd", "ucitrack", "gpio_switch", "packet_steering", "bootcount", "radius", "log", "firewall", "ubihealthd", "cgroup", "dbus", "fstab", "hostapd", "netifd", "nginx", "wireless", "umdns"];
const CRONTAB: &str = "/etc/crontabs/root";
const MARQUE: &str = "# gipdada-wifi";

/// Programme retrouvé dans les tâches planifiées : la ligne qui éteint porte les heures d'origine.
fn lire_cron(t: &str) -> Horaires {
    let mut h = Horaires::default();
    for l in t.lines() {
        let Some((debut, fin)) = l.split_once(MARQUE) else { continue };
        let n: Vec<u16> = fin.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        let [jour @ 1..=7, debut_m @ 0..=1439, fin_m @ 0..=1439] = n[..] else { continue };
        if !debut.contains("wifi down") { continue; }
        h.actif |= !l.trim_start().starts_with('#');
        h.coupures.push(Coupure { jour: jour as u8, debut: debut_m, fin: fin_m });
    }
    h.coupures.sort_by_key(|c| (c.jour, c.debut));
    h
}

/// Les autres tâches du routeur sont gardées telles quelles.
fn ecrire_cron(t: &str, h: &Horaires) -> String {
    let mut s: String = t.lines().filter(|l| !l.contains(MARQUE)).map(|l| format!("{l}\n")).collect();
    let coupe = if h.actif { "" } else { "#" };
    for c in &h.coupures {
        let ligne = |m: u16, jour: u8, sens: &str| format!("{coupe}{} {} * * {} /sbin/wifi {sens} {MARQUE} {} {} {}\n", m % 60, m / 60, jour % 7, c.jour, c.debut, c.fin);
        s += &ligne(c.debut, c.jour, "down");
        s += &ligne(c.fin, if c.fin <= c.debut { c.jour % 7 + 1 } else { c.jour }, "up");
    }
    s
}

/// Débit d'une prise : « 1000F » → « 1 Gb/s ».
fn vitesse(v: &str) -> String {
    let n: u32 = v.trim_end_matches(['F', 'H']).parse().unwrap_or(0);
    let t = debit(n);
    if v.ends_with('H') { format!("{t} (half duplex)") } else { t }
}

fn prises(v: &Value) -> Vec<Prise> {
    let l = || v.as_object().into_iter().flatten().filter(|(_, d)| d["present"] != false);
    let dsa = l().any(|(_, d)| d["devtype"] == "dsa");
    // Avec un switch intégré, les vraies prises sont celles du switch, pas la carte derrière.
    l().filter(|(n, d)| if dsa { d["devtype"] == "dsa" } else { d["devtype"] == "ethernet" && !n.contains('.') }).map(|(n, d)| Prise {
        nom: n.clone(), branchee: d["carrier"] == true, vitesse: if d["carrier"] == true { vitesse(&txt(&d["speed"])) } else { String::new() },
        max: liste(&d["link-supported"]).iter().filter_map(|m| m.split("base").next()?.parse().ok()).max().unwrap_or(0),
        recu: nombre(&d["statistics"]["rx_bytes"]).unwrap_or(0) as u64, envoye: nombre(&d["statistics"]["tx_bytes"]).unwrap_or(0) as u64,
    }).collect()
}

impl OpenWrt {
    pub(super) fn les_prises(&mut self) -> Res<Vec<Prise>> { Ok(prises(&self.appel("network.device", "status", json!({}))?)) }

    fn section_systeme(&mut self) -> Res<String> {
        let c = self.config("system")?;
        sections(&c, "system").first().map(|s| s.0.clone()).ok_or(tr("Réglages du système introuvables", "System settings not found").into())
    }

    fn crontab(&mut self) -> Res<String> {
        match self.ubus(&self.session, "file", "read", &json!({"path": CRONTAB}))? {
            (0, v) => Ok(txt(&v["data"])),
            // Pas encore de tâche planifiée.
            (4, _) => Ok(String::new()),
            (c, _) => Err(f!("Tâches planifiées illisibles (code {c})" => "Scheduled tasks unreadable (code {c})")),
        }
    }

    /// Tout est facultatif : un routeur sans ces outils n'affiche simplement pas la rubrique.
    pub(super) fn lire_plus(&mut self, e: &mut Etat, info: &Value) {
        if let Some(t) = nombre(&info["localtime"]) { e.decalage = Some((t - heure_locale()) / 60); }
        e.prises = self.les_prises().unwrap_or_default();
        if let Ok(v) = self.appel("rc", "list", json!({})) {
            e.services = v.as_object().into_iter().flatten().filter(|(n, s)| s["running"].is_boolean() && !CACHES.contains(&n.as_str()))
                .map(|(n, s)| Service { nom: n.clone(), marche: s["running"] == true, auto: s["enabled"] == true }).collect();
        }
        e.horaires = if e.radios.is_empty() { None } else { self.crontab().ok().map(|t| lire_cron(&t)) };
        (e.voisins, e.journal) = (self.voisins.clone(), self.journal.clone());
    }

    /// Appareils refusés par les filtres du Wi-Fi.
    pub(super) fn lire_filtre(&mut self, e: &mut Etat, wireless: &Value) {
        for (_, w) in sections(wireless, "wifi-iface").iter().filter(|(_, w)| w["mode"] == "ap" && w["macfilter"] == "deny") {
            for m in liste(&w["maclist"]) { client(e, &m.to_uppercase(), "", false).bloque = true; }
        }
    }

    /// Refuse un appareil sur tous les réseaux de cette borne, ou le laisse revenir.
    fn filtrer(&mut self, mac: &str, bloquer: bool) -> Res<()> {
        let c = self.config("wireless")?;
        let mut l = vec![];
        for (s, w) in sections(&c, "wifi-iface").into_iter().filter(|(_, w)| w["mode"] == "ap") {
            if w["macfilter"] == "allow" { return Err(tr("Ce Wi-Fi a déjà une liste d'appareils autorisés, réglée dans LuCI : modifie-la depuis LuCI", "This Wi-Fi already has a list of allowed devices, set in LuCI: change it in LuCI").into()); }
            let actif = w["macfilter"] == "deny";
            let avant = liste(&w["maclist"]);
            let mut macs = avant.clone();
            macs.retain(|m| !m.eq_ignore_ascii_case(mac));
            if bloquer {
                // Une vieille liste non utilisée ne doit pas se réveiller.
                if !actif { macs.clear(); }
                macs.push(mac.into());
            } else if !actif || macs.len() == avant.len() { continue; }
            if macs.is_empty() {
                l.push(("delete", json!({"section": s, "option": "maclist"})));
                l.push(("delete", json!({"section": s, "option": "macfilter"})));
            } else { l.push(("set", json!({"section": s, "values": {"macfilter": "deny", "maclist": macs}}))); }
        }
        if l.is_empty() { return Ok(()); }
        self.modifier("wireless", l)
    }

    fn interfaces_wifi(&mut self) -> Res<Vec<(String, String)>> {
        let st = self.appel("network.wireless", "status", json!({}))?;
        Ok(st.as_object().into_iter().flatten().flat_map(|(r, v)| v["interfaces"].as_array().into_iter().flatten().filter_map(|i| Some((r.clone(), i["ifname"].as_str()?.to_string())))).collect())
    }

    fn chercher_voisins(&mut self) -> Res<()> {
        let mut vus: Vec<Voisin> = vec![];
        let mut faits = vec![];
        for (radio, dev) in self.interfaces_wifi()? {
            if faits.contains(&radio) { continue; }
            let v = self.appel("iwinfo", "scan", json!({"device": dev}))?;
            faits.push(radio);
            for r in v["results"].as_array().into_iter().flatten() {
                let canal = nombre(&r["channel"]).unwrap_or(0) as u32;
                let bande = match nombre(&r["band"]) { Some(b @ (2 | 5 | 6)) => b as u8, _ => if canal <= 14 { 2 } else { 5 } };
                vus.push(Voisin { nom: txt(&r["ssid"]), canal, signal: nombre(&r["signal"]).unwrap_or(-100), bande, protege: r["encryption"]["enabled"] == true });
            }
        }
        if faits.is_empty() { return Err(tr("Le Wi-Fi est éteint : allume-le pour chercher les réseaux voisins", "The Wi-Fi is off: turn it on to look for nearby networks").into()); }
        vus.sort_by_key(|v| (v.bande, -v.signal));
        self.voisins = vus;
        Ok(())
    }

    fn lire_journal(&mut self) -> Res<()> {
        let v = self.appel("log", "read", json!({"lines": 300, "stream": false, "oneshot": true}))?;
        // L'heure du journal est celle du monde entier : on l'affiche à l'heure de ce PC.
        let ecart = heure_locale() - std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        self.journal = v["log"].as_array().into_iter().flatten().rev().map(|l| {
            let s = (nombre(&l["time"]).unwrap_or(0) / 1000 + (ecart + 30).div_euclid(60) * 60).rem_euclid(86400);
            format!("{:02}:{:02}:{:02}  {}", s / 3600, s / 60 % 60, s % 60, txt(&l["msg"]).trim())
        }).collect();
        Ok(())
    }

    fn programmer(&mut self, h: &Horaires) -> Res<()> {
        let avant = self.crontab()?;
        if h.actif {
            let i = self.appel("system", "info", json!({}))?;
            let d = nombre(&i["localtime"]).map_or(0, |t| (t - heure_locale()) / 60);
            if d.abs() > 5 { return Err(f!("L'horloge du routeur n'est pas à l'heure ({d:+} min) : le Wi-Fi se couperait au mauvais moment. Règle-la d'abord dans l'onglet Système" => "The router's clock is wrong ({d:+} min): the Wi-Fi would turn off at the wrong time. Set it first in the System tab")); }
        }
        let apres = ecrire_cron(&avant, h);
        self.appel("file", "write", json!({"path": CRONTAB, "data": apres, "mode": 0o600}))?;
        if self.crontab()? != apres { return Err(tr("Les tâches planifiées n'ont pas été enregistrées correctement", "The scheduled tasks were not saved correctly").into()); }
        self.appel("rc", "init", json!({"name": "cron", "action": "restart"}))?;
        // Changé pendant une coupure : personne d'autre ne rallumerait le Wi-Fi.
        let st = self.appel("network.wireless", "status", json!({}))?;
        if st.as_object().into_iter().flatten().any(|(_, r)| r["up"] == false && r["disabled"] != true) { self.appel("file", "exec", json!({"command": "/sbin/wifi", "params": ["up"]}))?; }
        Ok(())
    }

    /// None : ce n'est pas une action de ce fichier.
    pub(super) fn agir_plus(&mut self, a: &Action, replique: bool) -> Option<Res<()>> {
        Some(match a {
            Action::Puissance(r, v) if v == "auto" => self.config("wireless").and_then(|c| if c[r]["txpower"].is_null() { Ok(()) } else { self.modifier("wireless", vec![("delete", json!({"section": r, "option": "txpower"}))]) }),
            Action::Puissance(r, v) => self.regler_radio(r, json!({"txpower": v})),
            Action::Largeur(r, v) => self.regler_radio(r, json!({"htmode": v})),
            Action::NommerRouteur(n) if !nom_valide(n) => Err(tr("OpenWrt n'accepte que des lettres sans accent, des chiffres et des tirets", "OpenWrt only accepts unaccented letters, digits and hyphens").into()),
            Action::NommerRouteur(n) => self.section_systeme().and_then(|s| self.modifier("system", vec![("set", json!({"section": s, "values": {"hostname": n}}))])),
            Action::Fuseau(zone, posix) => self.section_systeme().and_then(|s| self.modifier("system", vec![("set", json!({"section": s, "values": {"zonename": zone, "timezone": posix}}))]))
                .and_then(|_| self.appel("rc", "init", json!({"name": "cron", "action": "restart"})).map(|_| ())),
            Action::Service(n, quoi) if CACHES.contains(&n.as_str()) || (n == "dnsmasq" && quoi == "stop") => Err(tr("Ce service est indispensable au routeur", "This service is essential to the router").into()),
            Action::Service(n, quoi) => self.appel("rc", "init", json!({"name": n, "action": quoi})).map(|_| ()),
            Action::Voisins => self.chercher_voisins(),
            Action::Journal => self.lire_journal(),
            Action::Horaires(h) => self.programmer(h),
            Action::Ejecter(mac) => self.ejecter(mac),
            Action::Bloquer(mac, oui) if replique => self.filtrer(mac, *oui),
            Action::Reconnecter => self.principal().and_then(|p| p.wan.ok_or(tr("Connexion Internet introuvable", "Internet connection not found").into())).and_then(|w| {
                let bas = self.appel("network.interface", "down", json!({"interface": w}));
                sleep(PAUSE / 2);
                // Rallumée quoi qu'il arrive.
                self.appel("network.interface", "up", json!({"interface": w})).and(bas).map(|_| ())
            }),
            _ => return None,
        })
    }

    fn ejecter(&mut self, mac: &str) -> Res<()> {
        for (_, dev) in self.interfaces_wifi()? {
            let v = self.appel("iwinfo", "assoclist", json!({"device": dev}))?;
            if v["results"].as_array().into_iter().flatten().any(|c| txt(&c["mac"]).eq_ignore_ascii_case(mac)) {
                return self.appel(&format!("hostapd.{dev}"), "del_client", json!({"addr": mac.to_lowercase(), "reason": 5, "deauth": true, "ban_time": 60000})).map(|_| ());
            }
        }
        Err(tr("Cet appareil n'est plus sur le Wi-Fi de ce routeur", "This device is no longer on this router's Wi-Fi").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horaires_dans_les_taches() {
        let autres = "30 4 * * * /etc/init.d/adblock reload\n";
        let h = Horaires { actif: true, coupures: vec![Coupure { jour: 1, debut: 60, fin: 390 }, Coupure { jour: 7, debut: 1410, fin: 360 }] };
        let t = ecrire_cron(autres, &h);
        assert_eq!(t, "30 4 * * * /etc/init.d/adblock reload\n0 1 * * 1 /sbin/wifi down # gipdada-wifi 1 60 390\n30 6 * * 1 /sbin/wifi up # gipdada-wifi 1 60 390\n30 23 * * 0 /sbin/wifi down # gipdada-wifi 7 1410 360\n0 6 * * 1 /sbin/wifi up # gipdada-wifi 7 1410 360\n");
        assert_eq!(lire_cron(&t), h);
        let arret = Horaires { actif: false, ..h.clone() };
        let t = ecrire_cron(&t, &arret);
        assert!(t.lines().skip(1).all(|l| l.starts_with('#')) && t.lines().count() == 5);
        assert_eq!(lire_cron(&t), arret);
        assert_eq!(ecrire_cron(&t, &Horaires::default()), autres);
    }

    #[test]
    fn les_vraies_prises() {
        assert_eq!([vitesse("1000F"), vitesse("2500F"), vitesse("100H"), vitesse("-1F")], ["1 Gb/s", "2,5 Gb/s", "100 Mb/s (half duplex)", ""]);
        let v = json!({"eth0": {"devtype": "ethernet", "carrier": true, "speed": "2500F"}, "wan": {"devtype": "dsa", "carrier": true, "speed": "1000F", "link-supported": ["10baseT-H", "1000baseT-F", "100baseT-F"], "statistics": {"rx_bytes": 5}}, "lan2": {"devtype": "dsa", "carrier": false, "speed": "10H"}, "br-lan": {"devtype": "bridge"}});
        let l = prises(&v);
        assert_eq!(l.iter().map(|p| (p.nom.as_str(), p.branchee, p.vitesse.as_str(), p.max, p.recu)).collect::<Vec<_>>(), [("lan2", false, "", 0, 0), ("wan", true, "1 Gb/s", 1000, 5)]);
    }
}
