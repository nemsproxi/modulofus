//! Fortune des personnages. Le calcul est dans `modulofus_core::fortune`.

use crate::crush::Mill;
use crate::net::Net;
use crate::purse::{shift, Purses};
use crate::share::Sharing;
use crate::trades::Book;
use crate::workshop::{now, Shop};
use modulofus_core::fortune::{day, measure, Fortune, Known, Point, View};
use modulofus_core::purse::Purse;
use modulofus_core::vault::{Ask, Banks, Heard, Vault};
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
    /// `top` : rang du dernier montant de kamas noté. Le second résultat contient les avertissements à afficher.
    pub fn new(folder: &Path, top: i64) -> (Self, [Option<String>; 2]) {
        let (fortune, curve) = Fortune::open(folder);
        let (vault, bank) = Vault::open(folder, now(), top);
        (Self { fortune: Mutex::new(fortune), vault: Mutex::new(vault), heard: AtomicI64::new(0) }, [curve, bank])
    }
    fn lock(&self) -> MutexGuard<'_, Fortune> {
        self.fortune.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Un jour sans jouer n'a pas de point.
    pub fn heard(&self, at: i64) {
        self.heard.store(at, Ordering::Relaxed);
    }
}

/// Ce que le jeu a dit depuis la dernière fois, pour suivre la banque.
fn bank<T>(handle: &AppHandle, wealth: &Wealth, f: impl FnOnce(&mut Vault, Heard, &Purse) -> T) -> T {
    let homes = handle.state::<Sharing>().homes();
    let mut vault = wealth.vault.lock().unwrap_or_else(|e| e.into_inner());
    // Rien de nouveau ne se note entre-temps : les rangs donnés ici et là-bas ne se croisent pas.
    let purses = handle.state::<Purses>();
    let mut purse = purses.lock();
    purse.reach(vault.rank());
    let moves = purse.moves(vault.since());
    let book = handle.state::<Book>();
    let book = book.lock();
    let done = f(&mut vault, Heard { trades: book.all(), moves: &moves, homes: &homes }, &purse);
    purse.reach(vault.rank());
    done
}

/// Chaque personnage connu du marché suivi, à l'instant, et ce qu'ils ont en banque.
fn points(handle: &AppHandle) -> (BTreeMap<String, Point>, Banks) {
    let now = now();
    let mut all: BTreeMap<String, Known> = BTreeMap::new();
    let (banks, held, top) = bank(handle, &handle.state::<Wealth>(), |vault, heard, purse| (vault.follow(heard, now), purse.amounts(), purse.top()));
    let mut banks = banks.unwrap_or_else(|e| {
        handle.state::<Arc<App>>().warn(e);
        Banks::default()
    });
    for (name, held) in held {
        let known = all.entry(name).or_default();
        (known.kamas, known.first) = (Some(held.last), held.new_on(day(now, shift(now)), shift(now)));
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
    for (name, bank) in std::mem::take(&mut banks.by) {
        if let Some(known) = all.get_mut(&name) {
            known.vault = bank;
        }
    }
    let shop = handle.state::<Shop>();
    let shop = shop.lock();
    let near = handle.state::<Sharing>().near(shop.market());
    all.retain(|name, _| near(name));
    banks.asks.retain(|ask| near(&ask.name));
    let mill = handle.state::<Mill>();
    let mill = mill.lock();
    let worth = |(name, mut known): (String, Known)| {
        known.worn = mill.worn(&|n| n == name).collect();
        known.jets = mill.valued(shop.market(), &|n| n == name, now);
        let point = Point { n: top, ..measure(&shop, &known, now) };
        (name, point)
    };
    (all.into_iter().map(worth).collect(), banks)
}

#[derive(serde::Serialize)]
pub struct Reply {
    #[serde(flatten)]
    view: View,
    /// Kamas sortis d'un sac sans raison connue, le plus récent d'abord : en banque, ou dépensés ?
    asks: Vec<Ask>,
}

#[tauri::command]
pub async fn fortune_get(handle: AppHandle, wealth: State<'_, Wealth>) -> Result<Option<Reply>, String> {
    let (points, banks) = points(&handle);
    let near = handle.state::<Sharing>().near(handle.state::<Shop>().lock().market());
    let now = now();
    let view = wealth.lock().view(&points, &banks.outs, near, now, shift(now));
    Ok(view.map(|view| Reply { view, asks: banks.asks }))
}

/// Le joueur a retiré l'argent de ses ventes sans que ModuloFus le voie.
#[tauri::command]
pub async fn vault_empty(handle: AppHandle, wealth: State<'_, Wealth>) -> Result<(), String> {
    let near = handle.state::<Sharing>().near(handle.state::<Shop>().lock().market());
    bank(&handle, &wealth, |vault, heard, _| vault.empty(heard, near, now()))?;
    let _ = handle.emit("workshop", ());
    Ok(())
}

/// Revient sur « J'ai tout retiré ».
#[tauri::command]
pub async fn vault_refill(handle: AppHandle, wealth: State<'_, Wealth>) -> Result<(), String> {
    bank(&handle, &wealth, |vault, _, _| vault.refill())?;
    let _ = handle.emit("workshop", ());
    Ok(())
}

/// Le joueur dit où sont passés ces kamas : en banque, ou dépensés. `None` : il revient sur sa réponse.
#[tauri::command]
pub async fn vault_settle(handle: AppHandle, wealth: State<'_, Wealth>, n: i64, banked: Option<bool>) -> Result<(), String> {
    bank(&handle, &wealth, |vault, _, _| vault.settle(n, banked))?;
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
        let (points, _) = points(&handle);
        let noted = wealth.lock().record(day(at, shift(at)), &points);
        if let Err(e) = noted {
            handle.state::<Arc<App>>().warn(e);
        }
    }));
}
