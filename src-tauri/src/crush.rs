//! Commandes du module Brisage. Le calcul est dans `modulofus_core::crush`.

use crate::net::Net;
use crate::purse::Purses;
use crate::share::Sharing;
use crate::trades::Book;
use crate::workshop::{now, Shop};
use modulofus_core::batch::{batch, Batch};
use modulofus_core::catalog::ItemId;
use modulofus_core::crush::{Crushed, Crusher, Fusion};
use modulofus_core::demand::Demands;
use modulofus_core::deals::{Deal, Market};
use modulofus_core::fair::{self, Fair};
use modulofus_core::gather::{gather, Stop};
use modulofus_core::stash::{self, Keep, Stash};
use modulofus_core::todo::Offering;
use modulofus_core::workshop::{Idea, IdeaFilter, Split};
use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, State};

pub struct Mill(pub Mutex<Crusher>);
/// Annonces d'équipements vues dernièrement.
#[derive(Default)]
pub struct Stands(Mutex<Market>);

impl Stands {
    pub fn lock(&self) -> MutexGuard<'_, Market> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[derive(serde::Serialize)]
pub struct Deals {
    deals: Vec<Deal>,
    splits: Vec<Split>,
    /// Équipements suivis.
    watched: usize,
}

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

#[derive(serde::Serialize)]
pub struct Owned {
    list: Vec<Crushed>,
    /// D'autres équipements sont sur un autre serveur de jeu : ces prix et ces coefficients ne sont pas les leurs.
    elsewhere: bool,
}

// Partout, l'atelier est pris avant le brisage.
#[tauri::command]
pub async fn crush_owned(shop: State<'_, Shop>, mill: State<'_, Mill>, sharing: State<'_, Sharing>) -> Reply<Owned> {
    let shop = shop.lock();
    let near = sharing.near(shop.market());
    let mill = mill.lock();
    Ok(Owned { list: mill.owned(&shop, &near, now()), elsewhere: mill.elsewhere(&near) })
}
#[tauri::command]
pub async fn crush_ranking(shop: State<'_, Shop>, mill: State<'_, Mill>) -> Reply<Vec<Crushed>> {
    let shop = shop.lock();
    Ok(mill.lock().ranking(&shop, now()))
}
#[tauri::command]
pub async fn crush_sheet(shop: State<'_, Shop>, mill: State<'_, Mill>, id: ItemId) -> Reply<Option<Crushed>> {
    let shop = shop.lock();
    Ok(mill.lock().sheet(&shop, id, now()))
}
#[tauri::command]
pub async fn crush_runes(shop: State<'_, Shop>, mill: State<'_, Mill>) -> Reply<Runes> {
    let shop = shop.lock();
    let mill = mill.lock();
    Ok(Runes { fusions: mill.fusions(&shop), unpriced: mill.unpriced(&shop) })
}
#[tauri::command]
pub async fn crush_coef(handle: AppHandle, shop: State<'_, Shop>, mill: State<'_, Mill>, id: ItemId, value: Option<f64>) -> Reply {
    let market = shop.lock().market();
    mill.lock().set_coef_in(market, id, value, now())?;
    let _ = handle.emit("workshop", ());
    Ok(())
}
pub fn demands(shop: &Shop, book: &Book, sharing: &Sharing) -> Demands {
    let market = shop.lock().market();
    Demands::read(&book.here(market, sharing), now())
}
/// Crafts qui rapportent, à vendre ou à briser.
#[tauri::command]
pub async fn craft_ideas(shop: State<'_, Shop>, mill: State<'_, Mill>, book: State<'_, Book>, sharing: State<'_, Sharing>, filter: IdeaFilter) -> Reply<Vec<Idea>> {
    let demands = demands(&shop, &book, &sharing);
    let shop = shop.lock();
    let mill = mill.lock();
    let now = now();
    Ok(shop.ideas(&filter, |item| mill.worth(&shop, item, now), &demands, now))
}
/// Part des kamas du plus riche que la fournée peut dépenser.
const SPENT: u64 = 2;

/// Quoi fabriquer aujourd'hui, et combien. `offering` : offrande du jour, si quelqu'un doit encore la faire.
#[tauri::command]
pub async fn craft_batch(shop: State<'_, Shop>, book: State<'_, Book>, sharing: State<'_, Sharing>, purses: State<'_, Purses>, offering: Option<Offering>) -> Reply<Batch> {
    let market = shop.lock().market();
    let trades = book.here(market, &sharing);
    let near = sharing.near(market);
    let now = now();
    let purse = purses.lock().view(now, 0).hands.into_iter().filter(|h| near(&h.name)).map(|h| h.kamas / SPENT).max();
    Ok(batch(&shop.lock(), &trades, &Demands::read(&trades, now), purse, offering, now))
}
/// Annonces à saisir et lots à redécouper, d'après les prix des dernières 24 heures.
#[tauri::command]
pub async fn market_deals(shop: State<'_, Shop>, mill: State<'_, Mill>, stands: State<'_, Stands>, book: State<'_, Book>, sharing: State<'_, Sharing>) -> Reply<Deals> {
    let near = sharing.near(shop.lock().market());
    let own = book.lock().open_sales(near);
    let shop = shop.lock();
    let mill = mill.lock();
    let stands = stands.lock();
    let now = now();
    Ok(Deals { deals: stands.deals(&shop, &mill, &own, now), splits: shop.splits(now - 86_400), watched: stands.len(now) })
}
/// Chez qui prendre ce que la liste de courses utilise déjà.
#[tauri::command]
pub async fn craft_gather(shop: State<'_, Shop>, net: State<'_, Net>, sharing: State<'_, Sharing>) -> Reply<Vec<Stop>> {
    let shop = shop.lock();
    let near = sharing.near(shop.market());
    Ok(gather(&shop, |item| net.places(item), &near, now()))
}
/// Ce que valent les jets de chacun de ses exemplaires de cet objet, ou de ceux d'un seul personnage.
#[tauri::command]
pub async fn gear_worth(shop: State<'_, Shop>, mill: State<'_, Mill>, sharing: State<'_, Sharing>, id: ItemId, who: Option<String>) -> Reply<Vec<Fair>> {
    let market = shop.lock().market();
    let near = sharing.near(market);
    let here = |name: &str| near(name) && who.as_ref().is_none_or(|who| who == name);
    let list = mill.lock().valued(market, &here, now());
    Ok(fair::sorted(list.into_iter().filter(|(item, _)| *item == id).map(|(_, fair)| fair).collect()))
}
/// Quoi faire de tout le stock. `kept` : objets à laisser de côté. `offering` : offrande du jour, si quelqu'un doit encore la faire.
#[tauri::command]
pub async fn stock_advice(
    shop: State<'_, Shop>,
    mill: State<'_, Mill>,
    net: State<'_, Net>,
    book: State<'_, Book>,
    sharing: State<'_, Sharing>,
    kept: BTreeSet<ItemId>,
    offering: Option<Offering>,
) -> Reply<Stash> {
    let demands = demands(&shop, &book, &sharing);
    let shop = shop.lock();
    let near = sharing.near(shop.market());
    let mill = mill.lock();
    Ok(stash::stash(&shop, &mill, &Keep { items: kept, offering }, |item| net.places(item), &near, &demands, now()))
}
