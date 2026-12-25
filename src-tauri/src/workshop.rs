//! Commandes des modules Prix & craft et Métiers. Le calcul est dans `modulofus_core::workshop`.

use modulofus_core::catalog::ItemId;
use modulofus_core::prices::Reading;
use modulofus_core::workshop::{ItemView, JobView, Prefs, Sheet, Shopping, Workshop};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, State};

pub struct Shop(pub Mutex<Workshop>);
type Shared<'a> = State<'a, Shop>;
type Reply<T = ()> = Result<T, String>;

impl Shop {
    pub fn lock(&self) -> MutexGuard<'_, Workshop> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Applique un changement, l'enregistre, puis demande aux fenêtres de se remettre à jour.
    fn change(&self, handle: &AppHandle, f: impl FnOnce(&mut Workshop)) -> Reply {
        let saved = {
            let mut shop = self.lock();
            f(&mut shop);
            shop.save()
        };
        let _ = handle.emit("workshop", ());
        saved
    }
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

#[tauri::command]
pub async fn craft_prefs(shop: Shared<'_>) -> Reply<Prefs> {
    Ok(shop.lock().prefs().clone())
}
#[tauri::command]
pub async fn craft_set_prefs(handle: AppHandle, shop: Shared<'_>, prefs: Prefs) -> Reply {
    shop.change(&handle, |w| w.change(|p| *p = prefs))
}
#[tauri::command]
pub async fn craft_search(shop: Shared<'_>, text: String, craftable: bool) -> Reply<Vec<ItemView>> {
    Ok(shop.lock().search(&text, craftable))
}
#[tauri::command]
pub async fn craft_sheet(shop: Shared<'_>, id: ItemId) -> Reply<Option<Sheet>> {
    Ok(shop.lock().sheet(id, now()))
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
pub async fn job_plan(shop: Shared<'_>) -> Reply<JobView> {
    Ok(shop.lock().job(now()))
}
