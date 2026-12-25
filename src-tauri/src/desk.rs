//! Commandes du pense-bête et des minuteurs.

use crate::workshop::now;
use modulofus_core::desk::{Content, Desk, DeskChange};
use modulofus_core::settings::ModuleId;
use modulofus_win::engine::App;
use std::sync::{Arc, Mutex, MutexGuard};
use std::{thread, time::Duration};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct Shared(pub Mutex<Desk>);

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, Desk> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[tauri::command]
pub async fn desk_get(desk: State<'_, Shared>) -> Result<Content, String> {
    Ok(desk.lock().content().clone())
}
#[tauri::command]
pub async fn desk_change(handle: AppHandle, desk: State<'_, Shared>, change: DeskChange) -> Result<(), String> {
    let result = desk.lock().apply(change, now());
    let _ = handle.emit("workshop", ());
    result
}

/// Surveille les minuteurs tant que leur module est actif.
pub fn watch(handle: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(1));
        let app = handle.state::<Arc<App>>();
        if !app.settings().panels[&ModuleId::Timers].enabled {
            continue;
        }
        let names = handle.state::<Shared>().lock().ring(now());
        if !names.is_empty() {
            app.alarm(names);
            let _ = handle.emit("workshop", ());
        }
    });
}
