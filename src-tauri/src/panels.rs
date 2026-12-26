//! Fenêtres de ModuloFus : la principale et une par module.

use modulofus_core::geometry::{bring_back, free_place, player_screen, Rect};
use modulofus_core::mishap::attempt;
use modulofus_core::naps::Naps;
use modulofus_core::settings::{ModuleId, PanelState, Settings};
use modulofus_win::{engine::App, game, snap};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL};
use windows::core::Interface;

pub const LAUNCHER: &str = "launcher";
/// Recherche flottante.
const PALETTE: &str = "palette";
/// Outil de chasse au trésor de DofusDB. Le site n'a accès à aucune commande de ModuloFus.
const HUNT: &str = "hunt";
const HUNT_PAGE: &str = "https://dofusdb.fr/fr/tools/treasure-hunt";
const HUNT_HEIGHT: f64 = 700.0;
/// Retire de la page ce qui recouvre l'outil. Aucun consentement n'est donné à la place du joueur.
const HUNT_CLEAN: &str = include_str!("chasse.js");
const MAX_HEIGHT: f64 = 800.0;
/// Barre d'icônes seule. Ses tiroirs l'élargissent.
const BAR: f64 = 48.0;
/// Une fenêtre masquée depuis ce temps rend sa mémoire. Plus long pour celles qui reviennent sans cesse.
const SHORT: Duration = Duration::from_secs(8);
const LONG: Duration = Duration::from_secs(60);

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
        ModuleId::Hunt => HUNT,
        ModuleId::Share => "share",
        ModuleId::Sell => "sell",
        ModuleId::Stock => "stock",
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
        LAUNCHER => BAR,
        PALETTE => 640.0,
        HUNT => 440.0,
        "windows" => 320.0,
        _ => 364.0,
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

/// Fenêtres masquées dont la page a rendu sa mémoire.
static NAPS: std::sync::Mutex<Naps> = std::sync::Mutex::new(Naps::new());

fn naps() -> std::sync::MutexGuard<'static, Naps> {
    NAPS.lock().unwrap_or_else(|e| e.into_inner())
}

/// À appeler avant de montrer une fenêtre : sa page retrouve toute sa mémoire d'abord.
pub fn wake(window: &WebviewWindow) {
    let resting = naps().wake(window.label());
    if resting {
        rest(window, false);
    }
}

/// Met la page au repos, ou la réveille. Masquer sa fenêtre ne suffit pas : sans le lui dire, elle continue de se dessiner. Au
/// repos, elle ne se dessine plus et garde le moins de mémoire possible, mais reçoit toujours ce qui est annoncé. Un WebView2 trop
/// ancien ignore ce qu'il ne connaît pas.
/// https://learn.microsoft.com/microsoft-edge/webview2/reference/win32/icorewebview2controller (IsVisible)
/// https://learn.microsoft.com/microsoft-edge/webview2/reference/win32/icorewebview2_19
fn rest(window: &WebviewWindow, on: bool) {
    let label = window.label().to_string();
    let _ = window.with_webview(move |page| {
        // Une demande plus récente a pu passer devant celle-ci.
        if naps().resting(&label) != on {
            return;
        }
        let level = if on { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
        let _ = unsafe { page.controller().SetIsVisible(!on) };
        let _ = unsafe { page.controller().CoreWebView2().and_then(|w| w.cast::<ICoreWebView2_19>()).and_then(|w| w.SetMemoryUsageTargetLevel(level)) };
    });
}

/// Ouvre la fenêtre, ou l'affiche si elle existe déjà.
pub fn show(handle: &AppHandle, app: &Arc<App>, label: &str) -> tauri::Result<()> {
    if let Some(window) = handle.get_webview_window(label) {
        // Toujours redit : une fenêtre restée vide se répare en la rouvrant.
        naps().wake(label);
        rest(&window, false);
        return window.show();
    }
    naps().wake(label);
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
            .min_inner_size(1.0, 1.0) // sinon Windows élargit la barre et les fenêtres repliées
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
            attempt(|| if own.is_visible().unwrap_or(false) && !own.is_minimized().unwrap_or(true) {
                if let Some(mut rect) = snap::rect(id) {
                    // Poussée par son tiroir, la fenêtre garde en mémoire la place choisie par le joueur.
                    if let Some((before, _)) = pushed().get(&name).filter(|(_, after)| *after == rect.x) {
                        rect.x = *before;
                    }
                    app.remember(|s| {
                        if let Some(p) = panel(s, &name) {
                            p.rect = Some(rect);
                        }
                    });
                }
            });
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            attempt(|| hide(&own, &app));
        }
        _ => {}
    });
    window.show()?;
    crate::start::mark(&format!("fenêtre {label}"));
    Ok(())
}

/// La croix masque la fenêtre : le module continue.
pub fn hide(window: &WebviewWindow, app: &Arc<App>) {
    let _ = window.hide();
    if let Some(id) = module(window.label()) {
        app.change(|s| set_all(s, id, |p| p.visible = false));
    }
}

/// Affiche la fenêtre de ce module. S'il travaille en arrière-plan, c'est la fenêtre principale.
pub fn show_module(handle: &AppHandle, app: &Arc<App>, id: ModuleId) {
    let Some(home) = id.home() else { return crate::tray::open_launcher(handle, app) };
    app.change(|s| set_all(s, id, |p| p.visible = true));
    let id = home;
    let _ = show(handle, app, label(id));
    // Déjà ouverte mais cachée derrière le jeu : on la ramène devant.
    if let Some(window) = handle.get_webview_window(label(id)) {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Masque la fenêtre d'un module, à la demande de la barre.
pub fn hide_module(handle: &AppHandle, app: &Arc<App>, id: ModuleId) {
    if let Some(window) = id.home().and_then(|h| handle.get_webview_window(label(h))) {
        hide(&window, app);
    }
}

/// Même changement pour tous les modules d'une fenêtre.
fn set_all(s: &mut Settings, id: ModuleId, change: impl Fn(&mut PanelState)) {
    for member in id.family() {
        if let Some(p) = s.panels.get_mut(&member) {
            change(p);
        }
    }
}

/// Ce qu'une fenêtre doit montrer à son ouverture, demandé par une autre.
#[derive(Default)]
pub struct Targets(std::sync::Mutex<Wanted>);
#[derive(Default)]
struct Wanted {
    /// Par module : l'objet, le lieu ou le monstre.
    targets: std::collections::HashMap<ModuleId, String>,
    /// Par fenêtre : l'onglet.
    tabs: std::collections::HashMap<String, ModuleId>,
    /// Dans la fenêtre principale : le tiroir, et l'endroit à y montrer.
    drawer: Option<String>,
}

impl Targets {
    fn lock(&self) -> std::sync::MutexGuard<'_, Wanted> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn take(&self, id: ModuleId) -> Option<String> {
        self.lock().targets.remove(&id)
    }
    pub fn take_tab(&self, window: &str) -> Option<ModuleId> {
        self.lock().tabs.remove(window)
    }
    pub fn take_drawer(&self) -> Option<String> {
        self.lock().drawer.take()
    }
}

/// Ouvre un module sur un objet, un lieu ou un monstre précis.
pub fn open_on(handle: &AppHandle, app: &Arc<App>, id: ModuleId, target: String) {
    let Some(home) = id.home() else { return show_module(handle, app, id) };
    {
        let targets = handle.state::<Targets>();
        let mut wanted = targets.lock();
        wanted.targets.insert(id, target);
        wanted.tabs.insert(label(home).into(), id);
    }
    if !app.settings().panels[&id].enabled {
        set_enabled(handle, app, id, true);
    }
    show_module(handle, app, id);
    // La fenêtre vient chercher sa cible elle-même : elle vient peut-être d'être créée.
    let _ = handle.emit_to(label(home), "target", ());
}

/// Ouvre la fenêtre principale sur un de ses tiroirs.
pub fn open_drawer(handle: &AppHandle, app: &Arc<App>, name: String) {
    handle.state::<Targets>().lock().drawer = Some(name);
    crate::tray::open_launcher(handle, app);
    let _ = handle.emit_to(LAUNCHER, "target", ());
}

/// Recherche flottante demandée au clavier, au milieu de l'écran où est le joueur. Un deuxième appui la referme.
pub fn toggle_search(handle: &AppHandle, app: &Arc<App>) {
    let before = game::foreground();
    let played = app.front_account().and_then(|(id, _)| snap::rect(id));
    let window = match handle.get_webview_window(PALETTE) {
        Some(window) => {
            wake(&window);
            window
        }
        None => match palette(handle, app) {
            Ok(window) => window,
            Err(e) => return app.warn(format!("La recherche n'a pas pu s'ouvrir : {e}")),
        },
    };
    let Ok(id) = window.hwnd().map(|h| h.0 as isize) else { return };
    if window.is_visible().unwrap_or(false) && before == Some(id) {
        return close_palette(handle, true);
    }
    *previous() = before.filter(|b| *b != id);
    if let Some(s) = player_screen(played, modulofus_win::reader::cursor(), &game::screens()) {
        // Posée deux fois : d'un écran à l'autre, la première change l'échelle, donc la largeur.
        for _ in 0..2 {
            let w = (width(PALETTE) * window.scale_factor().unwrap_or(1.0)).round() as i32;
            let _ = window.set_position(PhysicalPosition::new(s.x + (s.w - w) / 2, s.y + s.h / 6));
        }
    }
    let _ = handle.emit_to(PALETTE, "opened", ());
    let _ = window.show();
    game::activate(id);
    let _ = window.set_focus();
}

fn palette(handle: &AppHandle, app: &Arc<App>) -> tauri::Result<WebviewWindow> {
    let window = WebviewWindowBuilder::new(handle, PALETTE, WebviewUrl::default())
        .title("Recherche ModuloFus")
        .inner_size(width(PALETTE), 72.0)
        .decorations(false)
        .shadow(true)
        .resizable(false)
        .maximizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .build()?;
    modulofus_win::companion::round(window.hwnd()?.0 as isize);
    let (own, app) = (window.clone(), app.clone());
    window.on_window_event(move |event| match event {
        // Cliquer ailleurs la referme, comme un menu. Le clavier passe aussi de la fenêtre à sa page : seule la fenêtre qui
        // est devant un instant plus tard compte.
        WindowEvent::Focused(false) => {
            let own = own.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(150));
                if own.hwnd().is_ok_and(|h| game::foreground() != Some(h.0 as isize)) {
                    let _ = own.hide();
                }
            });
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            attempt(|| hide(&own, &app));
        }
        _ => {}
    });
    Ok(window)
}

fn previous() -> std::sync::MutexGuard<'static, Option<isize>> {
    static PREVIOUS: std::sync::Mutex<Option<isize>> = std::sync::Mutex::new(None);
    PREVIOUS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Referme la recherche. `back` : rend la main à la fenêtre d'avant, jeu ou non. Sinon une fenêtre vient d'être ouverte, et reste devant.
pub fn close_palette(handle: &AppHandle, back: bool) {
    if let Some(window) = handle.get_webview_window(PALETTE) {
        let _ = window.hide();
    }
    let before = previous().take();
    if let Some(before) = before.filter(|_| back) {
        game::activate(before);
    }
}

pub fn set_enabled(handle: &AppHandle, app: &Arc<App>, id: ModuleId, on: bool) {
    let home = id.home();
    app.change(|s| set_all(s, id, |p| (p.enabled, p.visible) = (on, home.is_some())));
    app.update_hooks();
    let Some(id) = home else { return };
    if on {
        let _ = show(handle, app, label(id));
    } else if let Some(window) = handle.get_webview_window(label(id)) {
        let _ = window.destroy();
    }
}

pub fn set_pinned(handle: &AppHandle, app: &Arc<App>, label: &str, on: bool) {
    app.change(|s| match module(label) {
        Some(id) => set_all(s, id, |p| p.pinned = on),
        None if label == LAUNCHER => s.launcher.pinned = on,
        None => {}
    });
    if let Some(window) = handle.get_webview_window(label) {
        let _ = window.set_always_on_top(on);
    }
}

/// Fenêtres poussées par leur tiroir : place d'avant, place d'après.
static PUSHED: std::sync::Mutex<std::collections::BTreeMap<String, (i32, i32)>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

fn pushed() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<String, (i32, i32)>> {
    PUSHED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Ajuste la taille au contenu, et remonte la fenêtre si elle dépasse en bas de l'écran.
pub fn fit(window: &WebviewWindow, height: f64, wanted: Option<f64>) {
    if window.label() == crate::screen::OVERLAY {
        return;
    }
    // Page pas encore affichée.
    if height < 1.0 {
        return;
    }
    crate::start::mark(&format!("page {}", window.label()));
    let height = height.clamp(40.0, MAX_HEIGHT);
    let width = wanted.map_or(width(window.label()), |w| w.clamp(24.0, 640.0));
    let Some(rect) = window.hwnd().ok().and_then(|h| snap::rect(h.0 as isize)) else { return };
    let px = |v: f64| (v * window.scale_factor().unwrap_or(1.0)).round() as i32;
    let target = LogicalSize::new(width, height);
    let (width, height) = (px(width), px(height));
    let screens = game::screens();
    let screen = screens.iter().find(|s| (s.x..s.x + s.w).contains(&rect.x) && (s.y..s.y + s.h).contains(&rect.y));
    let Some(s) = screen else {
        let _ = window.set_size(target);
        return;
    };
    let y = rect.y.min(s.y + s.h - height).max(s.y);
    let mut x = rect.x;
    // Une fenêtre à cheval sur deux écrans n'est déplacée que si elle s'élargit.
    if (width - rect.w).abs() > 1 {
        // Un tiroir ouvert près du bord droit pousse la fenêtre ; refermé, elle revient où le joueur l'avait mise.
        let mut pushed = pushed();
        let from = pushed.remove(window.label()).filter(|(_, after)| *after == rect.x).map_or(rect.x, |(before, _)| before);
        x = if width > rect.w { from.min(s.x + s.w - width).max(s.x) } else { from };
        if x != from {
            pushed.insert(window.label().into(), (from, x));
        }
    }
    // Sans garder le verrou : déplacer la fenêtre la fait aussitôt mémoriser.
    let _ = window.set_size(target);
    if (x, y) != (rect.x, rect.y) {
        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
}

/// Met toutes les fenêtres en accord avec les réglages, au lancement et après un import.
pub fn apply_all(handle: &AppHandle, app: &Arc<App>) {
    if let Err(e) = show(handle, app, LAUNCHER) {
        crate::report(&format!("La fenêtre de ModuloFus n'a pas pu s'ouvrir : {e}"));
    }
    for (id, state) in app.settings().panels.into_iter().filter(|(id, _)| id.home() == Some(*id)) {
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

/// Un écran a été débranché ou changé : aucune fenêtre ne doit rester hors de vue. Celles qui sont masquées rendent leur mémoire.
pub fn rescue(handle: &AppHandle, app: &App) {
    let screens = game::screens();
    for window in handle.webview_windows().into_values() {
        let Ok(id) = window.hwnd().map(|h| h.0 as isize) else { continue };
        // La petite fenêtre de prix, transparente au repos, peut servir à tout moment tant qu'un personnage est devant.
        let (hidden, after) = match window.label() {
            crate::screen::OVERLAY => (app.front_account().is_none(), LONG),
            PALETTE => (!game::visible(id), LONG),
            _ => (!game::visible(id), SHORT),
        };
        let asked = naps().see(window.label(), hidden, after, Instant::now());
        if let Some(on) = asked {
            rest(&window, on);
        }
        if [crate::screen::OVERLAY, PALETTE].contains(&window.label()) {
            continue;
        }
        let Some(rect) = snap::rect(id) else { continue };
        let back = bring_back(rect, &screens);
        if back != rect && window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true) {
            let _ = window.set_position(PhysicalPosition::new(back.x, back.y));
        }
    }
}
