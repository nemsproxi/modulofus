//! Appli Ganymède officielle : la lancer et placer sa fenêtre. Sa fenêtre n'est jamais lue ni modifiée.

use crate::game::{self, hwnd};
use crate::snap;
use modulofus_core::accounts::WindowId;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::{w, HSTRING};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

const PROCESS: &str = "ganymede.exe";

fn known(process: &str, chosen: Option<&Path>) -> bool {
    let name = chosen.and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
    process.eq_ignore_ascii_case(PROCESS) || name.is_some_and(|n| process.eq_ignore_ascii_case(&n))
}

/// `chosen` : programme désigné par le joueur, qui peut porter un autre nom.
pub fn find(chosen: Option<&Path>) -> Option<WindowId> {
    game::list(|p| known(p, chosen)).first().map(|w| w.id)
}

/// Cette fenêtre est toujours la sienne. Bien plus léger que d'interroger de nouveau tous les programmes ouverts.
pub fn still(id: WindowId, chosen: Option<&Path>) -> bool {
    game::shown(id) && game::program(id).is_some_and(|p| known(&p, chosen))
}

/// Endroit où son installeur la place.
pub fn default_path() -> Option<PathBuf> {
    let path = Path::new(&std::env::var_os("LOCALAPPDATA")?).join("Ganymede").join(PROCESS);
    path.is_file().then_some(path)
}

pub fn launch(path: &Path) -> Result<(), String> {
    let mut command = Command::new(path);
    if let Some(folder) = path.parent() {
        command.current_dir(folder);
    }
    command.spawn().map(|_| ()).map_err(|e| format!("Ganymède n'a pas pu s'ouvrir : {e}"))
}

pub fn move_to(id: WindowId, x: i32, y: i32) {
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    unsafe {
        let _ = SetWindowPos(hwnd(id), None, x, y, 0, 0, flags);
    }
}

/// Ouvre une adresse dans le navigateur du joueur.
pub fn browse(url: &str) -> Result<(), String> {
    let result = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
    // Au-delà de 32, Windows a trouvé un programme.
    (result.0 as usize > 32).then_some(()).ok_or_else(|| "Le navigateur n'a pas pu s'ouvrir.".into())
}

/// Coins arrondis de Windows 11. Sans effet avant.
pub fn round(id: WindowId) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
    let round = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd(id), DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), size_of_val(&round) as u32);
    }
}

/// Lance un installeur. Windows demande lui-même l'accord du joueur s'il faut des droits d'administrateur.
pub fn install(file: &Path) -> Result<(), String> {
    let result = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(file), None, None, SW_SHOWNORMAL) };
    (result.0 as usize > 32).then_some(()).ok_or_else(|| "L'installation n'a pas été lancée.".into())
}

/// À droite de `other`, ou à gauche s'il n'y a pas la place.
pub fn place_beside(id: WindowId, other: WindowId) {
    let (Some(own), Some(base)) = (snap::rect(id), snap::rect(other)) else { return };
    let right = base.x + base.w;
    let screens = game::screens();
    let fits = screens.iter().any(|s| base.x >= s.x && base.x < s.x + s.w && right + own.w <= s.x + s.w);
    move_to(id, if fits { right } else { base.x - own.w }, base.y);
}

pub fn set_topmost(id: WindowId, on: bool) {
    let place = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    unsafe {
        let _ = SetWindowPos(hwnd(id), Some(place), 0, 0, 0, 0, flags);
    }
}

pub fn is_topmost(id: WindowId) -> bool {
    unsafe { GetWindowLongPtrW(hwnd(id), GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}
