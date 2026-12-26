//! Kamas de chaque personnage, pour l'onglet Session. Le calcul est dans `modulofus_core::purse`.

use crate::desk::Shared;
use crate::trades::Book;
use crate::workshop::now;
use modulofus_core::purse::{sold_between, Purse, Run, View};
use modulofus_win::reader;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, State};

pub struct Purses(Mutex<Purse>);

/// Avance de l'heure du joueur sur l'heure universelle.
pub fn shift(now: i64) -> i64 {
    reader::local_seconds(now) - now
}

impl Purses {
    pub fn new(folder: &Path) -> Self {
        let now = now();
        Self(Mutex::new(Purse::open(folder, now, shift(now))))
    }
    pub fn lock(&self) -> MutexGuard<'_, Purse> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(serde::Serialize)]
pub struct Reply {
    #[serde(flatten)]
    view: View,
    /// Session en cours, si ses kamas viennent du jeu.
    run: Option<Run>,
    /// Ventes en HDV pendant chaque session, désignée par son début. Leur argent va en banque.
    sold: BTreeMap<i64, u64>,
}

#[tauri::command]
pub async fn purse_get(purses: State<'_, Purses>, desk: State<'_, Shared>, book: State<'_, Book>) -> Result<Reply, String> {
    let now = now();
    let sessions = desk.lock().content().sessions.clone();
    let sold = {
        let book = book.lock();
        sessions.iter().map(|s| (s.started_at, sold_between(book.all(), s.started_at, s.ended_at.unwrap_or(now)))).collect()
    };
    let purse = purses.lock();
    let run = sessions.last().filter(|s| s.auto && s.ended_at.is_none()).map(|s| purse.since(s.started_at));
    Ok(Reply { view: purse.view(now, shift(now)), run, sold })
}

#[tauri::command]
pub async fn purse_forget(handle: AppHandle, purses: State<'_, Purses>, name: String) -> Result<(), String> {
    purses.lock().forget(&name)?;
    let _ = handle.emit("workshop", ());
    Ok(())
}
