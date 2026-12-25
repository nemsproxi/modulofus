//! Gestes faits à la place du joueur, quand il l'a demandé : clic, saisie d'un prix, défilement.
#![allow(non_snake_case)] // `dwFlags` est un nom de Windows

use crate::click::press_left;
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
    press_left(x, y);
}

/// Remplace le contenu du champ où est le curseur. À n'appeler qu'après y avoir cliqué : ailleurs, les chiffres sont des
/// raccourcis du jeu.
pub fn replace_with(number: u64) {
    let press = |code| {
        key(code, 0, KEYBD_EVENT_FLAGS(0));
        key(code, 0, KEYEVENTF_KEYUP);
    };
    // « Tout sélectionner » n'est pas compris par tous les champs : l'ancien prix est effacé depuis la fin.
    press(VK_END);
    for _ in 0..LONGEST {
        press(VK_BACK);
    }
    // En caractères plutôt qu'en touches : le même résultat sur tous les claviers.
    for unit in number.to_string().encode_utf16() {
        key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE);
        key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
    }
}

/// Fait défiler vers le bas ce qui est sous la souris.
pub fn scroll_down(notches: i32) {
    for _ in 0..notches {
        let mi = MOUSEINPUT { mouseData: (-WHEEL_NOTCH) as u32, dwFlags: MOUSEEVENTF_WHEEL, ..Default::default() };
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

/// Échap est enfoncé, ou l'a été depuis la dernière question.
pub fn escape() -> bool {
    unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) != 0 }
}
