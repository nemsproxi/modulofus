//! Fenêtres ouvertes : les trouver, les mesurer, les afficher. Rien n'est lu dans le programme lui-même.

use modulofus_core::{accounts::WindowId, geometry::Rect, repeat::Client};
use std::{thread::sleep, time::Duration};
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, GetProcessTimes, OpenProcess, OpenProcessToken,
    QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug)]
pub struct Window {
    pub id: WindowId,
    pub title: String,
    /// Nom du fichier du programme, sans dossier. Vide si Windows refuse de le dire.
    pub process: String,
    pub class: String,
    pub w: i32,
    pub h: i32,
    pub minimized: bool,
    /// `None` si Windows refuse de répondre.
    pub elevated: Option<bool>,
}

pub(crate) fn hwnd(id: WindowId) -> HWND {
    HWND(id as *mut _)
}

unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
    (*(list.0 as *mut Vec<HWND>)).push(hwnd);
    true.into()
}

/// Fenêtres principales visibles et titrées dont le programme convient.
pub fn list(process_ok: impl Fn(&str) -> bool) -> Vec<Window> {
    find(|_| true, process_ok)
}

/// Le titre est regardé d'abord : inutile d'interroger les programmes des autres fenêtres.
pub fn titled(title_ok: impl Fn(&str) -> bool) -> Vec<Window> {
    find(title_ok, |_| true)
}

fn find(title_ok: impl Fn(&str) -> bool, process_ok: impl Fn(&str) -> bool) -> Vec<Window> {
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize));
        all.into_iter()
            .filter(|&h| shown(h.0 as WindowId))
            .filter_map(|h| {
                let title = text(|buffer| GetWindowTextW(h, buffer));
                if title.is_empty() || !title_ok(&title) {
                    return None;
                }
                let (process, elevated) = process_of(h).unwrap_or_default();
                if !process_ok(&process) {
                    return None;
                }
                let size = client(h.0 as WindowId)?;
                Some(Window {
                    id: h.0 as WindowId,
                    title,
                    process,
                    class: text(|buffer| GetClassNameW(h, buffer)),
                    w: size.w,
                    h: size.h,
                    minimized: IsIconic(h).as_bool(),
                    elevated,
                })
            })
            .collect()
    }
}

/// Fenêtre principale visible.
pub fn shown(id: WindowId) -> bool {
    unsafe { IsWindowVisible(hwnd(id)).as_bool() && GetWindow(hwnd(id), GW_OWNER).is_err() }
}

/// Nom du fichier de son programme, sans dossier.
pub fn program(id: WindowId) -> Option<String> {
    unsafe { process_of(hwnd(id)) }.map(|(name, _)| name)
}

fn text(read: impl Fn(&mut [u16]) -> i32) -> String {
    let mut buffer = [0u16; 512];
    let len = read(&mut buffer).max(0) as usize;
    String::from_utf16_lossy(&buffer[..len])
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

unsafe fn process_of(h: HWND) -> Option<(String, Option<bool>)> {
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    let process = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
    let (mut buffer, mut len) = ([0u16; 1024], 1024);
    QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len).ok()?;
    let path = String::from_utf16_lossy(&buffer[..len as usize]);
    let name = path.rsplit(['\\', '/']).next().unwrap_or_default().to_string();
    Some((name, elevated(process.0)))
}

unsafe fn elevated(process: HANDLE) -> Option<bool> {
    let mut token = HANDLE::default();
    OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
    let token = Handle(token);
    let (mut info, mut len) = (TOKEN_ELEVATION::default(), 0);
    let size = size_of::<TOKEN_ELEVATION>() as u32;
    GetTokenInformation(token.0, TokenElevation, Some(&mut info as *mut _ as *mut _), size, &mut len).ok()?;
    Some(info.TokenIsElevated != 0)
}

pub fn self_elevated() -> bool {
    unsafe {
        OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, GetCurrentProcessId())
            .ok()
            .map(Handle)
            .and_then(|p| elevated(p.0))
            .unwrap_or(false)
    }
}

/// Taille de la zone de jeu, sans les bordures de la fenêtre.
pub fn client(id: WindowId) -> Option<Client> {
    let mut r = RECT::default();
    unsafe { GetClientRect(hwnd(id), &mut r).ok()? };
    Some(Client { id, w: r.right, h: r.bottom })
}

/// Programme auquel appartient une fenêtre.
pub fn process(id: WindowId) -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd(id), Some(&mut pid));
    }
    pid
}

pub fn exists(id: WindowId) -> bool {
    unsafe { IsWindow(Some(hwnd(id))).as_bool() }
}

pub fn minimized(id: WindowId) -> bool {
    unsafe { IsIconic(hwnd(id)).as_bool() }
}

pub fn foreground() -> Option<WindowId> {
    let h = unsafe { GetForegroundWindow() };
    (!h.is_invalid()).then_some(h.0 as WindowId)
}

/// Vrai si la fenêtre appartient à ModuloFus.
pub fn is_own(id: WindowId) -> bool {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd(id), Some(&mut pid));
        pid == GetCurrentProcessId()
    }
}

/// Affichée, même derrière une autre. Windows répond sans déranger le fil de la fenêtre.
pub fn visible(id: WindowId) -> bool {
    unsafe { IsWindowVisible(hwnd(id)).as_bool() }
}

/// Millisecondes depuis la création de ce programme par Windows.
pub fn age() -> u64 {
    let (mut created, mut other) = (FILETIME::default(), [FILETIME::default(); 3]);
    let [exit, kernel, user] = &mut other;
    let now = unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), &mut created, exit, kernel, user);
        GetSystemTimePreciseAsFileTime()
    };
    let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    ticks(now).saturating_sub(ticks(created)) / 10_000
}

/// Fenêtre principale sous un point de l'écran.
pub fn at(x: i32, y: i32) -> Option<WindowId> {
    let h = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
    (!h.is_invalid()).then_some(h.0 as WindowId)
}

/// Met une fenêtre devant, après l'avoir restaurée si elle est réduite.
pub fn activate(id: WindowId) -> bool {
    if !exists(id) {
        return false;
    }
    let target = hwnd(id);
    unsafe {
        if IsIconic(target).as_bool() {
            // Sans attendre : une fenêtre de jeu occupée ne doit pas bloquer ModuloFus.
            let _ = ShowWindowAsync(target, SW_RESTORE);
        }
        if SetForegroundWindow(target).as_bool() && foreground() == Some(id) {
            return true;
        }
        // Windows réserve ce droit au programme qui a reçu la dernière entrée. Un événement de souris vide,
        // sans mouvement ni bouton, suffit à l'obtenir (méthode des PowerToys de Microsoft).
        SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32);
        if SetForegroundWindow(target).as_bool() && foreground() == Some(id) {
            return true;
        }
        // Dernier recours : se rattacher un instant au fil de la fenêtre active.
        let current = GetCurrentThreadId();
        let front = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let attached = front != 0 && front != current && AttachThreadInput(current, front, true).as_bool();
        // Sans attendre la fenêtre, qui peut être occupée à charger.
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_ASYNCWINDOWPOS;
        let _ = SetWindowPos(target, Some(HWND_TOP), 0, 0, 0, 0, flags);
        let ok = SetForegroundWindow(target).as_bool();
        if attached {
            let _ = AttachThreadInput(current, front, false);
        }
        // Le changement peut prendre un court instant.
        ok && (0..20).any(|_| {
            foreground() == Some(id) || {
                sleep(Duration::from_millis(5));
                false
            }
        })
    }
}

/// Place, taille et état d'une fenêtre, y compris agrandie ou réduite.
pub fn placement(id: WindowId) -> Option<WINDOWPLACEMENT> {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(hwnd(id), &mut p) }.ok().map(|_| p)
}

pub fn restore(id: WindowId, mut place: WINDOWPLACEMENT) {
    // Sans prendre le clavier au joueur.
    place.showCmd = match SHOW_WINDOW_CMD(place.showCmd as i32) {
        SW_SHOWMINIMIZED | SW_MINIMIZE => SW_SHOWMINNOACTIVE.0 as u32,
        SW_SHOWMAXIMIZED => SW_SHOWMAXIMIZED.0 as u32,
        _ => SW_SHOWNOACTIVATE.0 as u32,
    };
    place.flags |= WPF_ASYNCWINDOWPLACEMENT;
    unsafe {
        let _ = SetWindowPlacement(hwnd(id), &place);
    }
}

/// Place une fenêtre, bords visibles compris : Windows ajoute autour une bordure invisible.
pub fn place(id: WindowId, wanted: Rect) {
    let target = hwnd(id);
    let (mut outer, mut seen) = (RECT::default(), RECT::default());
    unsafe {
        if IsIconic(target).as_bool() || IsZoomed(target).as_bool() {
            let _ = ShowWindow(target, SW_RESTORE);
        }
        let size = size_of::<RECT>() as u32;
        let known = GetWindowRect(target, &mut outer).is_ok()
            && DwmGetWindowAttribute(target, DWMWA_EXTENDED_FRAME_BOUNDS, &mut seen as *mut _ as *mut _, size).is_ok()
            && seen.right > seen.left;
        // Pendant une animation, Windows peut donner l'ancien cadre : des bords absurdes sont ignorés.
        let known = known
            && [seen.left - outer.left, seen.top - outer.top, outer.right - seen.right, outer.bottom - seen.bottom]
                .iter()
                .all(|edge| (0..=40).contains(edge));
        if !known {
            seen = outer;
        }
        let (left, top) = (seen.left - outer.left, seen.top - outer.top);
        let (right, bottom) = (outer.right - seen.right, outer.bottom - seen.bottom);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        let (w, h) = (wanted.w + left + right, wanted.h + top + bottom);
        let _ = SetWindowPos(target, None, wanted.x - left, wanted.y - top, w, h, flags);
    }
}

/// Son d'alerte de Windows.
pub fn beep() {
    unsafe {
        let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK);
    }
}

/// Message d'erreur de Windows, pour les cas où l'interface ne peut pas s'afficher.
pub fn alert(text: &str) {
    let text = windows::core::HSTRING::from(text);
    unsafe { MessageBoxW(None, &text, windows::core::w!("ModuloFus"), MB_OK | MB_ICONERROR | MB_TOPMOST | MB_SETFOREGROUND) };
}

unsafe extern "system" fn collect_screen(m: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if GetMonitorInfoW(m, &mut info).as_bool() {
        let r = info.rcWork;
        let rect = Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top };
        let main = info.dwFlags & MONITORINFOF_PRIMARY != 0;
        (*(list.0 as *mut Vec<(bool, Rect)>)).push((main, rect));
    }
    true.into()
}

/// Écrans sans la barre des tâches, le principal en premier.
pub fn screens() -> Vec<Rect> {
    let mut found: Vec<(bool, Rect)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect_screen), LPARAM(&mut found as *mut _ as isize));
    }
    found.sort_by_key(|(main, _)| !main);
    found.into_iter().map(|(_, r)| r).collect()
}
