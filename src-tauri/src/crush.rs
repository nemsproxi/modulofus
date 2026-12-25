//! Commandes du module Brisage. Le calcul est dans `modulofus_core::crush`.

use crate::workshop::{now, Shop};
use modulofus_core::catalog::ItemId;
use modulofus_core::crush::{Crushed, Crusher, Fusion};
use modulofus_core::workshop::{Idea, IdeaFilter};
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, State};

pub struct Mill(pub Mutex<Crusher>);
type Reply<T = ()> = Result<T, String>;

impl Mill {
    pub fn lock(&self) -> MutexGuard<'_, Crusher> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(serde::Serialize)]
pub struct Runes {
    fusions: Vec<Fusion>,
    /// Runes à ouvrir en HDV pour connaître leur prix.
    unpriced: Vec<String>,
}

// Partout, l'atelier est pris avant le brisage.
#[tauri::command]
pub async fn crush_owned(shop: State<'_, Shop>, mill: State<'_, Mill>) -> Reply<Vec<Crushed>> {
    let shop = shop.lock();
    Ok(mill.lock().owned(&shop))
}
#[tauri::command]
pub async fn crush_ranking(shop: State<'_, Shop>, mill: State<'_, Mill>) -> Reply<Vec<Crushed>> {
    let shop = shop.lock();
    Ok(mill.lock().ranking(&shop))
}
#[tauri::command]
pub async fn crush_sheet(shop: State<'_, Shop>, mill: State<'_, Mill>, id: ItemId) -> Reply<Option<Crushed>> {
    let shop = shop.lock();
    Ok(mill.lock().sheet(&shop, id))
}
#[tauri::command]
pub async fn crush_runes(shop: State<'_, Shop>, mill: State<'_, Mill>) -> Reply<Runes> {
    let shop = shop.lock();
    let mill = mill.lock();
    Ok(Runes { fusions: mill.fusions(&shop), unpriced: mill.unpriced(&shop) })
}
#[tauri::command]
pub async fn crush_coef(handle: AppHandle, mill: State<'_, Mill>, id: ItemId, value: Option<f64>) -> Reply {
    mill.lock().set_coef(id, value, now())?;
    let _ = handle.emit("workshop", ());
    Ok(())
}
/// Crafts qui rapportent, à vendre ou à briser.
#[tauri::command]
pub async fn craft_ideas(shop: State<'_, Shop>, mill: State<'_, Mill>, filter: IdeaFilter) -> Reply<Vec<Idea>> {
    let shop = shop.lock();
    let mill = mill.lock();
    Ok(shop.ideas(&filter, |item| mill.worth(&shop, item), now()))
}
