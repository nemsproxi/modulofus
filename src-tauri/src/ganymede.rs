//! Suit l'étape affichée dans Ganymède. La lecture est dans `modulofus_core::ganymede`.

use modulofus_core::ganymede::{Follower, Step};
use modulofus_core::mishap::forever;
use modulofus_core::settings::ModuleId;
use modulofus_win::engine::App;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

pub struct Guide(Mutex<Follower>);

impl Guide {
    pub fn new() -> Self {
        let dir = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("com.ganymede.ganymede-app");
        Self(Mutex::new(Follower::new(dir)))
    }
    fn lock(&self) -> MutexGuard<'_, Follower> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[tauri::command]
pub async fn ganymede_step(guide: State<'_, Guide>) -> Result<Option<Step>, String> {
    Ok(guide.lock().step.clone())
}
#[tauri::command]
pub async fn copy_text(text: String) -> Result<(), String> {
    modulofus_win::clipboard::copy(&text)
}

pub fn watch(handle: AppHandle) {
    std::thread::spawn(move || forever(|| {
        let app = handle.state::<Arc<App>>().inner().clone();
        if app.settings().panels[&ModuleId::Ganymede].enabled && handle.state::<Guide>().lock().refresh() {
            let _ = handle.emit("workshop", ());
        }
        std::thread::sleep(Duration::from_millis(700));
    }));
}
