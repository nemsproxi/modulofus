//! Fortune des personnages. Le calcul est dans `modulofus_core::fortune`.

use crate::crush::Mill;
use crate::net::Net;
use crate::purse::{shift, Purses};
use crate::share::Sharing;
use crate::trades::Book;
use crate::workshop::{now, Shop};
use modulofus_core::fortune::{day, measure, Fortune, Known, Point, View};
use modulofus_core::vault::Vault;
use modulofus_win::engine::App;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

const EVERY: Duration = Duration::from_secs(60);

pub struct Wealth {
    fortune: Mutex<Fortune>,
    vault: Mutex<Vault>,
    /// Dernière fois que le jeu a parlé d'un personnage. Zéro : déjà noté.
    heard: AtomicI64,
}

impl Wealth {
    /// Le second résultat est un avertissement à afficher.
    pub fn new(folder: &Path) -> (Self, Option<String>) {
        let (fortune, warning) = Fortune::open(folder);
        (Self { fortune: Mutex::new(fortune), vault: Mutex::new(Vault::open(folder, now())), heard: AtomicI64::new(0) }, warning)
    }
    fn lock(&self) -> MutexGuard<'_, Fortune> {
        self.fortune.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Un jour sans jouer n'a pas de point.
    pub fn heard(&self, at: i64) {
        self.heard.store(at, Ordering::Relaxed);
    }
}

/// Chaque personnage connu du marché suivi, à l'instant.
fn points(handle: &AppHandle) -> BTreeMap<String, Point> {
    let now = now();
    let mut all: BTreeMap<String, Known> = BTreeMap::new();
    for (name, held) in handle.state::<Purses>().lock().amounts() {
        let known = all.entry(name).or_default();
        (known.kamas, known.first) = (Some(held.last), Some(held.first));
    }
    {
        let net = handle.state::<Net>();
        let stocks = net.stocks();
        for name in stocks.names().into_iter().filter(|n| !n.is_empty()) {
            all.entry(name.clone()).or_default().stock = stocks.sides(&name);
        }
    }
    for (name, own) in handle.state::<Book>().lock().open_by() {
        if let Some(known) = all.get_mut(&name) {
            known.sale += own.key.price;
        }
    }
    let banked = {
        let wealth = handle.state::<Wealth>();
        let mut vault = wealth.vault.lock().unwrap_or_else(|e| e.into_inner());
        let moves = handle.state::<Purses>().lock().moves(vault.since());
        vault.follow(handle.state::<Book>().lock().all(), &moves, now)
    };
    match banked {
        Ok(banked) => banked.into_iter().for_each(|(name, bank)| {
            if let Some(known) = all.get_mut(&name) {
                known.vault = bank;
            }
        }),
        Err(e) => handle.state::<Arc<App>>().warn(e),
    }
    let shop = handle.state::<Shop>();
    let shop = shop.lock();
    let near = handle.state::<Sharing>().near(shop.market());
    all.retain(|name, _| near(name));
    let mill = handle.state::<Mill>();
    let mill = mill.lock();
    let worth = |(name, mut known): (String, Known)| {
        known.worn = mill.worn(&|n| n == name).collect();
        known.jets = mill.valued(shop.market(), &|n| n == name, now);
        let point = measure(&shop, &known, now);
        (name, point)
    };
    all.into_iter().map(worth).collect()
}

#[tauri::command]
pub async fn fortune_get(handle: AppHandle, wealth: State<'_, Wealth>) -> Result<Option<View>, String> {
    let points = points(&handle);
    let near = handle.state::<Sharing>().near(handle.state::<Shop>().lock().market());
    let now = now();
    Ok(wealth.lock().view(&points, near, now, shift(now)))
}

/// Le joueur a retiré l'argent de ses ventes sans que ModuloFus le voie.
#[tauri::command]
pub async fn vault_empty(handle: AppHandle, wealth: State<'_, Wealth>) -> Result<(), String> {
    let near = handle.state::<Sharing>().near(handle.state::<Shop>().lock().market());
    {
        let mut vault = wealth.vault.lock().unwrap_or_else(|e| e.into_inner());
        let moves = handle.state::<Purses>().lock().moves(vault.since());
        vault.empty(handle.state::<Book>().lock().all(), &moves, near, now())?;
    }
    let _ = handle.emit("workshop", ());
    Ok(())
}

/// Le joueur dit où sont passés les kamas sortis des sacs : en banque, ou dépensés.
#[tauri::command]
pub async fn vault_settle(handle: AppHandle, wealth: State<'_, Wealth>, banked: bool) -> Result<(), String> {
    let market = handle.state::<Shop>().lock().market();
    let sharing = handle.state::<Sharing>();
    {
        let mut vault = wealth.vault.lock().unwrap_or_else(|e| e.into_inner());
        let moves = handle.state::<Purses>().lock().moves(vault.since());
        vault.settle(handle.state::<Book>().lock().all(), &moves, sharing.near(market), now(), banked)?;
    }
    wealth.lock().settle(sharing.near(market), banked)?;
    let _ = handle.emit("workshop", ());
    Ok(())
}

pub fn watch(handle: AppHandle) {
    std::thread::spawn(move || modulofus_core::mishap::forever(|| {
        std::thread::sleep(EVERY);
        let wealth = handle.state::<Wealth>();
        let at = wealth.heard.swap(0, Ordering::Relaxed);
        if at == 0 {
            return;
        }
        let points = points(&handle);
        let noted = wealth.lock().record(day(at, shift(at)), &points);
        if let Err(e) = noted {
            handle.state::<Arc<App>>().warn(e);
        }
    }));
}
