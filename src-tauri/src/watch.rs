//! Objets suivis à saisir : une liste dans À acheter, un nombre sur l'icône de la barre. Le choix est dans
//! `modulofus_core::watch`. Ni son, ni fenêtre qui s'ouvre.

use crate::share::Sharing;
use crate::trades::Book;
use crate::workshop::{now, Shop};
use modulofus_core::watch::{Signal, Watch};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

pub struct Guard(pub Mutex<Watch>);

#[derive(serde::Serialize)]
pub struct Watched {
    signals: Vec<Signal>,
    /// Objets suivis.
    followed: usize,
}

fn look(guard: &Guard, shop: &Shop, book: &Book, sharing: &Sharing, shown: bool) -> Watched {
    let (market, followed) = {
        let shop = shop.lock();
        (shop.market(), shop.prefs().followed.len())
    };
    if followed == 0 {
        return Watched { signals: Vec::new(), followed };
    }
    let trades = book.here(market, sharing);
    let shop = shop.lock();
    let signals = guard.0.lock().unwrap_or_else(|e| e.into_inner()).look(&shop, &trades, shown, now());
    Watched { signals, followed }
}

/// `shown` : le joueur a cette liste sous les yeux.
#[tauri::command]
pub async fn watch_list(
    handle: AppHandle,
    guard: State<'_, Guard>,
    shop: State<'_, Shop>,
    book: State<'_, Book>,
    sharing: State<'_, Sharing>,
    shown: bool,
) -> Result<Watched, String> {
    let watched = look(&guard, &shop, &book, &sharing, shown);
    if shown && watched.signals.iter().any(|s| s.new) {
        // Le nombre s'efface de la barre.
        let _ = handle.emit("workshop", ());
    }
    Ok(watched)
}
/// Offres pas encore montrées.
#[tauri::command]
pub async fn watch_count(guard: State<'_, Guard>, shop: State<'_, Shop>, book: State<'_, Book>, sharing: State<'_, Sharing>) -> Result<usize, String> {
    Ok(look(&guard, &shop, &book, &sharing, false).signals.iter().filter(|s| s.new).count())
}
