//! Refait un clic du joueur dans d'autres fenêtres.
#![allow(non_snake_case)] // `dwFlags` est un nom de Windows

use crate::game::{self, hwnd};
use modulofus_core::{accounts::WindowId, repeat::map_point, settings::ClickMethod};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{thread::sleep, time::Duration};
use windows::Win32::Foundation::{LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::System::SystemServices::MK_LBUTTON;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, MOUSE_EVENT_FLAGS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, PostMessageW, SetCursorPos, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
};

/// Le jeu regarde la souris une fois par image : l'appui doit durer plus d'une image.
const PRESS: Duration = Duration::from_millis(40);
/// Temps laissé à une fenêtre pour passer devant.
const SWITCH: Duration = Duration::from_millis(60);

/// Position de l'écran dans l'unité attendue par Windows : 0 à 65535 sur l'ensemble des écrans.
fn absolute(pos: i32, start: i32, len: i32) -> i32 {
    let (pos, len) = (i64::from(pos - start), i64::from(len.max(1)));
    ((pos * 65536 + len / 2) / len) as i32
}

/// Envoie la souris à cet endroit de l'écran, avec ou sans bouton.
fn send_mouse(x: i32, y: i32, button: MOUSE_EVENT_FLAGS) {
    let metric = |index| unsafe { GetSystemMetrics(index) };
    let dx = absolute(x, metric(SM_XVIRTUALSCREEN), metric(SM_CXVIRTUALSCREEN));
    let dy = absolute(y, metric(SM_YVIRTUALSCREEN), metric(SM_CYVIRTUALSCREEN));
    let dwFlags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK | button;
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, dwFlags, ..Default::default() } },
    };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

/// Clic gauche simulé. La position voyage avec le clic : bouger la souris entre-temps ne le dévie pas.
/// Amène la souris, sans cliquer. Le jeu doit voir le survol avant l'appui, sinon il peut ignorer le clic.
pub fn hover(x: i32, y: i32) {
    send_mouse(x, y, MOUSE_EVENT_FLAGS(0));
    sleep(PRESS);
}
pub fn press_left(x: i32, y: i32) {
    send_mouse(x, y, MOUSEEVENTF_LEFTDOWN);
    sleep(PRESS);
    send_mouse(x, y, MOUSEEVENTF_LEFTUP);
}

/// Refait dans chaque cible le clic fait en (x, y) à l'écran dans `source`.
pub fn repeat(method: ClickMethod, source: WindowId, x: i32, y: i32, targets: &[WindowId], stop: &AtomicBool) {
    let Some(from) = game::client(source) else { return };
    let mut start = POINT { x, y };
    unsafe {
        if !ScreenToClient(hwnd(source), &mut start).as_bool() {
            return;
        }
    }
    let mut cursor = POINT::default();
    let moved = method == ClickMethod::Foreground && !targets.is_empty() && unsafe { GetCursorPos(&mut cursor) }.is_ok();
    if moved {
        // Le jeu doit d'abord avoir vu le clic du joueur.
        sleep(PRESS);
    }
    for &id in targets {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        // Fermée ou réduite entre-temps : sautée.
        let Some(to) = game::client(id).filter(|c| c.w > 0 && c.h > 0) else { continue };
        let (px, py) = map_point(start.x, start.y, &from, &to);
        match method {
            ClickMethod::Background => background(id, px, py),
            ClickMethod::Foreground => foreground(id, px, py),
        }
    }
    if moved {
        game::activate(source);
        unsafe {
            let _ = SetCursorPos(cursor.x, cursor.y);
        }
    }
}

fn background(id: WindowId, x: i32, y: i32) {
    let at = LPARAM(((y as isize) << 16) | (x as isize & 0xffff));
    let post = |msg, keys: u32| unsafe {
        let _ = PostMessageW(Some(hwnd(id)), msg, WPARAM(keys as usize), at);
    };
    post(WM_MOUSEMOVE, 0);
    post(WM_LBUTTONDOWN, MK_LBUTTON.0);
    sleep(PRESS);
    post(WM_LBUTTONUP, 0);
}

fn foreground(id: WindowId, x: i32, y: i32) {
    if !game::activate(id) {
        return;
    }
    sleep(SWITCH);
    let mut p = POINT { x, y };
    unsafe {
        // Rien n'est cliqué si une autre fenêtre se trouve à cet endroit.
        if !ClientToScreen(hwnd(id), &mut p).as_bool() || game::at(p.x, p.y) != Some(id) {
            return;
        }
    }
    hover(p.x, p.y);
    press_left(p.x, p.y);
    sleep(PRESS);
}
