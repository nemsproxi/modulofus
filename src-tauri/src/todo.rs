//! « Que faire maintenant », calculé seulement quand la liste est à l'écran. Le choix est dans `modulofus_core::todo`.

use crate::crush::Mill;
use crate::share::Sharing;
use crate::trades::Book;
use crate::watch::{self, Guard};
use crate::workshop::{now, Shop};
use modulofus_core::catalog::ItemId;
use modulofus_core::demand::Demands;
use modulofus_core::relist;
use modulofus_core::todo::{rank, Offering, Sources, Step};
use modulofus_core::workshop::IdeaFilter;
use modulofus_win::engine::App;
use std::collections::BTreeSet;
use std::sync::Arc;
use tauri::{AppHandle, Manager, State};

/// `kept` : objets que le joueur ne vend pas. `offering` : offrande du jour, si quelqu'un doit encore la faire.
#[tauri::command]
pub async fn todo_get(handle: AppHandle, app: State<'_, Arc<App>>, shop: State<'_, Shop>, book: State<'_, Book>, kept: BTreeSet<ItemId>, offering: Option<Offering>) -> Result<Vec<Step>, String> {
    let market = shop.lock().market();
    let trades = book.here(market, &handle.state::<Sharing>());
    let now = now();
    let demands = Demands::read(&trades, now);
    let shop = shop.lock();
    let review = relist::whole(&shop, &trades, app.settings().price_floor, now).lines;
    let moves = watch::moves(&handle, &shop, &trades, &kept, offering, false);
    let near = handle.state::<Sharing>().near(market);
    let (ideas, jets) = {
        let mill = handle.state::<Mill>();
        let mill = mill.lock();
        let ideas = shop.ideas(&IdeaFilter { ready: true, ..IdeaFilter::default() }, |item| mill.sure(&shop, item, now), &demands, now);
        (ideas, mill.valued(market, &near, now))
    };
    let signals = handle.state::<Guard>().0.lock().unwrap_or_else(|e| e.into_inner()).look(&shop, &trades, false, now);
    Ok(rank(&shop, &Sources { review: &review, trades: &trades, moves: &moves, ideas: &ideas, signals: &signals, offering, jets: &jets }, now))
}
