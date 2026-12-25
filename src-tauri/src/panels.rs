//! Fenêtres de ModuloFus : la principale et une par module.

use modulofus_core::geometry::{bring_back, free_place, Rect};
use modulofus_core::settings::{ModuleId, PanelState, Settings};
use modulofus_win::{engine::App, game, snap};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

pub const LAUNCHER: &str = "launcher";
/// Outil de chasse au trésor de DofusDB. Le site n'a accès à aucune commande de ModuloFus.
const HUNT: &str = "hunt";
const HUNT_PAGE: &str = "https://dofusdb.fr/fr/tools/treasure-hunt";
const HUNT_HEIGHT: f64 = 700.0;
/// Retire de la page ce qui recouvre l'outil. Aucun consentement n'est donné à la place du joueur.
const HUNT_CLEAN: &str = include_str!("chasse.js");
const MAX_HEIGHT: f64 = 760.0;

pub fn label(id: ModuleId) -> &'static str {
    match id {
        ModuleId::Windows => "windows",
        ModuleId::Craft => "craft",
        ModuleId::Jobs => "jobs",
        ModuleId::Ganymede => "ganymede",
        ModuleId::Notes => "notes",
        ModuleId::Timers => "timers",
        ModuleId::Travel => "travel",
        ModuleId::Almanax => "almanax",
        ModuleId::Archi => "archi",
        ModuleId::Loot => "loot",
        ModuleId::Session => "session",
        ModuleId::Trades => "trades",
        ModuleId::Search => "search",
        ModuleId::Screen => "screen",
        ModuleId::Network => "network",
        ModuleId::Crush => "crush",
        ModuleId::Ideas => "ideas",
        ModuleId::Dungeons => "dungeons",
        ModuleId::Quests => "quests",
        ModuleId::Harvest => "harvest",
        ModuleId::Deals => "deals",
        ModuleId::Turn => "turn",
        ModuleId::Hunt => HUNT,
        ModuleId::Share => "share",
        ModuleId::Sell => "sell",
    }
}

fn module(label: &str) -> Option<ModuleId> {
    ModuleId::ALL.into_iter().find(|id| self::label(*id) == label)
}

fn panel<'a>(s: &'a mut Settings, label: &str) -> Option<&'a mut PanelState> {
    match module(label) {
        Some(id) => s.panels.get_mut(&id),
        None => (label == LAUNCHER).then_some(&mut s.launcher),
    }
}

fn width(label: &str) -> f64 {
    match label {
        LAUNCHER => 256.0,
        HUNT => 440.0,
        "windows" | "ganymede" | "timers" | "session" => 280.0,
        _ => 340.0,
    }
}

/// Place de départ : à côté de la fenêtre principale et des modules déjà ouverts.
fn first_place(handle: &AppHandle, label: &str, scale: f64) -> (i32, i32) {
    let main = game::screens().first().copied().unwrap_or(Rect { x: 0, y: 0, w: 1280, h: 720 });
    let px = |v: f64| (v * scale).round() as i32;
    let x = if label == LAUNCHER { 16.0 } else { 16.0 + width(LAUNCHER) };
    let wanted = Rect { x: main.x + px(x), y: main.y + px(16.0), w: px(width(label)), h: px(200.0) };
    if label == LAUNCHER {
        return (wanted.x, wanted.y);
    }
    let known = handle.webview_windows().into_iter().filter(|(other, _)| other != label && (other == LAUNCHER || module(other).is_some()));
    let open: Vec<Rect> = known.filter(|(_, w)| w.is_visible().unwrap_or(false)).filter_map(|(_, w)| snap::rect(w.hwnd().ok()?.0 as isize)).collect();
    free_place(wanted, &open, main)
}

/// Ouvre la fenêtre, ou l'affiche si elle existe déjà.
pub fn show(handle: &AppHandle, app: &Arc<App>, label: &str) -> tauri::Result<()> {
    if let Some(window) = handle.get_webview_window(label) {
        return window.show();
    }
    let mut settings = app.settings();
    let Some(state) = panel(&mut settings, label).cloned() else { return Ok(()) };
    let builder = if label == HUNT {
        // Une vraie fenêtre, que le joueur agrandit à son goût. Elle ne peut pas aller ailleurs que sur ce site.
        let page = HUNT_PAGE.parse().expect("adresse valide");
        WebviewWindowBuilder::new(handle, label, WebviewUrl::External(page))
            .title("Chasse au trésor, DofusDB")
            .inner_size(width(label), HUNT_HEIGHT)
            .min_inner_size(300.0, 240.0)
            .initialization_script(HUNT_CLEAN)
            .on_navigation(|url| url.scheme() == "https" && matches!(url.host_str(), Some("dofusdb.fr" | "www.dofusdb.fr")))
    } else {
        WebviewWindowBuilder::new(handle, label, WebviewUrl::default())
            .title("ModuloFus")
            .inner_size(width(label), 200.0)
            .decorations(false)
            .shadow(false)
            .resizable(false)
    };
    let window = builder
        .maximizable(false)
        .disable_drag_drop_handler() // sinon le glisser-déposer des comptes ne marche pas
        .skip_taskbar(label != LAUNCHER)
        .always_on_top(state.pinned)
        .visible(false)
        .build()?;
    let (x, y) = match state.rect {
        Some(r) => {
            let r = bring_back(r, &game::screens());
            (r.x, r.y)
        }
        None => first_place(handle, label, window.scale_factor()?),
    };
    window.set_position(PhysicalPosition::new(x, y))?;
    if let Some(r) = state.rect.filter(|r| label == HUNT && r.w > 200 && r.h > 200) {
        // Dimensions extérieures retenues : la barre de titre et les bords en sont retirés.
        let (outer, inner) = (window.outer_size()?, window.inner_size()?);
        let less = |full: i32, out: u32, inn: u32| (full as u32).saturating_sub(out.saturating_sub(inn));
        window.set_size(PhysicalSize::new(less(r.w, outer.width, inner.width), less(r.h, outer.height, inner.height)))?;
    }
    let id = window.hwnd()?.0 as isize;
    let leader = label == LAUNCHER;
    window.run_on_main_thread(move || snap::attach(id, leader))?;
    let (app, name) = (app.clone(), label.to_string());
    let own = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            // Windows place une fenêtre réduite en (-32000, -32000) : on ne retient pas cet endroit.
            if own.is_visible().unwrap_or(false) && !own.is_minimized().unwrap_or(true) {
                if let Some(rect) = snap::rect(id) {
                    app.remember(|s| {
                        if let Some(p) = panel(s, &name) {
                            p.rect = Some(rect);
                        }
                    });
                }
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            hide(&own, &app);
        }
        _ => {}
    });
    window.show()
}

/// La croix masque la fenêtre : le module continue.
pub fn hide(window: &WebviewWindow, app: &Arc<App>) {
    let _ = window.hide();
    if module(window.label()).is_some() {
        app.change(|s| {
            if let Some(p) = panel(s, window.label()) {
                p.visible = false;
            }
        });
    }
}

pub fn show_module(handle: &AppHandle, app: &Arc<App>, id: ModuleId) {
    app.change(|s| {
        if let Some(p) = s.panels.get_mut(&id) {
            p.visible = true;
        }
    });
    let _ = show(handle, app, label(id));
    // Déjà ouverte mais cachée derrière le jeu : on la ramène devant.
    if let Some(window) = handle.get_webview_window(label(id)) {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Ce qu'une fenêtre doit montrer à son ouverture, demandé par une autre.
#[derive(Default)]
pub struct Targets(pub std::sync::Mutex<std::collections::HashMap<String, String>>);

/// Ouvre un module sur un objet, un lieu ou un monstre précis.
pub fn open_on(handle: &AppHandle, app: &Arc<App>, id: ModuleId, target: String) {
    handle.state::<Targets>().0.lock().unwrap_or_else(|e| e.into_inner()).insert(label(id).into(), target);
    if !app.settings().panels[&id].enabled {
        set_enabled(handle, app, id, true);
    }
    show_module(handle, app, id);
    // La fenêtre vient chercher sa cible elle-même : elle vient peut-être d'être créée.
    let _ = handle.emit_to(label(id), "target", ());
}

/// Barre de recherche demandée au clavier. Un deuxième appui la referme.
pub fn toggle_search(handle: &AppHandle, app: &Arc<App>) {
    let window = handle.get_webview_window(label(ModuleId::Search));
    // La page web a le clavier, pas sa fenêtre : on demande à Windows laquelle est devant.
    let front = |w: &WebviewWindow| w.hwnd().is_ok_and(|h| game::foreground() == Some(h.0 as isize));
    match window.filter(|w| w.is_visible().unwrap_or(false) && front(w)) {
        Some(window) => {
            hide(&window, app);
            app.back_to_game();
        }
        None => open_on(handle, app, ModuleId::Search, String::new()),
    }
}

pub fn set_enabled(handle: &AppHandle, app: &Arc<App>, id: ModuleId, on: bool) {
    app.change(|s| {
        if let Some(p) = s.panels.get_mut(&id) {
            p.enabled = on;
            p.visible = true;
        }
    });
    app.update_hooks();
    if on {
        let _ = show(handle, app, label(id));
    } else if let Some(window) = handle.get_webview_window(label(id)) {
        let _ = window.destroy();
    }
}

pub fn set_pinned(handle: &AppHandle, app: &Arc<App>, label: &str, on: bool) {
    app.change(|s| {
        if let Some(p) = panel(s, label) {
            p.pinned = on;
        }
    });
    if let Some(window) = handle.get_webview_window(label) {
        let _ = window.set_always_on_top(on);
    }
}

/// Ajuste la hauteur au contenu, et remonte la fenêtre si elle dépasse en bas de l'écran.
pub fn fit(window: &WebviewWindow, height: f64) {
    if window.label() == crate::screen::OVERLAY {
        return;
    }
    let height = height.clamp(40.0, MAX_HEIGHT);
    let _ = window.set_size(LogicalSize::new(width(window.label()), height));
    let Some(rect) = window.hwnd().ok().and_then(|h| snap::rect(h.0 as isize)) else { return };
    let height = (height * window.scale_factor().unwrap_or(1.0)).round() as i32;
    let screens = game::screens();
    let Some(s) = screens.iter().find(|s| (s.x..s.x + s.w).contains(&rect.x) && (s.y..s.y + s.h).contains(&rect.y)) else {
        return;
    };
    let y = rect.y.min(s.y + s.h - height).max(s.y);
    if y != rect.y {
        let _ = window.set_position(PhysicalPosition::new(rect.x, y));
    }
}

/// Met toutes les fenêtres en accord avec les réglages, au lancement et après un import.
pub fn apply_all(handle: &AppHandle, app: &Arc<App>) {
    if let Err(e) = show(handle, app, LAUNCHER) {
        crate::report(&format!("La fenêtre de ModuloFus n'a pas pu s'ouvrir : {e}"));
    }
    for (id, state) in app.settings().panels {
        let existing = handle.get_webview_window(label(id));
        if state.enabled && state.visible {
            let _ = show(handle, app, label(id));
        } else if let Some(window) = existing {
            let _ = window.destroy();
        }
    }
    for (label, window) in handle.webview_windows() {
        if let Some(p) = panel(&mut app.settings(), &label) {
            let _ = window.set_always_on_top(p.pinned);
            if let Some(r) = p.rect {
                let r = bring_back(r, &game::screens());
                let _ = window.set_position(PhysicalPosition::new(r.x, r.y));
            }
        }
    }
}

/// Un écran a été débranché ou changé : aucune fenêtre ne doit rester hors de vue.
pub fn rescue(handle: &AppHandle) {
    let screens = game::screens();
    for window in handle.webview_windows().into_values().filter(|w| w.label() != crate::screen::OVERLAY) {
        let Some(rect) = window.hwnd().ok().and_then(|h| snap::rect(h.0 as isize)) else { continue };
        let back = bring_back(rect, &screens);
        if back != rect && window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true) {
            let _ = window.set_position(PhysicalPosition::new(back.x, back.y));
        }
    }
}
