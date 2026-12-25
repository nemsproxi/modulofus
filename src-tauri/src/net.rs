//! Écoute réseau : transforme ce que Dofus reçoit en prix, stock, achats et ventes.

use crate::crush::{Mill, Stands};
use crate::purse::Purses;
use crate::share::Sharing;
use crate::trades::Book;
use crate::workshop::{now, Shop};
use modulofus_core::catalog::ItemId;
use crate::copy::Copying;
use modulofus_core::sell::{Key, Sheet};
use modulofus_core::settings::ModuleId;
use modulofus_core::stock::{OnSale, Place, Stocks};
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
    /// Dernière fiche de chaque objet reçue par chaque compte, telle quelle.
    sheets: HashMap<(String, ItemId), (Instant, Sheet)>,
    sales: OnSale,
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
    /// Fiche de cet objet reçue par ce compte depuis `since`. Jamais une valeur gardée d'avant.
    pub fn sheet_since(&self, account: &str, item: ItemId, since: Instant) -> Option<Sheet> {
        lock(&self.heard).sheets.get(&(account.to_string(), item)).filter(|(at, s)| *at >= since && (s.average.is_some() || at.elapsed() > Duration::from_millis(1500))).map(|(_, s)| s.clone())
    }
    /// Ventes de ce compte dans l'HDV ouvert, à jour de chaque changement confirmé par le jeu.
    pub fn sales(&self, account: &str) -> Vec<Key> {
        self.known_sales(account).unwrap_or_default()
    }
    /// `None` : liste pas reçue, ou perdue avec un morceau du trafic.
    pub fn known_sales(&self, account: &str) -> Option<Vec<Key>> {
        lock(&self.heard).sales.of(account)
    }
    /// Où trouver un objet. Vide sans l'écoute réseau.
    pub fn places(&self, item: ItemId) -> Vec<Place> {
        lock(&self.stocks).places(item)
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

/// Télécharge l'installeur officiel de Npcap et l'ouvre. Le joueur le suit lui-même.
#[tauri::command]
pub async fn net_install() -> Result<(), String> {
    let work = || {
        let content = modulofus_update::npcap()?;
        let file = std::env::temp_dir().join("ModuloFus-npcap.exe");
        std::fs::write(&file, content).map_err(|e| format!("Impossible d'enregistrer l'installeur ({e})."))?;
        modulofus_win::companion::install(&file)
    };
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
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
                    handle.state::<Purses>().lock().pause();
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
                    let mut desk = Desk { handle: handle.clone(), app: app.clone(), talks: HashMap::new(), owners: HashMap::new(), followed: HashSet::new() };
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
    /// Programme de chaque connexion. Le personnage, lui, peut changer en cours de route.
    owners: HashMap<u16, u32>,
    /// HDV dont une liste a été vue depuis le début de l'écoute, sans rien manquer ensuite.
    followed: HashSet<String>,
}

impl Desk {
    fn hear(&mut self, segment: &Segment) {
        if segment.start {
            // Nouvelle connexion : peut-être un autre personnage.
            if let Some(name) = self.owners.remove(&segment.local).and_then(|process| self.app.account_of(process)) {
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
                    lock(&self.handle.state::<Net>().heard).sales.clear();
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
        let process = self.owners.get(&local).copied().or_else(|| net::owner(local));
        let Some(process) = process else { return String::new() };
        self.owners.insert(local, process);
        self.app.account_of(process).unwrap_or_default()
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
                    // Le prix de l'objet d'avant est quand même retiré du presse-papiers.
                    self.handle.state::<Copying>().offers(account, item);
                    return Ok(false);
                }
                let before = {
                    let mut heard = lock(&net.heard);
                    // Le prix moyen arrive dans un message à part, juste avant ou juste après.
                    let average = heard.sheets.get(&(account.to_string(), item)).filter(|(at, _)| at.elapsed() < Duration::from_secs(2)).and_then(|(_, s)| s.average);
                    heard.sheets.insert((account.to_string(), item), (Instant::now(), Sheet { offers: offers.clone(), average }));
                    heard.offers.insert(item, now)
                };
                self.handle.state::<Copying>().offers(account, item);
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
                if let Some((_, sheet)) = lock(&net.heard).sheets.get_mut(&(account.to_string(), item)) {
                    sheet.average = Some(price);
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
                        stocks.add(account, item, -(broken.count as i64))?;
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
                let new = lock(&net.status).kamas.insert(name.to_string(), kamas) != Some(kamas);
                Ok(self.handle.state::<Purses>().lock().record(account, kamas, now)? || new)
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
                let sale = |l: &modulofus_core::wire::Listing| Some((l.uid, Key { item: l.item, lot: u32::try_from(l.quantity).ok()?, price: l.price }));
                lock(&net.heard).sales.set(account, list.iter().filter_map(sale).collect());
                let place = named_place(account, Some(place));
                // Vrai si rien n'a pu échapper à l'écoute depuis la liste précédente de cet HDV.
                let sure = !self.followed.insert(place.clone());
                book.lock().listings(&list, &place, rate, now, sure)?;
                Ok(true)
            }
            Event::Listed { new, place } => {
                if let Ok(lot) = u32::try_from(new.quantity) {
                    lock(&net.heard).sales.add(account, new.uid, Key { item: new.item, lot, price: new.price });
                }
                lock(&net.stocks).add(account, new.item, -(new.quantity as i64))?;
                self.restock()?;
                book.lock().listed(&new, &named_place(account, place), tax, now)?;
                self.note("listed", new.item, new.quantity, new.price);
                Ok(true)
            }
            Event::Repriced(list) => {
                for (uid, price) in list {
                    lock(&net.heard).sales.reprice(account, uid, price);
                    book.lock().repriced(uid, price, tax, now)?;
                }
                Ok(true)
            }
            Event::Removed(uid) => {
                let back = lock(&net.heard).sales.take(account, uid);
                if let Some(back) = back {
                    lock(&net.stocks).add(account, back.item, i64::from(back.lot))?;
                    self.restock()?;
                }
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
