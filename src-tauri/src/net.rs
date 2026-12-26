//! Écoute réseau : transforme ce que Dofus reçoit en prix, stock, achats et ventes.

use crate::away::Absences;
use crate::crush::{Mill, Stands};
use crate::fortune::Wealth;
use crate::purse::Purses;
use crate::round;
use crate::share::Sharing;
use crate::trades::Book;
use crate::workshop::{now, Shop};
use modulofus_core::catalog::{Catalog, ItemId};
use modulofus_core::fair::{self, Bags, Board};
use modulofus_core::grasp::{self, Review};
use modulofus_core::mishap::{attempt, forever};
use crate::copy::Copying;
use modulofus_core::paste::Sheets;
use modulofus_core::sell::{Key, Mine, Sheet};
use modulofus_core::settings::ModuleId;
use modulofus_core::stock::{OnSale, Place, Stocks};
use modulofus_core::trades::fee;
use modulofus_core::wire::{Event, Names, Segment, Talk, SALE_LASTS};
use modulofus_win::{engine::App, net};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

/// Entre deux vérifications des réglages, du marché suivi et des cartes réseau.
const CHECK: Duration = Duration::from_millis(500);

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
    /// Ils ne sont plus compris, sans doute depuis une mise à jour du jeu.
    pub lost: bool,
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
    sheets: Sheets,
    sales: OnSale,
    /// Exemplaires dont les jets sont connus.
    bags: Bags,
    /// Plus rien n'est reconnu.
    deaf: bool,
    /// Fiches de l'HDV vues à l'écran, mais jamais reçues.
    missed: HashSet<ItemId>,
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
        lock(&self.heard).sheets.since(account, item, since, Instant::now())
    }
    /// Fiche de l'objet affiché depuis `since` dans l'onglet Vente de ce compte.
    pub fn sheet_now(&self, account: &str, item: ItemId, since: Instant) -> Option<Sheet> {
        lock(&self.heard).sheets.current(account, item, since, Instant::now())
    }
    /// En une ligne, pour le diagnostic.
    pub fn told(&self) -> String {
        let s = lock(&self.status);
        let phase = match s.phase {
            Phase::Off => "coupée",
            Phase::Missing => "Npcap manque",
            Phase::Failed => "en panne",
            Phase::Listening if s.lost => "ne comprend plus Dofus",
            Phase::Listening if s.traffic => "Dofus est entendu",
            Phase::Listening => "rien ne vient de Dofus",
        };
        // Ni combien d'objets, ni combien de kamas : ce texte se confie à quelqu'un d'autre.
        format!("{phase}, stock {}, {} prix moyens{}", if s.stock > 0 { "reçu" } else { "pas reçu" }, s.averages, s.error.as_ref().map(|e| format!(", {e}")).unwrap_or_default())
    }
    /// Le jeu est écouté et compris : les offres d'un objet choisi vont arriver.
    pub fn hears(&self) -> bool {
        let status = lock(&self.status);
        status.phase == Phase::Listening && status.traffic && !status.lost
    }
    /// Ventes de ce compte dans l'HDV ouvert, à jour de chaque changement confirmé par le jeu.
    pub fn sales(&self, account: &str) -> Vec<Mine> {
        self.known_sales(account).unwrap_or_default()
    }
    /// `None` : liste pas reçue, ou perdue avec un morceau du trafic.
    pub fn known_sales(&self, account: &str) -> Option<Vec<Mine>> {
        lock(&self.heard).sales.of(account)
    }
    /// Combien ce personnage a de cet objet, si les jets de chacun sont connus.
    pub fn holds(&self, account: &str, item: ItemId) -> Option<u64> {
        let known = lock(&self.heard).bags.knows(account, item);
        known.then(|| lock(&self.stocks).count(account, item))
    }
    /// Où trouver un objet. Vide sans l'écoute réseau.
    pub fn places(&self, item: ItemId) -> Vec<Place> {
        lock(&self.stocks).places(item)
    }
    /// Ce que possède chaque personnage.
    pub fn stocks(&self) -> MutexGuard<'_, Stocks> {
        lock(&self.stocks)
    }
    /// Le stock vient du jeu, tous comptes réunis : la fiche lue à l'écran n'en montre qu'un.
    /// Sans écoute, ou quand elle ne comprend plus le jeu, il vieillit : l'écran reprend la main.
    pub fn has_stock(&self) -> bool {
        let heard = self.hears();
        lock(&self.stocks).current(heard)
    }
    /// L'écran montre les offres de cet objet, que l'écoute n'a pas reçues. Vrai s'il faut prévenir les fenêtres.
    pub fn missed(&self, item: ItemId) -> bool {
        // Sans paquets, l'écoute attend seulement le jeu : ce n'est pas qu'elle ne le comprend plus.
        let traffic = lock(&self.status).traffic;
        traffic && self.judge(|h| { h.missed.insert(item); })
    }
    /// Note ce qui est compris ou non. Vrai si l'avis change.
    fn judge(&self, note: impl FnOnce(&mut Heard)) -> bool {
        let lost = {
            let mut heard = lock(&self.heard);
            note(&mut heard);
            let lost = heard.deaf || heard.missed.len() >= grasp::MISSED;
            if lost {
                // Ce qui a été reçu avant ne se met plus à jour : la lecture d'écran reprend tout.
                *heard = Heard { deaf: heard.deaf, missed: std::mem::take(&mut heard.missed), ..Heard::default() };
            }
            lost
        };
        std::mem::replace(&mut lock(&self.status).lost, lost) != lost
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
    let names = Arc::default();
    thread::spawn(move || forever(|| {
        let app = handle.state::<Arc<App>>().inner().clone();
        let enabled = || app.settings().panels[&ModuleId::Network].enabled;
        let phase = |phase: Phase, error: Option<String>| {
            let changed = {
                let net = handle.state::<Net>();
                let mut status = lock(&net.status);
                let changed = status.phase != phase || status.error != error;
                (status.phase, status.error) = (phase, error);
                status.traffic &= phase == Phase::Listening;
                status.lost &= phase == Phase::Listening;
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
                    let mut desk = Desk { handle: handle.clone(), app: app.clone(), catalog: Catalog::shared(), talks: HashMap::new(), names: Arc::clone(&names), owners: HashMap::new(), followed: HashSet::new(), market: None };
                    let start = Instant::now();
                    let mut checked = start;
                    loop {
                        match segments.recv_timeout(CHECK) {
                            Ok(segment) => desk.safely(|desk| desk.hear(&segment)),
                            Err(RecvTimeoutError::Timeout) => {}
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                        desk.safely(|desk| desk.late(start.elapsed().as_millis() as u64));
                        // Pas à chaque paquet : ils arrivent par dizaines, et le prix de l'objet cliqué est peut-être dans le suivant.
                        if checked.elapsed() < CHECK {
                            continue;
                        }
                        checked = Instant::now();
                        desk.safely(Desk::moved);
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
    }));
}

/// HDV d'un personnage. Vide si l'un des deux est inconnu : on ne mélange pas les ventes de deux comptes.
fn named_place(account: &str, place: Option<u64>) -> String {
    place.filter(|_| !account.is_empty()).map(|p| format!("{account}|{p:x}")).unwrap_or_default()
}

struct Desk {
    handle: AppHandle,
    app: Arc<App>,
    /// À part de l'atelier : les offres du jeu n'attendent pas une fenêtre qui s'en sert.
    catalog: Arc<Catalog>,
    /// Une conversation par connexion.
    talks: HashMap<u16, Talk>,
    names: Arc<Mutex<Names>>,
    /// Programme de chaque connexion. Le personnage, lui, peut changer en cours de route.
    owners: HashMap<u16, u32>,
    /// HDV dont une liste a été vue depuis le début de l'écoute, sans rien manquer ensuite.
    followed: HashSet<String>,
    market: Option<(u16, BTreeMap<String, u16>)>,
}

impl Desk {
    /// Une erreur n'arrête que cet événement. Ce qui était suivi d'un message à l'autre peut être faux : tout est repris de zéro,
    /// comme quand un morceau du trafic s'est perdu.
    fn safely(&mut self, work: impl FnOnce(&mut Self)) {
        if attempt(|| work(self)).is_none() {
            self.talks.clear();
            self.forget();
        }
    }

    /// Un lot a pu être repris sans qu'on le sache.
    fn forget(&mut self) {
        self.followed.clear();
        let net = self.handle.state::<Net>();
        let mut heard = lock(&net.heard);
        heard.sales.clear();
        heard.bags.clear();
    }

    fn hear(&mut self, segment: &Segment) {
        if segment.start {
            // Nouvelle connexion : peut-être un autre personnage.
            if let Some(name) = self.owners.remove(&segment.local).and_then(|process| self.app.account_of(process)) {
                lock(&self.handle.state::<Net>().heard).buyers.remove(&name);
            }
        }
        let events = self.talks.entry(segment.local).or_insert_with(|| Talk::new(Arc::clone(&self.names))).push(segment, &self.catalog);
        let first = !std::mem::replace(&mut lock(&self.handle.state::<Net>().status).traffic, true);
        self.handle_all(segment.local, events, first);
    }

    /// Le joueur regarde un autre serveur de jeu, ou vient d'en choisir un.
    fn moved(&mut self) {
        let market = self.market();
        if self.market.as_ref() != Some(&market) {
            let first = self.market.replace(market).is_none();
            let net = self.handle.state::<Net>();
            // Le jeu peut être fermé : le stock gardé suit quand même le serveur choisi.
            if first || lock(&net.status).lost || net.stocks().is_empty() {
                return;
            }
            match self.restock() {
                Ok(true) => drop(self.handle.emit("workshop", ())),
                Ok(false) => {}
                Err(e) => self.app.warn(e),
            }
        }
    }

    /// Reprend les connexions où un morceau s'est perdu.
    fn late(&mut self, ms: u64) {
        let ports: Vec<u16> = self.talks.keys().copied().collect();
        for port in ports {
            let Some(talk) = self.talks.get_mut(&port) else { continue };
            let events = talk.late(ms, &self.catalog);
            if talk.lost() {
                self.forget();
            }
            self.handle_all(port, events, false);
        }
        let deaf = match grasp::review(&mut self.talks, ms) {
            Review::Nothing => return,
            Review::Understood => false,
            // Seulement un personnage en jeu : un autre programme peut utiliser le même port.
            Review::Lost(ports) if ports.iter().any(|p| !self.account(*p).is_empty()) => true,
            Review::Lost(_) => return,
        };
        let changed = self.handle.state::<Net>().judge(|h| h.deaf = deaf);
        if changed {
            if deaf {
                // Les kamas ne se comptent plus : ce qui bouge d'ici le retour n'est pas un gain.
                self.handle.state::<Purses>().lock().pause();
            }
            let _ = self.handle.emit("workshop", ());
        }
    }

    fn handle_all(&mut self, port: u16, events: Vec<Event>, first: bool) {
        if events.is_empty() && !first {
            return;
        }
        let account = self.account(port);
        if !account.is_empty() && !events.is_empty() {
            self.handle.state::<Wealth>().heard(now());
            let book = self.handle.state::<Book>();
            let book = book.lock();
            let active = events.iter().any(|e| !matches!(e, Event::Sold { .. }));
            self.handle.state::<Absences>().lock().heard(&account, active, book.all(), now());
        }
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

    /// Marché suivi, et serveur de jeu de chaque personnage.
    fn market(&self) -> (u16, BTreeMap<String, u16>) {
        (self.handle.state::<Shop>().lock().market(), self.handle.state::<Sharing>().homes())
    }

    /// Reporte dans l'atelier le stock des comptes du marché suivi : d'un serveur de jeu à l'autre, rien ne se transporte.
    fn restock(&self) -> Result<bool, String> {
        let net = self.handle.state::<Net>();
        let shop = self.handle.state::<Shop>();
        let near = self.handle.state::<Sharing>().near(shop.lock().market());
        let all = lock(&net.stocks).total(near);
        let mut shop = shop.lock();
        let new = shop.replace_stock(&all);
        lock(&net.status).stock = shop.prefs().stock.len();
        shop.save()?;
        Ok(new)
    }

    fn note(&self, what: &'static str, item: ItemId, quantity: u64, price: u64) {
        let name = self.catalog.item(item).map_or_else(|| "Objet sans recette".into(), |i| i.name.clone());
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
        let known = |id: ItemId| self.catalog.item(id).is_some();
        let tax = || shop.lock().prefs().tax;
        let world = self.handle.state::<Sharing>().home(account);
        let now = now();
        let live = matches!(event, Event::Kamas(_));
        match event {
            Event::Offers { item, offers } => {
                let back = net.judge(|h| h.missed.clear());
                if !known(item) {
                    // Absent du catalogue : ses offres servent quand même au prix copié, et retirent celui d'avant.
                    lock(&net.heard).sheets.offers(account, item, offers, Instant::now());
                    self.handle.state::<Copying>().offers(account, item);
                    return Ok(back);
                }
                let before = {
                    let mut heard = lock(&net.heard);
                    heard.sheets.offers(account, item, offers.clone(), Instant::now());
                    heard.offers.insert(item, now)
                };
                self.handle.state::<Copying>().offers(account, item);
                let new = shop.lock().from(world, true).exact(item, &offers, None, now)?;
                round::looked(&self.handle, account, item);
                if new || before.is_none_or(|at| now - at > 5) {
                    self.note("offers", item, 1, offers.values().flatten().min().copied().unwrap_or(0));
                    let _ = self.handle.emit("seen", item);
                }
                Ok(new || back)
            }
            Event::Stalls { item, stalls } => {
                let (market, usual) = {
                    let mut shop = shop.lock();
                    let shop = shop.from(world, true);
                    (shop.market(), fair::usual(shop, item, now))
                };
                // Un personnage sans serveur choisi n'a pas de marché connu.
                if world == market {
                    let near = self.handle.state::<Sharing>().near(market);
                    // Le même prix sur un autre serveur est celui d'un inconnu.
                    let own = book.lock().open_sales(&near).into_iter().filter(|o| o.0 == item).map(|o| o.1);
                    let mill = self.handle.state::<Mill>();
                    let mut mill = mill.lock();
                    let board = Board::new(&mill, item, &stalls, own, usual, now);
                    self.handle.state::<Stands>().lock().set(market, item, stalls, now);
                    mill.note(market, item, &board, &near, now)?;
                }
                Ok(true)
            }
            Event::Average { item, price } => {
                lock(&net.heard).sheets.average(account, item, price, Instant::now());
                if !known(item) {
                    return Ok(false);
                }
                shop.lock().from(world, true).exact(item, &BTreeMap::new(), Some(price), now)
            }
            Event::Averages(list) => {
                let kept = shop.lock().from(world, false).averages(&list, now)?;
                if kept {
                    lock(&net.status).averages = list.len();
                    crate::watch::averages(&self.handle);
                }
                Ok(kept)
            }
            Event::Stock { bag, bank } => {
                let (first, shift) = {
                    let mut stocks = lock(&net.stocks);
                    (!stocks.known(), stocks.set(account, &bag, &bank, now)?)
                };
                let mut shop = shop.lock();
                if self.handle.state::<Sharing>().near(shop.market())(account) {
                    match shift {
                        Some(shift) => shop.made(|id| shift.get(&id).copied().unwrap_or(0)),
                        // Un personnage inconnu, ou jamais vu, ne dit rien de ce que les autres ont utilisé.
                        None if first && !account.is_empty() => shop.trust(),
                        None => {}
                    }
                }
                drop(shop);
                let new = self.restock()?;
                round::stocked(&self.handle, account);
                Ok(new)
            }
            Event::Gear(gear) => {
                let mill = self.handle.state::<Mill>();
                let mut mill = mill.lock();
                mill.set_worn(account, &gear, now)?;
                mill.set_gear(account, gear)?;
                drop(mill);
                lock(&net.heard).bags.told(account);
                Ok(true)
            }
            Event::Worn(gear) => {
                self.handle.state::<Mill>().lock().set_worn(account, &gear, now)?;
                Ok(true)
            }
            Event::Crushed(list) => {
                // Un coefficient ne vaut que sur son serveur de jeu.
                let market = shop.lock().market();
                let near = self.handle.state::<Sharing>().near(market)(account);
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
                        if near {
                            mill.lock().set_coef_in(world, item, Some(broken.coef), now)?;
                        }
                        // Le coefficient est montré à la place du prix.
                        self.note("crushed", item, broken.runes.iter().map(|r| r.1).sum(), broken.coef.round() as u64);
                    }
                }
                self.restock()?;
                Ok(true)
            }
            Event::Kamas(kamas) | Event::Held(kamas) => {
                let name = if account.is_empty() { "Personnage non suivi" } else { account };
                let new = lock(&net.status).kamas.insert(name.to_string(), kamas) != Some(kamas);
                let purses = self.handle.state::<Purses>();
                let mut purse = purses.lock();
                let told = if live { purse.record(account, kamas, now) } else { purse.held(account, kamas, now) };
                Ok(told? || new)
            }
            Event::Bought { item, quantity, price } => {
                {
                    let mut heard = lock(&net.heard);
                    heard.buyers.insert(account.to_string());
                    heard.bags.joined(account, Some(item));
                }
                self.handle.state::<Purses>().lock().paid(account, price, now)?;
                if !known(item) {
                    return Ok(false);
                }
                lock(&net.stocks).add(account, item, quantity as i64)?;
                self.restock()?;
                round::bought(&self.handle, account, &[(item, quantity)])?;
                book.lock().bought(item, quantity, price, now)?;
                self.note("bought", item, quantity, price);
                Ok(true)
            }
            Event::Listings { list, place, tax: rate } => {
                // La taxe du serveur est donnée par le jeu.
                if rate != tax() {
                    let mut shop = shop.lock();
                    shop.apply(modulofus_core::workshop::Change::Tax(rate));
                    shop.save()?;
                }
                // Fixer un prix relance la durée de la vente : ce qui en reste dit quand il l'a été.
                let sale = |l: &modulofus_core::wire::Listing| {
                    let key = Key { item: l.item, lot: u32::try_from(l.quantity).ok()?, price: l.price };
                    Some(Mine { uid: l.uid, key, since: now - (SALE_LASTS - l.left).max(0) })
                };
                lock(&net.heard).sales.set(account, list.iter().filter_map(sale).collect());
                let place = named_place(account, Some(place));
                // Vrai si rien n'a pu échapper à l'écoute depuis la liste précédente de cet HDV.
                let sure = !self.followed.insert(place.clone());
                let mut book = book.lock();
                book.listings(&list, &place, rate, now, sure)?;
                self.handle.state::<Absences>().lock().settled(account, Some(&place), book.all(), now);
                Ok(true)
            }
            Event::Listed { new, place } => {
                if let Ok(lot) = u32::try_from(new.quantity) {
                    lock(&net.heard).sales.add(account, Mine { uid: new.uid, key: Key { item: new.item, lot, price: new.price }, since: now });
                }
                round::listed(&self.handle, account, new.item, new.quantity);
                lock(&net.stocks).add(account, new.item, -(new.quantity as i64))?;
                self.restock()?;
                let tax = tax();
                self.handle.state::<Purses>().lock().paid(account, fee(new.price, tax), now)?;
                book.lock().listed(&new, &named_place(account, place), tax, now)?;
                self.note("listed", new.item, new.quantity, new.price);
                Ok(true)
            }
            Event::Repriced(list) => {
                let tax = tax();
                for (uid, price) in list {
                    self.handle.state::<Purses>().lock().paid(account, fee(price, tax), now)?;
                    lock(&net.heard).sales.reprice(account, uid, price, now);
                    book.lock().repriced(uid, price, tax, now)?;
                }
                Ok(true)
            }
            Event::Removed(uid) => {
                let back = {
                    let mut heard = lock(&net.heard);
                    let back = heard.sales.take(account, uid);
                    heard.bags.joined(account, back.map(|key| key.item));
                    back
                };
                if let Some(back) = back {
                    lock(&net.stocks).add(account, back.item, i64::from(back.lot))?;
                    self.restock()?;
                }
                book.lock().removed(uid, now)?;
                Ok(true)
            }
            Event::Sold { item, quantity, price } => {
                let sold = {
                    let mut book = book.lock();
                    let sold = book.sold(account, item, quantity, price, now)?;
                    self.handle.state::<Absences>().lock().settled(account, None, book.all(), now);
                    sold
                };
                if sold {
                    self.note("sold", item, quantity, price);
                }
                Ok(sold)
            }
        }
    }
}
