//! Écoute réseau : transforme ce que Dofus reçoit en prix, stock, achats et ventes.

use crate::crush::{Mill, Stands};
use crate::share::Sharing;
use crate::trades::Book;
use crate::workshop::{now, Shop};
use modulofus_core::catalog::ItemId;
use modulofus_core::settings::ModuleId;
use modulofus_core::stock::Stocks;
use modulofus_core::wire::{Event, Segment, Talk};
use modulofus_win::{engine::App, net};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Clone, Copy, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    #[default]
    Off,
    /// Npcap n'est pas installé.
    Missing,
    Listening,
    Failed,
}

/// Ce que le module montre.
#[derive(Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub phase: Phase,
    pub error: Option<String>,
    /// Des paquets de Dofus arrivent.
    pub traffic: bool,
    /// Kamas de chaque compte.
    pub kamas: BTreeMap<String, u64>,
    /// Objets différents en stock, et nombre de prix moyens reçus.
    pub stock: usize,
    pub averages: usize,
    pub recent: VecDeque<Note>,
}

#[derive(Clone, serde::Serialize)]
pub struct Note {
    pub at: i64,
    pub what: &'static str,
    pub name: String,
    pub quantity: u64,
    pub price: u64,
}

#[derive(Default)]
struct Heard {
    /// Vrais prix reçus, et quand.
    offers: HashMap<ItemId, i64>,
    /// Comptes dont un achat a été reconnu.
    buyers: HashSet<String>,
}

#[derive(Default)]
pub struct Net {
    status: Mutex<Status>,
    heard: Mutex<Heard>,
    stocks: Mutex<Stocks>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Net {
    pub fn new(folder: &std::path::Path) -> Self {
        Self { stocks: Mutex::new(Stocks::open(folder)), ..Self::default() }
    }
    /// Le réseau vient de donner les prix de cet objet : la lecture d'écran n'a rien à ajouter.
    pub fn knows(&self, item: ItemId) -> bool {
        lock(&self.heard).offers.get(&item).is_some_and(|at| now() - at < 600)
    }
    /// Offres de cet objet reçues depuis `since`.
    pub fn heard_since(&self, item: ItemId, since: i64) -> bool {
        lock(&self.heard).offers.get(&item).is_some_and(|at| *at >= since)
    }
    /// Le stock vient du jeu, tous comptes réunis : la fiche lue à l'écran n'en montre qu'un.
    pub fn has_stock(&self) -> bool {
        !lock(&self.stocks).is_empty()
    }
    /// Les achats de ce compte arrivent par le réseau.
    pub fn follows_purchases(&self, account: &str) -> bool {
        lock(&self.heard).buyers.contains(account)
    }
}

#[tauri::command]
pub async fn net_status(net: State<'_, Net>) -> Result<Status, String> {
    Ok(lock(&net.status).clone())
}

pub fn watch(handle: AppHandle) {
    thread::spawn(move || loop {
        let app = handle.state::<Arc<App>>().inner().clone();
        let enabled = || app.settings().panels[&ModuleId::Network].enabled;
        let phase = |phase: Phase, error: Option<String>| {
            let changed = {
                let net = handle.state::<Net>();
                let mut status = lock(&net.status);
                let changed = status.phase != phase || status.error != error;
                (status.phase, status.error) = (phase, error);
                status.traffic &= phase == Phase::Listening;
                if phase != Phase::Listening {
                    // Plus rien n'arrive par ici : la lecture d'écran reprend tout.
                    *lock(&net.heard) = Heard::default();
                }
                changed
            };
            if changed {
                let _ = handle.emit("workshop", ());
            }
        };
        if !enabled() {
            phase(Phase::Off, None);
        } else if !net::installed() {
            phase(Phase::Missing, None);
        } else {
            match net::Ear::open() {
                Err(e) => phase(Phase::Failed, Some(e)),
                Ok((ear, segments)) => {
                    phase(Phase::Listening, None);
                    let mut desk = Desk { handle: handle.clone(), app: app.clone(), talks: HashMap::new(), names: HashMap::new(), followed: HashSet::new() };
                    let start = Instant::now();
                    loop {
                        match segments.recv_timeout(Duration::from_millis(500)) {
                            Ok(segment) => desk.hear(&segment),
                            Err(RecvTimeoutError::Timeout) => {}
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                        desk.late(start.elapsed().as_millis() as u64);
                        if !enabled() {
                            break;
                        }
                        // Le temps d'ouvrir les cartes, puis on surveille qu'il en reste une.
                        if start.elapsed() > Duration::from_secs(4) {
                            match ear.deaf() {
                                Some(e) => phase(Phase::Failed, Some(e)),
                                None => phase(Phase::Listening, None),
                            }
                        }
                    }
                    drop(ear);
                }
            }
        }
        thread::sleep(Duration::from_secs(2));
    });
}

/// HDV d'un personnage. Vide si l'un des deux est inconnu : on ne mélange pas les ventes de deux comptes.
fn named_place(account: &str, place: Option<u64>) -> String {
    place.filter(|_| !account.is_empty()).map(|p| format!("{account}|{p:x}")).unwrap_or_default()
}

struct Desk {
    handle: AppHandle,
    app: Arc<App>,
    /// Une conversation par connexion.
    talks: HashMap<u16, Talk>,
    names: HashMap<u16, String>,
    /// HDV dont une liste a été vue depuis le début de l'écoute, sans rien manquer ensuite.
    followed: HashSet<String>,
}

impl Desk {
    fn hear(&mut self, segment: &Segment) {
        if segment.start {
            // Nouvelle connexion : peut-être un autre personnage.
            if let Some(name) = self.names.remove(&segment.local) {
                lock(&self.handle.state::<Net>().heard).buyers.remove(&name);
            }
        }
        let events = {
            let shop = self.handle.state::<Shop>();
            let shop = shop.lock();
            self.talks.entry(segment.local).or_default().push(segment, &shop.catalog)
        };
        let first = !std::mem::replace(&mut lock(&self.handle.state::<Net>().status).traffic, true);
        self.handle_all(segment.local, events, first);
    }

    /// Reprend les connexions où un morceau s'est perdu.
    fn late(&mut self, ms: u64) {
        let ports: Vec<u16> = self.talks.keys().copied().collect();
        for port in ports {
            let events = {
                let shop = self.handle.state::<Shop>();
                let shop = shop.lock();
                let Some(talk) = self.talks.get_mut(&port) else { continue };
                let events = talk.late(ms, &shop.catalog);
                if talk.lost() {
                    // Un lot a pu être repris sans qu'on le sache.
                    self.followed.clear();
                }
                events
            };
            self.handle_all(port, events, false);
        }
    }

    fn handle_all(&mut self, port: u16, events: Vec<Event>, first: bool) {
        if events.is_empty() && !first {
            return;
        }
        let account = self.account(port);
        let mut changed = first;
        for event in events {
            changed |= self.apply(&account, event).unwrap_or_else(|e| {
                self.app.warn(e);
                false
            });
        }
        if changed {
            let _ = self.handle.emit("workshop", ());
        }
    }

    /// Personnage qui tient cette connexion. Vide tant qu'il n'est pas suivi dans Fenêtres & souris.
    fn account(&mut self, local: u16) -> String {
        if let Some(name) = self.names.get(&local).filter(|n| !n.is_empty()) {
            return name.clone();
        }
        let name = net::owner(local).and_then(|process| self.app.account_of(process)).unwrap_or_default();
        self.names.insert(local, name.clone());
        name
    }

    /// Reporte le stock de tous les comptes dans l'atelier.
    fn restock(&self) -> Result<bool, String> {
        let net = self.handle.state::<Net>();
        let all = lock(&net.stocks).total();
        let shop = self.handle.state::<Shop>();
        let mut shop = shop.lock();
        let new = shop.replace_stock(&all);
        lock(&net.status).stock = shop.prefs().stock.len();
        shop.save()?;
        Ok(new)
    }

    fn note(&self, what: &'static str, item: ItemId, quantity: u64, price: u64) {
        let name = self.handle.state::<Shop>().lock().catalog.item(item).map_or_else(|| "Objet sans recette".into(), |i| i.name.clone());
        let net = self.handle.state::<Net>();
        let mut status = lock(&net.status);
        status.recent.push_front(Note { at: now(), what, name, quantity, price });
        status.recent.truncate(12);
    }

    /// Vrai s'il y a quelque chose de nouveau à montrer.
    fn apply(&mut self, account: &str, event: Event) -> Result<bool, String> {
        let shop = self.handle.state::<Shop>();
        let book = self.handle.state::<Book>();
        let net = self.handle.state::<Net>();
        let known = |id: ItemId| shop.lock().catalog.item(id).is_some();
        let tax = shop.lock().prefs().tax;
        let world = self.handle.state::<Sharing>().home(account);
        let now = now();
        match event {
            Event::Offers { item, offers } => {
                if !known(item) {
                    return Ok(false);
                }
                let before = lock(&net.heard).offers.insert(item, now);
                let new = shop.lock().from(world, true).exact(item, &offers, None, now)?;
                if new || before.is_none_or(|at| now - at > 5) {
                    self.note("offers", item, 1, offers.values().flatten().min().copied().unwrap_or(0));
                    let _ = self.handle.emit("seen", item);
                }
                Ok(new)
            }
            Event::Stalls { item, stalls } => {
                let market = shop.lock().from(world, true).market();
                // Un personnage sans serveur choisi n'a pas de marché connu.
                if world == market {
                    self.handle.state::<Stands>().lock().set(market, item, stalls, now);
                }
                Ok(true)
            }
            Event::Average { item, price } => {
                if !known(item) {
                    return Ok(false);
                }
                shop.lock().from(world, true).exact(item, &BTreeMap::new(), Some(price), now)
            }
            Event::Averages(list) => {
                let kept = shop.lock().from(world, false).averages(&list, now)?;
                if kept {
                    lock(&net.status).averages = list.len();
                }
                Ok(kept)
            }
            Event::Stock { bag, bank } => {
                lock(&net.stocks).set(account, &bag, &bank, now)?;
                self.restock()
            }
            Event::Gear(gear) => {
                let mill = self.handle.state::<Mill>();
                let mut mill = mill.lock();
                mill.set_worn(account, &gear, now)?;
                mill.set_gear(account, gear)?;
                Ok(true)
            }
            Event::Worn(gear) => {
                self.handle.state::<Mill>().lock().set_worn(account, &gear, now)?;
                Ok(true)
            }
            Event::Crushed(list) => {
                for broken in list {
                    let mill = self.handle.state::<Mill>();
                    mill.lock().forget(broken.uid)?;
                    let mut stocks = lock(&net.stocks);
                    for (rune, count) in &broken.runes {
                        stocks.add(account, *rune, *count as i64)?;
                    }
                    if let Some(item) = broken.item {
                        stocks.add(account, item, -1)?;
                        drop(stocks);
                        mill.lock().set_coef(item, Some(broken.coef), now)?;
                        // Le coefficient est montré à la place du prix.
                        self.note("crushed", item, broken.runes.iter().map(|r| r.1).sum(), broken.coef.round() as u64);
                    }
                }
                self.restock()?;
                Ok(true)
            }
            Event::Kamas(kamas) => {
                let name = if account.is_empty() { "Personnage non suivi" } else { account };
                Ok(lock(&net.status).kamas.insert(name.to_string(), kamas) != Some(kamas))
            }
            Event::Bought { item, quantity, price } => {
                lock(&net.heard).buyers.insert(account.to_string());
                if !known(item) {
                    return Ok(false);
                }
                lock(&net.stocks).add(account, item, quantity as i64)?;
                self.restock()?;
                book.lock().bought(item, quantity, price, now)?;
                self.note("bought", item, quantity, price);
                Ok(true)
            }
            Event::Listings { list, place, tax: rate } => {
                // La taxe du serveur est donnée par le jeu.
                if rate != tax {
                    let mut shop = shop.lock();
                    shop.apply(modulofus_core::workshop::Change::Tax(rate));
                    shop.save()?;
                }
                let place = named_place(account, Some(place));
                // Vrai si rien n'a pu échapper à l'écoute depuis la liste précédente de cet HDV.
                let sure = !self.followed.insert(place.clone());
                book.lock().listings(&list, &place, rate, now, sure)?;
                Ok(true)
            }
            Event::Listed { new, place } => {
                lock(&net.stocks).add(account, new.item, -(new.quantity as i64))?;
                self.restock()?;
                book.lock().listed(&new, &named_place(account, place), tax, now)?;
                self.note("listed", new.item, new.quantity, new.price);
                Ok(true)
            }
            Event::Repriced { uid, price } => {
                book.lock().repriced(uid, price, tax, now)?;
                Ok(true)
            }
            Event::Removed(uid) => {
                book.lock().removed(uid, now)?;
                Ok(true)
            }
            Event::Sold { item, quantity, price } => {
                let sold = book.lock().sold(item, quantity, price, now)?;
                if sold {
                    self.note("sold", item, quantity, price);
                }
                Ok(sold)
            }
        }
    }
}
