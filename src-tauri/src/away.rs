//! Bilans « Pendant ton absence ». Le calcul est dans `modulofus_core::away`.

use crate::trades::{names, Book};
use crate::workshop::{now, Shop};
use modulofus_core::away::{Away, Back};
use modulofus_core::catalog::ItemId;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, State};

pub struct Absences(pub Mutex<Away>);

impl Absences {
    /// Le journal des ventes est toujours pris avant.
    pub fn lock(&self) -> MutexGuard<'_, Away> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(serde::Serialize)]
pub struct AwayView {
    list: Vec<Back>,
    names: HashMap<ItemId, String>,
}

#[tauri::command]
pub async fn away_get(absences: State<'_, Absences>, book: State<'_, Book>, shop: State<'_, Shop>) -> Result<AwayView, String> {
    let list = {
        let book = book.lock();
        absences.lock().view(book.all())
    };
    let names = names(&shop, list.iter().flat_map(|b| b.lots.iter().map(|l| l.item)));
    Ok(AwayView { list, names })
}
/// Lu : ce bilan ne revient plus. `until` : ce qui était montré.
#[tauri::command]
pub async fn away_read(handle: AppHandle, absences: State<'_, Absences>, name: String, until: i64) -> Result<(), String> {
    absences.lock().read(&name, until, now());
    let _ = handle.emit("workshop", ());
    Ok(())
}
