//! Icône près de l'horloge.

use crate::panels;
use modulofus_core::mishap::attempt;
use modulofus_win::engine::App;
use std::sync::Arc;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::AppHandle;

const ID: &str = "modulofus";
const NORMAL: &[u8] = include_bytes!("../icons/32x32.png");
const REPEAT: &[u8] = include_bytes!("../icons/tray-repeat.png");

pub fn create(handle: &AppHandle, app: &Arc<App>) -> tauri::Result<()> {
    let open = MenuItem::with_id(handle, "open", "Ouvrir ModuloFus", true, None::<&str>)?;
    let stop = MenuItem::with_id(handle, "stop", "Couper le même clic", true, None::<&str>)?;
    let quit = MenuItem::with_id(handle, "quit", "Quitter", true, None::<&str>)?;
    let (menu_app, icon_app) = (app.clone(), app.clone());
    TrayIconBuilder::with_id(ID)
        .icon(Image::from_bytes(NORMAL)?)
        .tooltip("ModuloFus")
        .menu(&Menu::with_items(handle, &[&open, &stop, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(move |handle, event| match event.id().as_ref() {
            "open" => drop(attempt(|| open_launcher(handle, &menu_app))),
            "stop" => drop(attempt(|| menu_app.set_repeat(false))),
            "quit" => {
                attempt(|| menu_app.save());
                handle.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(move |icon, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                attempt(|| open_launcher(icon.app_handle(), &icon_app));
            }
        })
        .build(handle)?;
    Ok(())
}

pub fn open_launcher(handle: &AppHandle, app: &Arc<App>) {
    use tauri::Manager;
    let _ = panels::show(handle, app, panels::LAUNCHER);
    if let Some(window) = handle.get_webview_window(panels::LAUNCHER) {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

pub fn show_repeat(handle: &AppHandle, on: bool) {
    let Some(tray) = handle.tray_by_id(ID) else { return };
    let _ = tray.set_icon(Image::from_bytes(if on { REPEAT } else { NORMAL }).ok());
    let _ = tray.set_tooltip(Some(if on { "ModuloFus : même clic partout actif" } else { "ModuloFus" }));
}
