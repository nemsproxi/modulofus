//! Commandes du journal des achats et des ventes.

use crate::share::Sharing;
use crate::workshop::{now, Shop};
use modulofus_core::catalog::ItemId;
use modulofus_core::demand::{Demand, Demands};
use modulofus_core::prices::World;
use modulofus_core::relist::{self, Review};
use modulofus_core::trades::{read_sales, Sales, Summary, Trade, TradeChange, Trades};
use modulofus_win::engine::App;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, State};

pub struct Book(pub Mutex<Trades>);
type Reply<T = ()> = Result<T, String>;

impl Book {
    pub fn lock(&self) -> MutexGuard<'_, Trades> {
        self.0.lock().unwrap_or_else(|e| {
            // Une erreur a pu laisser un changement à moitié fait : il serait enregistré avec la vente suivante.
            let mut book = e.into_inner();
            book.reread();
            self.0.clear_poison();
            book
        })
    }

    /// Journal du marché suivi : une vente faite sur un autre serveur de jeu ne se compare pas à ces prix.
    pub fn here(&self, market: World, sharing: &Sharing) -> Vec<Trade> {
        let near = sharing.near(market);
        self.lock().all().iter().filter(|t| near(t.seller())).cloned().collect()
    }
}

#[derive(serde::Serialize)]
pub struct TradesView {
    trades: Vec<Trade>,
    summary: Summary,
    names: HashMap<ItemId, String>,
}

#[derive(serde::Serialize)]
pub struct SalesView {
    sales: Sales,
    names: HashMap<ItemId, String>,
}

pub fn names(shop: &Shop, ids: impl Iterator<Item = ItemId>) -> HashMap<ItemId, String> {
    let shop = shop.lock();
    ids.filter_map(|id| Some((id, shop.catalog.item(id)?.name.clone()))).collect()
}

/// `days` : durée du bilan. Vide : depuis le début.
#[tauri::command]
pub async fn trades_get(book: State<'_, Book>, shop: State<'_, Shop>, days: Option<i64>) -> Reply<TradesView> {
    let (trades, summary) = {
        let book = book.lock();
        (book.all().to_vec(), book.summary(days.map(|d| now() - d * 86_400)))
    };
    let names = names(&shop, trades.iter().map(|t| t.item));
    Ok(TradesView { trades, summary, names })
}
#[tauri::command]
pub async fn trades_change(handle: AppHandle, book: State<'_, Book>, shop: State<'_, Shop>, change: TradeChange) -> Reply {
    let tax = shop.lock().prefs().tax;
    let result = book.lock().apply(change, tax, now());
    let _ = handle.emit("workshop", ());
    result
}
#[tauri::command]
pub async fn trades_read(book: State<'_, Book>, shop: State<'_, Shop>, text: String) -> Reply<SalesView> {
    let journal = book.lock().all().to_vec();
    let sales = read_sales(&text, &shop.lock().catalog, &journal);
    let names = names(&shop, sales.found.iter().map(|s| s.item));
    Ok(SalesView { sales, names })
}
/// Ventes en cours à revoir, d'après les derniers prix vus.
#[tauri::command]
pub async fn sales_review(app: State<'_, Arc<App>>, book: State<'_, Book>, shop: State<'_, Shop>, sharing: State<'_, Sharing>) -> Reply<Review> {
    let market = shop.lock().market();
    let trades = book.here(market, &sharing);
    Ok(relist::review(&shop.lock(), &trades, app.settings().price_floor, now()))
}
/// Comment se vendent ceux du joueur. Rien : il n'en a jamais vendu.
#[tauri::command]
pub async fn craft_demand(book: State<'_, Book>, shop: State<'_, Shop>, sharing: State<'_, Sharing>, id: ItemId) -> Reply<Option<Demand>> {
    let market = shop.lock().market();
    Ok(Demands::read(&book.here(market, &sharing), now()).item(id))
}
