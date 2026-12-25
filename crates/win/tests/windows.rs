//! Tests sur de vraies fenêtres. Ils partagent la souris et le premier plan : un seul à la fois.
#![cfg(windows)]

use modulofus_core::input::{InputEvent, MouseButton, Trigger};
use modulofus_core::settings::ClickMethod;
use modulofus_win::{click, game, hook, snap};
use std::sync::{atomic::AtomicBool, mpsc, Mutex, MutexGuard};
use std::{thread, time::Duration};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY};
use windows::Win32::UI::WindowsAndMessaging::*;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
static CLICKS: Mutex<Vec<(isize, i32, i32)>> = Mutex::new(Vec::new());

fn start() -> MutexGuard<'static, ()> {
    let guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    CLICKS.lock().unwrap().clear();
    guard
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_LBUTTONUP {
        CLICKS.lock().unwrap().push((hwnd.0 as isize, lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32));
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// Fenêtre de test avec son propre fil et sa boucle de messages.
struct TestWindow(isize);

impl TestWindow {
    fn new(title: &str, x: i32, y: i32, w: i32, h: i32) -> Self {
        Self::with(title, x, y, w, h, |_| {})
    }
    fn with(title: &str, x: i32, y: i32, w: i32, h: i32, init: fn(isize)) -> Self {
        let (tx, rx) = mpsc::channel();
        let title = HSTRING::from(title);
        thread::spawn(move || unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("ModuloFusTest"), ..Default::default() };
            RegisterClassW(&class);
            let style = WS_POPUP | WS_VISIBLE;
            let hwnd =
                CreateWindowExW(WS_EX_APPWINDOW, w!("ModuloFusTest"), &title, style, x, y, w, h, None, None, None, None)
                    .unwrap();
            init(hwnd.0 as isize);
            tx.send(hwnd.0 as isize).unwrap();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                DispatchMessageW(&msg);
            }
        });
        Self(rx.recv().unwrap())
    }
    fn hwnd(&self) -> HWND {
        HWND(self.0 as *mut _)
    }
    fn rect(&self) -> (i32, i32, i32, i32) {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.hwnd(), &mut r).unwrap() };
        (r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
    fn close(&self) {
        unsafe { SendMessageW(self.hwnd(), WM_CLOSE, None, None) };
    }
}
impl Drop for TestWindow {
    fn drop(&mut self) {
        self.close();
    }
}

fn wait_for(mut ok: impl FnMut() -> bool) -> bool {
    (0..60).any(|_| {
        thread::sleep(Duration::from_millis(50));
        ok()
    })
}

#[test]
fn liste_les_fenetres_et_ignore_les_fermees() {
    let _g = start();
    let a = TestWindow::new("Kiwi - Iop - 3", 0, 0, 200, 100);
    let b = TestWindow::new("Prune - Cra - 3", 300, 0, 200, 100);
    let titles = || {
        let mut t: Vec<_> = game::list(|_| true).into_iter().filter(|w| w.class == "ModuloFusTest").map(|w| w.title).collect();
        t.sort();
        t
    };
    assert_eq!(titles(), ["Kiwi - Iop - 3", "Prune - Cra - 3"]);
    let found = game::list(|p| p.starts_with("windows-")).into_iter().find(|w| w.id == a.0).expect("nom du programme");
    assert_eq!((found.w, found.h, found.minimized), (200, 100, false));
    b.close();
    assert_eq!(titles(), ["Kiwi - Iop - 3"]);
    assert!(!game::activate(b.0));
}

#[test]
fn active_et_restaure_une_fenetre() {
    let _g = start();
    let a = TestWindow::new("A", 0, 0, 200, 100);
    let b = TestWindow::new("B", 300, 0, 200, 100);
    assert!(game::activate(a.0) && wait_for(|| game::foreground() == Some(a.0)));
    assert!(game::activate(b.0) && wait_for(|| game::foreground() == Some(b.0)));
    unsafe { let _ = ShowWindow(a.hwnd(), SW_MINIMIZE); }
    assert!(wait_for(|| unsafe { IsIconic(a.hwnd()).as_bool() }));
    assert!(game::activate(a.0) && wait_for(|| game::foreground() == Some(a.0)));
    assert!(!unsafe { IsIconic(a.hwnd()).as_bool() });
}

fn repeat_with(method: ClickMethod) {
    let a = TestWindow::new("A", 0, 0, 400, 200);
    let b = TestWindow::new("B", 420, 0, 200, 100);
    let gone = TestWindow::new("C", 0, 300, 200, 100);
    let gone_id = gone.0;
    gone.close();
    game::activate(a.0);
    let mut p = POINT { x: 100, y: 60 };
    unsafe { ClientToScreen(a.hwnd(), &mut p).unwrap() };
    click::repeat(method, a.0, p.x, p.y, &[gone_id, b.0], &AtomicBool::new(false));
    assert!(wait_for(|| !CLICKS.lock().unwrap().is_empty()), "aucun clic, premier plan : {:?}, a {} b {}", game::foreground(), a.0, b.0);
    assert_eq!(*CLICKS.lock().unwrap(), [(b.0, 50, 30)]);
    assert!(wait_for(|| game::foreground() == Some(a.0)), "la fenêtre de départ revient devant");
}

#[test]
fn clic_en_arriere_plan() {
    let _g = start();
    repeat_with(ClickMethod::Background);
}
#[test]
fn clic_au_premier_plan() {
    let _g = start();
    repeat_with(ClickMethod::Foreground);
}
#[test]
fn arret_demande_aucun_clic() {
    let _g = start();
    let a = TestWindow::new("A", 0, 0, 400, 200);
    let b = TestWindow::new("B", 420, 0, 200, 100);
    click::repeat(ClickMethod::Background, a.0, 10, 10, &[b.0], &AtomicBool::new(true));
    thread::sleep(Duration::from_millis(300));
    assert!(CLICKS.lock().unwrap().is_empty());
}

#[test]
fn crochet_voit_les_touches_et_les_clics_simules() {
    let _g = start();
    let (tx, rx) = mpsc::channel::<InputEvent>();
    let hooks = hook::Hooks::start(move |e| {
        tx.send(*e).unwrap();
        true
    })
    .unwrap();
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0x77), dwFlags: flags, ..Default::default() } },
    };
    unsafe { SendInput(&[key(Default::default()), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
    let down = rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let up = rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(down.trigger, Trigger::Key { vk: 0x77, ctrl: false, alt: false, shift: false });
    assert!(down.down && !up.down && down.injected);
    click::press_left(10, 10);
    let left = rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(left.trigger, Trigger::Mouse(MouseButton::Left));
    assert!(left.injected, "un clic de ModuloFus doit être reconnu comme simulé");
    drop(hooks);
    while rx.try_recv().is_ok() {}
    unsafe { SendInput(&[key(Default::default()), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
    assert!(rx.recv_timeout(Duration::from_millis(400)).is_err(), "crochet retiré");
}

fn move_cursor(x: i32, y: i32) {
    let mut p = POINT::default();
    unsafe { SetCursorPos(x, y).unwrap() };
    let ok = wait_for(|| unsafe { GetCursorPos(&mut p) }.is_ok() && (p.x, p.y) == (x, y));
    assert!(ok, "souris en ({}, {}) au lieu de ({x}, {y})", p.x, p.y);
}

fn drag(w: &TestWindow, from: (i32, i32), path: &[(i32, i32)]) {
    unsafe {
        move_cursor(from.0, from.1);
        SendMessageW(w.hwnd(), WM_ENTERSIZEMOVE, None, None);
        for &(x, y) in path {
            move_cursor(x, y);
            let (l, t, ww, h) = w.rect();
            let mut r = RECT { left: l, top: t, right: l + ww, bottom: t + h };
            SendMessageW(w.hwnd(), WM_MOVING, None, Some(LPARAM(&mut r as *mut _ as isize)));
            SetWindowPos(w.hwnd(), None, r.left, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
        }
        SendMessageW(w.hwnd(), WM_EXITSIZEMOVE, None, None);
    }
}

#[test]
fn aimante_et_se_decolle() {
    let _g = start();
    let a = TestWindow::with("A", 200, 200, 200, 150, |h| snap::attach(h, false));
    let _b = TestWindow::with("B", 500, 200, 100, 150, |h| snap::attach(h, false));
    // Le bord droit arrive à 495 : collé à 500.
    drag(&a, (210, 210), &[(260, 210), (305, 214)]);
    assert_eq!(a.rect(), (300, 200, 200, 150));
    // On repart de la souris : 20 px plus loin, la fenêtre se décolle.
    drag(&a, (310, 210), &[(305, 210), (290, 210)]);
    assert_eq!(a.rect().0, 280);
}

#[test]
fn la_fenetre_principale_entraine_son_groupe() {
    let _g = start();
    let main = TestWindow::with("Principale", 200, 200, 200, 150, |h| snap::attach(h, true));
    let stuck = TestWindow::with("Collée", 400, 200, 100, 150, |h| snap::attach(h, false));
    let far = TestWindow::with("Loin", 200, 500, 100, 50, |h| snap::attach(h, false));
    drag(&main, (210, 210), &[(240, 230), (260, 240)]);
    assert_eq!(main.rect(), (250, 230, 200, 150));
    assert_eq!(stuck.rect(), (450, 230, 100, 150));
    assert_eq!(far.rect(), (200, 500, 100, 50));
    // Un module déplacé part seul.
    drag(&stuck, (460, 240), &[(560, 240)]);
    assert_eq!(main.rect().0, 250);
    assert_eq!(stuck.rect().0, 550);
}
