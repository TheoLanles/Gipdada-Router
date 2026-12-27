//! Cadence d'affichage. Le vsync d'OpenGL ratait un rafraîchissement sur deux (82 images par seconde sur un écran à 165 Hz) :
//! il est coupé, et l'app attend elle-même entre deux images pour ne pas dépasser l'écran.
use std::{thread, time::{Duration, Instant}};

#[link(name = "user32")]
extern "system" {
    fn MonitorFromWindow(h: isize, drapeaux: u32) -> isize;
    fn GetMonitorInfoW(ecran: isize, infos: *mut u32) -> i32;
    fn EnumDisplaySettingsW(nom: *const u16, mode: u32, reglage: *mut u32) -> i32;
}

/// Rafraîchissement de l'écran où est la fenêtre, en hertz.
fn frequence(fenetre: isize) -> Option<u32> {
    if fenetre == 0 { return None; }
    // MONITORINFOEXW : 104 octets, le nom de l'écran commence à l'octet 40.
    let mut infos = [0u32; 26];
    infos[0] = 104;
    // MONITOR_DEFAULTTONEAREST.
    if unsafe { GetMonitorInfoW(MonitorFromWindow(fenetre, 2), infos.as_mut_ptr()) } == 0 { return None; }
    // DEVMODEW : 220 octets, sa taille à l'octet 68 et la fréquence à l'octet 184.
    let mut mode = [0u32; 55];
    mode[17] = 220;
    // ENUM_CURRENT_SETTINGS.
    if unsafe { EnumDisplaySettingsW(infos[10..].as_ptr().cast(), u32::MAX, mode.as_mut_ptr()) } == 0 { return None; }
    Some(mode[46])
}

/// Durée d'une image. Windows répond 0 ou 1 pour « fréquence par défaut », et un écran virtuel n'importe quoi.
fn periode(hz: Option<u32>) -> Duration { Duration::from_secs_f64(1.0 / hz.filter(|h| (24..=1000).contains(h)).unwrap_or(60) as f64) }

pub struct Cadence { periode: Duration, prochaine: Instant }

impl Cadence {
    pub fn new(fenetre: isize) -> Self { Self { periode: periode(frequence(fenetre)), prochaine: Instant::now() } }

    /// L'écran, ou sa fréquence, a pu changer.
    pub fn suivre(&mut self, fenetre: isize) { self.periode = periode(frequence(fenetre)); }

    /// Attente avant cette image. Une image en retard ne décale pas les suivantes ; après une pause, on repart de maintenant.
    fn avancer(&mut self, t: Instant) -> Duration {
        let attente = self.prochaine.saturating_duration_since(t).min(self.periode);
        let debut = if t.saturating_duration_since(self.prochaine) < self.periode { self.prochaine.min(t + self.periode) } else { t };
        self.prochaine = debut + self.periode;
        attente
    }

    /// À appeler au début de chaque image. Rien à attendre pour la première après une pause.
    pub fn attendre(&mut self) {
        let d = self.avancer(Instant::now());
        if !d.is_zero() { thread::sleep(d); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequences_bizarres() {
        assert_eq!([None, Some(0), Some(1), Some(60)].map(periode), [periode(Some(60)); 4]);
        assert_eq!(periode(Some(200)), Duration::from_millis(5));
    }

    #[test]
    fn rythme_regulier() {
        let ms = Duration::from_millis;
        let t = Instant::now() + ms(100);
        let mut c = Cadence { periode: ms(10), prochaine: t };
        // Première image tout de suite, la suivante demandée 3 ms après attend les 7 autres.
        assert_eq!(c.avancer(t), ms(0));
        assert_eq!(c.avancer(t + ms(3)), ms(7));
        // Réveil 1 ms trop tard : le retard est rattrapé, pas ajouté.
        assert_eq!(c.avancer(t + ms(14)), ms(6));
        // Après une longue pause, ni attente ni rafale.
        assert_eq!(c.avancer(t + ms(500)), ms(0));
        assert_eq!(c.avancer(t + ms(501)), ms(9));
    }
}
