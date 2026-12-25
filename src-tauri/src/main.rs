#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod commands;
#[cfg(windows)]
mod panels;
#[cfg(windows)]
mod tray;

#[cfg(not(windows))]
fn main() {
    eprintln!("ModuloFus fonctionne seulement sous Windows.");
}

#[cfg(windows)]
fn main() {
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
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|handle, _, _| {
            if let Some(app) = handle.try_state::<Arc<App>>() {
                tray::open_launcher(handle, &app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::set_enabled,
            commands::show_panel,
            commands::hide_window,
            commands::set_pinned,
            commands::fit,
            commands::activate,
            commands::set_order,
            commands::set_checked,
            commands::set_repeat,
            commands::set_click_method,
            commands::capture_trigger,
            commands::set_binding,
            commands::export_settings,
            commands::import_settings,
            commands::dismiss_warning,
            commands::diagnostic,
        ])
        .setup(|tauri_app| {
            let handle = tauri_app.handle().clone();
            let path = handle.path().app_config_dir()?.join("settings.json");
            let app = App::start(Windows(handle.clone()), path);
            tauri_app.manage(app.clone());
            tray::create(&handle, &app)?;
            panels::apply_all(&handle, &app);
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(2));
                panels::rescue(&handle);
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("ModuloFus n'a pas pu démarrer")
        .run(|handle, event| match event {
            // Toutes les fenêtres masquées : l'appli reste près de l'horloge.
            tauri::RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            tauri::RunEvent::Exit => {
                if let Some(app) = handle.try_state::<Arc<App>>() {
                    app.save();
                }
            }
            _ => {}
        });
}
