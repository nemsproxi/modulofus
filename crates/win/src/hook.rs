//! Écoute de la souris et du clavier, sur un fil à part.

use crate::game;
use modulofus_core::input::{InputEvent, MouseButton, Trigger};
use modulofus_core::mishap::attempt;
use std::{cell::RefCell, sync::mpsc, thread};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Rend vrai pour arrêter l'événement. Doit répondre vite : toute la souris attend.
type Callback = Box<dyn FnMut(&InputEvent) -> bool>;

thread_local! {
    static CALLBACK: RefCell<Option<Callback>> = const { RefCell::new(None) };
}

/// Les crochets restent en place tant que cette valeur existe.
pub struct Hooks {
    /// La souris est écoutée aussi.
    pub mouse: bool,
    thread_id: u32,
    thread: Option<thread::JoinHandle<()>>,
}

impl Hooks {
    /// Sans `mouse`, seul le clavier passe par ici : chaque mouvement de la souris n'attend pas ModuloFus pour rien.
    pub fn start(mouse: bool, callback: impl FnMut(&InputEvent) -> bool + Send + 'static) -> Result<Self, String> {
        let (tx, rx) = mpsc::channel();
        let thread = thread::spawn(move || unsafe {
            CALLBACK.with(|c| *c.borrow_mut() = Some(Box::new(callback)));
            // Avec plusieurs Dofus ouverts, un fil ordinaire attend parfois son tour, et la souris de tout le PC avec lui.
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            // Crée la file de messages avant d'annoncer le fil prêt.
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
            let module = GetModuleHandleW(None).ok().map(Into::into);
            let mut hooks = Vec::new();
            let set = (|| -> windows::core::Result<()> {
                hooks.push(SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0)?);
                if mouse {
                    hooks.push(SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), module, 0)?);
                }
                Ok(())
            })();
            let remove = |hooks: Vec<HHOOK>| hooks.into_iter().for_each(|h| drop(UnhookWindowsHookEx(h)));
            match set {
                Ok(()) => {}
                Err(e) => {
                    remove(hooks);
                    let _ = tx.send(Err(format!("Écoute de la souris impossible : {e}")));
                    return;
                }
            }
            let _ = tx.send(Ok(GetCurrentThreadId()));
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
            remove(hooks);
        });
        let thread_id = rx.recv().map_err(|_| "Écoute de la souris interrompue".to_string())??;
        Ok(Self { mouse, thread_id, thread: Some(thread) })
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Une erreur ne peut pas traverser Windows sans fermer l'appli : l'événement suit alors son chemin.
fn swallow(event: &InputEvent) -> bool {
    attempt(|| CALLBACK.with(|c| c.try_borrow_mut().ok().and_then(|mut c| c.as_mut().map(|f| f(event))))).flatten().unwrap_or(false)
}

unsafe extern "system" fn on_mouse(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    use MouseButton::*;
    if code == HC_ACTION as i32 {
        let info = &*(lp.0 as *const MSLLHOOKSTRUCT);
        let extra = if (info.mouseData >> 16) as u16 == XBUTTON2 { X2 } else { X1 };
        let button = match wp.0 as u32 {
            WM_LBUTTONDOWN => Some((Left, true)),
            WM_LBUTTONUP => Some((Left, false)),
            WM_RBUTTONDOWN => Some((Right, true)),
            WM_RBUTTONUP => Some((Right, false)),
            WM_MBUTTONDOWN => Some((Middle, true)),
            WM_MBUTTONUP => Some((Middle, false)),
            WM_XBUTTONDOWN => Some((extra, true)),
            WM_XBUTTONUP => Some((extra, false)),
            _ => None,
        };
        if let Some((button, down)) = button {
            let event = InputEvent {
                trigger: Trigger::Mouse(button),
                down,
                x: info.pt.x,
                y: info.pt.y,
                time_ms: info.time,
                injected: info.flags & (LLMHF_INJECTED | LLMHF_LOWER_IL_INJECTED) != 0,
                under_cursor: game::at(info.pt.x, info.pt.y),
            };
            if swallow(&event) {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}

unsafe extern "system" fn on_key(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        // Maj, Ctrl, Alt et Windows ne sont jamais un raccourci à eux seuls.
        if !matches!(info.vkCode, 0x10..=0x12 | 0xA0..=0xA5 | 0x5B | 0x5C) {
            let held = |key: VIRTUAL_KEY| GetAsyncKeyState(i32::from(key.0)) < 0;
            let event = InputEvent {
                trigger: Trigger::Key {
                    vk: info.vkCode as u16,
                    ctrl: held(VK_CONTROL),
                    alt: held(VK_MENU),
                    shift: held(VK_SHIFT),
                },
                down: matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN),
                x: 0,
                y: 0,
                time_ms: info.time,
                injected: info.flags.contains(LLKHF_INJECTED),
                under_cursor: None,
            };
            if swallow(&event) {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, wp, lp)
}
