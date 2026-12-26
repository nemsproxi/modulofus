//! Ce que l'interface peut demander. Les commandes sont `async` : sous Windows, ouvrir une fenêtre
//! depuis une commande synchrone bloque l'appli.

use crate::panels;
use crate::desk::Shared as Desk;
use crate::trades::Book;
use crate::workshop::Shop;
use modulofus_core::desk::Content;
use modulofus_core::accounts::{without_names, WindowId};
use modulofus_core::input::{Action, Trigger};
use modulofus_core::files;
use modulofus_core::import::{self, Parts};
use modulofus_core::settings::{self, ClickMethod, ModuleId, Settings};
use modulofus_core::geometry::Layout;
use modulofus_core::trades::Trade;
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
    trades: Vec<Trade>,
}

fn everything(app: &App, shop: &Shop, desk: &Desk, book: &Book) -> Everything {
    Everything {
        settings: app.settings(),
        workshop: Some(shop.lock().backup()),
        desk: Some(desk.lock().content().clone()),
        trades: book.lock().all().to_vec(),
    }
}

type Shared<'a> = State<'a, Arc<App>>;
type Reply<T = ()> = Result<T, String>;

#[tauri::command]
pub async fn get_state(app: Shared<'_>) -> Reply<AppState> {
    Ok(app.view())
}
/// Premier geste du joueur dans une fenêtre de ModuloFus.
#[tauri::command]
pub async fn acted(app: Shared<'_>) -> Reply {
    app.acted();
    Ok(())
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
/// À qui rendre la main quand la recherche flottante se referme.
#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Back {
    /// Au jeu, après un trajet copié.
    Game,
    /// À la fenêtre d'avant.
    Before,
    /// À personne : une fenêtre vient d'être ouverte.
    Opened,
}
#[tauri::command]
pub async fn close_palette(handle: AppHandle, app: Shared<'_>, to: Back) -> Reply {
    panels::close_palette(&handle, to != Back::Opened);
    if to == Back::Game {
        app.back_to_game();
    }
    Ok(())
}
/// Près de la souris, ce que la recherche flottante vient de lancer.
#[tauri::command]
pub async fn tell(handle: AppHandle, what: serde_json::Value) -> Reply {
    crate::copy::tell(&handle, &what);
    Ok(())
}
#[tauri::command]
pub async fn hide_panel(handle: AppHandle, app: Shared<'_>, id: ModuleId) -> Reply {
    panels::hide_module(&handle, &app, id);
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
pub async fn fit(window: WebviewWindow, height: f64, width: Option<f64>) -> Reply {
    panels::fit(&window, height, width);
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
    app.set_binding(action, trigger)?;
    // Le raccourci de la recherche fonctionne même sans Fenêtres & souris.
    app.update_hooks();
    Ok(())
}
#[tauri::command]
pub async fn export_settings(app: Shared<'_>, shop: State<'_, Shop>, desk: State<'_, Desk>, book: State<'_, Book>, path: PathBuf) -> Reply {
    let all = everything(&app, &shop, &desk, &book);
    files::save(&path, &all).map_err(|e| format!("Export impossible : {e}"))
}
#[tauri::command]
pub async fn import_settings(
    handle: AppHandle,
    app: Shared<'_>,
    shop: State<'_, Shop>,
    desk: State<'_, Desk>,
    book: State<'_, Book>,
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
    // Absente des exports d'avant la version 0.1.4.
    let trades: Option<Vec<Trade>> =
        serde_json::from_value(all["trades"].clone()).map_err(|_| "La partie « ventes » de ce fichier est abîmée.")?;
    // L'import remplace réglages et carnets : l'état d'avant reste récupérable.
    let folder = handle.path().app_config_dir().map_err(|e| e.to_string())?;
    let before = everything(&app, &shop, &desk, &book);
    files::save(&folder.join("avant-import.json"), &before).map_err(|e| format!("Import annulé, copie de secours impossible : {e}"))?;
    // Les réglages passent en dernier : eux seuls ne peuvent pas échouer.
    let parts = Parts { workshop, desk: content, trades };
    import::restore(parts, &mut shop.lock(), &mut desk.lock(), &mut book.lock()).map_err(|e| format!("Import annulé, rien n'a changé. {e}"))?;
    app.import(settings);
    let _ = handle.emit("workshop", ());
    panels::apply_all(&handle, &app);
    Ok(())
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
pub async fn companion_auto(app: Shared<'_>, on: bool) -> Reply {
    app.companion_auto(on);
    Ok(())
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
/// Ce qu'il faut pour comprendre une panne, à envoyer à quelqu'un : ni personnage, ni titre de fenêtre, ni nom de session Windows.
#[tauri::command]
pub async fn diagnostic(
    handle: AppHandle,
    app: Shared<'_>,
    copying: State<'_, crate::copy::Copying>,
    net: State<'_, crate::net::Net>,
    screen: State<'_, crate::screen::Watch>,
    sharing: State<'_, crate::share::Sharing>,
) -> Reply<String> {
    let (summary, lines) = copying.report();
    let started = handle.path().app_config_dir().map(|d| crate::start::told(&d)).unwrap_or_default();
    let sight = screen.lock().error.clone().unwrap_or_else(|| "prête".into());
    let text = format!("{summary}\n{}Écoute réseau : {}\nLecture de l'écran : {sight}\nLancement : {started}\n{lines}", app.diagnostic(), net.told());
    let mut names = app.everyone();
    names.extend(sharing.homes().into_keys());
    names.extend(std::env::var("USERNAME"));
    Ok(without_names(&text, &names))
}
#[tauri::command]
pub async fn arrange(app: Shared<'_>, layout: Layout) -> Reply {
    app.arrange(layout);
    Ok(())
}
#[tauri::command]
pub async fn undo_arrange(app: Shared<'_>) -> Reply {
    app.undo_arrange();
    Ok(())
}
#[tauri::command]
pub async fn set_theme(app: Shared<'_>, theme: String) -> Reply {
    app.change(|s| s.theme = theme);
    Ok(())
}
/// Ouvre une fiche dans le navigateur. Seuls les sites prévus sont acceptés.
#[tauri::command]
pub async fn open_site(url: String) -> Reply {
    const SITES: [&str; 4] = [
        "https://www.google.com/search?q=site%3Adofuspourlesnoobs.com%20",
        "https://dofusdb.fr/",
        "https://www.dofuspourlesnoobs.com/",
        "https://npcap.com/",
    ];
    if !SITES.iter().any(|s| url.starts_with(s)) {
        return Err("Ce site n'est pas prévu.".into());
    }
    modulofus_win::companion::browse(&url)
}
#[tauri::command]
pub async fn open_on(handle: AppHandle, app: Shared<'_>, id: ModuleId, target: String) -> Reply {
    panels::open_on(&handle, &app, id, target);
    Ok(())
}
#[tauri::command]
pub async fn take_target(targets: State<'_, panels::Targets>, id: ModuleId) -> Reply<Option<String>> {
    Ok(targets.take(id))
}
#[tauri::command]
pub async fn open_drawer(handle: AppHandle, app: Shared<'_>, name: String) -> Reply {
    panels::open_drawer(&handle, &app, name);
    Ok(())
}
#[tauri::command]
pub async fn take_drawer(targets: State<'_, panels::Targets>) -> Reply<Option<String>> {
    Ok(targets.take_drawer())
}
/// Onglet demandé pour cette fenêtre.
#[tauri::command]
pub async fn take_tab(window: WebviewWindow, targets: State<'_, panels::Targets>) -> Reply<Option<ModuleId>> {
    Ok(targets.take_tab(window.label()))
}
#[tauri::command]
pub async fn back_to_game(app: Shared<'_>) -> Reply {
    app.back_to_game();
    Ok(())
}
