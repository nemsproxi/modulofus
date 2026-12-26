//! Objets suivis à saisir : une liste dans À acheter, un nombre sur l'icône de la barre. Le choix est dans
//! `modulofus_core::watch`. Prix qui bougent, dans `modulofus_core::moves`. Ni son, ni fenêtre qui s'ouvre.

use crate::crush::Mill;
use crate::share::Sharing;
use crate::trades::Book;
use crate::workshop::{now, Shop};
use modulofus_core::catalog::ItemId;
use modulofus_core::moves::{Move, Moves};
use modulofus_core::stash;
use modulofus_core::todo::Offering;
use modulofus_core::trades::Trade;
use modulofus_core::watch::{Signal, Watch};
use modulofus_core::workshop::Workshop;
use std::collections::BTreeSet;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

pub struct Guard(pub Mutex<Watch>);
/// Pris après l'atelier et le brisage.
pub struct Swings(pub Mutex<Moves>);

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

/// Prix qui ont bougé. `shop` est déjà pris, et `trades` vient de son marché. `kept` : objets que le joueur ne vend pas.
pub fn moves(handle: &AppHandle, shop: &Workshop, trades: &[Trade], kept: &BTreeSet<ItemId>, offering: Option<Offering>, shown: bool) -> Vec<Move> {
    let near = handle.state::<Sharing>().near(shop.market());
    let busy = stash::unsold(shop, &handle.state::<Mill>().lock(), &near, offering, now());
    let spare = |item| {
        let owned = shop.prefs().stock.get(&item).copied().filter(|_| !kept.contains(&item));
        owned.unwrap_or(0).saturating_sub(busy.get(&item).copied().unwrap_or(0))
    };
    handle.state::<Swings>().0.lock().unwrap_or_else(|e| e.into_inner()).look(shop, trades, spare, shown, now())
}
/// `shown` : le joueur a cette liste sous les yeux.
#[tauri::command]
pub async fn price_moves(handle: AppHandle, shop: State<'_, Shop>, book: State<'_, Book>, sharing: State<'_, Sharing>, kept: BTreeSet<ItemId>, offering: Option<Offering>, shown: bool) -> Result<Vec<Move>, String> {
    let market = shop.lock().market();
    let trades = book.here(market, &sharing);
    let list = moves(&handle, &shop.lock(), &trades, &kept, offering, shown);
    Ok(list)
}
/// Le jeu vient de donner tous ses prix moyens.
pub fn averages(handle: &AppHandle) {
    let shop = handle.state::<Shop>();
    let market = shop.lock().market();
    let trades = handle.state::<Book>().here(market, &handle.state::<Sharing>());
    let shop = shop.lock();
    handle.state::<Swings>().0.lock().unwrap_or_else(|e| e.into_inner()).note(&shop, &trades, now());
}
