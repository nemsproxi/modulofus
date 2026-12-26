//! Tests sur de vraies fenêtres.
#![cfg(windows)]

mod common;

use common::*;
use modulofus_core::input::{InputEvent, MouseButton, Trigger};
use modulofus_core::catalog::Catalog;
use modulofus_core::screen;
use modulofus_core::settings::ClickMethod;
use modulofus_win::{click, companion, game, hook, net, reader, snap};
use std::sync::{atomic::AtomicBool, mpsc};
use std::{thread, time::Duration};
use windows::Win32::Foundation::{COLORREF, LPARAM, POINT, RECT};
use windows::core::{s, w};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, CreateFontW, CreateSolidBrush, FillRect, GdiFlush, GetDC, ReleaseDC, SelectObject, SetBkMode, SetTextColor, TextOutW,
    TRANSPARENT, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    OUT_DEFAULT_PRECIS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY};
use windows::Win32::UI::WindowsAndMessaging::*;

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
    assert!(game::activate(a.0), "devant : {:?}", game::foreground());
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
    let hooks = hook::Hooks::start(true, move |e| {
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
    // Le clavier seul.
    let (tx, rx) = mpsc::channel::<InputEvent>();
    let hooks = hook::Hooks::start(false, move |e| tx.send(*e).is_ok()).unwrap();
    // Ce clic-là part pour de vrai : il ne doit pas tomber sur la fenêtre d'un autre programme.
    let under = TestWindow::new("Clic", 0, 0, 300, 200);
    game::activate(under.0);
    assert!(wait_for(|| game::at(150, 100) == Some(under.0)));
    click::press_left(150, 100);
    unsafe { SendInput(&[key(Default::default()), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
    let first = rx.recv_timeout(Duration::from_secs(3)).unwrap();
    assert!(matches!(first.trigger, Trigger::Key { vk: 0x77, .. }), "le clic n'est pas passé par ici : {first:?}");
    // La touche est relâchée avant de partir : sinon le crochet s'en va au milieu d'un appui.
    assert!(!rx.recv_timeout(Duration::from_secs(3)).unwrap().down);
    drop(hooks);
}

/// Une erreur dans ModuloFus ne ferme pas l'appli au milieu d'un appui : la touche suit son chemin, et la suivante est entendue.
#[test]
fn crochet_survit_a_une_erreur() {
    let _g = start();
    let (tx, rx) = mpsc::channel::<bool>();
    let hooks = hook::Hooks::start(false, move |e| {
        tx.send(e.down).unwrap();
        assert!(!e.down, "erreur voulue par ce test");
        false
    })
    .unwrap();
    let key = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0x77), dwFlags: flags, ..Default::default() } } };
    for _ in 0..2 {
        unsafe { SendInput(&[key(Default::default()), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
        assert_eq!([(); 2].map(|_| rx.recv_timeout(Duration::from_secs(3)).unwrap()), [true, false]);
    }
    drop(hooks);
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
fn une_fenetre_d_un_autre_programme_suit_le_groupe() {
    let _g = start();
    let main = TestWindow::with("Principale", 200, 200, 48, 150, |h| snap::attach(h, true));
    let other = TestWindow::new("Ganymède", 700, 200, 100, 150);
    snap::follow(Some(other.0));
    companion::place_beside(other.0, main.0);
    assert!(wait_for(|| other.rect() == (248, 200, 100, 150)), "collée à droite : {:?}", other.rect());
    drag(&main, (210, 210), &[(240, 230), (260, 240)]);
    assert!(wait_for(|| other.rect().0 == 298 && other.rect().1 == 230));
    snap::follow(None);
    drag(&main, (260, 240), &[(210, 210)]);
    assert_eq!(other.rect().0, 298, "plus suivie");
    companion::set_topmost(other.0, true);
    assert!(wait_for(|| companion::is_topmost(other.0)));
    companion::set_topmost(other.0, false);
    assert!(wait_for(|| !companion::is_topmost(other.0)));
    let mine = std::env::current_exe().unwrap();
    assert!(companion::still(other.0, Some(&mine)) && !companion::still(other.0, None), "reconnue à son programme");
    assert!(companion::find(Some(&mine)).is_some());
    other.close();
    assert!(!companion::still(other.0, Some(&mine)));
    companion::place_beside(other.0, main.0);
}

#[test]
fn la_fenetre_principale_entraine_son_groupe() {
    let _g = start();
    // Tiroir ouvert : la barre fait 48 de large, le reste recouvre une fenêtre qui n'est pas collée.
    let main = TestWindow::with("Principale", 200, 200, 300, 150, |h| snap::attach(h, true));
    let covered = TestWindow::with("Recouverte", 380, 210, 100, 50, |h| snap::attach(h, false));
    let stuck = TestWindow::with("Collée", 248, 200, 100, 150, |h| snap::attach(h, false));
    let far = TestWindow::with("Loin", 200, 500, 100, 50, |h| snap::attach(h, false));
    drag(&main, (210, 210), &[(240, 230), (260, 240)]);
    assert_eq!(main.rect(), (250, 230, 300, 150));
    assert_eq!(stuck.rect(), (298, 230, 100, 150));
    assert_eq!(covered.rect(), (380, 210, 100, 50));
    assert_eq!(far.rect(), (200, 500, 100, 50));
    // Un module déplacé part seul.
    drag(&stuck, (308, 240), &[(708, 240)]);
    assert_eq!(main.rect().0, 250);
    assert_eq!(stuck.rect().0, 698);
}

#[test]
fn age_du_programme_et_fenetre_masquee() {
    let _g = start();
    let before = game::age();
    let w = TestWindow::new("Masquée", 50, 50, 200, 150);
    assert!(game::visible(w.0));
    unsafe { let _ = ShowWindow(w.hwnd(), SW_HIDE); }
    assert!(!game::visible(w.0));
    thread::sleep(Duration::from_millis(100));
    let after = game::age();
    assert!((before + 90..before + 5000).contains(&after) && before < 600_000, "{before} puis {after}");
}

#[test]
fn photographie_une_fenetre() {
    let _g = start();
    let w = TestWindow::new("Photo", 50, 50, 200, 150);
    let full = reader::capture(w.0, None).unwrap();
    let c = game::client(w.0).unwrap();
    assert_eq!((full.image.w as i32, full.image.h as i32), (c.w, c.h));
    assert_eq!(full.image.pixels.len(), full.image.w * full.image.h * 4);
    let part = reader::capture(w.0, Some((full.x + 5, full.y + 5, 40, 30))).unwrap();
    assert_eq!((part.x, part.y, part.image.w, part.image.h), (full.x, full.y, 45, 35), "coupé aux bords de la fenêtre");
    assert!(reader::capture(w.0, Some((-5000, -5000, 40, 30))).is_none());
    // Une partie montre la même chose que l'image entière, à sa place dans la fenêtre.
    let part = reader::part(w.0, (30.4, 20.9, 60.0, 500.0)).unwrap();
    assert_eq!((part.at(), part.image.w, part.image.h, part.window), ((30.0, 20.0), 60, c.h as usize - 20, (full.x, full.y, c.w, c.h)));
    let row = |shot: &reader::Shot, x: usize, y: usize| shot.image.pixels[(y * shot.image.w + x) * 4..][..60 * 4].to_vec();
    assert!((0..part.image.h).all(|y| row(&part, 0, y) == row(&full, 30, y + 20)));
    assert_eq!(reader::part(w.0, (-10.0, -10.0, 50.0, 40.0)).map(|p| (p.at(), p.image.w, p.image.h)), Some(((0.0, 0.0), 40, 30)));
    assert!(reader::part(w.0, (500.0, 0.0, 60.0, 60.0)).is_none(), "hors de la fenêtre");
    let now = 1_798_200_000;
    let gap = reader::local_seconds(now) - now;
    assert!(gap.abs() <= 43_200 && gap % 900 == 0);
}

/// Toute la chaîne : dessiner, photographier, lire, reconnaître. Sauté si ce Windows n'a pas la lecture de texte.
#[test]
fn lit_un_objet_affiche_dans_une_fenetre() {
    let _g = start();
    let reader = match reader::Reader::new() {
        Ok(reader) => reader,
        Err(e) => return println!("sauté : {e}"),
    };
    let w = TestWindow::new("Lecture", 50, 50, 460, 220);
    assert!(game::activate(w.0));
    thread::sleep(Duration::from_millis(200));
    unsafe {
        let dc = GetDC(Some(w.hwnd()));
        // Fond sombre et texte clair, comme dans Dofus. Sans fond, ce qui est derrière la fenêtre se verrait.
        FillRect(dc, &RECT { left: 0, top: 0, right: 460, bottom: 220 }, CreateSolidBrush(COLORREF(0x20_24_26)));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0xF0_F0_F0));
        let font = CreateFontW(-20, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        SelectObject(dc, font.into());
        for (y, text) in [(20, "Anneau Ouroboulos"), (52, "Niv. 80"), (120, "Prix moyen : 41 500")] {
            let _ = TextOutW(dc, 30, y, &text.encode_utf16().collect::<Vec<_>>());
        }
        let _ = GdiFlush();
        ReleaseDC(Some(w.hwnd()), dc);
    }
    assert_eq!(game::foreground(), Some(w.0), "une autre fenêtre est passée devant");
    let shot = reader::capture(w.0, None).unwrap();
    let lines = reader.read(&shot.image, (0.0, 0.0, shot.image.w as f32, shot.image.h as f32), 2.0);
    let text: Vec<String> = lines.iter().map(|l| screen::sentence(std::slice::from_ref(l))).collect();
    println!("lu : {text:?}");
    let catalog = Catalog::embedded();
    let seen = screen::read(&lines, &catalog);
    assert_eq!(seen.first().map(|s| (s.item, s.average)), Some((catalog.named("Anneau Ouroboulos").unwrap().id, Some(41_500))), "{text:?}");
}

#[test]
fn retrouve_le_programme_d_une_connexion() {
    use std::net::{TcpListener, TcpStream};
    let _g = start();
    // Le port de Dofus peut être pris sur cette machine : rien à vérifier dans ce cas.
    let Ok(server) = TcpListener::bind(("127.0.0.1", modulofus_core::wire::PORT)) else { return };
    let client = TcpStream::connect(server.local_addr().unwrap()).unwrap();
    let port = client.local_addr().unwrap().port();
    let owner = net::owner(port);
    // Wine trouve la connexion, mais pas son programme.
    let wine = unsafe { GetModuleHandleW(w!("ntdll.dll")).ok().and_then(|m| GetProcAddress(m, s!("wine_get_version"))) }.is_some();
    if !wine {
        assert_eq!(owner, Some(std::process::id()));
    }
    assert_eq!(net::owner(1), None);
    let w = TestWindow::new("Programme", 0, 0, 100, 100);
    assert_eq!(game::process(w.0), std::process::id());
}

#[test]
fn sans_npcap_l_ecoute_est_indisponible_sans_planter() {
    let _g = start();
    if !net::installed() {
        assert!(net::Ear::open().is_err());
    }
}

#[test]
fn copie_un_texte_sans_fenetre_active() {
    let _g = start();
    modulofus_win::clipboard::copy("/travel -20,58 é").unwrap();
    modulofus_win::clipboard::copy("/travel 5,-18 é").unwrap();
    assert_eq!(modulofus_win::clipboard::read().as_deref(), Some("/travel 5,-18 é"));
}

#[test]
fn une_image_ou_rien_dans_le_presse_papiers() {
    use modulofus_core::round::Board;
    use modulofus_win::clipboard::look;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::{DataExchange::*, Memory::*};
    let _g = start();
    unsafe {
        OpenClipboard(None).unwrap();
        EmptyClipboard().unwrap();
        CloseClipboard().unwrap();
        assert_eq!(look(), Board::Text(String::new()));
        // Un format privé, comme en posent les logiciels de dessin.
        let format = RegisterClipboardFormatW(w!("ModuloFus essai"));
        OpenClipboard(None).unwrap();
        EmptyClipboard().unwrap();
        SetClipboardData(format, Some(HANDLE(GlobalAlloc(GMEM_MOVEABLE, 8).unwrap().0))).unwrap();
        CloseClipboard().unwrap();
    }
    assert_eq!(look(), Board::Other);
    modulofus_win::clipboard::copy("Fer").unwrap();
    assert_eq!(look(), Board::Text("Fer".into()));
}

#[test]
fn remplace_le_prix_dans_un_vrai_champ() {
    use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
    use windows::Win32::UI::WindowsAndMessaging::*;
    let _g = start();
    unsafe {
        let style = WS_VISIBLE | WS_POPUP;
        let field = CreateWindowExW(WS_EX_TOPMOST, w!("EDIT"), w!("7 970"), style, 40, 40, 200, 40, None, None, None, None).unwrap();
        let text = || {
            let mut buffer = [0u16; 32];
            let n = GetWindowTextW(field, &mut buffer);
            String::from_utf16_lossy(&buffer[..n as usize])
        };
        let pump = || {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        };
        let _ = SetForegroundWindow(field);
        let _ = SetFocus(Some(field));
        pump();
        let typing = std::thread::spawn(|| modulofus_win::act::clear(|| true) && modulofus_win::act::write(7874, || true) && !modulofus_win::act::write(99, || false));
        for _ in 0..300 {
            pump();
            std::thread::sleep(std::time::Duration::from_millis(10));
            if typing.is_finished() && text() == "7874" {
                break;
            }
        }
        let seen = text();
        let _ = DestroyWindow(field);
        assert_eq!(seen, "7874");
    }
}
