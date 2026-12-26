//! Tournées : le nom du prochain objet attend dans le presse-papiers. Rien n'est cliqué ni tapé dans le jeu.
//! Le choix est dans `modulofus_core::round`.

use crate::copy::{self, Copying};
use crate::net::Net;
use crate::share::Sharing;
use crate::workshop::{now, Shop};
use modulofus_core::catalog::ItemId;
use modulofus_core::round::{Buying, Clip, Leg};
use modulofus_win::{clipboard, engine::App};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

type Reply<T = ()> = Result<T, String>;

#[derive(Default)]
struct Turn {
    round: Option<Buying>,
    clip: Clip,
    /// Dernière étape connue : objet et quantité.
    told: Option<(ItemId, u64)>,
}

/// L'atelier est toujours pris avant la tournée.
#[derive(Default)]
pub struct Rounds(Mutex<Turn>);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Annoncé près de la souris. Sans étape, c'est fini.
#[derive(Clone, serde::Serialize)]
struct Notice {
    leg: Option<Leg>,
}

#[derive(serde::Serialize)]
pub struct View {
    legs: Vec<Leg>,
}

#[tauri::command]
pub async fn round_get(shop: State<'_, Shop>, rounds: State<'_, Rounds>) -> Reply<Option<View>> {
    let shop = shop.lock();
    let mut turn = lock(&rounds.0);
    let Some(round) = &mut turn.round else { return Ok(None) };
    round.settle(&shop);
    let legs = round.legs(&shop, now());
    Ok((!legs.is_empty()).then_some(View { legs }))
}
#[tauri::command]
pub async fn round_buy(handle: AppHandle) -> Reply {
    begin(&handle, |shop| Buying::start(shop, now()));
    Ok(())
}
#[tauri::command]
pub async fn round_skip(handle: AppHandle) -> Reply {
    choose(&handle, Buying::skip);
    Ok(())
}
#[tauri::command]
pub async fn round_take(handle: AppHandle, id: ItemId) -> Reply {
    choose(&handle, |round| round.take(id));
    Ok(())
}
#[tauri::command]
pub async fn round_stop(handle: AppHandle, rounds: State<'_, Rounds>) -> Reply {
    let mut turn = lock(&rounds.0);
    turn.round = None;
    release(&handle, &mut turn);
    drop(turn);
    let _ = handle.emit("workshop", ());
    Ok(())
}

fn begin(handle: &AppHandle, round: impl FnOnce(&modulofus_core::workshop::Workshop) -> Buying) {
    {
        let shop = handle.state::<Shop>();
        let shop = shop.lock();
        let rounds = handle.state::<Rounds>();
        let mut turn = lock(&rounds.0);
        (turn.round, turn.told) = (Some(round(&shop)), None);
        turn.clip.ask();
    }
    step(handle);
}

fn choose(handle: &AppHandle, change: impl FnOnce(&mut Buying)) {
    {
        let rounds = handle.state::<Rounds>();
        let mut turn = lock(&rounds.0);
        let Some(round) = &mut turn.round else { return };
        change(round);
        turn.told = None;
        turn.clip.ask();
    }
    step(handle);
}

/// Achats vus dans le jeu. Ceux d'un autre serveur ne comptent pas.
pub fn bought(handle: &AppHandle, account: &str, list: &[(ItemId, u64)]) -> Reply {
    let shop = handle.state::<Shop>();
    let mut shop = shop.lock();
    if list.is_empty() || !handle.state::<Sharing>().near(shop.market())(account) {
        return Ok(());
    }
    // Annoncé par le jeu, le stock est déjà à jour.
    let known = handle.state::<Net>().has_stock();
    let rounds = handle.state::<Rounds>();
    let mut turn = lock(&rounds.0);
    let Some(round) = &mut turn.round else { return Ok(()) };
    for (item, quantity) in list {
        if let Some(owned) = round.bought(&shop, *item, *quantity).filter(|_| !known) {
            shop.set_stock(*item, owned);
        }
    }
    shop.save()
}

/// Retire le nom du presse-papiers, sauf si autre chose y a été copié depuis.
fn release(handle: &AppHandle, turn: &mut Turn) {
    let Some(name) = turn.clip.end() else { return };
    let copying = handle.state::<Copying>();
    let _price = lock(&copying.price);
    if clipboard::read().is_some_and(|text| text == name) {
        let _ = clipboard::copy("");
    }
}

/// Un pas. Vrai si une tournée est en cours.
fn step(handle: &AppHandle) -> bool {
    let shop = handle.state::<Shop>();
    let shop = shop.lock();
    let rounds = handle.state::<Rounds>();
    let mut turn = lock(&rounds.0);
    let Some(round) = &mut turn.round else { return false };
    round.settle(&shop);
    let leg = round.first(&shop, now());
    drop(shop);
    let place = leg.as_ref().map(|l| (l.item.id, l.quantity));
    // Au départ et après « Passer », la fenêtre le montre déjà.
    let quiet = turn.told.is_none();
    let moved = turn.told != place;
    turn.told = place;
    match &leg {
        Some(leg) => {
            let copying = handle.state::<Copying>();
            let mut price = lock(&copying.price);
            let name = &leg.item.name;
            // Occupé, le presse-papiers est repris au prochain pas.
            if turn.clip.wants(name, *price, |_| false, clipboard::read, Instant::now()) && clipboard::copy(name).is_ok() {
                turn.clip.wrote(name, price.given);
                price.held = None;
            }
        }
        None => {
            turn.round = None;
            release(handle, &mut turn);
        }
    }
    drop(turn);
    if moved {
        let _ = handle.emit("workshop", ());
        if !quiet && handle.state::<Arc<App>>().front_account().is_some() {
            copy::tell(handle, &Notice { leg });
        }
    }
    true
}

pub fn watch(handle: AppHandle) {
    thread::spawn(move || loop {
        let on = step(&handle);
        thread::sleep(Duration::from_millis(if on { 100 } else { 300 }));
    });
}
