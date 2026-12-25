//! Fenêtres de test. Les tests partagent la souris et le premier plan : un seul à la fois.
#![allow(dead_code)]

use std::sync::{mpsc, Mutex, MutexGuard};
use std::{thread, time::Duration};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
pub static CLICKS: Mutex<Vec<(isize, i32, i32)>> = Mutex::new(Vec::new());

pub fn start() -> MutexGuard<'static, ()> {
    let guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    CLICKS.lock().unwrap().clear();
    guard
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_LBUTTONUP {
        CLICKS.lock().unwrap().push((hwnd.0 as isize, lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32));
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

/// Fenêtre de test avec son propre fil et sa boucle de messages.
pub struct TestWindow(pub isize);

impl TestWindow {
    pub fn new(title: &str, x: i32, y: i32, w: i32, h: i32) -> Self {
        Self::with(title, x, y, w, h, |_| {})
    }
    pub fn with(title: &str, x: i32, y: i32, w: i32, h: i32, init: fn(isize)) -> Self {
        let (tx, rx) = mpsc::channel();
        let title = HSTRING::from(title);
        thread::spawn(move || unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("ModuloFusTest"), ..Default::default() };
            RegisterClassW(&class);
            let style = WS_POPUP | WS_VISIBLE;
            let hwnd =
                CreateWindowExW(WS_EX_APPWINDOW, w!("ModuloFusTest"), &title, style, x, y, w, h, None, None, None, None)
                    .unwrap();
            init(hwnd.0 as isize);
            tx.send(hwnd.0 as isize).unwrap();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                DispatchMessageW(&msg);
            }
        });
        Self(rx.recv().unwrap())
    }
    pub fn hwnd(&self) -> HWND {
        HWND(self.0 as *mut _)
    }
    pub fn rect(&self) -> (i32, i32, i32, i32) {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.hwnd(), &mut r).unwrap() };
        (r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
    pub fn close(&self) {
        unsafe { SendMessageW(self.hwnd(), WM_CLOSE, None, None) };
    }
}
impl Drop for TestWindow {
    fn drop(&mut self) {
        self.close();
    }
}

pub fn wait_for(mut ok: impl FnMut() -> bool) -> bool {
    (0..60).any(|_| {
        thread::sleep(Duration::from_millis(50));
        ok()
    })
}

