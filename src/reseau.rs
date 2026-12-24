//! Réseaux auxquels ce PC est relié : adresses, masques et routeur par défaut.
use std::net::{Ipv4Addr, UdpSocket, SocketAddr};

#[link(name = "iphlpapi")]
extern "system" {
    fn GetIpAddrTable(table: *mut u32, taille: *mut u32, trier: i32) -> u32;
    fn GetIpNetTable(table: *mut u32, taille: *mut u32, trier: i32) -> u32;
    fn GetBestRoute(vers: u32, depuis: u32, route: *mut u32) -> u32;
}

/// Windows range les adresses dans l'ordre des octets du réseau.
fn adresse(n: u32) -> Ipv4Addr { Ipv4Addr::from(n.to_le_bytes()) }

/// (adresse du PC, masque) de chaque carte reliée à un réseau privé.
pub fn cartes() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    let mut taille = 0u32;
    unsafe { GetIpAddrTable(std::ptr::null_mut(), &mut taille, 0); }
    // Un peu de marge, si une carte arrive entre les deux appels.
    let mut t = vec![0u32; taille as usize / 4 + 32];
    taille = t.len() as u32 * 4;
    if unsafe { GetIpAddrTable(t.as_mut_ptr(), &mut taille, 0) } != 0 { return vec![]; }
    // Nombre de lignes, puis 6 mots par ligne : adresse, carte, masque, diffusion, réassemblage, état.
    t[1..].chunks_exact(6).take(t[0] as usize).map(|l| (adresse(l[0]), adresse(l[2]))).filter(|(a, _)| a.is_private()).collect()
}

/// Routeur par lequel ce PC va sur Internet.
pub fn passerelle() -> Option<Ipv4Addr> {
    let mut r = [0u32; 14];
    let ok = unsafe { GetBestRoute(u32::from_le_bytes([192, 0, 2, 1]), 0, r.as_mut_ptr()) } == 0;
    Some(adresse(r[3])).filter(|a| ok && a.is_private())
}

/// (adresse IP, adresse MAC) des appareils que Windows connaît déjà. Rien n'est envoyé sur le réseau.
pub fn voisins() -> Vec<(Ipv4Addr, String)> {
    let mut taille = 0u32;
    unsafe { GetIpNetTable(std::ptr::null_mut(), &mut taille, 0); }
    let mut t = vec![0u32; taille as usize / 4 + 96];
    taille = t.len() as u32 * 4;
    if unsafe { GetIpNetTable(t.as_mut_ptr(), &mut taille, 0) } != 0 { return vec![]; }
    // Nombre de lignes, puis 6 mots par ligne : carte, longueur de la MAC, MAC sur deux mots, adresse, type (2 : périmé).
    let l: Vec<(Ipv4Addr, String)> = t[1..].chunks_exact(6).take(t[0] as usize).filter(|l| l[1] == 6 && l[5] != 2).map(|l| {
        let m: Vec<String> = l[2].to_le_bytes().iter().chain(&l[3].to_le_bytes()[..2]).map(|b| format!("{b:02X}")).collect();
        (adresse(l[4]), m.join(":"))
    }).filter(|(a, _)| a.is_private()).collect();
    // Un répéteur peut répondre à la place des autres : une MAC pour plusieurs adresses ne prouve rien.
    l.iter().filter(|x| !l.iter().any(|y| y.1 == x.1 && y.0 != x.0)).cloned().collect()
}

/// Adresse du PC sur la route d'Internet. « connect » en UDP choisit la carte réseau mais n'envoie rien.
fn principale() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    match s.local_addr().ok()? { SocketAddr::V4(a) if a.ip().is_private() => Some(*a.ip()), _ => None }
}

pub fn meme(a: Ipv4Addr, b: Ipv4Addr, masque: Ipv4Addr) -> bool { u32::from(a) & u32::from(masque) == u32::from(b) & u32::from(masque) }

const M24: Ipv4Addr = Ipv4Addr::new(255, 255, 255, 0);

/// Masque du réseau où se trouve `ip`, tel que ce PC le connaît. Sinon, celui de presque toutes les maisons.
pub fn masque(ip: Ipv4Addr) -> Ipv4Addr {
    if cfg!(test) { return M24; }
    static CARTES: std::sync::OnceLock<Vec<(Ipv4Addr, Ipv4Addr)>> = std::sync::OnceLock::new();
    CARTES.get_or_init(cartes).iter().find(|(a, m)| u32::from(*m) != 0 && meme(*a, ip, *m)).map_or(M24, |c| c.1)
}

/// Adresses où chercher un routeur : lui d'abord, puis tout le voisinage. Un VPN ou une machine virtuelle ajoute sa carte : on regarde toutes les cartes.
pub fn a_chercher() -> Vec<Ipv4Addr> { liste(passerelle(), principale(), &cartes()) }

fn liste(passerelle: Option<Ipv4Addr>, principale: Option<Ipv4Addr>, cartes: &[(Ipv4Addr, Ipv4Addr)]) -> Vec<Ipv4Addr> {
    let moi: Vec<Ipv4Addr> = principale.into_iter().chain(cartes.iter().map(|c| c.0)).collect();
    let mut l: Vec<Ipv4Addr> = passerelle.into_iter().collect();
    // Les adresses les plus courantes des box, même hors du morceau de réseau parcouru.
    for (a, m) in cartes { l.push(Ipv4Addr::from((u32::from(*a) & u32::from(*m)) + 1)); }
    let mut blocs: Vec<[u8; 3]> = vec![];
    for a in passerelle.iter().chain(&moi) { let o = a.octets(); if !blocs.contains(&[o[0], o[1], o[2]]) { blocs.push([o[0], o[1], o[2]]); } }
    // Quatre morceaux de 254 adresses au plus : la recherche reste courte.
    for [a, b, c] in blocs.into_iter().take(4) { l.extend((1..=254).map(|d| Ipv4Addr::new(a, b, c, d))); }
    let mut vus = std::collections::HashSet::new();
    l.retain(|a| !moi.contains(a) && vus.insert(*a));
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ip(t: &str) -> Ipv4Addr { t.parse().unwrap() }

    #[test]
    fn cartes_lisibles() {
        for (a, m) in cartes() { assert!(a.is_private() && u32::from(m).leading_ones() == 32 - u32::from(m).trailing_zeros(), "{a} {m}"); }
    }
    #[test]
    fn voisins_lisibles() {
        for (a, m) in voisins() { assert!(a.is_private() && m.len() == 17, "{a} {m}"); }
    }
    #[test]
    fn ou_chercher() {
        // VPN devant, vrai réseau derrière, et une box en 192.168.0.1.
        let l = liste(Some(ip("192.168.0.1")), Some(ip("10.8.0.2")), &[(ip("192.168.0.20"), M24), (ip("10.8.0.2"), M24)]);
        assert_eq!((l[0], l.len()), (ip("192.168.0.1"), 254 * 2 - 2));
        assert!(!l.contains(&ip("10.8.0.2")) && l.contains(&ip("10.8.0.1")));
        assert!(liste(None, None, &[]).is_empty());
    }
    #[test]
    fn grands_reseaux() {
        assert!(meme(ip("10.0.3.9"), ip("10.0.0.1"), ip("255.255.252.0")) && !meme(ip("10.0.4.9"), ip("10.0.0.1"), ip("255.255.252.0")));
        // La box au début d'un grand réseau est essayée même si le PC est loin.
        assert!(liste(None, None, &[(ip("10.0.3.9"), ip("255.255.252.0"))]).contains(&ip("10.0.0.1")));
    }
}
