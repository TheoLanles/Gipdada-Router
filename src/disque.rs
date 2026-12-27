//! Écritures sur le disque hors du fil de la fenêtre : un antivirus ou un disque lent ne bloque plus une image. Un seul fil, l'ordre est gardé.
use std::sync::{mpsc::{channel, Sender}, Mutex, OnceLock};

type Tache = Box<dyn FnOnce() + Send>;
static FIL: OnceLock<Mutex<Sender<Tache>>> = OnceLock::new();

fn envoyer(t: Tache) {
    let fil = FIL.get_or_init(|| {
        let (tx, rx) = channel::<Tache>();
        std::thread::spawn(move || for t in rx { let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(t)); });
        Mutex::new(tx)
    });
    let _ = fil.lock().unwrap_or_else(|e| e.into_inner()).send(t);
}

/// La tâche ne doit ni écrire dans le journal ni appeler `finir` : elle s'attendrait elle-même.
pub fn plus_tard(t: impl FnOnce() + Send + 'static) { envoyer(Box::new(t)); }

/// Attend que tout soit écrit : avant d'effacer un fichier, qui reviendrait sinon, et avant de quitter.
pub fn finir() {
    if FIL.get().is_none() { return; }
    let (tx, rx) = channel();
    envoyer(Box::new(move || { let _ = tx.send(()); }));
    let _ = rx.recv();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dans_l_ordre_puis_fini() {
        let f = std::env::temp_dir().join(format!("gipdada-disque-{}", std::process::id()));
        for i in 0..20 { let f = f.clone(); plus_tard(move || { if i == 3 { panic!("essai"); } std::fs::write(f, i.to_string()).unwrap(); }); }
        finir();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "19");
        // Rien en attente : le fichier effacé ne revient pas.
        std::fs::remove_file(&f).unwrap();
        finir();
        assert!(!f.exists());
    }
}
