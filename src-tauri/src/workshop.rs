//! Commandes des modules Prix & craft et Métiers. Le calcul est dans `modulofus_core::workshop`.

use crate::crush::{demands, Mill};
use crate::share::Sharing;
use crate::trades::Book;
use modulofus_core::catalog::{ItemId, JobId};
use modulofus_core::prices::Reading;
use modulofus_core::workshop::{AllCrafts, Change, CostView, Filter, Found, IdeaFilter, IdeaSort, ItemView, JobView, Pasted, Prefs, Review, Sheet, Shopping, Workshop};
use modulofus_win::engine::App;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct Shop(pub Mutex<Workshop>);
type Shared<'a> = State<'a, Shop>;
type Reply<T = ()> = Result<T, String>;

impl Shop {
    pub fn lock(&self) -> MutexGuard<'_, Workshop> {
        let mut shop = self.0.lock().unwrap_or_else(|e| e.into_inner());
        shop.clock(now());
        shop
    }

    /// Applique un changement, l'enregistre, puis demande aux fenêtres de se remettre à jour.
    pub fn change(&self, handle: &AppHandle, f: impl FnOnce(&mut Workshop)) -> Reply {
        let saved = {
            let mut shop = self.lock();
            f(&mut shop);
            shop.save()
        };
        if let Err(e) = saved {
            handle.state::<Arc<App>>().warn(e);
        }
        let _ = handle.emit("workshop", ());
        Ok(())
    }
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

#[tauri::command]
pub async fn craft_prefs(shop: Shared<'_>) -> Reply<Prefs> {
    Ok(shop.lock().prefs().clone())
}
#[tauri::command]
pub async fn craft_change(handle: AppHandle, shop: Shared<'_>, change: Change) -> Reply {
    shop.change(&handle, |w| w.apply(change))
}
#[tauri::command]
pub async fn craft_jobs(shop: Shared<'_>) -> Reply<Vec<(JobId, String)>> {
    Ok(shop.lock().jobs())
}
#[tauri::command]
pub async fn craft_search(shop: Shared<'_>, text: String, craftable: bool) -> Reply<Vec<ItemView>> {
    Ok(shop.lock().search(&text, craftable))
}
#[derive(serde::Serialize)]
pub struct Detail {
    #[serde(flatten)]
    found: Found,
    /// Bénéfice en le fabriquant pour le briser, si son coefficient est récent.
    crush: Option<i64>,
}

/// Image, prix, stock et bénéfices de chaque résultat de la recherche.
#[tauri::command]
pub async fn search_details(shop: Shared<'_>, mill: State<'_, Mill>, items: Vec<ItemId>) -> Reply<Vec<Detail>> {
    let shop = shop.lock();
    let mill = mill.lock();
    let now = now();
    Ok(items.into_iter().take(80).filter_map(|id| Some(Detail { found: shop.found(id, now)?, crush: mill.gain(&shop, id, now) })).collect())
}
#[tauri::command]
pub async fn craft_sheet(shop: Shared<'_>, id: ItemId) -> Reply<Option<Sheet>> {
    Ok(shop.lock().sheet(id, now()))
}
#[tauri::command]
pub async fn craft_costs(shop: Shared<'_>, items: Vec<(ItemId, u64)>) -> Reply<Vec<Option<CostView>>> {
    Ok(shop.lock().costs(&items, now()))
}
#[tauri::command]
pub async fn craft_history(shop: Shared<'_>, id: ItemId) -> Reply<Vec<Reading>> {
    Ok(shop.lock().history(id).to_vec())
}
#[tauri::command]
pub async fn craft_set_price(handle: AppHandle, shop: Shared<'_>, id: ItemId, lot: u32, price: Option<u64>) -> Reply {
    shop.lock().set_price(id, lot, price, now())?;
    let _ = handle.emit("workshop", ());
    Ok(())
}
#[tauri::command]
pub async fn craft_ranking(shop: Shared<'_>) -> Reply<Vec<Sheet>> {
    Ok(shop.lock().ranking(now()))
}
#[tauri::command]
pub async fn craft_follow(handle: AppHandle, shop: Shared<'_>, id: ItemId, on: bool) -> Reply {
    shop.change(&handle, |w| w.follow(id, on))
}
#[tauri::command]
pub async fn craft_shopping(shop: Shared<'_>) -> Reply<Shopping> {
    Ok(shop.lock().shopping(now()))
}
#[tauri::command]
pub async fn craft_set_basket(handle: AppHandle, shop: Shared<'_>, id: ItemId, quantity: u64) -> Reply {
    shop.change(&handle, |w| w.set_basket(id, quantity))
}
#[tauri::command]
pub async fn craft_set_stock(handle: AppHandle, shop: Shared<'_>, id: ItemId, quantity: u64) -> Reply {
    shop.change(&handle, |w| w.set_stock(id, quantity))
}
#[tauri::command]
pub async fn job_plan(shop: Shared<'_>, today: String) -> Reply<JobView> {
    Ok(shop.lock().job(&today, now()))
}
#[tauri::command]
pub async fn job_to_basket(handle: AppHandle, shop: Shared<'_>, today: String) -> Reply {
    shop.change(&handle, |w| w.job_to_basket(&today, now()))
}
#[tauri::command]
pub async fn craft_all(shop: Shared<'_>, filter: Filter) -> Reply<AllCrafts> {
    Ok(shop.lock().all_crafts(&filter, now()))
}
/// Crafts du moment dont les prix sont à garder à jour.
const BEST: usize = 5;

pub fn review(handle: &AppHandle) -> Vec<Review> {
    let shop = handle.state::<Shop>();
    let demands = demands(&shop, &handle.state::<Book>(), &handle.state::<Sharing>());
    let shop = shop.lock();
    let now = now();
    let best: Vec<ItemId> = {
        let mill = handle.state::<Mill>();
        let mill = mill.lock();
        shop.ideas(&IdeaFilter { sort: IdeaSort::Selling, ..IdeaFilter::default() }, |item| mill.worth(&shop, item, now), &demands, now).iter().take(BEST).map(|i| i.item.id).collect()
    };
    shop.review(&best, now)
}
#[tauri::command]
pub async fn craft_review(handle: AppHandle) -> Reply<Vec<Review>> {
    Ok(review(&handle))
}
#[tauri::command]
pub async fn craft_read_list(shop: Shared<'_>, text: String) -> Reply<Pasted> {
    Ok(shop.lock().read_list(&text))
}
#[tauri::command]
pub async fn craft_add_basket(handle: AppHandle, shop: Shared<'_>, items: Vec<(ItemId, u64)>) -> Reply {
    shop.change(&handle, |w| w.add_basket(&items))
}
/// Objet, vente après taxe, coût pour l'obtenir.
type Worth = (ItemId, Option<u64>, Option<u64>);

#[tauri::command]
pub async fn craft_worth(shop: Shared<'_>, items: Vec<ItemId>) -> Reply<Vec<Worth>> {
    let shop = shop.lock();
    Ok(items.into_iter().map(|i| (i, shop.resale(i), shop.acquire(i))).collect())
}
