//! Fait à chaque message du jeu et à chaque clic les mêmes appels que `src-tauri`, dans le même ordre.

use modulofus_core::away::Away;
use modulofus_core::batch::{batch, Batch};
use modulofus_core::catalog::ItemId;
use modulofus_core::crush::Crusher;
use modulofus_core::demand::Demands;
use modulofus_core::fair::{self, Bags, Board};
use modulofus_core::gather::{gather, Stop};
use modulofus_core::moves::{Move, Moves};
use modulofus_core::prices::World;
use modulofus_core::purse::Purse;
use modulofus_core::relist;
use modulofus_core::round::{Round, Selling};
use modulofus_core::sell::{Key, Mine};
use modulofus_core::shared::Shared;
use modulofus_core::stash::{self, Keep, Row, Stash};
use modulofus_core::stock::{OnSale, Stocks};
use modulofus_core::todo::{rank, Offering, Sources, Step};
use modulofus_core::trades::{fee, Trade, Trades};
use modulofus_core::watch::Watch;
use modulofus_core::wire::{Event, SALE_LASTS};
use modulofus_core::workshop::{Change, IdeaFilter, Workshop};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// Part du prix moyen sous laquelle rien n'est conseillé, en pour cent : la valeur de départ des réglages.
const FLOOR: u64 = 70;

pub struct App {
    dir: PathBuf,
    pub shop: Workshop,
    pub book: Trades,
    pub stocks: Stocks,
    pub away: Away,
    pub mill: Crusher,
    pub purse: Purse,
    pub round: Option<Round>,
    keep: Keep,
    homes: Shared,
    moves: Moves,
    watch: Watch,
    sales: OnSale,
    bags: Bags,
    followed: HashSet<String>,
    market: World,
}

/// Tout ce que les fenêtres montrent au même moment.
pub struct Advice {
    pub steps: Vec<Step>,
    pub batch: Batch,
    pub stash: Stash,
    pub moves: Vec<Move>,
    pub review: Vec<relist::Line>,
    pub stops: Vec<Stop>,
}

impl App {
    pub fn open(dir: &Path, now: i64) -> Self {
        let shop = Workshop::open_at(dir, now).0;
        Self {
            dir: dir.into(),
            market: shop.market(),
            shop,
            book: Trades::open(dir).0,
            stocks: Stocks::open(dir),
            away: Away::open(dir),
            mill: Crusher::open(dir),
            purse: Purse::open(dir, now, 0),
            round: None,
            keep: Keep::default(),
            homes: Shared::open(dir),
            moves: Moves::open(dir),
            watch: Watch::open(dir),
            sales: OnSale::default(),
            bags: Bags::default(),
            followed: HashSet::new(),
        }
    }
    /// Fermée, puis rouverte : seuls les fichiers restent.
    pub fn restart(&mut self, now: i64) {
        *self = Self::open(&self.dir.clone(), now);
    }
    pub fn set_home(&mut self, name: &str, world: World, now: i64) {
        self.homes.set_home(name, world, now).unwrap();
    }

    /// Un morceau du trafic s'est perdu.
    pub fn forget(&mut self) {
        self.followed.clear();
        self.sales.clear();
        self.bags.clear();
    }

    pub fn near(&self) -> impl Fn(&str) -> bool {
        self.homes.near(self.shop.market())
    }
    pub fn here(&self) -> Vec<Trade> {
        let near = self.near();
        self.book.all().iter().filter(|t| near(t.seller())).cloned().collect()
    }

    fn restock(&mut self) {
        let all = self.stocks.total(self.near());
        self.shop.replace_stock(&all);
        self.shop.save().unwrap();
    }

    /// Messages arrivés ensemble sur une connexion.
    pub fn hear(&mut self, who: &str, events: Vec<Event>, now: i64) {
        self.shop.clock(now);
        if !who.is_empty() {
            let active = events.iter().any(|e| !matches!(e, Event::Sold { .. }));
            self.away.heard(who, active, self.book.all(), now);
        }
        for event in events {
            self.apply(who, event, now);
        }
        if self.market != self.shop.market() {
            self.market = self.shop.market();
            self.restock();
        }
    }

    fn apply(&mut self, who: &str, event: Event, now: i64) {
        let world = self.homes.home(who);
        let tax = self.shop.prefs().tax;
        match event {
            Event::Offers { item, offers } => {
                self.shop.from(world, true).exact(item, &offers, None, now).unwrap();
                if let Some(Round::Check(tour)) = &mut self.round {
                    tour.looked(&self.shop, item, world);
                }
            }
            Event::Stalls { item, stalls } => {
                let shop = self.shop.from(world, true);
                let (market, usual) = (shop.market(), fair::usual(shop, item, now));
                if world == market {
                    let near = self.near();
                    let own: Vec<u64> = self.book.open_sales(&near).into_iter().filter(|o| o.0 == item).map(|o| o.1).collect();
                    let board = Board::new(&self.mill, item, &stalls, own, usual, now);
                    self.mill.note(market, item, &board, &near, now).unwrap();
                }
            }
            Event::Average { item, price } => {
                self.shop.from(world, true).exact(item, &BTreeMap::new(), Some(price), now).unwrap();
            }
            Event::Averages(list) => {
                if self.shop.from(world, false).averages(&list, now).unwrap() {
                    let trades = self.here();
                    self.moves.note(&self.shop, &trades, now);
                }
            }
            Event::Stock { bag, bank } => {
                let (first, shift) = (!self.stocks.known(), self.stocks.set(who, &bag, &bank, now).unwrap());
                if self.near()(who) {
                    match shift {
                        Some(shift) => self.shop.made(|id| shift.get(&id).copied().unwrap_or(0)),
                        None if first && !who.is_empty() => self.shop.trust(),
                        None => {}
                    }
                }
                self.restock();
                self.stocked(who, now);
            }
            Event::Gear(gear) => {
                self.mill.set_worn(who, &gear, now).unwrap();
                self.mill.set_gear(who, gear).unwrap();
                self.bags.told(who);
            }
            Event::Worn(gear) => self.mill.set_worn(who, &gear, now).unwrap(),
            Event::Crushed(list) => {
                let near = self.near()(who);
                for broken in list {
                    self.mill.forget(broken.uid).unwrap();
                    for (rune, count) in &broken.runes {
                        self.stocks.add(who, *rune, *count as i64).unwrap();
                    }
                    if let Some(item) = broken.item {
                        self.stocks.add(who, item, -(broken.count as i64)).unwrap();
                        if near {
                            self.mill.set_coef_in(world, item, Some(broken.coef), now).unwrap();
                        }
                    }
                }
                self.restock();
            }
            Event::Kamas(kamas) => drop(self.purse.record(who, kamas, now).unwrap()),
            Event::Held(kamas) => drop(self.purse.held(who, kamas, now).unwrap()),
            Event::Bought { item, quantity, price } => {
                self.bags.joined(who, Some(item));
                self.purse.paid(who, price, now).unwrap();
                self.stocks.add(who, item, quantity as i64).unwrap();
                self.restock();
                if self.near()(who) {
                    if let Some(Round::Buy(tour)) = &mut self.round {
                        tour.bought(&self.shop, item, quantity);
                    }
                }
                self.book.bought(item, quantity, price, now).unwrap();
            }
            Event::Listings { list, place, tax: rate } => {
                if rate != tax {
                    self.shop.apply(Change::Tax(rate));
                    self.shop.save().unwrap();
                }
                let sale = |l: &modulofus_core::wire::Listing| Mine { uid: l.uid, key: Key { item: l.item, lot: l.quantity as u32, price: l.price }, since: now - (SALE_LASTS - l.left).max(0) };
                self.sales.set(who, list.iter().map(sale).collect());
                let place = named(who, Some(place));
                let sure = !self.followed.insert(place.clone());
                self.book.listings(&list, &place, rate, now, sure).unwrap();
                self.away.settled(who, Some(&place), self.book.all(), now);
            }
            Event::Listed { new, place } => {
                self.sales.add(who, Mine { uid: new.uid, key: Key { item: new.item, lot: new.quantity as u32, price: new.price }, since: now });
                if let Some(Round::Sell(tour)) = &mut self.round {
                    tour.listed(who, new.item, new.quantity);
                }
                self.stocks.add(who, new.item, -(new.quantity as i64)).unwrap();
                self.restock();
                self.purse.paid(who, fee(new.price, tax), now).unwrap();
                self.book.listed(&new, &named(who, place), tax, now).unwrap();
            }
            Event::Repriced(list) => {
                for (uid, price) in list {
                    self.purse.paid(who, fee(price, tax), now).unwrap();
                    self.sales.reprice(who, uid, price, now);
                    self.book.repriced(uid, price, tax, now).unwrap();
                }
            }
            Event::Removed(uid) => {
                let back = self.sales.take(who, uid);
                self.bags.joined(who, back.map(|key| key.item));
                if let Some(back) = back {
                    self.stocks.add(who, back.item, i64::from(back.lot)).unwrap();
                    self.restock();
                }
                self.book.removed(uid, now).unwrap();
            }
            Event::Sold { item, quantity, price } => {
                self.book.sold(who, item, quantity, price, now).unwrap();
                self.away.settled(who, None, self.book.all(), now);
            }
        }
    }

    // --- Fenêtres ---

    fn demands(&self, now: i64) -> Demands {
        Demands::read(&self.here(), now)
    }

    pub fn look(&mut self, offering: Option<Offering>, now: i64) -> Advice {
        let (trades, near, market) = (self.here(), self.near(), self.shop.market());
        let demands = Demands::read(&trades, now);
        let review = relist::whole(&self.shop, &trades, FLOOR, now).lines;
        let busy = stash::unsold(&self.shop, &self.mill, &near, offering, now);
        let spare = |item: ItemId| self.shop.prefs().stock.get(&item).copied().unwrap_or(0).saturating_sub(busy.get(&item).copied().unwrap_or(0));
        let moves = self.moves.look(&self.shop, &trades, spare, false, now);
        let ideas = self.shop.ideas(&IdeaFilter { ready: true, ..IdeaFilter::default() }, |item| self.mill.sure(&self.shop, item, now), &demands, now);
        let jets = self.mill.valued(market, &near, now);
        let signals = self.watch.look(&self.shop, &trades, false, now);
        let steps = rank(&self.shop, &Sources { review: &review, trades: &trades, moves: &moves, ideas: &ideas, signals: &signals, offering, jets: &jets }, now);
        let purse = self.purse.view(now, 0).hands.into_iter().filter(|h| near(&h.name)).map(|h| h.kamas / 2).max();
        let batch = batch(&self.shop, &trades, &demands, purse, offering, now);
        let stash = stash::stash(&self.shop, &self.mill, &Keep { offering, ..Keep::default() }, |item| self.stocks.places(item), &near, &demands, now);
        let stops = gather(&self.shop, |item| self.stocks.places(item), &near, now);
        Advice { steps, batch, stash, moves, review, stops }
    }

    fn rows(&self, who: &str, now: i64) -> Vec<Row> {
        if !self.near()(who) {
            return Vec::new();
        }
        let stock = self.stocks.total(|name| name == who);
        stash::sales(&self.shop, &self.mill, &self.keep, who, &stock, &self.near(), &self.demands(now), now)
    }
    /// « Faire les ventes », ou un clic sur « Vends » dans Que faire maintenant.
    pub fn sell(&mut self, last: &str, first: Option<ItemId>, offering: Option<Offering>, now: i64) -> bool {
        self.keep.offering = offering;
        for who in std::iter::once(last.to_string()).chain(self.stocks.names()) {
            let mut tour = Selling::start(&who, self.rows(&who, now), first, &self.shop);
            if tour.who() == who && first.is_none_or(|item| tour.ask(item)) {
                self.round = Some(Round::Sell(tour));
                return true;
            }
        }
        false
    }
    fn stocked(&mut self, who: &str, now: i64) {
        if self.round.as_ref().and_then(Round::who) == Some(who) {
            self.follow(who, now);
        }
    }
    /// Ce personnage est passé devant.
    pub fn follow(&mut self, who: &str, now: i64) {
        let rows = self.rows(who, now);
        if let Some(Round::Sell(tour)) = &mut self.round {
            tour.follow(who, rows, &self.shop);
        }
    }
    /// Étape en cours. `None` : la tournée est finie.
    pub fn leg(&mut self, now: i64) -> Option<modulofus_core::round::Leg> {
        let round = self.round.as_mut()?;
        round.settle(&self.shop, |who, item| self.stocks.count(who, item));
        let leg = round.first(&self.shop, now);
        if leg.is_none() {
            self.round = None;
        }
        leg
    }
}

/// HDV d'un personnage.
pub fn named(who: &str, place: Option<u64>) -> String {
    place.filter(|_| !who.is_empty()).map(|p| format!("{who}|{p:x}")).unwrap_or_default()
}
