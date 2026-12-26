//! Presse-papiers, pour copier sans que la fenêtre de ModuloFus soit active.

use modulofus_core::round::Board;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{CloseClipboard, CountClipboardFormats, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

const UNICODE_TEXT: u32 = 13;

/// Une autre application peut tenir le presse-papiers un court instant.
fn open() -> bool {
    (0..10).any(|i| {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        unsafe { OpenClipboard(None) }.is_ok()
    })
}

pub fn copy(text: &str) -> Result<(), String> {
    if !open() {
        return Err("Le presse-papiers est occupé.".into());
    }
    let done = unsafe { fill(text) };
    unsafe {
        let _ = CloseClipboard();
    }
    done.map_err(|e| format!("Copie impossible : {e}"))
}

/// Texte du presse-papiers.
pub fn read() -> Option<String> {
    match look() {
        Board::Text(text) => Some(text),
        Board::Busy | Board::Other => None,
    }
}

/// Ce que contient le presse-papiers.
pub fn look() -> Board {
    if !open() {
        return Board::Busy;
    }
    unsafe {
        let text = GetClipboardData(UNICODE_TEXT).ok().and_then(|h| {
            let memory = HGLOBAL(h.0);
            let start = GlobalLock(memory).cast::<u16>();
            let text = (!start.is_null()).then(|| windows::core::PCWSTR(start).to_string().ok()).flatten();
            let _ = GlobalUnlock(memory);
            text
        });
        let empty = CountClipboardFormats() == 0;
        let _ = CloseClipboard();
        match text {
            Some(text) => Board::Text(text),
            None if empty => Board::Text(String::new()),
            None => Board::Other,
        }
    }
}

/// Le presse-papiers doit être ouvert.
unsafe fn fill(text: &str) -> windows::core::Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    EmptyClipboard()?;
    let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
    let target = GlobalLock(memory).cast::<u16>();
    if target.is_null() {
        let _ = GlobalFree(Some(memory));
        return Err(windows::core::Error::from_thread());
    }
    std::ptr::copy_nonoverlapping(wide.as_ptr(), target, wide.len());
    let _ = GlobalUnlock(memory);
    // Accepté, le bloc appartient à Windows. Refusé, il reste à rendre.
    if let Err(e) = SetClipboardData(UNICODE_TEXT, Some(HANDLE(memory.0))) {
        let _ = GlobalFree(Some(memory));
        return Err(e);
    }
    Ok(())
}
