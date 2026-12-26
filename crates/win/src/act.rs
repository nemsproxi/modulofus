//! Gestes faits à la place du joueur, quand il l'a demandé : clic, saisie d'un prix, défilement.
#![allow(non_snake_case)] // `dwFlags` est un nom de Windows

use crate::click::{hover, press_left};
use std::{thread::sleep, time::Duration};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Le jeu lit le clavier une fois par image.
const KEY: Duration = Duration::from_millis(20);
/// « 100 000 000 000 », le plus grand prix, avec ses espaces.
const LONGEST: usize = 15;
const WHEEL_NOTCH: i32 = 120;

fn key(code: VIRTUAL_KEY, unicode: u16, flags: KEYBD_EVENT_FLAGS) {
    let ki = KEYBDINPUT { wVk: code, wScan: unicode, dwFlags: flags, ..Default::default() };
    let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
    sleep(KEY);
}

pub fn click(x: i32, y: i32) {
    hover(x, y);
    press_left(x, y);
}

/// Vide le champ où est le curseur. « Tout sélectionner » n'est pas compris par tous les champs : l'ancien prix est effacé
/// depuis la fin. `may` est demandé avant chaque touche. Rend faux si c'est interrompu.
pub fn clear(may: impl Fn() -> bool) -> bool {
    let press = |code: VIRTUAL_KEY| {
        // Certains jeux lisent la touche physique. Fin est une touche « étendue ».
        let scan = unsafe { MapVirtualKeyW(u32::from(code.0), MAPVK_VK_TO_VSC) } as u16;
        let more = if code == VK_END { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
        key(code, scan, more);
        key(code, scan, more | KEYEVENTF_KEYUP);
    };
    if !may() {
        return false;
    }
    press(VK_END);
    (0..LONGEST).all(|_| may() && { press(VK_BACK); true })
}

/// Écrit un nombre dans le champ où est le curseur. À n'appeler qu'une fois certain qu'il y est : ailleurs, les chiffres
/// sont des raccourcis du jeu.
pub fn write(number: u64, may: impl Fn() -> bool) -> bool {
    // En caractères plutôt qu'en touches : le même résultat sur tous les claviers.
    number.to_string().encode_utf16().all(|unit| {
        may() && {
            key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE);
            key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
            true
        }
    })
}

/// Fait défiler ce qui est sous la souris : vers le bas, ou vers le haut si `notches` est négatif.
pub fn scroll(notches: i32) {
    for _ in 0..notches.abs() {
        let mi = MOUSEINPUT { mouseData: (-WHEEL_NOTCH * notches.signum()) as u32, dwFlags: MOUSEEVENTF_WHEEL, ..Default::default() };
        let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } };
        unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
        sleep(KEY);
    }
}

/// Place la souris sans cliquer.
pub fn point(x: i32, y: i32) {
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::SetCursorPos(x, y);
    }
}

/// Le bouton gauche est enfoncé, ou l'a été depuis la dernière question : un clic plus court qu'un regard compte aussi.
pub fn left_down() -> bool {
    unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) != 0 }
}

/// Échap est enfoncé, ou l'a été depuis la dernière question.
pub fn escape() -> bool {
    unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) != 0 }
}
