//! Icône des raccourcis épinglés. Windows garde les icônes en mémoire : après un changement de logo, la barre des tâches
//! et le menu Démarrer montreraient encore l'ancien. Au premier lancement avec un nouveau logo, l'app fait relire les siens.
use sha2::{Digest, Sha256};
use std::{ffi::c_void, os::windows::ffi::OsStrExt, path::{Path, PathBuf}, ptr::null_mut, time::SystemTime};

const ICONE: &[u8] = include_bytes!("../ressources/icone.ico");

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const SUITE: [u8; 8] = [0xC0, 0, 0, 0, 0, 0, 0, 0x46];
const LIEN: Guid = Guid(0x0002_1401, 0, 0, SUITE);
const ILIEN: Guid = Guid(0x0002_14F9, 0, 0, SUITE);
const IFICHIER: Guid = Guid(0x0000_010B, 0, 0, SUITE);

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(r: *mut c_void, mode: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(classe: *const Guid, dans: *mut c_void, contexte: u32, interface: *const Guid, objet: *mut Objet) -> i32;
}
#[link(name = "shell32")]
extern "system" { fn SHChangeNotify(quoi: i32, drapeaux: u32, a: *const c_void, b: *const c_void); }

type Objet = *mut *const usize;
/// Fonction n° `$n` d'un objet COM.
macro_rules! com { ($o:expr, $n:expr, ($($t:ty),*), $($a:expr),*) => { std::mem::transmute::<usize, unsafe extern "system" fn(Objet, $($t),*) -> i32>(*(*$o).add($n))($o, $($a),*) } }

fn large(p: &Path) -> Vec<u16> { p.as_os_str().encode_wide().chain([0]).collect() }
fn texte(t: &[u16]) -> String { String::from_utf16_lossy(&t[..t.iter().position(|c| *c == 0).unwrap_or(t.len())]) }

/// Un raccourci ouvert. COM doit être prêt dans le fil.
struct Raccourci { lien: Objet, fichier: Objet, chemin: PathBuf }

impl Raccourci {
    fn ouvrir(chemin: &Path) -> Option<Self> {
        let mut r = Self { lien: null_mut(), fichier: null_mut(), chemin: chemin.into() };
        // CLSCTX_INPROC_SERVER, QueryInterface, puis IPersistFile::Load en lecture et écriture partagée.
        unsafe {
            if CoCreateInstance(&LIEN, null_mut(), 1, &ILIEN, &mut r.lien) < 0 { return None; }
            if com!(r.lien, 0, (*const Guid, *mut Objet), &IFICHIER, &mut r.fichier) < 0 { return None; }
            (com!(r.fichier, 5, (*const u16, u32), large(chemin).as_ptr(), 0x40) >= 0).then_some(r)
        }
    }
    fn cible(&self) -> String {
        let mut t = [0u16; 1024];
        unsafe { com!(self.lien, 3, (*mut u16, i32, *mut c_void, u32), t.as_mut_ptr(), 1024, null_mut(), 0); }
        texte(&t)
    }
    /// Fichier choisi pour l'icône. Vide : celle du programme.
    fn icone(&self) -> String {
        let (mut t, mut n) = ([0u16; 1024], 0i32);
        unsafe { com!(self.lien, 16, (*mut u16, i32, *mut i32), t.as_mut_ptr(), 1024, &mut n); }
        texte(&t)
    }
    fn changer_icone(&self, exe: &Path) -> bool {
        unsafe { com!(self.lien, 17, (*const u16, i32), large(exe).as_ptr(), 0) >= 0 && com!(self.fichier, 6, (*const u16, i32), large(&self.chemin).as_ptr(), 1) >= 0 }
    }
}

impl Drop for Raccourci {
    fn drop(&mut self) { for o in [self.fichier, self.lien] { if !o.is_null() { unsafe { com!(o, 2, (),); } } } }
}

/// Le .msi donnait à son raccourci une copie de l'icône, effacée à la mise à jour suivante. Une icône choisie par l'utilisateur est gardée.
fn du_msi(icone: &str) -> bool { icone.to_lowercase().contains(r"\installer\{") }

fn raccourcis(d: &Path, niveau: u8, vus: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) { vus.push(p); }
        else if niveau > 0 && e.file_type().is_ok_and(|t| t.is_dir()) { raccourcis(&p, niveau - 1, vus); }
    }
}

/// Fait relire l'icône de `exe` par Windows, avec les raccourcis de `dossiers` qui l'ouvrent. Rend leur nombre.
fn rafraichir(exe: &Path, dossiers: &[PathBuf]) -> usize {
    let prevenir = |quoi: i32, p: Option<&Path>| { let l = p.map(large); unsafe { SHChangeNotify(quoi, if l.is_some() { 5 } else { 0 }, l.as_ref().map_or(null_mut(), |l| l.as_ptr() as *mut c_void), null_mut()) } };
    let mut vus = vec![];
    for d in dossiers { raccourcis(d, 2, &mut vus); }
    let ici = exe.to_string_lossy().to_lowercase();
    let pret = unsafe { CoInitializeEx(null_mut(), 2) } >= 0;
    // SHCNE_UPDATEITEM pour le programme et chaque raccourci, SHCNE_ASSOCCHANGED pour vider les icônes gardées.
    prevenir(0x2000, Some(exe));
    let mut n = 0;
    for p in vus {
        let Some(r) = Raccourci::ouvrir(&p).filter(|r| r.cible().to_lowercase() == ici) else { continue };
        if du_msi(&r.icone()) { r.changer_icone(exe); }
        drop(r);
        // Le menu Démarrer regarde la date du raccourci. Sans droit d'écriture, tant pis : l'installateur l'a déjà refait.
        if let Ok(f) = std::fs::File::options().write(true).open(&p) { let _ = f.set_modified(SystemTime::now()); }
        prevenir(0x2000, Some(&p));
        n += 1;
    }
    prevenir(0x0800_0000, None);
    if pret { unsafe { CoUninitialize(); } }
    n
}

/// Une seule fois par logo et par emplacement de l'app.
pub fn suivre_logo() {
    let (Some(note), Ok(exe)) = (crate::dossier().map(|d| d.join("logo.txt")), std::env::current_exe()) else { return };
    let vu = format!("{:x} {}", Sha256::digest(ICONE), exe.display());
    if std::fs::read_to_string(&note).is_ok_and(|n| n == vu) { return; }
    std::thread::spawn(move || {
        let v = |n: &str, suite: &str| std::env::var_os(n).map(|d| PathBuf::from(d).join(suite));
        let dossiers: Vec<_> = [v("APPDATA", r"Microsoft\Internet Explorer\Quick Launch\User Pinned"), v("APPDATA", r"Microsoft\Windows\Start Menu"), v("ProgramData", r"Microsoft\Windows\Start Menu"), v("USERPROFILE", "Desktop"), v("PUBLIC", "Desktop")].into_iter().flatten().collect();
        rafraichir(&exe, &dossiers);
        let _ = std::fs::write(note, vu);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seulement_nos_raccourcis() {
        let d = std::env::temp_dir().join(format!("gipdada-raccourcis-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sous")).unwrap();
        let (exe, autre) = (std::env::current_exe().unwrap(), PathBuf::from(r"C:\Windows\explorer.exe"));
        unsafe { CoInitializeEx(null_mut(), 2); }
        let creer = |nom: &str, cible: &Path, icone: &str| unsafe {
            let mut r = Raccourci { lien: null_mut(), fichier: null_mut(), chemin: d.join(nom) };
            assert!(CoCreateInstance(&LIEN, null_mut(), 1, &ILIEN, &mut r.lien) >= 0 && com!(r.lien, 0, (*const Guid, *mut Objet), &IFICHIER, &mut r.fichier) >= 0);
            assert!(com!(r.lien, 20, (*const u16), large(cible).as_ptr()) >= 0 && (icone.is_empty() || com!(r.lien, 17, (*const u16, i32), large(Path::new(icone)).as_ptr(), 0) >= 0));
            assert!(com!(r.fichier, 6, (*const u16, i32), large(&r.chemin).as_ptr(), 1) >= 0);
            std::fs::File::options().write(true).open(&r.chemin).unwrap().set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000)).unwrap();
        };
        creer("nous.lnk", &exe, "");
        creer(r"sous\msi.lnk", &exe, r"C:\Windows\Installer\{7B0E3C52}\icone.ico");
        creer("choisie.lnk", &exe, r"C:\Windows\System32\shell32.dll");
        creer("autre.lnk", &autre, "");
        assert_eq!(rafraichir(&exe, std::slice::from_ref(&d)), 3);
        let icone = |n: &str| Raccourci::ouvrir(&d.join(n)).unwrap().icone().to_lowercase();
        // L'icône perdue du .msi devient celle de l'app ; celle choisie par l'utilisateur reste.
        assert_eq!((icone("nous.lnk"), icone(r"sous\msi.lnk"), icone("choisie.lnk")), (String::new(), exe.to_string_lossy().to_lowercase(), r"c:\windows\system32\shell32.dll".into()));
        let recent = |n: &str| std::fs::metadata(d.join(n)).unwrap().modified().unwrap().elapsed().unwrap().as_secs() < 60;
        assert_eq!((recent("nous.lnk"), recent("autre.lnk")), (true, false));
        unsafe { CoUninitialize(); }
        std::fs::remove_dir_all(d).unwrap();
    }
}
