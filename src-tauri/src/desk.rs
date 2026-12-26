//! Commandes du pense-bête et des minuteurs.

use crate::workshop::now;
use modulofus_core::desk::{Content, Desk, DeskChange};
use modulofus_core::mishap::forever;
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
    let app = handle.state::<Arc<App>>();
    // Relancer ou retirer un minuteur vaut « vu ».
    let seen = match &change {
        DeskChange::Start(id) | DeskChange::RemoveTimer(id) => {
            desk.lock().content().timers.iter().find(|t| t.id == *id).map(|t| t.text.clone())
        }
        _ => None,
    };
    let saves = matches!(change, DeskChange::Favorite { .. } | DeskChange::Offered { .. } | DeskChange::AlmanaxFor { .. });
    let result = desk.lock().apply(change, now());
    if let Some(name) = seen {
        app.forget_alarm(&name);
    }
    let _ = handle.emit("workshop", ());
    match result {
        // Ces écrans n'ont pas de place pour une erreur : elle s'affiche dans la fenêtre principale.
        Err(e) if saves => {
            app.warn(e);
            Ok(())
        }
        other => other,
    }
}

/// Surveille les minuteurs tant que leur module est actif.
pub fn watch(handle: AppHandle) {
    thread::spawn(move || forever(|| {
        thread::sleep(Duration::from_secs(1));
        let app = handle.state::<Arc<App>>();
        if !app.settings().panels[&ModuleId::Timers].enabled {
            return;
        }
        let names = handle.state::<Shared>().lock().ring(now());
        if !names.is_empty() {
            app.alarm(names);
            let _ = handle.emit("workshop", ());
        }
    }));
}
