//! Un joueur simulé soir après soir : trois personnages sur un serveur, un sur un autre. L'appli ne voit que les messages
//! du jeu, parfois perdus, parfois pendant qu'elle est fermée. Après chaque soirée, ce qu'elle dit est comparé au vrai monde.
//!
//! `cargo test -p modulofus-core --test joueur -- --nocapture`, avec `SOIREES=40 GRAINES=15` pour une longue simulation,
//! `GRAINE=7` pour en revoir une, `RACONTE=1` pour chaque différence et `MESSAGES=3` pour les messages du quatrième jour.
//! Une différence entre parenthèses se compte sans faire échouer l'essai.

mod appli;
mod monde;

use appli::{Advice, App};
use modulofus_core::catalog::ItemId;
use modulofus_core::prices::LOTS;
use modulofus_core::round::{Buying, Checking, Purpose, Round};
use modulofus_core::todo::{Kind, Offering};
use modulofus_core::trades::{fee, State};
use modulofus_core::wire::{Broken, Event, Listing, Stall};
use modulofus_core::workshop::{Change, Outlet};
use monde::{Fate, Land, Lot, DAY};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const START: i64 = 20_000 * DAY + 19 * 3600;
const HERE: u16 = 295;
/// Lots mis en vente au plus en une visite.
const ROOM: usize = 40;

struct Game {
    land: Land,
    app: App,
    now: i64,
    /// Jusqu'où les ventes ont été tirées au sort.
    passed: i64,
    on: bool,
    /// Messages perdus, pour cent.
    loss: u64,
    /// Personnages dont le sac a changé sans que le jeu l'ait dit à l'appli.
    dirty: BTreeSet<usize>,
    /// Dernière action entendue de chaque personnage. `None` : l'appli a manqué quelque chose depuis.
    active: Vec<Option<i64>>,
    /// Vendu pendant son absence, et pas encore lu.
    unread: Vec<Option<u64>>,
    /// Vendu depuis sa dernière action.
    late: Vec<u64>,
    /// Ce qui reste vraiment à fabriquer ou à acheter de sa liste de courses.
    list: BTreeMap<ItemId, u64>,
    /// Dernier coefficient de chaque objet, sur chaque serveur.
    coefs: BTreeMap<(u16, ItemId), f64>,
    /// Son dernier retour.
    back: Vec<i64>,
    offering: Option<Offering>,
    /// HDV ouvert.
    at: Option<(usize, u64)>,
    /// Différences : combien de fois, et la première.
    found: RefCell<BTreeMap<&'static str, (usize, String)>>,
    seed: u64,
    loud: bool,
    _dir: tempfile::TempDir,
}

impl Game {
    fn new(seed: u64, loss: u64) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::open(dir.path(), START);
        let land = Land::new(seed);
        for h in &land.heroes {
            app.set_home(h.name, h.world, START);
        }
        app.shop.apply(Change::JobLevel { job: 24, level: 60 });
        // Trop bas pour les fougasses.
        app.shop.apply(Change::JobLevel { job: 28, level: 10 });
        app.shop.follow(land.id("Bronze"), true);
        app.shop.follow(land.id("Ortie"), true);
        app.shop.save().unwrap();
        let count = land.heroes.len();
        Self { land, app, now: START, passed: START, on: true, loss, dirty: (0..count).collect(), active: vec![None; count], unread: vec![None; count], late: vec![0; count], back: vec![0; count], list: BTreeMap::new(), coefs: BTreeMap::new(), offering: None, at: None, found: RefCell::default(), seed, loud: std::env::var("RACONTE").is_ok(), _dir: dir }
    }

    fn found(&self, what: &'static str, how: String) {
        let how = format!("graine {}, jour {} : {how}", self.seed, (self.now - START) / DAY);
        if self.loud {
            println!("{what} : {how}");
        }
        self.found.borrow_mut().entry(what).or_insert((0, how)).0 += 1;
    }
    fn name(&self, item: ItemId) -> String {
        self.land.catalog.item(item).map_or_else(|| item.to_string(), |i| i.name.clone())
    }

    // --- Messages ---

    /// `lots` : ceux dont parle ce message. Faux si l'appli ne l'a pas entendu.
    fn say(&mut self, h: usize, events: Vec<Event>, lots: &[u64]) -> bool {
        self.now += 2 + self.land.rng.below(9) as i64;
        let lost = self.on && self.land.rng.chance(self.loss);
        if std::env::var("MESSAGES").is_ok_and(|d| d.parse() == Ok((self.now - START) / DAY)) {
            println!("{} {} {} {events:?}", self.now, self.land.heroes[h].name, if !self.on { "FERME" } else if lost { "PERDU" } else { "" });
        }
        if self.on && !lost {
            // Les premières ventes arrivent parfois avant que le personnage soit connu.
            let known = !events.iter().all(|e| matches!(e, Event::Sold { .. })) || !self.land.rng.chance(20);
            let name = if known { self.land.heroes[h].name } else { "" };
            // Une absence : plus d'une demi-heure sans rien faire. Ses ventes comptent depuis sa dernière action.
            let sold: u64 = events.iter().map(|e| if let Event::Sold { price, .. } = e { *price } else { 0 }).sum();
            self.late[h] += sold;
            // Les deux minutes qui suivent son retour comptent encore.
            if sold == 0 || self.now - self.back[h] <= 120 {
                let late = std::mem::take(&mut self.late[h]);
                if self.active[h].is_some_and(|at| self.now - at > 1800) {
                    self.back[h] = self.now;
                }
                if self.now - self.back[h] <= 120 {
                    self.unread[h] = self.unread[h].map(|n| n + late);
                }
                if sold == 0 {
                    self.active[h] = self.active[h].map(|_| self.now);
                }
            }
            self.app.hear(name, events, self.now);
            return true;
        }
        if lost {
            self.app.forget();
        }
        self.dirty.insert(h);
        (self.active[h], self.unread[h]) = (None, None);
        self.land.lots.iter_mut().filter(|l| lots.contains(&l.uid)).for_each(|l| l.missed = true);
        false
    }
    fn kamas(&self, h: usize) -> Event {
        Event::Kamas(self.land.heroes[h].kamas)
    }
    fn tax(&self, h: usize) -> u64 {
        if self.land.heroes[h].world == HERE { 200 } else { 100 }
    }

    /// Le temps passe. Les ventes de `h`, connecté, sont annoncées tout de suite.
    fn pass(&mut self, h: Option<usize>) {
        self.land.pass(self.passed, self.now);
        for lot in self.land.lots.iter().filter(|l| l.fate == Fate::Back && l.closed > self.passed) {
            self.dirty.insert(lot.who);
        }
        self.passed = self.now;
        if let Some(h) = h {
            self.sold(h);
        }
    }
    fn sold(&mut self, h: usize) {
        let new: Vec<Lot> = self.land.lots.iter().filter(|l| l.untold && l.who == h).cloned().collect();
        for lot in new {
            self.land.lots.iter_mut().find(|l| l.uid == lot.uid).unwrap().untold = false;
            self.say(h, vec![Event::Sold { item: lot.item, quantity: lot.quantity, price: lot.price }], &[lot.uid]);
        }
    }

    fn login(&mut self, h: usize) {
        self.sold(h);
        let account = self.land.heroes[h].account;
        self.land.heroes[h].kamas += std::mem::take(&mut self.land.banks[account].kamas);
        self.say(h, vec![self.kamas(h)], &[]);
    }

    /// Ouvre tous ses HDV.
    fn open(&mut self, h: usize) {
        (1..=4).for_each(|place| self.enter(h, place));
    }
    /// Un lot se met en vente, change de prix ou se reprend dans son HDV.
    fn enter(&mut self, h: usize, place: u64) {
        self.at = Some((h, place));
        let held = |items: &BTreeMap<ItemId, u64>| items.iter().filter(|(_, n)| **n > 0).map(|(i, n)| (*i, *n)).collect::<HashMap<_, _>>();
        let hero = &self.land.heroes[h];
        let mut bag = held(&hero.bag);
        hero.gear.iter().for_each(|o| *bag.entry(o.item).or_default() += 1);
        let events = vec![Event::Stock { bag, bank: held(&self.land.banks[hero.account].items) }, Event::Gear(hero.gear.clone()), Event::Held(hero.kamas)];
        if self.say(h, events, &[]) {
            self.dirty.remove(&h);
        }
        let (now, tax) = (self.now, self.tax(h));
        let list = self.land.lots.iter().filter(|l| l.fate == Fate::Open && l.who == h && self.land.place(l.item) == place).map(|l| Listing { uid: l.uid, item: l.item, quantity: l.quantity, price: l.price, left: l.ends - now }).collect();
        self.say(h, vec![Event::Listings { list, place, tax }], &[]);
    }
    fn go(&mut self, h: usize, item: ItemId) {
        let place = self.land.place(item);
        if self.at != Some((h, place)) {
            self.enter(h, place);
        }
    }
    /// Ouvre la fiche d'un objet.
    fn see(&mut self, h: usize, item: ItemId) {
        let world = self.land.heroes[h].world;
        let mut events = vec![Event::Offers { item, offers: self.land.offers(world, item) }];
        if let Some(price) = self.land.rival(world, item, 1).filter(|_| self.land.gear(item)) {
            let mut stall = |part: u64| Stall { price: price * part / 100, effects: vec![(123, 11 + self.land.rng.below(5) as u32), (125, 11 + self.land.rng.below(5) as u32)] };
            events.push(Event::Stalls { item, stalls: vec![stall(100), stall(104), stall(130)] });
        }
        self.say(h, events, &[]);
        if self.land.rng.chance(20) {
            self.say(h, vec![Event::Average { item, price: self.land.average(world, item) }], &[]);
        }
    }

    // --- Gestes ---

    /// Le prix que ModuloFus copie : 1 kama sous le moins cher, ou le même s'il est à lui.
    fn price(&self, h: usize, item: ItemId, lot: u32) -> u64 {
        let world = self.land.heroes[h].world;
        let own = self.land.own(world, item, lot).unwrap_or(u64::MAX);
        match self.land.rival(world, item, lot) {
            Some(rival) if own <= rival => own,
            Some(rival) => (rival - 1).max(1),
            None if own < u64::MAX => own,
            None => self.land.average(world, item) * u64::from(lot),
        }
    }
    fn list(&mut self, h: usize, item: ItemId, lot: u32) -> Option<bool> {
        self.go(h, item);
        let price = self.price(h, item, lot);
        let new = self.land.list(h, item, lot, price, self.tax(h), self.now + 1)?;
        let place = Some(self.land.place(item));
        let listing = Listing { uid: new.uid, item, quantity: new.quantity, price, left: new.ends - self.now };
        let events = vec![Event::Listed { new: listing, place }, self.kamas(h)];
        Some(self.say(h, events, &[new.uid]))
    }
    fn lot(&self, uid: u64) -> Option<ItemId> {
        self.land.lots.iter().find(|l| l.uid == uid && l.fate == Fate::Open).map(|l| l.item)
    }
    fn take_back(&mut self, h: usize, uid: u64) {
        let Some(item) = self.lot(uid) else { return };
        self.go(h, item);
        let Some(lot) = self.land.lots.iter_mut().find(|l| l.uid == uid && l.fate == Fate::Open) else { return };
        (lot.fate, lot.closed) = (Fate::Taken, self.now);
        let (item, quantity) = (lot.item, lot.quantity);
        self.land.give(h, item, quantity);
        self.say(h, vec![Event::Removed(uid)], &[uid]);
    }
    fn reprice(&mut self, h: usize, uid: u64, price: u64) {
        let Some(item) = self.lot(uid) else { return };
        self.go(h, item);
        let (tax, now) = (self.tax(h), self.now + 1);
        let Some(lot) = self.land.lots.iter_mut().find(|l| l.uid == uid && l.fate == Fate::Open) else { return };
        let cost = fee(price, tax);
        (lot.price, lot.ends, lot.fees) = (price, now + modulofus_core::wire::SALE_LASTS, lot.fees + cost);
        self.land.heroes[h].kamas = self.land.heroes[h].kamas.saturating_sub(cost);
        let events = vec![Event::Repriced(vec![(uid, price)]), self.kamas(h)];
        self.say(h, events, &[uid]);
    }
    fn buy(&mut self, h: usize, item: ItemId, lot: u32) -> Option<bool> {
        let price = self.land.buy(h, item, lot)?;
        let offers = self.land.offers(self.land.heroes[h].world, item);
        let events = vec![self.kamas(h), Event::Bought { item, quantity: u64::from(lot), price }, Event::Offers { item, offers }];
        Some(self.say(h, events, &[]))
    }
    /// Rassemble chez `h` de quoi fabriquer, puis fabrique. Le jeu n'en dit rien tant que l'HDV n'est pas rouvert.
    fn craft(&mut self, h: usize, item: ItemId, count: u64) -> bool {
        let parts = self.land.catalog.recipe(item).unwrap().ingredients.clone();
        self.dirty.insert(h);
        for (part, n) in &parts {
            let mut need = (n * count).saturating_sub(self.land.bag(h, *part) + self.land.bank(h, *part));
            for other in self.land.near(self.land.heroes[h].world) {
                let given = need.min(if self.land.heroes[other].account == self.land.heroes[h].account { self.land.bag(other, *part) } else { self.land.bag(other, *part) + self.land.bank(other, *part) });
                if other != h && given > 0 && self.land.take(other, *part, given) {
                    self.land.give(h, *part, given);
                    self.dirty.insert(other);
                    need -= given;
                }
            }
            if need > 0 {
                return false;
            }
        }
        parts.iter().for_each(|(part, n)| assert!(self.land.take(h, *part, n * count)));
        self.land.give(h, item, count);
        if let Some(left) = self.list.get_mut(&item) {
            *left = left.saturating_sub(count);
        }
        true
    }
    fn crush(&mut self, h: usize, item: ItemId) {
        let Some(own) = self.land.heroes[h].gear.iter().find(|o| o.item == item && !o.worn).cloned() else { return };
        self.land.heroes[h].gear.retain(|o| o.uid != own.uid);
        let coef = 20.0 + self.land.rng.below(300) as f64;
        let runes = vec![(self.land.id("Rune Cha"), 1 + coef as u64 / 30)];
        runes.iter().for_each(|(rune, n)| self.land.give(h, *rune, *n));
        if self.say(h, vec![Event::Crushed(vec![Broken { uid: own.uid, item: Some(item), count: 1, coef, runes }])], &[]) {
            self.coefs.insert((self.land.heroes[h].world, item), coef);
        }
    }

    // --- Conseils ---

    /// Ce que la liste de courses et l'offrande du jour vont prendre.
    fn reserved(&self, item: ItemId) -> u64 {
        let basket = &self.app.shop.prefs().basket;
        let used = |(target, n): (&ItemId, &u64)| match self.land.catalog.recipe(*target) {
            Some(r) => r.ingredients.iter().filter(|(i, _)| *i == item).map(|(_, count)| count * n).sum(),
            None => if *target == item { *n } else { 0 },
        };
        basket.iter().map(used).sum::<u64>() + modulofus_core::todo::given(self.offering, item)
    }
    /// La liste demande cet objet : ses ingrédients sont là pour lui.
    fn asked(&self, item: ItemId, part: ItemId) -> u64 {
        let count = self.app.shop.prefs().basket.get(&item).copied().unwrap_or(0);
        self.land.catalog.recipe(item).unwrap().ingredients.iter().filter(|(i, _)| *i == part).map(|(_, n)| n * count).sum()
    }
    /// Ce qui peut se vendre, tous personnages de ce serveur réunis.
    fn spare(&self, item: ItemId) -> u64 {
        let worn: u64 = self.land.near(HERE).iter().map(|h| self.land.worn(*h, item)).sum();
        self.land.total(HERE, item).saturating_sub(worn + self.reserved(item))
    }
    fn able(&self, item: ItemId) -> bool {
        let r = self.land.catalog.recipe(item).unwrap();
        self.app.shop.prefs().job_levels.get(&r.job).is_none_or(|level| *level >= r.level)
    }
    /// Ce que coûtent vraiment ces ingrédients aujourd'hui, à l'unité ou par gros lots.
    fn worth(&self, item: ItemId, count: u64) -> u64 {
        let unit = |lot: u32| self.land.rival(HERE, item, lot).map(|p| p as f64 / f64::from(lot));
        let best = LOTS.into_iter().filter(|l| u64::from(*l) <= count).filter_map(unit).fold(f64::MAX, f64::min);
        (if best < f64::MAX { best } else { self.land.usual(HERE, item) as f64 } * count as f64) as u64
    }
    /// Bénéfice réel d'une fabrication vendue par lots de `lot`.
    fn profit(&self, item: ItemId, count: u64, lot: u32) -> i64 {
        let cost: u64 = self.land.catalog.recipe(item).unwrap().ingredients.iter().map(|(i, n)| self.worth(*i, n * count)).sum();
        let price = self.land.rival(HERE, item, lot).unwrap_or(self.land.usual(HERE, item) * u64::from(lot));
        // Un prix d'hier a pu bouger dans la nuit : ce n'est pas la faute du conseil.
        let today = |i: ItemId| self.app.shop.offers(i).iter().all(|o| self.now - o.at < 6 * 3600);
        if !today(item) || !self.land.catalog.recipe(item).unwrap().ingredients.iter().all(|(i, _)| today(*i)) {
            return 0;
        }
        (self.app.shop.prefs().after_tax(price.saturating_sub(1)) * (count / u64::from(lot))) as i64 - cost as i64
    }

    /// Un ingrédient dont le moins cher est au joueur : le jeu ne dit pas à combien est le vendeur suivant.
    fn own_part(&self, item: ItemId) -> bool {
        let parts = &self.land.catalog.recipe(item).unwrap().ingredients;
        parts.iter().any(|(i, _)| self.app.shop.offers(*i).iter().any(|o| modulofus_core::relist::mine(self.app.book.all(), *i, o)))
    }
    /// Prix connus de l'appli, et les vrais, pour comprendre une perte.
    fn known(&self, item: ItemId) -> String {
        let parts = self.land.catalog.recipe(item).unwrap().ingredients.iter().map(|(i, _)| *i);
        let one = |i: ItemId| {
            let seen: Vec<String> = self.app.shop.offers(i).iter().map(|o| format!("{}×{} il y a {} h", o.lot, o.price, (self.now - o.at) / 3600)).collect();
            format!("{} vu {seen:?} vrai {:?}", self.name(i), LOTS.map(|l| self.land.rival(HERE, i, l).unwrap_or(0)))
        };
        std::iter::once(item).chain(parts).map(one).collect::<Vec<_>>().join(", ")
    }

    fn look(&mut self) -> Option<Advice> {
        if !self.on || self.app.shop.market() != HERE {
            return None;
        }
        let a = self.app.look(self.offering, self.now);
        // Le sac d'un personnage a changé sans qu'il ait rouvert l'HDV : l'appli ne peut pas le savoir.
        if self.land.near(HERE).iter().any(|h| self.dirty.contains(h)) {
            return Some(a);
        }
        for s in &a.steps {
            let id = s.item.id;
            let text = format!("{:?} {} ×{} = {:?}", s.kind, s.item.name, s.count, s.value);
            match s.kind {
                Kind::Sell if s.count > self.spare(id) => self.found("à faire : vendre ce qu'il n'a pas de trop", format!("{text}, {} de trop", self.spare(id))),
                Kind::Craft | Kind::Crush => {
                    let parts = self.land.catalog.recipe(id).unwrap().ingredients.clone();
                    if let Some((part, _)) = parts.iter().find(|(i, n)| n * s.count > self.spare(*i) + self.asked(id, *i)) {
                        self.found("à faire : fabriquer sans avoir de quoi", format!("{text}, {} de trop en {} sur {}, courses {:?}, offrande {:?}", self.spare(*part), self.name(*part), self.land.total(HERE, *part), self.app.shop.prefs().basket, self.offering));
                    }
                    if !self.able(id) {
                        self.found("à faire : fabriquer au-dessus de son niveau", text.clone());
                    }
                    if s.kind == Kind::Craft && self.profit(id, s.count, 1) < 0 {
                        self.found(if self.own_part(id) { "(son propre lot) fabriquer à perte" } else { "à faire : fabriquer à perte" }, format!("{text}, en vrai {}, {}", self.profit(id, s.count, 1), self.known(id)));
                    }
                    let waiting = self.land.total(HERE, id) + self.land.lots.iter().filter(|l| l.fate == Fate::Open && l.item == id && self.land.heroes[l.who].world == HERE).map(|l| l.quantity).sum::<u64>();
                    if waiting >= 10 && s.kind == Kind::Craft {
                        self.found("à faire : fabriquer ce qui attend déjà", format!("{text}, {waiting} en attente"));
                    }
                }
                Kind::Buy => {
                    let unit = self.worth(id, 1000);
                    if unit > self.land.usual(HERE, id) * 1000 * 97 / 100 {
                        self.found("à faire : acheter à perte", format!("{text}, {unit} contre {}", self.land.usual(HERE, id) * 1000));
                    }
                }
                _ => {}
            }
            // Un clic lance la tournée sur cet objet.
            if s.kind == Kind::Sell && !self.app.sell("", Some(id), self.offering, self.now) {
                let craft = a.stash.rows.iter().find(|r| r.item.id == id).and_then(|r| r.craft.as_ref()).map(|c| (&c.name, c.ready, c.profit));
                let held: Vec<(u64, u64)> = self.land.near(HERE).iter().map(|h| (self.land.bag(*h, id), self.land.bank(*h, id))).collect();
                self.found("à faire dit de vendre, la tournée refuse", format!("{text}, {held:?}, réservé {}, mieux {craft:?}", self.reserved(id)));
            }
            self.app.round = None;
        }
        for r in &a.stash.rows {
            if let Some(c) = r.coef.filter(|c| self.coefs.get(&(HERE, r.item.id)) != Some(&c.value)) {
                self.found("mon stock : coefficient d'un autre serveur", format!("{} {}", r.item.name, c.value));
            }
            if r.quantity > self.spare(r.item.id) {
                self.found("mon stock : vendre ce qui est réservé", format!("{:?} {} ×{}, {} de trop", r.outlet, r.item.name, r.quantity, self.spare(r.item.id)));
            }
            if r.craft.as_ref().is_some_and(|c| !self.able(c.id)) {
                self.found("mon stock : garder pour un craft au-dessus de son niveau", format!("{} pour {}", r.item.name, r.craft.as_ref().unwrap().name));
            }
        }
        for m in a.moves.iter().filter(|m| m.up && m.count > self.spare(m.item.id)) {
            self.found("prix qui bougent : vendre ce qui est réservé", format!("{} ×{}, {} de trop", m.item.name, m.count, self.spare(m.item.id)));
        }
        for p in &a.batch.picks {
            let real = self.profit(p.item.id, p.quantity, p.lot);
            if real < 0 {
                self.found(if self.own_part(p.item.id) { "(son propre lot) fournée à perte" } else { "fournée à perte" }, format!("{} ×{} par {}, {} annoncé, {real} en vrai, {}", p.item.name, p.quantity, p.lot, p.profit, self.known(p.item.id)));
            }
            if !self.able(p.item.id) {
                self.found("fournée au-dessus de son niveau", p.item.name.clone());
            }
        }
        for stop in &a.stops {
            for p in &stop.items {
                let h = self.land.heroes.iter().position(|h| h.name == stop.name).unwrap();
                if p.quantity > if stop.bank { self.land.bank(h, p.item.id) } else { self.land.bag(h, p.item.id) } {
                    self.found("rassembler ce qui n'y est pas", format!("{} ×{} chez {}", p.item.name, p.quantity, stop.name));
                }
            }
        }
        let selling = |id: ItemId| a.stash.rows.iter().any(|r| r.item.id == id && r.outlet == Outlet::Sell);
        for s in a.steps.iter().filter(|s| s.kind == Kind::Buy && selling(s.item.id)) {
            self.found("(pour voir) à faire dit d'acheter, mon stock de vendre", s.item.name.clone());
        }
        Some(a)
    }

    // --- Tournées ---

    fn sell_round(&mut self, h: usize, first: Option<ItemId>) {
        let name = self.land.heroes[h].name;
        if !self.app.sell(name, first, self.offering, self.now) {
            return;
        }
        let (mut listed, mut turns) = (0, 0);
        while let Some(leg) = self.app.leg(self.now) {
            turns += 1;
            if turns > 400 {
                self.found("tournée sans fin", format!("vente de {}", leg.item.name));
                break;
            }
            if listed >= ROOM {
                break;
            }
            let who = self.app.round.as_ref().and_then(|r| r.who()).unwrap_or_default().to_string();
            if who != name {
                self.app.follow(name, self.now);
                if self.app.round.as_ref().and_then(|r| r.who()) != Some(name) {
                    break;
                }
                continue;
            }
            let id = leg.item.id;
            let clean = !self.dirty.contains(&h);
            if clean && self.land.heroes[h].world == HERE && self.land.near(HERE).iter().all(|h| !self.dirty.contains(h)) && leg.quantity > self.spare(id) {
                self.found("tournée : vendre ce qui est réservé", format!("{} ×{}, {} de trop", leg.item.name, leg.quantity, self.spare(id)));
            }
            if self.land.rng.chance(6) {
                self.skip();
                continue;
            }
            // Un autre objet au passage, ou un seul lot de celui-ci.
            if self.land.rng.chance(5) {
                let other = self.any(h);
                self.list(h, other, 1);
                listed += 1;
                continue;
            }
            for pile in &leg.lots {
                for _ in 0..pile.count {
                    match self.list(h, id, pile.size) {
                        Some(_) => listed += 1,
                        None if clean && !self.dirty.contains(&h) && self.land.heroes[h].kamas > 100_000 => {
                            self.found("tournée : vendre ce qu'il n'a pas", format!("{} ×{}, {:?}", leg.item.name, leg.quantity, leg.lots));
                        }
                        None => {}
                    }
                }
            }
            if self.app.leg(self.now).is_some_and(|l| l.item.id == id) {
                // Un reste, ou un message perdu.
                self.skip();
            }
        }
        self.app.round = None;
    }
    fn skip(&mut self) {
        if let Some(round) = &mut self.app.round {
            round.skip();
        }
    }
    fn any(&mut self, h: usize) -> ItemId {
        let list: Vec<ItemId> = self.land.goods.iter().copied().filter(|i| self.land.bag(h, *i) > self.land.worn(h, *i)).collect();
        self.land.rng.pick(&list).unwrap_or(312)
    }
    fn buy_round(&mut self, h: usize) {
        self.app.round = Some(Round::Buy(Buying::start(&self.app.shop, self.now)));
        let mut turns = 0;
        while let Some(leg) = self.app.leg(self.now) {
            turns += 1;
            if turns > 400 {
                self.found("tournée sans fin", format!("achat de {}", leg.item.name));
                break;
            }
            let mut done = true;
            for pile in &leg.lots {
                for _ in 0..pile.count {
                    done &= self.buy(h, leg.item.id, pile.size) == Some(true);
                }
            }
            if self.app.leg(self.now).is_some_and(|l| l.item.id == leg.item.id) {
                if done && self.app.shop.market() == HERE {
                    self.found("tournée : tout acheté, et elle n'avance pas", format!("{} ×{}", leg.item.name, leg.quantity));
                }
                self.skip();
            }
        }
    }
    fn check_round(&mut self, h: usize) {
        let items: Vec<ItemId> = self.app.shop.review(&[], self.now).iter().map(|r| r.item.id).collect();
        self.app.round = Some(Round::Check(Checking::start(&self.app.shop, &items, self.now)));
        let mut turns = 0;
        while let Some(leg) = self.app.leg(self.now) {
            assert_eq!(self.app.round.as_ref().unwrap().purpose(), Purpose::Check);
            turns += 1;
            if turns > 100 {
                self.found("tournée sans fin", format!("prix de {}", leg.item.name));
                break;
            }
            self.see(h, leg.item.id);
            if self.app.leg(self.now).is_some_and(|l| l.item.id == leg.item.id) {
                self.skip();
            }
        }
    }

    /// Fait ce que dit « Que faire maintenant ».
    fn todo(&mut self, h: usize) {
        for _ in 0..3 {
            let Some(advice) = self.look() else { return };
            let Some(step) = advice.steps.first() else { return };
            let id = step.item.id;
            match step.kind {
                Kind::Sell => self.sell_round(h, Some(id)),
                Kind::Craft | Kind::Crush => {
                    if !self.craft(h, id, step.count) {
                        return;
                    }
                    self.open(h);
                    for _ in 0..step.count.min(3) {
                        match step.kind {
                            Kind::Crush => self.crush(h, id),
                            _ => { self.list(h, id, 1); }
                        }
                    }
                }
                Kind::Buy => {
                    let lot = advice.moves.iter().find(|m| m.item.id == id).map_or(100, |m| m.lot.max(1));
                    self.buy(h, id, lot);
                }
                Kind::Behind | Kind::Back => {
                    let mine: Vec<Lot> = self.land.lots.iter().filter(|l| l.who == h && l.fate == Fate::Open).cloned().collect();
                    for lot in mine {
                        let same = |l: &&modulofus_core::relist::Line| (l.item.id, l.lot, l.price) == (lot.item, lot.quantity, lot.price);
                        let Some(line) = advice.review.iter().find(same) else { continue };
                        if step.kind == Kind::Back && lot.ends - self.now < 2 * DAY {
                            self.take_back(h, lot.uid);
                            self.list(h, lot.item, lot.quantity as u32);
                        } else if let Some(put) = line.put.filter(|_| step.kind == Kind::Behind) {
                            self.reprice(h, lot.uid, put);
                        }
                    }
                }
                Kind::Almanax => self.offer(h),
            }
            self.open(h);
        }
    }
    fn offer(&mut self, h: usize) {
        let Some(o) = &mut self.offering else { return };
        if self.land.take(h, o.item, o.quantity) {
            self.land.heroes[h].kamas += o.reward;
            o.heads -= 1;
            if o.heads == 0 {
                self.offering = None;
            }
            self.dirty.insert(h);
            self.say(h, vec![self.kamas(h)], &[]);
        }
    }
    fn want(&mut self, item: ItemId, count: u64) {
        let count = self.app.shop.prefs().basket.get(&item).copied().unwrap_or(0) + count;
        self.app.shop.set_basket(item, count);
        self.app.shop.save().unwrap();
        self.list.insert(item, count);
    }
    /// La fournée du jour, des courses à la vente.
    fn make(&mut self, h: usize) {
        let Some(advice) = self.look() else { return };
        let picks: Vec<(ItemId, u64)> = advice.batch.picks.iter().map(|p| (p.item.id, p.quantity)).collect();
        if picks.is_empty() {
            return;
        }
        for (item, count) in &picks {
            self.want(*item, *count);
        }
        self.look();
        self.buy_round(h);
        self.look();
        // Parfois remis à plus tard : la liste reste.
        if self.land.rng.chance(30) {
            return;
        }
        for (item, count) in picks {
            // Parfois une partie seulement.
            let part = if count > 1 && self.land.rng.chance(25) { count / 2 } else { count };
            self.craft(h, item, part);
        }
        // « J'ai tout fabriqué ».
        if self.land.rng.chance(30) && self.list.values().all(|left| *left == 0) {
            self.app.shop.apply(Change::Made);
            self.app.shop.save().unwrap();
        }
        self.open(h);
        // Passé à un autre pour qu'il le vende.
        if self.land.rng.chance(30) {
            let near = self.land.near(HERE);
            if let (Some(to), Some(item)) = (self.land.rng.pick(&near).filter(|to| *to != h), Some(self.any(h))) {
                if self.land.take(h, item, 1) {
                    self.land.give(to, item, 1);
                    self.dirty.extend([h, to]);
                }
            }
        }
        self.sell_round(h, None);
    }

    // --- Soirées ---

    fn evening(&mut self, day: i64) {
        self.now = START + day * DAY + self.land.rng.below(7200) as i64;
        self.land.market();
        self.pass(None);
        if !self.on && self.land.rng.chance(70) {
            self.start();
        } else if self.on && self.loss > 0 && self.land.rng.chance(12) {
            self.on = false;
        }
        let near = self.land.near(HERE).len() as u64;
        self.offering = (day % 3 == 0).then(|| {
            let item = self.land.id(["Ortie", "Fer", "Cuivre", "Blé"][(day / 3 % 4) as usize]);
            let quantity = 10 + self.land.rng.below(40);
            Offering { item, quantity, reward: self.land.usual(HERE, item) * quantity * 13 / 10, heads: near }
        });
        if self.land.rng.chance(10) {
            // Une ressource demandée telle quelle.
            let item = self.land.id("Cuivre");
            let count = 50 + self.land.rng.below(200);
            self.want(item, count);
        } else if self.land.rng.chance(20) {
            self.app.shop.apply(Change::ClearBasket);
            self.app.shop.save().unwrap();
            self.list.clear();
        }
        let all = day % 7 == 0;
        let mut crew: Vec<usize> = (0..self.land.heroes.len()).filter(|_| all || self.land.rng.chance(60)).collect();
        let turn = (self.land.rng.below(4) as usize).min(crew.len());
        crew.rotate_left(turn);
        for h in crew.clone() {
            self.play(h);
        }
        if self.on {
            self.audit(&crew);
        }
    }
    fn start(&mut self) {
        self.app.restart(self.now);
        self.on = true;
        // L'heure de la dernière action n'est écrite que toutes les cinq minutes : une demi-heure d'absence l'est à peu près.
        self.unread.fill(None);
    }

    /// Ce qu'il fait loin de l'HDV : le jeu n'en dit rien à l'appli.
    fn life(&mut self, h: usize) {
        for _ in 0..self.land.rng.below(4) {
            let (item, count) = (self.any(h), 1 + self.land.rng.below(30));
            self.dirty.insert(h);
            match self.land.rng.below(5) {
                // Donné, ou utilisé ailleurs.
                0 => drop(self.land.take(h, item, count.min(self.land.bag(h, item) - self.land.worn(h, item)))),
                // Reçu tout fait.
                1 | 2 => {
                    let made = self.land.rng.pick(&["Ferrite", "Ébonite", "Aluminite", "Michette", "Slipwaïï"]).unwrap();
                    self.land.give(h, self.land.id(made), count.min(5));
                }
                3 => self.land.store(h, item, count),
                _ => {
                    let near = self.land.near(self.land.heroes[h].world);
                    if let Some(to) = self.land.rng.pick(&near).filter(|to| *to != h && self.land.bag(h, item) >= count + self.land.worn(h, item)) {
                        self.land.take(h, item, count);
                        self.land.give(to, item, count);
                        self.dirty.insert(to);
                    }
                }
            }
        }
    }
    fn play(&mut self, h: usize) {
        self.pass(None);
        self.life(h);
        self.login(h);
        self.open(h);
        let world = self.land.heroes[h].world;
        let list: Vec<(ItemId, u64)> = self.land.goods.iter().map(|i| (*i, self.land.average(world, *i))).collect();
        for item in self.land.goods.clone() {
            if self.land.rng.chance(60) {
                self.see(h, item);
            }
        }
        self.say(h, vec![Event::Averages(list)], &[]);
        match self.land.rng.below(6) {
            0 | 1 => self.sell_round(h, None),
            2 | 3 => self.todo(h),
            4 if world == HERE => self.make(h),
            _ => self.check_round(h),
        }
        if self.land.rng.chance(15) {
            let item = self.land.id("Slipwaïï");
            self.crush(h, item);
        }
        // À sa façon.
        if self.land.rng.chance(40) {
            let mine: Vec<u64> = self.land.lots.iter().filter(|l| l.who == h && l.fate == Fate::Open).map(|l| l.uid).collect();
            if let Some(uid) = self.land.rng.pick(&mine) {
                self.take_back(h, uid);
            }
            if let Some(uid) = self.land.rng.pick(&mine) {
                let price = self.land.lots.iter().find(|l| l.uid == uid).unwrap().price;
                self.reprice(h, uid, (price * 98 / 100).max(1));
            }
            let item = self.any(h);
            self.list(h, item, 1);
        }
        self.look();
        if self.land.rng.chance(8) && self.on {
            self.start();
        }
        self.pass(Some(h));
    }

    /// Fin de soirée : chacun rouvre ses HDV sans rien perdre, puis tout est comparé.
    fn audit(&mut self, crew: &[usize]) {
        let loss = std::mem::take(&mut self.loss);
        for h in crew {
            self.pass(None);
            self.login(*h);
            self.open(*h);
            self.compare(*h);
            (self.active[*h], self.unread[*h], self.late[*h]) = (Some(self.now), Some(0), 0);
        }
        // Les conseils portent sur le dernier marché regardé.
        if let Some(h) = crew.iter().find(|h| self.land.heroes[**h].world == HERE) {
            self.see(*h, 312);
        }
        if self.land.near(HERE).iter().all(|h| !self.dirty.contains(h)) {
            self.compare_list();
        }
        self.look();
        self.loss = loss;
    }
    fn compare_list(&mut self) {
        for item in std::mem::take(&mut self.list) {
            let (told, name) = (self.app.shop.prefs().basket.get(&item.0).copied().unwrap_or(0), self.name(item.0));
            if told > item.1 {
                self.found("(liste) demande encore ce qui est fabriqué", format!("{name} ×{told} au lieu de {}", item.1));
            } else if told < item.1 {
                self.found("(liste) oublie ce qui reste à fabriquer", format!("{name} ×{told} au lieu de {}", item.1));
            }
        }
        // Le joueur la corrige.
        self.list = self.app.shop.prefs().basket.clone();
    }
    fn compare(&mut self, h: usize) {
        let (name, account, world) = (self.land.heroes[h].name, self.land.heroes[h].account, self.land.heroes[h].world);
        let mates: Vec<usize> = (0..self.land.heroes.len()).filter(|o| self.land.heroes[*o].account == account).collect();
        if mates.iter().all(|m| !self.dirty.contains(m)) {
            for item in self.land.goods.clone() {
                let real = mates.iter().map(|m| self.land.bag(*m, item)).sum::<u64>() + self.land.bank(h, item);
                let told: u64 = mates.iter().map(|m| self.app.stocks.count(self.land.heroes[*m].name, item)).sum();
                if real != told {
                    self.found("stock faux", format!("{} de {name} : {told} au lieu de {real}", self.name(item)));
                }
            }
        }
        let near = self.land.near(world);
        if self.app.shop.market() == world && near.iter().all(|m| !self.dirty.contains(m)) {
            for item in self.land.goods.clone() {
                let (real, told) = (self.land.total(world, item), self.app.shop.prefs().stock.get(&item).copied().unwrap_or(0));
                if real != told {
                    self.found("stock de l'atelier faux", format!("{} : {told} au lieu de {real}, dit par perso {:?}", self.name(item), near.iter().map(|m| self.app.stocks.count(self.land.heroes[*m].name, item)).collect::<Vec<_>>()));
                }
            }
        }
        // Lots, par objet, quantité et prix : deux lots identiques ne se distinguent pas.
        type Tally = BTreeMap<(ItemId, u64, u64), ([usize; 4], u64, bool)>;
        let (mut real, mut told) = (Tally::new(), Tally::new());
        for l in self.land.lots.iter().filter(|l| l.who == h) {
            let line = real.entry((l.item, l.quantity, l.price)).or_default();
            line.0[l.fate as usize] += 1;
            line.1 += l.fees;
        }
        for t in self.app.book.all().iter().filter(|t| t.seller() == name) {
            let line = told.entry((t.item, t.quantity, t.price)).or_default();
            let ended = t.closed_at.zip(t.ends).is_some_and(|(closed, ends)| closed >= ends - 60);
            let fate = match t.state {
                State::Listed => Fate::Open,
                State::Sold => Fate::Sold,
                State::Withdrawn if ended => Fate::Back,
                _ => Fate::Taken,
            };
            line.0[fate as usize] += 1;
            (line.1, line.2) = (line.1 + t.fees, line.2 | t.guessed);
        }
        // Son dernier prix a pu être manqué lui aussi : tous les lots de cette taille sont dans le doute.
        let missed = |key: &(ItemId, u64, u64)| self.land.lots.iter().any(|l| l.who == h && (l.item, l.quantity) == (key.0, key.1) && (l.missed || l.untold));
        for key in real.keys().chain(told.keys()).copied().collect::<BTreeSet<_>>() {
            let (mut r, t) = (real.get(&key).copied().unwrap_or_default(), told.get(&key).copied().unwrap_or_default());
            r.2 = missed(&key);
            let how = format!("{} ×{} à {} de {name} : {:?} taxe {} au lieu de {:?} taxe {}", self.name(key.0), key.1, key.2, t.0, t.1, r.0, r.1);
            if r.0[0] != t.0[0] {
                self.found("lots en vente faux", how);
            } else if !r.2 && r.0 != t.0 && r.0[1] + r.0[3] == t.0[1] + t.0[3] {
                // De deux lots identiques partis entre deux visites, le jeu ne dit pas lequel s'est vendu.
                self.found("(lots identiques) un vendu, un rendu", how);
            } else if !r.2 && r.0 != t.0 {
                self.found("ventes fausses, tout entendu", how);
            } else if !r.2 && r.1 != t.1 {
                self.found("taxes fausses, tout entendu", how);
            } else if t.0[1] > r.0[1] && !t.2 {
                self.found("(message perdu) ventes fausses, sans le dire", how);
            }
        }
        if let Some(told) = self.app.purse.amounts().get(name).map(|k| k.last).filter(|k| *k != self.land.heroes[h].kamas) {
            self.found("kamas faux", format!("{name} : {told} au lieu de {}", self.land.heroes[h].kamas));
        }
        let back = self.app.away.view(self.app.book.all()).into_iter().find(|b| b.name == name);
        if let Some(real) = self.unread[h] {
            let told = back.as_ref().map_or(0, |b| b.earned);
            if real != told {
                self.found("bilan d'absence faux", format!("{name} : {told} au lieu de {real}"));
            }
        }
        if let Some(b) = back {
            self.app.away.read(name, b.until, self.now);
        }
    }
}

fn number(name: &str, usual: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(usual)
}

#[test]
fn des_semaines_de_jeu() {
    let mut all: BTreeMap<&'static str, (usize, String)> = BTreeMap::new();
    let from = number("GRAINE", 1);
    for seed in from..from + number("GRAINES", 2) {
        let mut game = Game::new(seed, if seed % 2 == 0 { 3 } else { 0 });
        for day in 0..number("SOIREES", 7) as i64 {
            game.evening(day);
        }
        if std::env::var("BOURSE").is_ok() {
            let worth = |g: &Game| g.land.heroes.iter().map(|h| h.kamas).sum::<u64>();
            println!("graine {seed} : {} kamas, {} lots, {} ventes", worth(&game), game.land.lots.len(), game.land.lots.iter().filter(|l| l.fate == Fate::Sold).count());
        }
        for (what, (count, how)) in game.found.into_inner() {
            all.entry(what).or_insert((0, how)).0 += count;
        }
    }
    for (what, (count, how)) in &all {
        println!("{count:5} {what}\n      {how}");
    }
    assert!(all.keys().all(|what| what.starts_with('(')), "différences avec le vrai monde");
}
