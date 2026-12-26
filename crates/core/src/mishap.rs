//! Une erreur de programmation n'arrête que ce qu'elle touche : un message du jeu, un clic, un regard à l'écran. L'appli continue.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread::sleep;
use std::time::Duration;

#[cfg(not(panic = "unwind"))]
compile_error!("Sans `panic = \"unwind\"`, la moindre erreur ferme l'appli : rien ne peut être rattrapé.");

const LONGEST: Duration = Duration::from_secs(300);

thread_local! {
    static CAUGHT: Cell<u32> = const { Cell::new(0) };
}
static SEEN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
static NEWS: AtomicBool = AtomicBool::new(false);

/// Fait `work`, ou rend `None` si une erreur l'a arrêté en route. Ce qu'il changeait peut être à moitié fait : c'est à l'appelant
/// de l'oublier ou de le relire. Un verrou qu'il tenait se reprend avec `into_inner`, comme partout dans l'appli.
pub fn attempt<T>(work: impl FnOnce() -> T) -> Option<T> {
    CAUGHT.set(CAUGHT.get() + 1);
    let done = catch_unwind(AssertUnwindSafe(work));
    CAUGHT.set(CAUGHT.get() - 1);
    done.ok()
}

/// L'erreur en cours dans ce fil va être rattrapée.
pub fn caught() -> bool {
    CAUGHT.get() > 0
}

/// Répète `turn` sans fin. Après une erreur, il attend de plus en plus longtemps : la même reviendrait sans doute aussitôt.
pub fn forever(mut turn: impl FnMut()) {
    let mut failed = 0;
    loop {
        failed = if attempt(&mut turn).is_some() { 0 } else { failed + 1 };
        sleep(pause(failed));
    }
}

/// Attente après tant d'erreurs de suite.
fn pause(failed: u32) -> Duration {
    match failed {
        0 => Duration::ZERO,
        n => Duration::from_secs(1 << (n - 1).min(10)).min(LONGEST),
    }
}

/// Vrai la première fois que cette erreur arrive depuis le lancement : elle n'est notée qu'une fois.
pub fn first_time(place: &str) -> bool {
    // Rattrapée, elle n'a arrêté aucune demande d'une fenêtre.
    if !caught() {
        NEWS.store(true, Ordering::Relaxed);
    }
    SEEN.lock().unwrap_or_else(|e| e.into_inner()).insert(place.into())
}

/// Une erreur que personne ne rattrape est arrivée depuis la dernière question : une demande d'une fenêtre s'est peut-être perdue.
pub fn news() -> bool {
    NEWS.swap(false, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_erreur_n_arrete_que_son_travail() {
        let list = Mutex::new(vec![1, 2]);
        assert!(!caught());
        let broken = attempt(|| {
            assert!(caught());
            let mut list = list.lock().unwrap();
            list.push(3);
            assert_eq!(attempt(|| list.len()), Some(3), "l'un dans l'autre");
            assert!(caught());
            let far = list.len() + 6;
            list[far]
        });
        assert_eq!((broken, caught()), (None, false));
        assert_eq!(list.lock().unwrap_or_else(|e| e.into_inner()).len(), 3, "le verrou reste utilisable");
        assert_eq!(attempt(|| 5), Some(5));
    }
    #[test]
    fn la_meme_erreur_ne_tourne_pas_en_boucle() {
        let waits: Vec<u64> = (0..12).map(|n| pause(n).as_secs()).collect();
        assert_eq!(waits, [0, 1, 2, 4, 8, 16, 32, 64, 128, 256, 300, 300]);
        assert_eq!(pause(u32::MAX), LONGEST);
    }
    #[test]
    fn notee_une_seule_fois() {
        assert!(first_time("fair.rs:12") && !first_time("fair.rs:12") && first_time("wire.rs:9"));
        assert!(news() && !news());
        attempt(|| first_time("wire.rs:9"));
        assert!(!news(), "rattrapée : aucune demande n'est perdue");
    }
}
