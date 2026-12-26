//! Tournées : le nom du prochain objet attend dans le presse-papiers. Rien n'est cliqué ni tapé dans le jeu.
//! Le choix est dans `modulofus_core::round`.

use crate::copy::{self, Copying};
use crate::crush::{demands, Mill};
use crate::net::Net;
use crate::share::Sharing;
use crate::trades::Book;
use crate::workshop::{self, now, Shop};
use modulofus_core::catalog::ItemId;
use modulofus_core::mishap::{attempt, forever};
use modulofus_core::round::{Buying, Checking, Clip, Leg, Purpose, Round, Selling};
use modulofus_core::settings::ModuleId;
use modulofus_core::stash::{self, Keep, Row};
use modulofus_core::todo::Offering;
use modulofus_core::workshop::ItemView;
use modulofus_win::{clipboard, engine::App};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

type Reply<T = ()> = Result<T, String>;

/// Passer d'un personnage à l'autre pour un message ne change pas la tournée.
const STAYS: Duration = Duration::from_millis(1500);
/// Juste après la dernière mise en vente, le jeu peut encore montrer l'objet.
const ECHO: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Turn {
    round: Option<Round>,
    /// La dernière, si elle est allée au bout. Arrêtée ou remplacée, elle n'y est pas.
    done: Option<Purpose>,
    clip: Clip,
    /// Dernière étape connue : objet et quantité.
    told: Option<(ItemId, u64)>,
    /// Ce que le joueur garde.
    kept: Keep,
    /// Personnage devant qui n'est pas celui de la tournée, depuis quand, et s'il a déjà été essayé.
    other: Option<(String, Instant, bool)>,
    /// Dernier objet mis en vente.
    listed: Option<(ItemId, Instant)>,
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
    kind: Purpose,
    /// Les courses sont faites : le premier objet à fabriquer.
    next: Option<ItemView>,
}

#[derive(serde::Serialize)]
pub struct View {
    kind: Purpose,
    /// Personnage qui vend.
    who: Option<String>,
    legs: Vec<Leg>,
}

#[tauri::command]
pub async fn round_get(shop: State<'_, Shop>, net: State<'_, Net>, rounds: State<'_, Rounds>) -> Reply<Option<View>> {
    let shop = shop.lock();
    let mut turn = lock(&rounds.0);
    let Some(round) = &mut turn.round else { return Ok(None) };
    round.settle(&shop, |who, item| net.stocks().count(who, item));
    let legs = round.legs(&shop, now());
    Ok((!legs.is_empty()).then(|| View { kind: round.purpose(), who: round.who().map(String::from), legs }))
}
/// Tournée finie d'elle-même, s'il n'y en a pas eu d'autre depuis.
#[tauri::command]
pub async fn round_done(shop: State<'_, Shop>, rounds: State<'_, Rounds>) -> Reply<Option<Purpose>> {
    let shop = shop.lock();
    let turn = lock(&rounds.0);
    // Vide, mais pas encore refermée par le prochain pas.
    let empty = turn.round.as_ref().filter(|round| round.first(&shop, now()).is_none()).map(Round::purpose);
    Ok(turn.done.or(empty))
}
#[tauri::command]
pub async fn round_buy(handle: AppHandle, shop: State<'_, Shop>) -> Reply {
    let round = Buying::start(&shop.lock(), now());
    begin(&handle, Round::Buy(round), Keep::default());
    Ok(())
}
/// `items` : prix à revoir. Sans eux, ceux que Prix & craft conseille.
#[tauri::command]
pub async fn round_check(handle: AppHandle, items: Option<Vec<ItemId>>) -> Reply {
    let items = items.unwrap_or_else(|| workshop::review(&handle).iter().map(|r| r.item.id).collect());
    if items.is_empty() {
        return Err("Aucun prix à revoir.".into());
    }
    let round = Checking::start(&handle.state::<Shop>().lock(), &items, now());
    begin(&handle, Round::Check(round), Keep::default());
    Ok(())
}
/// Pour le dernier personnage joué, ou le premier qui a quelque chose à vendre. `kept` : objets à laisser de côté. `first` : objet
/// par lequel commencer, avec le personnage qui l'a. `offering` : offrande du jour, si quelqu'un doit encore la faire.
#[tauri::command]
pub async fn round_sell(handle: AppHandle, app: State<'_, Arc<App>>, net: State<'_, Net>, kept: BTreeSet<ItemId>, offering: Option<Offering>, first: Option<ItemId>) -> Reply {
    let kept = Keep { items: kept, offering };
    if !net.has_stock() {
        return Err("Il faut l'écoute réseau et le jeu ouvert pour connaître ton stock.".into());
    }
    let last = app.last_account();
    let others = net.stocks().names();
    for who in last.into_iter().chain(others) {
        let rows = sales(&handle, &who, &kept);
        let mut tour = Selling::start(&who, rows, first, &handle.state::<Shop>().lock());
        if tour.who() == who && !who.is_empty() && first.is_none_or(|item| tour.ask(item)) {
            begin(&handle, Round::Sell(tour), kept);
            return Ok(());
        }
    }
    Err("Rien à vendre dans les sacs de tes personnages.".into())
}
#[tauri::command]
pub async fn round_skip(handle: AppHandle) -> Reply {
    choose(&handle, Round::skip);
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
    (turn.round, turn.done) = (None, None);
    release(&handle, &mut turn);
    drop(turn);
    let _ = handle.emit("workshop", ());
    Ok(())
}

/// Ce que ce personnage peut vendre. Vide s'il est sur un autre serveur : ces prix ne sont pas les siens.
fn sales(handle: &AppHandle, who: &str, kept: &Keep) -> Vec<Row> {
    let (shop, sharing) = (handle.state::<Shop>(), handle.state::<Sharing>());
    let demands = demands(&shop, &handle.state::<Book>(), &sharing);
    let shop = shop.lock();
    let near = sharing.near(shop.market());
    if !near(who) {
        return Vec::new();
    }
    let stock = handle.state::<Net>().stocks().total(|name| name == who);
    let mill = handle.state::<Mill>();
    let mill = mill.lock();
    stash::sales(&shop, &mill, kept, who, &stock, &near, &demands, now())
}

fn begin(handle: &AppHandle, round: Round, kept: Keep) {
    {
        let rounds = handle.state::<Rounds>();
        let mut turn = lock(&rounds.0);
        turn.done = None;
        (turn.round, turn.kept, turn.told, turn.other, turn.listed) = (Some(round), kept, None, None, None);
        turn.clip.ask();
    }
    step(handle);
}

fn choose(handle: &AppHandle, change: impl FnOnce(&mut Round)) {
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
    let Some(Round::Buy(tour)) = &mut turn.round else { return Ok(()) };
    for (item, quantity) in list {
        if let Some(owned) = tour.bought(&shop, *item, *quantity).filter(|_| !known) {
            shop.set_stock(*item, owned);
        }
    }
    shop.save()
}

/// Les offres de cet objet sont à l'écran de ce personnage.
pub fn looked(handle: &AppHandle, account: &str, item: ItemId) {
    let world = handle.state::<Sharing>().home(account);
    let shop = handle.state::<Shop>();
    let shop = shop.lock();
    let rounds = handle.state::<Rounds>();
    let mut turn = lock(&rounds.0);
    if let Some(Round::Check(tour)) = &mut turn.round {
        tour.looked(&shop, item, world);
    }
}

/// Lot mis en vente, vu avant que le stock ne baisse.
pub fn listed(handle: &AppHandle, account: &str, item: ItemId, quantity: u64) {
    let rounds = handle.state::<Rounds>();
    let mut turn = lock(&rounds.0);
    if let Some(Round::Sell(tour)) = &mut turn.round {
        if tour.listed(account, item, quantity) {
            turn.listed = Some((item, Instant::now()));
        }
    }
}

/// Le stock de ce personnage vient d'arriver, en ouvrant l'HDV : celui d'avant pouvait dater.
pub fn stocked(handle: &AppHandle, account: &str) {
    let rounds = handle.state::<Rounds>();
    let kept = {
        let mut turn = lock(&rounds.0);
        // Il n'avait rien à vendre d'après l'ancien stock : la tournée le réessaie.
        if let Some((_, _, tried)) = turn.other.as_mut().filter(|(name, ..)| name == account) {
            *tried = false;
        }
        match &turn.round {
            Some(Round::Sell(tour)) if tour.who() == account => turn.kept.clone(),
            _ => return,
        }
    };
    let rows = sales(handle, account, &kept);
    let shop = handle.state::<Shop>();
    let shop = shop.lock();
    let mut turn = lock(&rounds.0);
    let Turn { round: Some(round @ Round::Sell(_)), clip, .. } = &mut *turn else { return };
    if round.who() != Some(account) {
        return;
    }
    let first = |round: &Round| round.first(&shop, now()).map(|l| l.item.id);
    let before = first(round);
    if let Round::Sell(tour) = round {
        tour.follow(account, rows, &shop);
    }
    if first(round) != before {
        clip.shy();
    }
}

/// Le joueur vend maintenant avec un autre personnage : la tournée le suit.
fn follow(handle: &AppHandle) {
    let front = handle.state::<Arc<App>>().front_account().map(|(_, name)| name).filter(|name| !name.is_empty());
    let rounds = handle.state::<Rounds>();
    let (name, kept) = {
        let mut turn = lock(&rounds.0);
        let (who, waits) = match &turn.round {
            Some(Round::Sell(tour)) => (tour.who().to_string(), tour.waits()),
            _ => return,
        };
        let Some(name) = front.filter(|name| *name != who) else { return turn.other = None };
        match &mut turn.other {
            Some((other, since, tried)) if *other == name => {
                if *tried || waits || since.elapsed() < STAYS {
                    return;
                }
                *tried = true;
            }
            other => {
                *other = Some((name, Instant::now(), false));
                return;
            }
        }
        (name, turn.kept.clone())
    };
    let rows = sales(handle, &name, &kept);
    let shop = handle.state::<Shop>();
    let shop = shop.lock();
    let mut turn = lock(&rounds.0);
    if let Some(Round::Sell(tour)) = &mut turn.round {
        if tour.follow(&name, rows, &shop) {
            turn.clip.shy();
        }
    }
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

/// L'onglet Vente est lu pour le prix copié.
fn reads(handle: &AppHandle) -> bool {
    let s = handle.state::<Arc<App>>().settings();
    s.copy_price && s.panels[&ModuleId::Sell].enabled
}

/// Un pas. Vrai si une tournée est en cours.
fn step(handle: &AppHandle) -> bool {
    let net = handle.state::<Net>();
    let shop = handle.state::<Shop>();
    let shop = shop.lock();
    let rounds = handle.state::<Rounds>();
    let mut turn = lock(&rounds.0);
    let away = turn.other.is_some();
    let Some(round) = &mut turn.round else { return false };
    if let Round::Sell(tour) = round {
        if away || !reads(handle) {
            tour.blind();
        } else {
            let shown = lock(&handle.state::<Copying>().price).shown;
            tour.tab(shown, Instant::now());
        }
    }
    let held = |who: &str, item: ItemId| net.stocks().count(who, item);
    round.settle(&shop, held);
    let leg = round.first(&shop, now());
    let who = round.who().unwrap_or_default().to_string();
    let kind = round.purpose();
    // Un objet passé reste à acheter : rien ne se fabrique encore.
    let list = (leg.is_none() && matches!(kind, Purpose::Buy)).then(|| shop.shopping(now())).filter(|list| list.buy.is_empty());
    let next = list.and_then(|list| list.craft.into_iter().next()).map(|line| line.item);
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
            // Tout vient d'être mis en vente : si le jeu le montre encore, son prix ne sert plus.
            let last = turn.listed.filter(|(_, at)| at.elapsed() < ECHO).map(|(item, _)| item);
            let spent = |item: ItemId| last == Some(item) && held(&who, item) == 0;
            // Occupé, le presse-papiers est repris au prochain pas.
            if turn.clip.wants(name, *price, spent, clipboard::look, Instant::now()) && clipboard::copy(name).is_ok() {
                turn.clip.wrote(name, price.given);
                price.held = None;
            }
        }
        None => {
            (turn.round, turn.done) = (None, Some(kind));
            release(handle, &mut turn);
        }
    }
    drop(turn);
    if moved {
        let _ = handle.emit("workshop", ());
        if !quiet && handle.state::<Arc<App>>().front_account().is_some() {
            copy::tell(handle, &Notice { leg, kind, next });
        }
    }
    true
}

pub fn watch(handle: AppHandle) {
    thread::spawn(move || forever(|| {
        let on = attempt(|| {
            follow(&handle);
            step(&handle)
        });
        if on.is_none() {
            // Reprise telle quelle, la tournée retomberait sur la même erreur.
            let mut turn = std::mem::take(&mut *lock(&handle.state::<Rounds>().0));
            attempt(|| release(&handle, &mut turn));
            if turn.round.is_some() {
                let _ = handle.emit("workshop", ());
            }
        }
        thread::sleep(Duration::from_millis(if on == Some(true) { 100 } else { 300 }));
    }));
}
