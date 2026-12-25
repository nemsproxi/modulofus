//! Regarde l'image de Dofus et y lit du texte, avec la reconnaissance fournie par Windows.
//! Lecture seule : rien n'est envoyé au jeu, et aucune image n'est enregistrée.

use crate::game::hwnd;
use modulofus_core::accounts::WindowId;
use modulofus_core::screen::{replace, Image, Line, Word};
use windows::core::{Result, HSTRING};
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, GetMonitorInfoW, MonitorFromPoint, ReleaseDC,
    SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST, SRCCOPY,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetCursorPos, SetLayeredWindowAttributes, SetWindowDisplayAffinity, SetWindowPos, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE,
    LWA_ALPHA, WDA_EXCLUDEFROMCAPTURE,
};

/// Image de la zone de jeu, et sa place à l'écran.
pub struct Shot {
    pub image: Image,
    pub x: i32,
    pub y: i32,
}

pub fn cursor() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok().map(|_| (p.x, p.y))
}

/// Secondes à l'heure du joueur, celle que Dofus affiche dans le chat.
pub fn local_seconds(now: i64) -> i64 {
    let t = unsafe { GetLocalTime() };
    let local = i64::from(t.wHour) * 3600 + i64::from(t.wMinute) * 60 + i64::from(t.wSecond);
    // Écart avec l'heure universelle, entre -12 h et +12 h, arrondi au quart d'heure.
    let gap = (local - now.rem_euclid(86_400) + 43_200).rem_euclid(86_400) - 43_200;
    now + (gap as f64 / 900.0).round() as i64 * 900
}

/// Photographie la fenêtre telle qu'elle est affichée, en entier ou autour d'un point de l'écran.
pub fn capture(id: WindowId, around: Option<(i32, i32, i32, i32)>) -> Option<Shot> {
    let mut client = RECT::default();
    let mut origin = POINT::default();
    unsafe {
        GetClientRect(hwnd(id), &mut client).ok()?;
        ClientToScreen(hwnd(id), &mut origin).ok().ok()?;
    }
    let (mut left, mut top, mut right, mut bottom) = (origin.x, origin.y, origin.x + client.right, origin.y + client.bottom);
    if let Some((x, y, rx, ry)) = around {
        (left, top, right, bottom) = (left.max(x - rx), top.max(y - ry), right.min(x + rx), bottom.min(y + ry));
    }
    let (w, h) = (right - left, bottom - top);
    if w < 20 || h < 20 {
        return None;
    }
    let mut pixels = vec![0u8; w as usize * h as usize * 4];
    let copied = unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let before = SelectObject(memory, bitmap.into());
        let drawn = BitBlt(memory, 0, 0, w, h, Some(screen), left, top, SRCCOPY).is_ok();
        SelectObject(memory, before);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // Négatif : la première ligne est en haut.
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let lines = GetDIBits(memory, bitmap, 0, h as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        drawn && lines == h
    };
    // Windows laisse souvent la transparence à zéro : l'image serait lue comme vide.
    pixels.iter_mut().skip(3).step_by(4).for_each(|alpha| *alpha = 255);
    copied.then_some(Shot { image: Image { w: w as usize, h: h as usize, pixels }, x: left, y: top })
}

pub struct Reader {
    engine: OcrEngine,
    limit: usize,
}

impl Reader {
    /// À créer dans le fil qui s'en servira.
    pub fn new() -> std::result::Result<Self, String> {
        let start = || -> Result<Self> {
            // Déjà fait dans ce fil : sans gravité.
            let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            let french = Language::CreateLanguage(&HSTRING::from("fr-FR"))?;
            let engine = OcrEngine::TryCreateFromLanguage(&french).or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages())?;
            Ok(Self { engine, limit: OcrEngine::MaxImageDimension()? as usize })
        };
        start().map_err(|_| {
            "Windows ne sait pas lire le texte à l'écran. Ajoute le français dans Paramètres > Heure et langue > Langue, avec l'option « Reconnaissance optique de caractères ».".into()
        })
    }

    fn lines(&self, image: &Image) -> Result<Vec<Line>> {
        let writer = DataWriter::new()?;
        writer.WriteBytes(&image.pixels)?;
        let bitmap =
            SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, image.w as i32, image.h as i32)?;
        let result = self.engine.RecognizeAsync(&bitmap)?.join()?;
        let mut lines = Vec::new();
        for line in result.Lines()? {
            let mut words = Vec::new();
            for word in line.Words()? {
                let r = word.BoundingRect()?;
                words.push(Word { text: word.Text()?.to_string(), x: r.X, y: r.Y, w: r.Width, h: r.Height });
            }
            lines.push(words);
        }
        Ok(lines)
    }

    /// Lit un morceau de l'image, agrandi. Les places rendues sont celles de l'image d'origine.
    pub fn read(&self, image: &Image, area: (f32, f32, f32, f32), scale: f32) -> Vec<Line> {
        let (x, y, w, h) = area;
        let longest = w.min(image.w as f32).max(h.min(image.h as f32)).max(1.0);
        let scale = scale.min(self.limit as f32 / longest);
        let (part, x, y) = image.enlarge(x, y, w, h, scale);
        if part.w < 20 || part.h < 20 {
            return Vec::new();
        }
        self.lines(&part).map(|l| replace(l, x, y, scale)).unwrap_or_default()
    }
}

/// Haut de l'écran où se trouve ce point, et échelle d'affichage de cet écran.
pub fn screen_at(x: i32, y: i32) -> (i32, f64) {
    let (mut dpi, mut other) = (96, 96);
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(monitor, &mut info);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut other);
    }
    (info.rcMonitor.top, f64::from(dpi) / 96.0)
}

/// Montre ou efface une fenêtre sans la fermer : son contenu reste prêt, et le jeu garde le clavier.
pub fn set_seen(id: isize, on: bool) {
    unsafe {
        let _ = SetLayeredWindowAttributes(HWND(id as *mut _), COLORREF(0), if on { 255 } else { 0 }, LWA_ALPHA);
    }
}

/// Déplace une fenêtre de ModuloFus sans prendre le clavier au jeu.
pub fn float(id: isize, x: i32, y: i32) {
    unsafe {
        let _ = SetWindowPos(HWND(id as *mut _), Some(HWND_TOPMOST), x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
    }
}

/// Retire une fenêtre des captures, pour ne pas relire ce qu'elle affiche elle-même.
pub fn hide_from_captures(id: isize) {
    unsafe {
        let _ = SetWindowDisplayAffinity(HWND(id as *mut _), WDA_EXCLUDEFROMCAPTURE);
    }
}
