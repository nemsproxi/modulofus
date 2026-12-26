//! Le moteur complet sur de vraies fenêtres.
//! Ce fichier doit garder un nom qui commence par « dofus » : le programme de test porte ce nom,
//! et c'est ce qui fait passer ses fenêtres pour des comptes.
#![cfg(windows)]

mod common;

use common::*;
use modulofus_core::geometry::Layout;
use modulofus_core::input::{Action, InputEvent, MouseButton, Trigger};
use modulofus_core::settings::{ClickMethod, ModuleId, Settings};
use modulofus_win::{engine::{App, AppState, Ui}, game};
use std::sync::{Arc, Mutex};
use std::{thread, time::Duration};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::{IsZoomed, ShowWindow, SW_SHOWMAXIMIZED};

struct Log(Arc<Mutex<Vec<bool>>>, Arc<Mutex<Vec<AppState>>>);
impl Ui for Log {
    fn search(&self) {}
    fn state(&self, state: AppState) {
        self.1.lock().unwrap().push(state);
    }
    fn repeat(&self, on: bool) {
        self.0.lock().unwrap().push(on);
    }
}

struct Bench {
    app: Arc<App>,
    repeats: Arc<Mutex<Vec<bool>>>,
    states: Arc<Mutex<Vec<AppState>>>,
    dir: tempfile::TempDir,
}

/// Moteur dont l'utilisateur a déjà choisi toutes les fenêtres proposées.
fn bench() -> Bench {
    let b = fresh();
    if wait_for(|| !b.app.view().candidates.is_empty()) {
        b.app.choose_windows(b.app.view().candidates.iter().map(|c| c.id).collect());
    }
    b
}

fn fresh() -> Bench {
    known(&[], &[])
}

/// Lancé avec des personnages déjà acceptés, et d'autres déjà refusés.
fn known(remembered: &[&str], refused: &[&str]) -> Bench {
    let (dir, repeats) = (tempfile::tempdir().unwrap(), Arc::new(Mutex::new(Vec::new())));
    let names = |l: &[&str]| l.iter().map(|n| n.to_string()).collect();
    let settings = Settings { remembered: names(remembered), refused: names(refused), ..Settings::default() };
    modulofus_core::settings::save(&dir.path().join("settings.json"), &settings).unwrap();
    let states = Arc::new(Mutex::new(Vec::new()));
    let app = App::start(Log(repeats.clone(), states.clone()), dir.path().join("settings.json"), "1.2.3");
    Bench { app, repeats, states, dir }
}

impl Bench {
    fn names(&self) -> Vec<Option<String>> {
        self.app.view().accounts.into_iter().map(|a| a.name).collect()
    }
    fn press(&self, trigger: Trigger, x: i32, y: i32) -> bool {
        let event = |down, time_ms| InputEvent {
            trigger, down, x, y, time_ms, injected: false, under_cursor: game::at(x, y),
        };
        let swallowed = self.app.on_input(&event(true, 1000));
        self.app.on_input(&event(false, 1060));
        swallowed
    }
}

/// Met une fenêtre devant et attend que Windows l'ait fait.
fn bring(w: &TestWindow) {
    game::activate(w.0);
    assert!(wait_for(|| game::foreground() == Some(w.0)), "devant : {:?}", game::foreground());
}

const X2: Trigger = Trigger::Mouse(MouseButton::X2);
const F8: Trigger = Trigger::Key { vk: 0x77, ctrl: false, alt: false, shift: false };

fn accounts() -> (TestWindow, TestWindow, TestWindow) {
    (
        TestWindow::new("Kiwi - Iop - 3.8.4.9", 0, 0, 200, 200),
        TestWindow::new("Prune - Cra - 3.8.4.9", 220, 0, 200, 200),
        TestWindow::new("Mangue - Eni - 3.8.4.9", 440, 0, 200, 200),
    )
}
fn some(names: &[&str]) -> Vec<Option<String>> {
    names.iter().map(|n| Some(n.to_string())).collect()
}

#[test]
fn passe_d_un_compte_a_l_autre_dans_l_ordre_choisi() {
    let _g = start();
    let (kiwi, prune, mangue) = accounts();
    let b = bench();
    assert!(wait_for(|| b.names().len() == 3));
    b.app.set_order(vec!["Mangue".into(), "Kiwi".into(), "Prune".into()]);
    assert_eq!(b.names(), some(&["Mangue", "Kiwi", "Prune"]));
    bring(&mangue);
    assert!(b.press(X2, 5, 5), "le bouton est avalé en jeu");
    assert!(wait_for(|| game::foreground() == Some(kiwi.0)));
    // Un compte fermé est sauté.
    prune.close();
    assert!(wait_for(|| b.names().len() == 2));
    b.press(X2, 5, 5);
    assert!(wait_for(|| game::foreground() == Some(mangue.0)));
}

#[test]
fn choix_des_fenetres_au_lancement() {
    let _g = start();
    let (kiwi, prune, _mangue) = accounts();
    let other = TestWindow::new("Documentation Python 3.12", 0, 300, 200, 100);
    let _hidden = TestWindow::new("Sans version", 300, 300, 200, 100);
    let b = fresh();
    assert!(wait_for(|| b.app.view().candidates.len() == 4));
    let view = b.app.view();
    assert!(view.choosing && view.accounts.is_empty(), "rien n'est suivi avant le choix");
    let suggested = |id| view.candidates.iter().find(|c| c.id == id).unwrap().suggested;
    assert!(suggested(kiwi.0));
    assert!(view.candidates.iter().any(|c| c.id == other.0), "proposée, à décocher");
    b.app.choose_windows(vec![kiwi.0]);
    assert_eq!(b.names(), some(&["Kiwi"]));
    assert!(!b.app.view().choosing);
    assert_eq!(b.app.settings().remembered, ["Kiwi"]);
    // Une fenêtre ouverte ensuite est annoncée, jamais ajoutée d'office.
    let late = TestWindow::new("Fraise - Sram - 3.8.4.9", 440, 300, 200, 100);
    assert!(wait_for(|| b.app.view().new_windows == 1));
    assert_eq!(b.names(), some(&["Kiwi"]));
    b.app.start_choice();
    assert!(b.app.view().choosing);
    assert!(b.app.view().candidates.iter().any(|c| c.id == kiwi.0 && c.suggested));
    b.app.choose_windows(vec![kiwi.0, prune.0, late.0]);
    assert_eq!(b.names().len(), 3);
    assert_eq!(b.app.view().new_windows, 0);
}

#[test]
fn personnages_connus_repris_sans_question() {
    let _g = start();
    let (_kiwi, _prune, _mangue) = accounts();
    let _login = TestWindow::new("Dofus 3.8.4.9", 0, 300, 200, 100);
    let _page = TestWindow::new("Kiwi", 300, 300, 200, 100);
    let b = known(&["Kiwi", "Prune"], &["Mangue"]);
    assert!(!b.app.view().choosing, "aucune question, même avant le premier regard");
    assert!(wait_for(|| b.names().len() == 2));
    assert!(!b.app.view().choosing, "Mangue est déjà refusée, et l'écran de connexion n'est personne");
    assert!(b.app.starting(), "une mise à jour peut encore s'installer");
    let told = b.app.diagnostic();
    assert!(told.contains("3.8.4.9, personnage") && told.contains("Personnages suivis : 2"), "{told}");
    assert!(["Kiwi", "Prune", "Mangue", "Iop"].iter().all(|n| !told.contains(n)), "aucun titre : {told}");
    // Un inconnu : une seule question, sans lâcher les autres.
    let new = TestWindow::new("Fraise - Sram - 3.8.4.9", 440, 300, 200, 100);
    assert!(wait_for(|| b.app.view().choosing));
    assert_eq!(b.names().len(), 2);
    let ticked: Vec<_> = b.app.view().candidates.into_iter().filter(|c| c.suggested).filter_map(|c| c.name).collect();
    assert_eq!(ticked, ["Fraise", "Kiwi", "Prune"]);
    let ids = |names: &[&str]| b.app.view().candidates.iter().filter(|c| c.name.as_deref().is_some_and(|n| names.contains(&n))).map(|c| c.id).collect();
    b.app.choose_windows(ids(&["Kiwi", "Prune"]));
    let sorted = |mut names: Vec<String>| {
        names.sort();
        names
    };
    assert_eq!(sorted(b.app.settings().remembered), ["Kiwi", "Prune"]);
    assert_eq!(sorted(b.app.settings().refused), ["Fraise", "Mangue"]);
    assert!(!b.app.starting());
    new.close();
    let _again = TestWindow::new("Fraise - Sram - 3.8.4.9", 440, 300, 200, 100);
    thread::sleep(Duration::from_millis(1200));
    let view = b.app.view();
    assert_eq!((view.choosing, view.new_windows), (false, 0), "refusée : plus un mot");
}

#[test]
fn le_premier_geste_repousse_la_mise_a_jour() {
    let _g = start();
    let (kiwi, prune, _mangue) = accounts();
    let b = known(&["Kiwi", "Prune"], &["Mangue"]);
    assert!(wait_for(|| b.names().len() == 2));
    bring(&kiwi);
    assert!(!b.press(Trigger::Mouse(MouseButton::Left), 5, 5));
    assert!(b.app.starting(), "jouer n'est pas se servir de ModuloFus");
    assert!(b.press(X2, 5, 5));
    assert!(wait_for(|| game::foreground() == Some(prune.0)));
    assert!(!b.app.starting(), "un raccourci en est un");
    // Dans une fenêtre de ModuloFus, c'est la page qui le dit.
    let b = known(&["Kiwi", "Prune"], &["Mangue"]);
    assert!(b.app.starting());
    b.app.acted();
    assert!(!b.app.starting());
}

#[test]
fn file_d_alertes() {
    let _g = start();
    let (kiwi, prune, mangue) = accounts();
    let b = bench();
    assert!(wait_for(|| b.names().len() == 3));
    let key = Trigger::Key { vk: 0x78, ctrl: false, alt: false, shift: false };
    b.app.set_binding(Action::NextAlert, Some(key)).unwrap();
    bring(&kiwi);
    for id in [mangue.0, prune.0, mangue.0, kiwi.0, 12] {
        b.app.on_flash(id);
    }
    let rank = |id| b.app.view().accounts.iter().find(|a| a.id == id).unwrap().alert;
    assert_eq!((rank(mangue.0), rank(prune.0), rank(kiwi.0)), (Some(1), Some(2), None), "pas la fenêtre déjà devant");
    b.press(key, 0, 0);
    assert!(wait_for(|| game::foreground() == Some(mangue.0)));
    assert!(wait_for(|| rank(mangue.0).is_none() && rank(prune.0) == Some(1)));
    // Aller soi-même sur la fenêtre règle aussi l'alerte.
    bring(&prune);
    assert!(wait_for(|| rank(prune.0).is_none()));
}

#[test]
fn chef_et_fenetre_precedente() {
    let _g = start();
    let (kiwi, prune, mangue) = accounts();
    let b = bench();
    assert!(wait_for(|| b.names().len() == 3));
    b.app.set_order(vec!["Kiwi".into(), "Prune".into(), "Mangue".into()]);
    let key = |vk| Trigger::Key { vk, ctrl: false, alt: false, shift: false };
    b.app.set_binding(Action::First, Some(key(0x79))).unwrap();
    b.app.set_binding(Action::Back, Some(key(0x7A))).unwrap();
    for w in [&prune, &mangue] {
        bring(w);
        assert!(wait_for(|| b.app.view().accounts.iter().any(|a| a.active && a.id == w.0)));
    }
    b.press(key(0x7A), 0, 0);
    assert!(wait_for(|| game::foreground() == Some(prune.0)), "la précédente");
    b.press(key(0x79), 0, 0);
    assert!(wait_for(|| game::foreground() == Some(kiwi.0)), "le chef");
}

#[test]
fn range_les_fenetres_et_les_remet() {
    let _g = start();
    let (kiwi, prune, mangue) = accounts();
    let b = bench();
    assert!(wait_for(|| b.names().len() == 3));
    b.app.set_order(vec!["Mangue".into(), "Kiwi".into(), "Prune".into()]);
    let before = [kiwi.rect(), prune.rect(), mangue.rect()];
    b.app.arrange(Layout::Row);
    assert!(wait_for(|| mangue.rect().0 < kiwi.rect().0 && kiwi.rect().0 < prune.rect().0));
    assert!(wait_for(|| kiwi.rect().2 == prune.rect().2 && kiwi.rect().3 == mangue.rect().3));
    b.app.undo_arrange();
    assert!(wait_for(|| [kiwi.rect(), prune.rect(), mangue.rect()] == before));
}

#[test]
fn rangement_d_une_fenetre_agrandie_puis_d_une_nouvelle() {
    let _g = start();
    let (kiwi, prune, mangue) = accounts();
    let b = bench();
    assert!(wait_for(|| b.names().len() == 3));
    let zoomed = |w: &TestWindow| unsafe { IsZoomed(w.hwnd()) }.as_bool();
    unsafe { let _ = ShowWindow(kiwi.hwnd(), SW_SHOWMAXIMIZED); }
    assert!(wait_for(|| zoomed(&kiwi)));
    b.app.arrange(Layout::Row);
    assert!(!zoomed(&kiwi));
    b.app.undo_arrange();
    assert!(wait_for(|| zoomed(&kiwi)), "de nouveau agrandie");
    // Rangées, puis fermées : le bouton ne vise plus des fenêtres mortes, et celles qui restent se remettent.
    b.app.arrange(Layout::Row);
    kiwi.close();
    prune.close();
    assert!(wait_for(|| b.names().len() == 1));
    let place = mangue.rect();
    b.app.undo_arrange();
    assert!(wait_for(|| mangue.rect() != place));
    assert!(!b.app.view().can_undo_arrange);
}

#[test]
fn nouveautes_montrees_une_seule_fois() {
    let _g = start();
    let b = fresh();
    b.app.greet(Some("- A".into()));
    assert_eq!(b.app.view().whats_new, None, "première installation");
    b.app.change(|s| s.last_version = Some("1.2.2".into()));
    b.app.greet(Some("- A".into()));
    assert_eq!(b.app.view().whats_new.as_deref(), Some("- A"));
    b.app.dismiss_news();
    b.app.greet(Some("- A".into()));
    assert_eq!((b.app.view().whats_new, b.app.view().version.as_str()), (None, "1.2.3"));
}

#[test]
fn un_enregistrement_rate_est_retente() {
    let _g = start();
    let b = fresh();
    // Un dossier à la place du brouillon : l'écriture échoue tant qu'il est là.
    let draft = b.dir.path().join("settings.tmp");
    std::fs::create_dir(&draft).unwrap();
    b.app.change(|s| s.theme = "nuit".into());
    assert!(wait_for(|| b.app.view().warning.is_some()));
    std::fs::remove_dir(&draft).unwrap();
    let saved = || std::fs::read_to_string(b.dir.path().join("settings.json")).is_ok_and(|t| t.contains("nuit"));
    assert!(wait_for(saved), "le réglage serait perdu à la fermeture");
}

#[test]
fn deux_appuis_rapides_avancent_de_deux_comptes() {
    let _g = start();
    let (kiwi, prune, mangue) = accounts();
    let b = bench();
    assert!(wait_for(|| b.names().len() == 3));
    b.app.set_order(vec!["Kiwi".into(), "Prune".into(), "Mangue".into()]);
    bring(&kiwi);
    assert!(wait_for(|| b.app.view().accounts[0].active));
    b.press(X2, 5, 5);
    b.press(X2, 5, 5);
    let done = wait_for(|| game::foreground() == Some(mangue.0));
    let who = |id: isize| [(kiwi.0, "Kiwi"), (prune.0, "Prune"), (mangue.0, "Mangue")].into_iter().find(|w| w.0 == id).map(|w| w.1);
    let active = b.app.view().accounts.iter().find(|a| a.active).map(|a| a.id);
    assert!(done, "devant : {:?}, actif : {:?}", game::foreground().map(who), active.map(who));
}

#[test]
fn repete_le_clic_sur_les_comptes_coches_puis_f8() {
    let _g = start();
    let (kiwi, prune, _mangue) = accounts();
    let b = bench();
    b.app.set_click_method(ClickMethod::Background);
    assert!(wait_for(|| b.names().len() == 3));
    b.app.set_checked("Mangue".into(), false);
    bring(&kiwi);
    let mut p = POINT { x: 50, y: 70 };
    unsafe { ClientToScreen(kiwi.hwnd(), &mut p).unwrap() };
    let left = Trigger::Mouse(MouseButton::Left);
    b.press(left, p.x, p.y);
    thread::sleep(Duration::from_millis(300));
    assert!(CLICKS.lock().unwrap().is_empty(), "coupé au lancement");
    b.app.set_repeat(true);
    assert!(!b.press(left, p.x, p.y), "le clic du joueur continue vers le jeu");
    assert!(wait_for(|| !CLICKS.lock().unwrap().is_empty()));
    thread::sleep(Duration::from_millis(200));
    assert_eq!(*CLICKS.lock().unwrap(), [(prune.0, 50, 70)]);
    assert!(b.press(F8, 0, 0));
    assert!(wait_for(|| b.repeats.lock().unwrap().last() == Some(&false)));
    assert!(!b.app.view().repeat);
    b.press(left, p.x, p.y);
    thread::sleep(Duration::from_millis(300));
    assert_eq!(CLICKS.lock().unwrap().len(), 1);
}

#[test]
fn repart_de_la_fenetre_choisie_a_la_main() {
    let _g = start();
    let (kiwi, _prune, mangue) = accounts();
    let b = bench();
    assert!(wait_for(|| b.names().len() == 3));
    b.app.set_order(vec!["Kiwi".into(), "Prune".into(), "Mangue".into()]);
    // Plusieurs fois, pour tomber entre deux relevés de la liste des fenêtres.
    for _ in 0..4 {
        bring(&kiwi);
        thread::sleep(Duration::from_millis(620));
        bring(&mangue);
        b.press(X2, 5, 5);
        assert!(wait_for(|| game::foreground() == Some(kiwi.0)), "après Mangue vient Kiwi : devant {:?}, k {} p {} m {}", game::foreground(), kiwi.0, _prune.0, mangue.0);
    }
}

#[test]
fn clic_pendant_une_repetition_fenetre_par_fenetre() {
    let _g = start();
    let (kiwi, prune, mangue) = accounts();
    let b = bench();
    assert!(wait_for(|| b.names().len() == 3));
    b.app.set_click_method(ClickMethod::Foreground);
    b.app.set_repeat(true);
    bring(&kiwi);
    let mut p = POINT { x: 50, y: 70 };
    unsafe { ClientToScreen(kiwi.hwnd(), &mut p).unwrap() };
    let left = Trigger::Mouse(MouseButton::Left);
    b.press(left, p.x, p.y);
    // Le joueur reclique pendant que les autres comptes passent devant.
    assert!(wait_for(|| game::foreground() != Some(kiwi.0)));
    let front = if game::foreground() == Some(prune.0) { &prune } else { &mangue };
    let mut q = POINT { x: 20, y: 90 };
    unsafe { ClientToScreen(front.hwnd(), &mut q).unwrap() };
    b.press(left, q.x, q.y);
    thread::sleep(Duration::from_millis(1200));
    assert_eq!(game::foreground(), Some(kiwi.0), "on revient sur le compte de départ");
    let mut clicks: Vec<isize> = CLICKS.lock().unwrap().iter().map(|c| c.0).collect();
    clicks.sort();
    let mut expected = [prune.0, mangue.0];
    expected.sort();
    assert_eq!(clicks, expected);
}

#[test]
fn f8_annonce_meme_quand_la_file_est_pleine() {
    let _g = start();
    let (kiwi, _prune, _mangue) = accounts();
    let b = bench();
    assert!(wait_for(|| b.names().len() == 3));
    b.app.set_repeat(true);
    bring(&kiwi);
    let mut p = POINT { x: 50, y: 70 };
    unsafe { ClientToScreen(kiwi.hwnd(), &mut p).unwrap() };
    for _ in 0..12 {
        b.press(Trigger::Mouse(MouseButton::Left), p.x, p.y);
    }
    b.press(F8, 0, 0);
    assert!(wait_for(|| b.repeats.lock().unwrap().last() == Some(&false)));
}

#[test]
fn module_coupe_plus_de_repetition() {
    let _g = start();
    let b = fresh();
    b.app.set_repeat(true);
    assert!(b.app.view().repeat);
    b.app.change(|s| s.panels.get_mut(&ModuleId::Windows).unwrap().enabled = false);
    b.app.update_hooks();
    assert_eq!(b.app.listens(), Some(false), "reste la recherche, au clavier");
    assert!(!b.app.view().repeat);
    b.app.set_repeat(true);
    assert!(!b.app.view().repeat);
}

#[test]
fn saisie_d_un_raccourci() {
    let _g = start();
    let b = fresh();
    let app = b.app.clone();
    let wait = thread::spawn(move || app.capture_trigger());
    assert!(wait_for(|| b.press(Trigger::Mouse(MouseButton::Middle), 0, 0)));
    assert_eq!(wait.join().unwrap(), Some(Trigger::Mouse(MouseButton::Middle)));
    let app = b.app.clone();
    let wait = thread::spawn(move || app.capture_trigger());
    assert!(wait_for(|| b.press(Trigger::Key { vk: 0x1B, ctrl: false, alt: false, shift: false }, 0, 0)));
    assert_eq!(wait.join().unwrap(), None);
    assert!(b.app.set_binding(Action::Previous, Some(X2)).is_err(), "déjà pris par Suivante");
    assert!(b.app.set_binding(Action::Previous, Some(Trigger::Mouse(MouseButton::Middle))).is_ok());
}

#[test]
fn enregistre_et_reprend_des_reglages() {
    let _g = start();
    let b = fresh();
    let file = b.dir.path().join("settings.json");
    let before = b.app.settings();
    b.app.set_checked("Prune".into(), false);
    assert!(wait_for(|| std::fs::read_to_string(&file).is_ok_and(|t| t.contains("Prune"))));
    b.app.import(before);
    assert!(b.app.settings().repeat_unchecked.is_empty());
}

#[test]
fn reglages_impossibles_a_enregistrer_signales_une_fois() {
    let _g = start();
    let b = fresh();
    // Un dossier à la place du brouillon : aucune écriture n'aboutit.
    let block = b.dir.path().join("settings.tmp");
    let warned = || b.app.view().warning.is_some();
    std::fs::create_dir(&block).unwrap();
    b.app.set_checked("Prune".into(), false);
    assert!(wait_for(warned));
    b.app.dismiss_warning();
    b.app.set_checked("Kiwi".into(), false);
    thread::sleep(Duration::from_secs(3));
    assert!(!warned(), "déjà dit");
    std::fs::remove_dir(&block).unwrap();
    assert!(wait_for(|| std::fs::read_to_string(b.dir.path().join("settings.json")).is_ok_and(|t| t.contains("Kiwi"))));
    // Enregistré entre-temps : une nouvelle panne se dit de nouveau.
    std::fs::create_dir(&block).unwrap();
    b.app.set_checked("Mangue".into(), false);
    assert!(wait_for(warned));
}

#[test]
fn annonce_le_compte_actif_apres_un_clic_dans_une_autre_fenetre() {
    let _g = start();
    let (kiwi, prune, _mangue) = accounts();
    let b = bench();
    assert!(wait_for(|| b.names().len() == 3));
    bring(&kiwi);
    let shown = |id| b.states.lock().unwrap().last().is_some_and(|s| s.accounts.iter().any(|a| a.active && a.id == id));
    assert!(wait_for(|| shown(kiwi.0)));
    bring(&prune);
    // Le clic arrive avant le relevé suivant.
    b.press(Trigger::Mouse(MouseButton::Left), 5, 5);
    assert!(wait_for(|| shown(prune.0)));
    // Une fenêtre qui n'est pas un compte passe devant : Prune reste le dernier joué.
    let other = TestWindow::new("Bloc-notes", 660, 0, 200, 200);
    bring(&other);
    assert!(wait_for(|| b.app.view().accounts.iter().all(|a| !a.active)));
    assert_eq!(b.app.last_account().as_deref(), Some("Prune"));
}
