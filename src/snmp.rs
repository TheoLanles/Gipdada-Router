//! SNMP v1 et v2c, en lecture seule : seules des demandes « get » existent ici, aucune écriture.
use std::{net::UdpSocket, time::Duration};

#[derive(Clone, Debug, PartialEq)]
pub enum Val { Nombre(u64), Octets(Vec<u8>), Oid(Vec<u32>), /** Objet absent, ou fin de la table. */ Rien }

impl Val {
    pub fn nombre(&self) -> Option<u64> { if let Val::Nombre(n) = self { Some(*n) } else { None } }
    /// Texte propre, sur une ligne.
    pub fn texte(&self) -> String { if let Val::Octets(o) = self { String::from_utf8_lossy(o).replace('\0', "").split_whitespace().collect::<Vec<_>>().join(" ") } else { String::new() } }
}

pub fn oid(s: &str) -> Vec<u32> { s.split('.').filter_map(|n| n.parse().ok()).collect() }

fn bloc(genre: u8, c: &[u8]) -> Vec<u8> {
    let mut v = vec![genre];
    if c.len() < 128 { v.push(c.len() as u8) } else { v.extend([0x82, (c.len() >> 8) as u8, c.len() as u8]) }
    v.extend(c);
    v
}

fn entier(n: u32) -> Vec<u8> {
    let o = n.to_be_bytes();
    // Le plus court possible, mais jamais négatif.
    let i = (0..3).find(|i| o[*i] != 0 || o[i + 1] & 0x80 != 0).unwrap_or(3);
    let mut c = o[i..].to_vec();
    if c[0] & 0x80 != 0 { c.insert(0, 0); }
    bloc(2, &c)
}

fn ecrire_oid(o: &[u32]) -> Vec<u8> {
    let mut c = vec![];
    let premiers = o.first().unwrap_or(&1) * 40 + o.get(1).unwrap_or(&3);
    for n in std::iter::once(&premiers).chain(o.iter().skip(2)) {
        for d in (0..5).rev() { let x = n >> (7 * d); if x > 0 || d == 0 { c.push((x & 0x7f) as u8 | if d > 0 { 0x80 } else { 0 }); } }
    }
    bloc(6, &c)
}

/// Lit un bloc : (genre, contenu, suite). None si le paquet est abîmé.
fn lire(b: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (g, l) = (*b.first()?, *b.get(1)? as usize);
    let (n, d) = if l < 128 { (l, 2) } else { let k = l & 0x7f; if k > 3 { return None; } (b.get(2..2 + k)?.iter().fold(0, |a, x| a << 8 | *x as usize), 2 + k) };
    Some((g, b.get(d..d.checked_add(n)?)?, &b[d + n..]))
}

fn lire_oid(c: &[u8]) -> Vec<u32> {
    let (mut l, mut n) = (vec![], 0u32);
    for x in c { n = n << 7 | (*x & 0x7f) as u32; if x & 0x80 == 0 { l.push(n); n = 0; } }
    if let Some(p) = l.first().copied() { let a = (p / 40).min(2); l.splice(0..1, [a, p - a * 40]); }
    l
}

fn valeur(g: u8, c: &[u8]) -> Val {
    match g {
        2 | 0x41 | 0x42 | 0x43 | 0x46 => Val::Nombre(c.iter().skip_while(|x| **x == 0).take(8).fold(0, |a, x| a << 8 | *x as u64)),
        4 | 0x40 | 0x44 => Val::Octets(c.to_vec()),
        6 => Val::Oid(lire_oid(c)),
        _ => Val::Rien,
    }
}

pub struct Snmp { s: UdpSocket, communaute: String, v2: bool, numero: u32 }

impl Snmp {
    /// `port` : 161, sauf dans les essais.
    pub fn new(ip: &str, port: u16, communaute: &str, attente: Duration) -> Option<Self> {
        let s = UdpSocket::bind("0.0.0.0:0").ok()?;
        s.connect((ip, port)).ok()?;
        s.set_read_timeout(Some(attente)).ok()?;
        Some(Self { s, communaute: communaute.into(), v2: true, numero: std::process::id() & 0xffff })
    }

    /// Cherche la version que parle l'appareil. Faux : il ne répond pas, ou refuse cette communauté (SNMP ne dit pas lequel).
    pub fn repond(&mut self) -> bool {
        for v2 in [true, false] {
            self.v2 = v2;
            if self.get(&["1.3.6.1.2.1.1.3.0"]).is_some_and(|l| l[0] != Val::Rien) { return true; }
        }
        false
    }

    fn demander(&mut self, genre: u8, oids: &[Vec<u32>], suite: u32) -> Option<Vec<(Vec<u32>, Val)>> {
        self.numero += 1;
        let vars: Vec<u8> = oids.iter().flat_map(|o| bloc(0x30, &[ecrire_oid(o), vec![5, 0]].concat())).collect();
        let pdu = bloc(genre, &[entier(self.numero), entier(0), entier(suite), bloc(0x30, &vars)].concat());
        let paquet = bloc(0x30, &[entier(self.v2 as u32), bloc(4, self.communaute.as_bytes()), pdu].concat());
        let mut t = [0u8; 65_000];
        for _ in 0..2 {
            self.s.send(&paquet).ok()?;
            // Une vieille réponse en retard est sautée.
            while let Ok(n) = self.s.recv(&mut t) { if let Some((id, r)) = reponse(&t[..n]) { if id == self.numero as u64 { return Some(r); } } }
        }
        None
    }

    pub fn get(&mut self, oids: &[&str]) -> Option<Vec<Val>> {
        let l: Vec<Vec<u32>> = oids.iter().map(|o| oid(o)).collect();
        let r = self.demander(0xa0, &l, 0)?;
        // En v1, un seul objet absent fait échouer toute la demande.
        if r.len() == l.len() && !(r.iter().all(|x| x.1 == Val::Rien) && l.len() > 1) { return Some(r.into_iter().map(|x| x.1).collect()); }
        Some(l.into_iter().map(|o| self.demander(0xa0, &[o], 0).and_then(|r| r.into_iter().next()).map_or(Val::Rien, |x| x.1)).collect())
    }

    /// Colonne d'une table : (ce qui suit `base` dans l'identifiant, valeur).
    pub fn colonne(&mut self, base: &str) -> Vec<(Vec<u32>, Val)> {
        let base = oid(base);
        let (mut l, mut ici) = (vec![], base.clone());
        while l.len() < 4000 {
            let Some(r) = (if self.v2 { self.demander(0xa5, &[ici.clone()], 30) } else { self.demander(0xa1, &[ici.clone()], 0) }) else { break };
            if r.is_empty() { break; }
            for (o, v) in r {
                // Certains vieux switchs tournent en rond : on s'arrête dès que la liste n'avance plus.
                if v == Val::Rien || !o.starts_with(&base) || o <= ici { return l; }
                l.push((o[base.len()..].to_vec(), v));
                ici = o;
            }
        }
        l
    }
}

/// (numéro, objets) d'une réponse sans erreur ; une erreur donne une liste vide.
fn reponse(b: &[u8]) -> Option<(u64, Vec<(Vec<u32>, Val)>)> {
    let (_, m, _) = lire(b)?;
    let (_, _, m) = lire(m)?;
    let (_, _, m) = lire(m)?;
    let (0xa2, p, _) = lire(m)? else { return None };
    let (_, id, p) = lire(p)?;
    let (_, erreur, p) = lire(p)?;
    let (_, _, p) = lire(p)?;
    let (_, mut vars, _) = lire(p)?;
    let mut l = vec![];
    while let Some((0x30, v, reste)) = lire(vars) {
        vars = reste;
        let (_, o, v) = lire(v)?;
        let (g, c, _) = lire(v)?;
        l.push((lire_oid(o), valeur(g, c)));
    }
    if erreur.iter().any(|x| *x != 0) { l.clear(); }
    Some((valeur(2, id).nombre()?, l))
}

/// Faux switch pour les essais : répond « get », « suivant » et « suivants » à partir d'une liste d'objets. `v1` : ne parle que l'ancienne version.
#[cfg(test)]
pub mod essais {
    use super::*;
    pub fn serveur(communaute: &'static str, v1: bool, objets: Vec<(&'static str, Val)>) -> u16 {
        let s = UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = s.local_addr().unwrap().port();
        let mut l: Vec<(Vec<u32>, Val)> = objets.into_iter().map(|(o, v)| (oid(o), v)).collect();
        l.sort_by(|a, b| a.0.cmp(&b.0));
        std::thread::spawn(move || {
            let mut t = [0u8; 4000];
            while let Ok((n, qui)) = s.recv_from(&mut t) {
                let (_, m, _) = lire(&t[..n]).unwrap();
                let (_, version, m) = lire(m).unwrap();
                let (_, c, m) = lire(m).unwrap();
                if c != communaute.as_bytes() || (v1 && version != [0]) { continue; }
                let (genre, p, _) = lire(m).unwrap();
                let (_, id, p) = lire(p).unwrap();
                let (_, _, p) = lire(p).unwrap();
                let (_, suite, p) = lire(p).unwrap();
                let (_, mut vars, _) = lire(p).unwrap();
                let (mut r, mut erreur) = (vec![], 0);
                while let Some((_, v, reste)) = lire(vars) {
                    vars = reste;
                    let o = lire_oid(lire(v).unwrap().1);
                    let suivants: Vec<_> = if genre == 0xa0 { l.iter().filter(|x| x.0 == o).take(1).collect() } else { l.iter().filter(|x| x.0 > o).take(if genre == 0xa5 { valeur(2, suite).nombre().unwrap() as usize } else { 1 }).collect() };
                    if suivants.is_empty() { if v1 { erreur = 2; } r.push(bloc(0x30, &[ecrire_oid(&o), vec![if v1 { 5 } else { 0x82 }, 0]].concat())); }
                    for (o, v) in suivants {
                        let v = match v { Val::Nombre(n) => bloc(0x46, &n.to_be_bytes()), Val::Octets(o) => bloc(4, o), Val::Oid(o) => ecrire_oid(o), Val::Rien => vec![5, 0] };
                        r.push(bloc(0x30, &[ecrire_oid(o), v].concat()));
                    }
                }
                let pdu = bloc(0xa2, &[bloc(2, id), entier(erreur), entier(0), bloc(0x30, &r.concat())].concat());
                let _ = s.send_to(&bloc(0x30, &[bloc(2, version), bloc(4, c), pdu].concat()), qui);
            }
        });
        port
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codage() {
        assert_eq!(ecrire_oid(&oid("1.3.6.1.4.1.11863")), [6, 7, 0x2b, 6, 1, 4, 1, 0xdc, 0x57]);
        assert_eq!(lire_oid(lire(&ecrire_oid(&oid("1.3.6.1.4.1.11863.255.4294967295"))).unwrap().1), oid("1.3.6.1.4.1.11863.255.4294967295"));
        assert_eq!((entier(0), entier(127), entier(128), entier(70000)), (vec![2, 1, 0], vec![2, 1, 127], vec![2, 2, 0, 128], vec![2, 3, 1, 0x11, 0x70]));
        // Paquets abîmés : jamais de panique.
        for b in [&[][..], &[0x30], &[0x30, 0x84, 1, 1, 1, 1], &[0x30, 5, 2, 1], &[0x30, 0x82, 0xff, 0xff, 0]] { assert!(reponse(b).is_none()); }
    }
    #[test]
    fn deux_versions() {
        for v1 in [false, true] {
            let p = essais::serveur("secret", v1, vec![("1.3.6.1.2.1.1.3.0", Val::Nombre(4200)), ("1.3.6.1.2.1.2.2.1.2.1", Val::Octets(b"Port 1".into())), ("1.3.6.1.2.1.2.2.1.2.2", Val::Octets(b"Port 2".into())), ("1.3.6.1.2.1.2.2.1.3.1", Val::Nombre(6))]);
            let s = |c: &str| Snmp::new("127.0.0.1", p, c, Duration::from_millis(80)).unwrap();
            assert!(!s("public").repond());
            let mut s = s("secret");
            assert!(s.repond() && s.v2 != v1);
            assert_eq!(s.colonne("1.3.6.1.2.1.2.2.1.2").iter().map(|x| (x.0[0], x.1.texte())).collect::<Vec<_>>(), [(1, "Port 1".to_string()), (2, "Port 2".to_string())]);
            assert_eq!(s.get(&["1.3.6.1.2.1.1.3.0", "1.3.6.1.2.1.1.5.0"]).unwrap(), [Val::Nombre(4200), Val::Rien]);
        }
    }
}
