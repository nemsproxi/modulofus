//! Où passe le temps du lancement : écrit une fois, au calme, dans `demarrage.txt`. Le contrôle avant chaque publication et le
//! diagnostic le relisent.

use modulofus_win::game;
use std::path::Path;
use std::sync::Mutex;

const FILE: &str = "demarrage.txt";
/// Étapes du lancement, en millisecondes depuis la création du programme. `None` : c'est écrit.
static MARKS: Mutex<Option<Vec<(String, u64)>>> = Mutex::new(Some(Vec::new()));

/// Une étape est atteinte. Seule la première fois compte.
pub fn mark(what: &str) {
    if let Some(marks) = MARKS.lock().unwrap_or_else(|e| e.into_inner()).as_mut().filter(|m| m.iter().all(|(w, _)| w != what)) {
        marks.push((what.into(), game::age()));
    }
}

/// Le lancement est fini depuis un moment.
pub fn settle(folder: &Path) {
    if game::age() < 20_000 {
        return;
    }
    let Some(marks) = MARKS.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    let text: String = marks.iter().map(|(what, ms)| format!("{ms} ms {what}\n")).collect();
    let _ = std::fs::write(folder.join(FILE), text);
}

/// En une ligne, pour le diagnostic.
pub fn told(folder: &Path) -> String {
    let text = std::fs::read_to_string(folder.join(FILE)).unwrap_or_default();
    text.lines().collect::<Vec<_>>().join(", ")
}
