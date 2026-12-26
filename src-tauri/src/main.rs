#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod away;
#[cfg(windows)]
mod commands;
#[cfg(windows)]
mod crush;
#[cfg(windows)]
mod copy;
mod desk;
#[cfg(windows)]
mod fortune;
#[cfg(windows)]
mod ganymede;
#[cfg(windows)]
mod start;
#[cfg(windows)]
mod trades;
#[cfg(windows)]
mod net;
#[cfg(windows)]
mod panels;
#[cfg(windows)]
mod purse;
#[cfg(windows)]
mod round;
#[cfg(windows)]
mod screen;
#[cfg(windows)]
mod sell;
#[cfg(windows)]
mod share;
#[cfg(windows)]
mod todo;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod watch;
#[cfg(windows)]
mod workshop;

#[cfg(windows)]
use modulofus_core::mishap;

#[cfg(not(windows))]
fn main() {
    eprintln!("ModuloFus fonctionne seulement sous Windows.");
}

/// Note l'erreur dans `%APPDATA%\\fr.modulofus.app\\erreurs.txt`, et rend l'endroit.
#[cfg(windows)]
fn note(text: &str) -> Option<std::path::PathBuf> {
    use std::io::Write;
    let folder = std::path::PathBuf::from(std::env::var_os("APPDATA")?).join("fr.modulofus.app");
    let _ = std::fs::create_dir_all(&folder);
    let path = folder.join("erreurs.txt");
    let file = std::fs::OpenOptions::new().create(true).append(true).open(&path);
    file.and_then(|mut f| writeln!(f, "{text}")).is_ok().then_some(path)
}

/// Note l'erreur et l'affiche, même sans interface.
#[cfg(windows)]
pub fn report(text: &str) {
    let place = note(text).map(|path| format!("\n\nNoté dans : {}", path.display())).unwrap_or_default();
    modulofus_win::game::alert(&format!("{text}{place}"));
}

/// Seule une erreur qui ferme l'appli est montrée : les autres n'arrêtent que ce qu'elles touchent, et sont seulement notées.
#[cfg(windows)]
fn listen_to_panics() {
    let main = std::thread::current().id();
    std::panic::set_hook(Box::new(move |info| {
        let text = format!("ModuloFus a rencontré une erreur : {info}");
        // Une erreur qui traverse Windows ferme l'appli, quel que soit le fil.
        let fatal = std::thread::current().id() == main && !mishap::caught() || text.contains("cannot unwind");
        let place = info.location().map(|l| l.to_string()).unwrap_or_default();
        if fatal && mishap::first_time("fatale") {
            report(&text);
        } else if mishap::first_time(&place) {
            note(&text);
        }
    }));
}

#[cfg(windows)]
fn main() {
    start::mark("programme");
    listen_to_panics();
    use modulofus_win::engine::{App, AppState, Ui};
    use std::sync::Arc;
    use tauri::{AppHandle, Emitter, Manager};

    struct Windows(AppHandle);
    impl Ui for Windows {
        fn state(&self, state: AppState) {
            let _ = self.0.emit("state", state);
        }
        fn repeat(&self, on: bool) {
            tray::show_repeat(&self.0, on);
        }
        fn search(&self) {
            if let Some(app) = self.0.try_state::<Arc<App>>() {
                panels::toggle_search(&self.0, &app);
            }
        }
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|handle, _, _| {
            if let Some(app) = handle.try_state::<Arc<App>>() {
                mishap::attempt(|| tray::open_launcher(handle, &app));
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::acted,
            commands::set_enabled,
            commands::show_panel,
            commands::hide_window,
            commands::set_pinned,
            commands::fit,
            commands::activate,
            commands::choose_windows,
            commands::start_choice,
            commands::skip_choice,
            commands::set_order,
            commands::set_checked,
            commands::set_repeat,
            commands::set_click_method,
            commands::capture_trigger,
            commands::set_binding,
            commands::export_settings,
            commands::import_settings,
            commands::dismiss_warning,
            commands::dismiss_alarms,
            update::update_check,
            update::update_install,
            update::set_auto_update,
            update::dismiss_news,
            desk::desk_get,
            desk::desk_change,
            commands::diagnostic,
            crush::craft_ideas,
            crush::market_deals,
            crush::stock_advice,
            crush::gear_worth,
            crush::craft_gather,
            crush::craft_batch,
            crush::crush_owned,
            crush::crush_ranking,
            crush::crush_sheet,
            crush::crush_runes,
            crush::crush_coef,
            purse::purse_get,
            purse::purse_forget,
            fortune::fortune_get,
            fortune::vault_empty,
            fortune::vault_settle,
            fortune::vault_refill,
            net::net_status,
            net::net_install,
            screen::screen_status,
            screen::screen_text,
            screen::set_glance,
            commands::arrange,
            commands::undo_arrange,
            commands::set_theme,
            commands::open_site,
            commands::open_on,
            commands::take_target,
            commands::take_tab,
            commands::open_drawer,
            commands::take_drawer,
            commands::hide_panel,
            commands::close_palette,
            commands::tell,
            commands::back_to_game,
            trades::trades_get,
            trades::trades_change,
            trades::trades_read,
            trades::sales_review,
            trades::craft_demand,
            away::away_get,
            away::away_read,
            watch::watch_list,
            watch::watch_count,
            watch::price_moves,
            todo::todo_get,
            ganymede::ganymede_step,
            ganymede::copy_text,
            copy::copy_status,
            copy::copy_journal,
            copy::set_copy_price,
            copy::set_price_floor,
            round::round_get,
            round::round_done,
            round::round_buy,
            round::round_sell,
            round::round_check,
            round::round_skip,
            round::round_take,
            round::round_stop,
            sell::sell_status,
            sell::sell_check,
            sell::sell_apply,
            sell::sell_stop,
            share::share_status,
            share::share_set,
            share::share_home,
            commands::companion_open,
            commands::companion_choose,
            commands::companion_pin,
            commands::companion_auto,
            commands::companion_beside,
            workshop::craft_prefs,
            workshop::craft_change,
            workshop::craft_jobs,
            workshop::job_to_basket,
            workshop::craft_search,
            workshop::search_details,
            workshop::craft_sheet,
            workshop::craft_history,
            workshop::craft_costs,
            workshop::craft_set_price,
            workshop::craft_ranking,
            workshop::craft_follow,
            workshop::craft_shopping,
            workshop::craft_set_basket,
            workshop::craft_set_stock,
            workshop::job_plan,
            workshop::craft_worth,
            workshop::craft_all,
            workshop::craft_review,
            workshop::craft_read_list,
            workshop::craft_add_basket,
        ])
        .setup(|tauri_app| {
            start::mark("moteur");
            let handle = tauri_app.handle().clone();
            let folder = handle.path().app_config_dir()?;
            let app = App::start(Windows(handle.clone()), folder.join("settings.json"), &handle.package_info().version.to_string());
            let (shop, warning) = modulofus_core::workshop::Workshop::open_at(&folder, workshop::now());
            tauri_app.manage(workshop::Shop(std::sync::Mutex::new(shop)));
            let (mut notes, desk_warning) = modulofus_core::desk::Desk::open(&folder);
            // Le module Archimonstres a été retiré : ce que le joueur a coché reste lisible.
            let documents = handle.path().document_dir().unwrap_or_else(|_| folder.clone());
            let exported = notes.export_captures(&documents).unwrap_or_else(|e| {
                app.warn(e);
                None
            });
            tauri_app.manage(desk::Shared(std::sync::Mutex::new(notes)));
            let (book, trades_warning) = modulofus_core::trades::Trades::open(&folder);
            tauri_app.manage(trades::Book(std::sync::Mutex::new(book)));
            tauri_app.manage(away::Absences(std::sync::Mutex::new(modulofus_core::away::Away::open(&folder))));
            tauri_app.manage(panels::Targets::default());
            tauri_app.manage(crush::Stands::default());
            let mut crusher = modulofus_core::crush::Crusher::open(&folder);
            let crush_warning = crusher.warning.take();
            tauri_app.manage(crush::Mill(std::sync::Mutex::new(crusher)));
            tauri_app.manage(watch::Guard(std::sync::Mutex::new(modulofus_core::watch::Watch::open(&folder))));
            tauri_app.manage(watch::Swings(std::sync::Mutex::new(modulofus_core::moves::Moves::open(&folder))));
            tauri_app.manage(net::Net::new(&folder));
            tauri_app.manage(purse::Purses::new(&folder));
            let top = tauri_app.state::<purse::Purses>().lock().top();
            let (wealth, fortune_warnings) = fortune::Wealth::new(&folder, top);
            tauri_app.manage(wealth);
            tauri_app.manage(screen::Watch::default());
            let (sharing, share_warning) = share::Sharing::new(&folder);
            tauri_app.manage(sharing);
            tauri_app.manage(sell::Selling::default());
            tauri_app.manage(copy::Copying::default());
            tauri_app.manage(round::Rounds::default());
            tauri_app.manage(ganymede::Guide::new());
            tauri_app.manage(app.clone());
            // Tout ce qui précède doit être prêt avant le premier fil et la première fenêtre : un état demandé trop tôt
            // arrête l'appli.
            if let Some(path) = exported {
                app.warn(format!("Le module Archimonstres est retiré. Tes captures sont dans {}", path.display()));
            }
            for text in warning.into_iter().chain(desk_warning).chain(trades_warning).chain(crush_warning).chain(share_warning).chain(fortune_warnings.into_iter().flatten()) {
                app.warn(text);
            }
            start::mark("données");
            ganymede::watch(handle.clone());
            desk::watch(handle.clone());
            update::start(&handle, &app);
            let flashed = app.clone();
            modulofus_win::alerts::listen(move |id| flashed.on_flash(id));
            tray::create(&handle, &app)?;
            panels::apply_all(&handle, &app);
            net::watch(handle.clone());
            share::watch(handle.clone());
            round::watch(handle.clone());
            fortune::watch(handle.clone());
            // Sans elle, le reste de l'appli marche quand même.
            match screen::create(&handle) {
                Ok(()) => {
                    screen::watch(handle.clone());
                    copy::watch(handle.clone());
                }
                Err(e) => app.warn(format!("La lecture automatique n'a pas pu démarrer : {e}")),
            }
            let settings = app.settings();
            if settings.companion.auto == Some(true) && settings.panels[&modulofus_core::settings::ModuleId::Ganymede].enabled {
                // Absente ou déplacée : son module le dira quand on voudra l'ouvrir.
                let _ = app.companion_open();
            }
            std::thread::spawn(move || mishap::forever(|| {
                std::thread::sleep(std::time::Duration::from_secs(2));
                if mishap::news() {
                    // Une demande arrêtée en route ne répondra jamais : les fenêtres cessent de l'attendre.
                    let _ = handle.emit("mishap", ());
                }
                panels::rescue(&handle, &app);
                start::settle(&folder);
            }));
            start::mark("tout");
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| {
            report(&format!("ModuloFus n'a pas pu démarrer : {e}"));
            std::process::exit(1);
        })
        .run(|handle, event| match event {
            // Toutes les fenêtres masquées : l'appli reste près de l'horloge.
            tauri::RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            tauri::RunEvent::Exit => {
                if let Some(app) = handle.try_state::<Arc<App>>() {
                    mishap::attempt(|| app.save());
                    mishap::attempt(|| app.release_companion());
                    mishap::attempt(|| update::on_quit(handle, &app));
                }
            }
            _ => {}
        });
}
