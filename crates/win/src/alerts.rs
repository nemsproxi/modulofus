//! Fenêtres qui clignotent dans la barre des tâches : tour de jeu, échange, invitation, message.
//! Windows l'annonce à qui le demande ; rien n'est lu dans le jeu.

use modulofus_core::accounts::WindowId;
use modulofus_core::mishap::attempt;
use std::{cell::RefCell, thread};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

/// HSHELL_REDRAW avec le bit de poids fort : la fenêtre clignote.
const FLASH: usize = 0x8006;

type Callback = Box<dyn Fn(WindowId)>;

thread_local! {
    static CALLBACK: RefCell<Option<(u32, Callback)>> = const { RefCell::new(None) };
}

unsafe extern "system" fn on_message(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    CALLBACK.with(|c| {
        if let Some((shell, callback)) = c.borrow().as_ref() {
            if msg == *shell && wp.0 & 0xffff == FLASH {
                // Une erreur ne peut pas traverser Windows sans fermer l'appli.
                attempt(|| callback(lp.0));
            }
        }
    });
    DefWindowProcW(h, msg, wp, lp)
}

/// Écoute jusqu'à la fermeture de l'appli.
pub fn listen(callback: impl Fn(WindowId) + Send + 'static) {
    thread::spawn(move || unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(on_message), lpszClassName: w!("ModuloFusAlertes"), ..Default::default() };
        RegisterClassW(&class);
        let shell = RegisterWindowMessageW(w!("SHELLHOOK"));
        CALLBACK.with(|c| *c.borrow_mut() = Some((shell, Box::new(callback))));
        // Jamais affichée, mais une vraie fenêtre : les fenêtres réservées aux messages ne reçoivent pas ces annonces.
        let hidden = CreateWindowExW(WS_EX_TOOLWINDOW, class.lpszClassName, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None);
        let Ok(hidden) = hidden else { return };
        if !RegisterShellHookWindow(hidden).as_bool() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
}
