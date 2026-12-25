//! Ce que l'interface peut demander. Les commandes sont `async` : sous Windows, ouvrir une fenêtre
//! depuis une commande synchrone bloque l'appli.

use crate::panels;
use crate::desk::Shared as Desk;
use crate::workshop::Shop;
use modulofus_core::desk::Content;
use modulofus_core::accounts::WindowId;
use modulofus_core::input::{Action, Trigger};
use modulofus_core::files;
use modulofus_core::settings::{self, ClickMethod, ModuleId, Settings};
use modulofus_core::workshop::Backup;
use modulofus_win::engine::{App, AppState};
use std::{path::PathBuf, sync::Arc};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

/// Contenu d'un export : réglages, atelier et prix, pense-bête et carnets.
#[derive(serde::Serialize)]
struct Everything {
    settings: Settings,
    workshop: Option<Backup>,
    desk: Option<Content>,
}

type Shared<'a> = State<'a, Arc<App>>;
type Reply<T = ()> = Result<T, String>;

#[tauri::command]
pub async fn get_state(app: Shared<'_>) -> Reply<AppState> {
    Ok(app.view())
}
#[tauri::command]
pub async fn set_enabled(handle: AppHandle, app: Shared<'_>, id: ModuleId, on: bool) -> Reply {
    panels::set_enabled(&handle, &app, id, on);
    Ok(())
}
#[tauri::command]
pub async fn show_panel(handle: AppHandle, app: Shared<'_>, id: ModuleId) -> Reply {
    panels::show_module(&handle, &app, id);
    Ok(())
}
#[tauri::command]
pub async fn hide_window(window: WebviewWindow, app: Shared<'_>) -> Reply {
    panels::hide(&window, &app);
    Ok(())
}
#[tauri::command]
pub async fn set_pinned(window: WebviewWindow, handle: AppHandle, app: Shared<'_>, on: bool) -> Reply {
    panels::set_pinned(&handle, &app, window.label(), on);
    Ok(())
}
#[tauri::command]
pub async fn fit(window: WebviewWindow, height: f64) -> Reply {
    panels::fit(&window, height);
    Ok(())
}
#[tauri::command]
pub async fn activate(app: Shared<'_>, id: WindowId) -> Reply {
    app.activate(id);
    Ok(())
}
#[tauri::command]
pub async fn choose_windows(app: Shared<'_>, ids: Vec<WindowId>) -> Reply {
    app.choose_windows(ids);
    Ok(())
}
#[tauri::command]
pub async fn start_choice(handle: AppHandle, app: Shared<'_>) -> Reply {
    app.start_choice();
    // Le choix se fait dans la fenêtre principale.
    crate::tray::open_launcher(&handle, &app);
    Ok(())
}
#[tauri::command]
pub async fn skip_choice(app: Shared<'_>) -> Reply {
    app.skip_choice();
    Ok(())
}
#[tauri::command]
pub async fn set_order(app: Shared<'_>, names: Vec<String>) -> Reply {
    app.set_order(names);
    Ok(())
}
#[tauri::command]
pub async fn set_checked(app: Shared<'_>, name: String, on: bool) -> Reply {
    app.set_checked(name, on);
    Ok(())
}
#[tauri::command]
pub async fn set_repeat(app: Shared<'_>, on: bool) -> Reply {
    app.set_repeat(on);
    Ok(())
}
#[tauri::command]
pub async fn set_click_method(app: Shared<'_>, method: ClickMethod) -> Reply {
    app.set_click_method(method);
    Ok(())
}
#[tauri::command]
pub async fn capture_trigger(app: Shared<'_>) -> Reply<Option<Trigger>> {
    let app = app.inner().clone();
    tauri::async_runtime::spawn_blocking(move || app.capture_trigger()).await.map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn set_binding(app: Shared<'_>, action: Action, trigger: Option<Trigger>) -> Reply {
    app.set_binding(action, trigger)
}
#[tauri::command]
pub async fn export_settings(app: Shared<'_>, shop: State<'_, Shop>, desk: State<'_, Desk>, path: PathBuf) -> Reply {
    let content = desk.lock().content().clone();
    let all = Everything { settings: app.settings(), workshop: Some(shop.lock().backup()), desk: Some(content) };
    files::save(&path, &all).map_err(|e| format!("Export impossible : {e}"))
}
#[tauri::command]
pub async fn import_settings(
    handle: AppHandle,
    app: Shared<'_>,
    shop: State<'_, Shop>,
    desk: State<'_, Desk>,
    path: PathBuf,
) -> Reply {
    let text = std::fs::read_to_string(path).map_err(|e| format!("Lecture impossible : {e}"))?;
    let all: serde_json::Value = serde_json::from_str(&text).map_err(|_| "Ce fichier est illisible.")?;
    // Tout est vérifié avant de changer quoi que ce soit.
    let settings = settings::parse(&all["settings"].to_string())?;
    let workshop: Option<Backup> =
        serde_json::from_value(all["workshop"].clone()).map_err(|_| "La partie « prix » de ce fichier est abîmée.")?;
    let content: Option<Content> =
        serde_json::from_value(all["desk"].clone()).map_err(|_| "La partie « pense-bête » de ce fichier est abîmée.")?;
    app.import(settings);
    let mut result = Ok(());
    if let Some(backup) = workshop {
        shop.change(&handle, |w| result = w.restore(backup))?;
    }
    if let Some(content) = content {
        result = result.and(desk.lock().restore(content));
        let _ = handle.emit("workshop", ());
    }
    panels::apply_all(&handle, &app);
    result
}
#[tauri::command]
pub async fn companion_open(app: Shared<'_>) -> Reply {
    app.companion_open()
}
#[tauri::command]
pub async fn companion_choose(app: Shared<'_>, path: PathBuf) -> Reply {
    app.companion_choose(path)
}
#[tauri::command]
pub async fn companion_pin(app: Shared<'_>, on: bool) -> Reply {
    app.companion_pin(on);
    Ok(())
}
#[tauri::command]
pub async fn companion_beside(handle: AppHandle, app: Shared<'_>) -> Reply {
    // À côté de la fenêtre principale, celle qui entraîne les autres.
    if let Some(hwnd) = handle.get_webview_window(panels::LAUNCHER).and_then(|w| w.hwnd().ok()) {
        app.companion_beside(hwnd.0 as WindowId);
    }
    Ok(())
}
#[tauri::command]
pub async fn dismiss_alarms(app: Shared<'_>) -> Reply {
    app.dismiss_alarms();
    Ok(())
}
#[tauri::command]
pub async fn dismiss_warning(app: Shared<'_>) -> Reply {
    app.dismiss_warning();
    Ok(())
}
#[tauri::command]
pub async fn diagnostic(app: Shared<'_>) -> Reply<String> {
    Ok(app.diagnostic())
}
