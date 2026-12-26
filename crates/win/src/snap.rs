//! Aimantation des fenêtres de ModuloFus pendant qu'on les déplace.

use crate::game::{hwnd, screens};
use modulofus_core::accounts::WindowId;
use modulofus_core::geometry::{attached_group, snap, Rect};
use modulofus_core::mishap::attempt;
use std::sync::Mutex;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Largeur de la barre principale, tiroirs fermés, avant l'échelle de l'écran.
const BAR: i32 = 48;
/// En pixels logiques : multiplié par l'échelle de l'écran.
const DISTANCE: i32 = 12;
const SUBCLASS: usize = 1;

struct Drag {
    window: WindowId,
    /// Écart entre la souris et le coin de la fenêtre au début du déplacement.
    grab: (i32, i32),
    /// Fenêtres entraînées, avec leur position par rapport à celle qui bouge.
    group: Vec<(WindowId, i32, i32)>,
}

struct Shared {
    windows: Vec<(WindowId, bool)>,
    drag: Option<Drag>,
    /// Fenêtre d'un autre programme, traitée comme un module.
    guest: Option<WindowId>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared { windows: Vec::new(), drag: None, guest: None });

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn rect(id: WindowId) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd(id), &mut r).ok()? };
    Some(Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top })
}

/// À appeler depuis le fil de la fenêtre. `leader` : entraîne les fenêtres qui lui sont collées.
pub fn attach(id: WindowId, leader: bool) {
    shared().windows.push((id, leader));
    unsafe {
        let _ = SetWindowSubclass(hwnd(id), Some(on_message), SUBCLASS, 0);
    }
}

/// Aimante aussi la fenêtre d'un autre programme. `None` : plus aucune.
pub fn follow(id: Option<WindowId>) {
    shared().guest = id;
}

fn visible_others(shared: &Shared, id: WindowId) -> Vec<(WindowId, Rect)> {
    let shown = |w: &WindowId| unsafe { IsWindowVisible(hwnd(*w)).as_bool() && !IsIconic(hwnd(*w)).as_bool() };
    shared
        .windows
        .iter()
        .map(|(other, _)| *other)
        .chain(shared.guest)
        .filter(|other| *other != id && shown(other))
        .filter_map(|other| Some((other, rect(other)?)))
        .collect()
}

fn begin(id: WindowId) {
    let mut shared = shared();
    let (Some(own), mut cursor) = (rect(id), POINT::default()) else { return };
    unsafe {
        if GetCursorPos(&mut cursor).is_err() {
            return;
        }
    }
    let leader = shared.windows.contains(&(id, true));
    let others = if leader { visible_others(&shared, id) } else { Vec::new() };
    // Tiroir ouvert, la barre n'emporte pas les fenêtres qu'il recouvre.
    let bar = BAR * unsafe { GetDpiForWindow(hwnd(id)) }.max(96) as i32 / 96;
    let base = Rect { w: if leader { own.w.min(bar) } else { own.w }, ..own };
    let rects: Vec<Rect> = std::iter::once(base).chain(others.iter().map(|(_, r)| *r)).collect();
    let group = attached_group(&rects, 0)
        .into_iter()
        .map(|i| (others[i - 1].0, rects[i].x - own.x, rects[i].y - own.y))
        .collect();
    shared.drag = Some(Drag { window: id, grab: (cursor.x - own.x, cursor.y - own.y), group });
}

/// Place voulue par la souris, aimantée. On repart de la souris et non du rectangle proposé par Windows,
/// sinon la fenêtre resterait collée.
fn moving(id: WindowId, proposed: &mut RECT) -> bool {
    let (place, group) = {
        let shared = shared();
        let Some(drag) = shared.drag.as_ref().filter(|d| d.window == id) else { return false };
        let mut cursor = POINT::default();
        unsafe {
            if GetCursorPos(&mut cursor).is_err() {
                return false;
            }
        }
        let wanted = Rect {
            x: cursor.x - drag.grab.0,
            y: cursor.y - drag.grab.1,
            w: proposed.right - proposed.left,
            h: proposed.bottom - proposed.top,
        };
        let others: Vec<Rect> = visible_others(&shared, id)
            .into_iter()
            .filter(|(other, _)| !drag.group.iter().any(|(g, ..)| g == other))
            .map(|(_, r)| r)
            .collect();
        let dpi = unsafe { GetDpiForWindow(hwnd(id)) }.max(96) as i32;
        (snap(wanted, &others, &screens(), DISTANCE * dpi / 96), drag.group.clone())
    };
    *proposed = RECT { left: place.x, top: place.y, right: place.x + place.w, bottom: place.y + place.h };
    for (other, dx, dy) in group {
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        unsafe {
            let _ = SetWindowPos(hwnd(other), None, place.x + dx, place.y + dy, 0, 0, flags);
        }
    }
    true
}

unsafe extern "system" fn on_message(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let id = h.0 as WindowId;
    match msg {
        // Une erreur ne peut pas traverser Windows sans fermer l'appli.
        WM_ENTERSIZEMOVE => drop(attempt(|| begin(id))),
        WM_MOVING if attempt(|| moving(id, &mut *(lp.0 as *mut RECT))) == Some(true) => return LRESULT(1),
        WM_EXITSIZEMOVE => shared().drag = None,
        WM_NCDESTROY => {
            shared().windows.retain(|(other, _)| *other != id);
            let _ = RemoveWindowSubclass(h, Some(on_message), SUBCLASS);
        }
        _ => {}
    }
    DefSubclassProc(h, msg, wp, lp)
}
