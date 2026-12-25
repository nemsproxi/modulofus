#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            tauri::WebviewWindowBuilder::new(app, "launcher", tauri::WebviewUrl::default()).title("ModuloFus").build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("ModuloFus n'a pas pu démarrer");
}
