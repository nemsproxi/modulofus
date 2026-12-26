//! Tournée : une liste d'objets à passer en revue dans l'HDV, pour acheter, pour vendre ou pour revoir un prix. Le nom du prochain est copié, et
//! ce qui est vu dans le jeu fait passer au suivant.

use crate::catalog::ItemId;
use crate::cost;
use crate::prices::{Offer, World, AVERAGE, LOTS};
use crate::screen::ChatTrade;
use crate::stash::Row;
use crate::trades::{State, Trade};
use crate::workshop::{ItemView, Workshop};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

/// Un achat plus ancien était dans le chat avant d'être fait : il est déjà compté.
const FRESH: i64 = 3;

/// Des lots d'une même taille, et le prix d'un seul.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Pile {
    pub size: u32,
    pub count: u64,
    pub price: Option<u64>,
}

/// Une étape : un objet.
#[derive(Clone, Debug, Serialize)]
pub struct Leg {
    pub item: ItemView,
    /// Ce qu'il en reste à prendre, ou à mettre en vente.
    pub quantity: u64,
    /// Les plus gros lots d'abord.
    pub lots: Vec<Pile>,
    pub total: Option<u64>,
    /// D'après un prix moyen, ou le relevé d'un autre joueur.
    pub estimated: bool,
    pub old: bool,
}

/// Découpe en gros lots d'abord, comme le jeu la propose.
pub(crate) fn greedy(mut quantity: u64, gear: bool) -> Vec<(u32, u64)> {
    let mut lots = Vec::new();
    for size in LOTS.into_iter().rev().filter(|size| !gear || *size == 1) {
        let count = quantity / u64::from(size);
        quantity %= u64::from(size);
        if count > 0 {
            lots.push((size, count));
        }
    }
    lots
}

/// Famille d'HDV. Le jeu ne la dit pas : une erreur ne change que l'ordre des étapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum House {
    Gear,
    Creatures,
    Runes,
    Consumables,
    Resources,
}

fn house(item: &ItemView) -> House {
    let kind = item.kind.as_str();
    let starts = |list: &[&str]| list.iter().any(|k| kind.starts_with(k));
    if starts(&["Familier", "Montilier", "Dragodinde", "Muldo", "Volkorne", "Monture"]) {
        House::Creatures
    } else if item.equipment {
        House::Gear
    } else if starts(&["Rune", "Orbe de forgemagie", "Potion de forgemagie"]) {
        House::Runes
    } else if starts(&["Potion", "Pain", "Friandise", "Bière", "Boisson", "Parchemin", "Viande comestible", "Poisson comestible", "Objet utilisable", "Fée d'artifice"]) {
        House::Consumables
    } else {
        House::Resources
    }
}

#[derive(Clone, Debug)]
struct Want {
    item: ItemView,
    /// À posséder à la fin.
    total: u64,
    /// Plus petite quantité vue en stock depuis le départ.
    base: u64,
    /// Achats vus depuis le départ.
    seen: u64,
}

impl Want {
    /// Le stock du jeu et les achats vus arrivent dans un ordre quelconque : le même achat n'est compté qu'une fois.
    fn owned(&self, stock: u64) -> u64 {
        stock.max(self.base + self.seen)
    }
}

fn held(shop: &Workshop, item: ItemId) -> u64 {
    shop.prefs().stock.get(&item).copied().unwrap_or(0)
}

/// Tournée de courses. La liste est celle du départ : un prix qui change en route ne fait pas abandonner l'objet affiché.
#[derive(Clone, Debug)]
pub struct Buying {
    list: Vec<Want>,
    /// Marché du départ. Zéro : pas encore connu.
    market: World,
}

impl Buying {
    /// D'un HDV à l'autre, et dans chacun ce qui demande le moins d'achats d'abord.
    pub fn start(shop: &Workshop, now: i64) -> Self {
        let mut list: Vec<(House, u64, Want)> = Vec::new();
        for line in shop.shopping(now).buy {
            let base = held(shop, line.item.id);
            let lots = if line.cost.lots.is_empty() { greedy(line.quantity, line.item.equipment) } else { line.cost.lots };
            list.push((house(&line.item), lots.iter().map(|l| l.1).sum(), Want { item: line.item, total: base + line.quantity, base, seen: 0 }));
        }
        let mut efforts: BTreeMap<House, u64> = BTreeMap::new();
        for (house, effort, _) in &list {
            *efforts.entry(*house).or_default() += effort;
        }
        list.sort_by(|(ha, a, wa), (hb, b, wb)| (efforts[ha], ha, a, &wa.item.name).cmp(&(efforts[hb], hb, b, &wb.item.name)));
        Self { list: list.into_iter().map(|(.., want)| want).collect(), market: shop.market() }
    }

    /// Le joueur regarde l'HDV d'un autre serveur : son stock là-bas ne dit rien de ces courses.
    fn away(&self, shop: &Workshop) -> bool {
        self.market != 0 && self.market != shop.market()
    }

    /// Un achat vu dans le jeu. Rend la quantité possédée ensuite, si l'objet est dans la tournée.
    pub fn bought(&mut self, shop: &Workshop, item: ItemId, quantity: u64) -> Option<u64> {
        if self.away(shop) {
            return None;
        }
        let want = self.list.iter_mut().find(|w| w.item.id == item)?;
        want.seen += quantity;
        Some(want.owned(held(shop, item)))
    }

    /// Passe l'objet en cours.
    pub fn skip(&mut self) {
        if !self.list.is_empty() {
            self.list.remove(0);
        }
    }

    /// Le joueur préfère commencer par celui-ci.
    pub fn take(&mut self, item: ItemId) {
        if let Some(at) = self.list.iter().position(|w| w.item.id == item) {
            self.list[..=at].rotate_right(1);
        }
    }

    /// Retire ce qui est acheté.
    pub fn settle(&mut self, shop: &Workshop) {
        if self.away(shop) {
            return;
        }
        self.market = shop.market();
        self.list.retain_mut(|w| {
            let stock = held(shop, w.item.id);
            w.base = w.base.min(stock);
            w.owned(stock) < w.total
        });
    }

    pub fn legs(&self, shop: &Workshop, now: i64) -> Vec<Leg> {
        self.list.iter().map(|w| self.leg(shop, w, now)).collect()
    }
    pub fn first(&self, shop: &Workshop, now: i64) -> Option<Leg> {
        self.list.first().map(|w| self.leg(shop, w, now))
    }
    fn leg(&self, shop: &Workshop, want: &Want, now: i64) -> Leg {
        let stock = if self.away(shop) { want.base } else { held(shop, want.item.id) };
        leg(shop, want, want.total.saturating_sub(want.owned(stock)), now)
    }
}

fn leg(shop: &Workshop, want: &Want, quantity: u64, now: i64) -> Leg {
    let (id, gear) = (want.item.id, want.item.equipment);
    let offers: Vec<Offer> = shop.offers(id).into_iter().filter(|o| !gear || o.lot == 1).collect();
    let average = shop.average(id);
    let bought = cost::buy(&offers, quantity);
    let sizes = bought.as_ref().map_or_else(|| greedy(quantity, gear), |p| p.lots.clone());
    let offer = |size: u32| offers.iter().find(|o| o.lot == size);
    let guess = |size: u32| average.map(|a| a.price.saturating_mul(u64::from(size)));
    let used: Vec<&Offer> = if bought.is_some() { sizes.iter().filter_map(|(size, _)| offer(*size)).collect() } else { average.iter().collect() };
    Leg {
        item: want.item.clone(),
        quantity,
        lots: sizes.iter().map(|(size, count)| Pile { size: *size, count: *count, price: offer(*size).map(|o| o.price).or_else(|| guess(*size)) }).collect(),
        total: bought.as_ref().map(|p| p.total).or_else(|| average.map(|a| a.price.saturating_mul(quantity))),
        estimated: bought.is_none() || used.iter().any(|o| o.shared),
        old: used.iter().any(|o| now - o.at > shop.prefs().old_after * 3600),
    }
}

/// Objet à mettre en vente.
#[derive(Clone, Debug)]
struct Sale {
    item: ItemView,
    quantity: u64,
    lots: Vec<(u32, u64)>,
    /// Kamas attendus de tout ce qui reste, taxe déduite.
    value: u64,
    estimated: bool,
    old: bool,
    started: bool,
    /// L'onglet Vente l'a montré.
    seen: bool,
}

impl Sale {
    /// `None` : tout sert à fabriquer mieux.
    fn new(row: Row, shop: &Workshop) -> Option<Self> {
        // Ce qu'un craft faisable vend plus cher n'est pas à vendre.
        let used = row.craft.as_ref().map_or(0, |craft| {
            let ingredients = shop.catalog.recipe(craft.id).map_or(&[][..], |r| &r.ingredients);
            ingredients.iter().filter(|(i, _)| *i == row.item.id).map(|(_, n)| n * craft.ready).sum()
        });
        let planned: u64 = row.lots.iter().map(|(size, n)| u64::from(*size) * n).sum();
        let all = if planned > 0 { planned } else { row.quantity };
        let mut sale = Self { quantity: all, lots: row.lots, value: row.value, estimated: row.estimated, old: row.old, started: false, seen: false, item: row.item };
        if sale.lots.is_empty() {
            sale.lots = greedy(all, sale.item.equipment);
        }
        sale.cap(row.quantity.saturating_sub(used));
        (sale.quantity > 0).then_some(sale)
    }

    /// Il n'en reste que tant.
    fn cap(&mut self, left: u64) {
        if left < self.quantity {
            self.value = (u128::from(self.value) * u128::from(left) / u128::from(self.quantity)) as u64;
            (self.quantity, self.lots) = (left, greedy(left, self.item.equipment));
        }
    }

    fn listed(&mut self, quantity: u64) {
        self.started = true;
        let same = self.lots.iter_mut().find(|(size, _)| u64::from(*size) == quantity);
        let left = self.quantity.saturating_sub(quantity);
        let Some(same) = same else { return self.cap(left) };
        same.1 -= 1;
        self.lots.retain(|(_, n)| *n > 0);
        let lots = std::mem::take(&mut self.lots);
        self.cap(left);
        self.lots = lots;
    }
}

/// Étapes d'une tournée de vente : au-delà, les places manquent.
const MOST: usize = 40;

/// Une lecture ratée ou deux ne veulent pas dire que l'onglet Vente est fermé.
const CLOSED: Duration = Duration::from_secs(3);

/// Tournée de vente : elle suit le personnage devant, et vend ce qu'il a, le plus de valeur d'abord.
#[derive(Clone, Debug)]
pub struct Selling {
    who: String,
    list: Vec<Sale>,
    /// Déjà mis en vente ou passés, par personnage.
    done: BTreeSet<(String, ItemId)>,
    /// L'onglet Vente montrait un objet. Depuis quand il n'en montre plus.
    tab: Option<Option<Instant>>,
    /// Objet pour lequel la tournée a été lancée.
    asked: Option<ItemId>,
}

impl Selling {
    /// `rows` : voir `stash::sales`. Vide : rien à vendre. `first` : objet que le joueur demande à vendre, à passer ensuite à `ask`.
    pub fn start(who: &str, rows: Vec<Row>, first: Option<ItemId>, shop: &Workshop) -> Self {
        let mut tour = Self { who: String::new(), list: Vec::new(), done: BTreeSet::new(), tab: None, asked: first };
        tour.follow(who, rows, shop);
        tour
    }

    /// Le joueur est passé sur ce personnage, ou son stock vient d'arriver. Faux s'il n'a rien à vendre : la tournée reste telle
    /// quelle.
    pub fn follow(&mut self, who: &str, rows: Vec<Row>, shop: &Workshop) -> bool {
        if self.waits() && self.who != who {
            return false;
        }
        let new = rows.into_iter().filter(|r| !self.done.contains(&(who.into(), r.item.id))).filter_map(|r| {
            // Demandé, il se vend, même si un craft en tirerait plus.
            let craft = r.craft.clone().filter(|_| self.asked != Some(r.item.id));
            Sale::new(Row { craft, ..r }, shop)
        });
        let mut list: Vec<Sale> = new.collect();
        list.sort_by_key(|s| std::cmp::Reverse(s.value));
        // L'objet en cours reste devant, déjà en vente ou non.
        if let Some(now) = self.list.first().filter(|_| self.who == who) {
            if let Some(at) = list.iter().position(|s| s.item.id == now.item.id) {
                (list[at].started, list[at].seen) = (now.started, now.seen);
                list[..=at].rotate_right(1);
            }
        }
        list.truncate(MOST);
        if !list.is_empty() {
            (self.who, self.list) = (who.into(), list);
        }
        !self.list.is_empty() && self.who == who
    }

    pub fn who(&self) -> &str {
        &self.who
    }

    /// Un lot mis en vente. À dire avant que le stock ne baisse, sinon il compterait deux fois. Faux si un autre personnage vend.
    pub fn listed(&mut self, who: &str, item: ItemId, quantity: u64) -> bool {
        if who != self.who {
            return false;
        }
        // Un autre objet : il en a fini avec celui d'avant.
        if self.list.first().is_some_and(|s| s.started && s.item.id != item) {
            self.skip();
        }
        if let Some(sale) = self.list.iter_mut().find(|s| s.item.id == item) {
            sale.listed(quantity);
        }
        true
    }

    pub fn skip(&mut self) {
        if !self.list.is_empty() {
            let sale = self.list.remove(0);
            self.done.insert((self.who.clone(), sale.item.id));
        }
    }

    /// Ce que montre l'onglet Vente. S'il se ferme, le reste d'un objet déjà en vente n'intéresse pas le joueur. Un objet qui n'y
    /// a jamais été reconnu attend : rien ne dit que l'onglet est fermé.
    pub fn tab(&mut self, shown: Option<ItemId>, now: Instant) {
        if let Some(item) = shown {
            self.list.iter_mut().filter(|s| s.item.id == item).for_each(|s| s.seen = true);
            self.tab = Some(None);
            return;
        }
        let Some(gone) = &mut self.tab else { return };
        if now.saturating_duration_since(*gone.get_or_insert(now)) < CLOSED {
            return;
        }
        self.tab = None;
        if self.list.first().is_some_and(|s| s.started && s.seen) {
            self.skip();
        }
    }
    /// L'onglet Vente de ce personnage n'est plus regardé : ne plus le voir ne dit pas qu'il est fermé.
    pub fn blind(&mut self) {
        self.tab = None;
    }

    /// Commence par cet objet. Faux si ce personnage n'a pas de quoi le vendre.
    pub fn take(&mut self, item: ItemId) -> bool {
        let at = self.list.iter().position(|s| s.item.id == item);
        if let Some(at) = at {
            self.list[..=at].rotate_right(1);
            self.asked = self.asked.filter(|asked| *asked == item);
        }
        at.is_some()
    }

    /// Commence par cet objet, et reste sur ce personnage tant que l'objet n'est ni vendu ni passé.
    pub fn ask(&mut self, item: ItemId) -> bool {
        let found = self.take(item);
        self.asked = found.then_some(item);
        found
    }
    pub fn waits(&self) -> bool {
        self.asked.is_some_and(|item| self.list.iter().any(|s| s.item.id == item))
    }

    /// `held` : ce que ce personnage a encore.
    fn settle(&mut self, held: impl Fn(&str, ItemId) -> u64) {
        self.list.iter_mut().for_each(|s| s.cap(held(&self.who, s.item.id)));
        // Fini, il ne revient pas.
        self.done.extend(self.list.iter().filter(|s| s.quantity == 0).map(|s| (self.who.clone(), s.item.id)));
        self.list.retain(|s| s.quantity > 0);
    }
}

fn sale(s: &Sale) -> Leg {
    Leg {
        item: s.item.clone(),
        quantity: s.quantity,
        lots: s.lots.iter().map(|(size, count)| Pile { size: *size, count: *count, price: None }).collect(),
        total: Some(s.value),
        estimated: s.estimated,
        old: s.old,
    }
}

/// Tournée de prix : chaque objet est à ouvrir dans l'HDV, un par un. Rien n'est à acheter ni à taper.
#[derive(Clone, Debug)]
pub struct Checking {
    list: Vec<ItemView>,
    /// Marché du départ. Zéro : pas encore connu.
    market: World,
    since: i64,
}

impl Checking {
    /// D'un HDV à l'autre, celui du premier objet d'abord. Dans chacun, l'ordre donné reste.
    pub fn start(shop: &Workshop, items: &[ItemId], now: i64) -> Self {
        let mut list: Vec<ItemView> = Vec::new();
        for item in items.iter().filter_map(|id| shop.view_id(*id)) {
            if !list.iter().any(|i| i.id == item.id) {
                list.push(item);
            }
        }
        list.truncate(MOST);
        let mut order: Vec<House> = Vec::new();
        for item in &list {
            if !order.contains(&house(item)) {
                order.push(house(item));
            }
        }
        list.sort_by_key(|i| order.iter().position(|h| *h == house(i)));
        Self { list, market: shop.market(), since: now }
    }

    fn away(&self, shop: &Workshop) -> bool {
        self.market != 0 && self.market != shop.market()
    }

    /// Le joueur regarde les offres de cet objet. Sans offre, ou au même prix qu'à l'instant, le journal des prix n'en garde rien.
    /// `world` : serveur du personnage qui regarde. Inconnu ou autre que celui du marché, ses prix ne sont pas ceux à revoir.
    pub fn looked(&mut self, shop: &Workshop, item: ItemId, world: World) {
        if !self.away(shop) && world == shop.market() {
            self.list.retain(|i| i.id != item);
        }
    }

    /// Retire ceux dont une offre a été relevée ou tapée depuis le départ.
    fn settle(&mut self, shop: &Workshop) {
        if self.away(shop) {
            return;
        }
        self.market = shop.market();
        self.list.retain(|i| !shop.history(i.id).iter().any(|r| r.lot != AVERAGE && r.at > self.since));
    }

    fn take(&mut self, item: ItemId) {
        if let Some(at) = self.list.iter().position(|i| i.id == item) {
            self.list[..=at].rotate_right(1);
        }
    }

    /// `total` : le dernier prix connu, à l'unité.
    fn leg(&self, shop: &Workshop, item: &ItemView, now: i64) -> Leg {
        let offers = shop.offers(item.id);
        let known = offers.first().copied().or_else(|| shop.average(item.id));
        Leg {
            item: item.clone(),
            quantity: 0,
            lots: Vec::new(),
            total: known.map(|o| o.price.div_ceil(u64::from(o.lot.max(1)))),
            estimated: offers.is_empty() || known.is_some_and(|o| o.shared),
            old: known.is_some_and(|o| now - o.at > shop.prefs().old_after * 3600),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Round {
    Buy(Buying),
    Sell(Selling),
    Check(Checking),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Purpose {
    Buy,
    Sell,
    Check,
}

impl Round {
    pub fn purpose(&self) -> Purpose {
        match self {
            Self::Buy(_) => Purpose::Buy,
            Self::Sell(_) => Purpose::Sell,
            Self::Check(_) => Purpose::Check,
        }
    }
    /// Personnage qui vend.
    pub fn who(&self) -> Option<&str> {
        match self {
            Self::Buy(_) | Self::Check(_) => None,
            Self::Sell(tour) => Some(&tour.who),
        }
    }
    /// Passe l'objet en cours.
    pub fn skip(&mut self) {
        match self {
            Self::Buy(tour) => tour.skip(),
            Self::Sell(tour) => tour.skip(),
            Self::Check(tour) => drop(tour.list.drain(..tour.list.len().min(1))),
        }
    }
    /// Le joueur préfère commencer par celui-ci.
    pub fn take(&mut self, item: ItemId) {
        match self {
            Self::Buy(tour) => tour.take(item),
            Self::Sell(tour) => {
                tour.take(item);
            }
            Self::Check(tour) => tour.take(item),
        }
    }
    /// Retire ce qui est fait. `held` : ce qu'un personnage a d'un objet.
    pub fn settle(&mut self, shop: &Workshop, held: impl Fn(&str, ItemId) -> u64) {
        match self {
            Self::Buy(tour) => tour.settle(shop),
            Self::Sell(tour) => tour.settle(held),
            Self::Check(tour) => tour.settle(shop),
        }
    }
    pub fn legs(&self, shop: &Workshop, now: i64) -> Vec<Leg> {
        match self {
            Self::Buy(tour) => tour.legs(shop, now),
            Self::Sell(tour) => tour.list.iter().map(sale).collect(),
            Self::Check(tour) => tour.list.iter().map(|i| tour.leg(shop, i, now)).collect(),
        }
    }
    pub fn first(&self, shop: &Workshop, now: i64) -> Option<Leg> {
        match self {
            Self::Buy(tour) => tour.first(shop, now),
            Self::Sell(tour) => tour.list.first().map(sale),
            Self::Check(tour) => tour.list.first().map(|i| tour.leg(shop, i, now)),
        }
    }
}

/// Achats que le chat vient d'annoncer. `new` : ce que le journal a ajouté d'après `chat`. `local` : heure du joueur.
pub fn just_bought(new: &[Trade], chat: &[ChatTrade], local: i64) -> Vec<(ItemId, u64)> {
    let age = |c: &ChatTrade| (local.div_euclid(60) - i64::from(c.minute)).rem_euclid(1440);
    let fresh = |t: &&Trade| {
        t.state == State::Bought
            && chat.iter().any(|c| c.bought && (c.item, c.quantity, c.price) == (t.item, t.quantity, t.price) && (age(c) <= FRESH || age(c) >= 1440 - FRESH))
    };
    new.iter().filter(fresh).map(|t| (t.item, t.quantity)).collect()
}

/// Ce que le prix copié fait du presse-papiers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Price {
    /// Objet dont le prix y est.
    pub held: Option<ItemId>,
    /// Objet affiché dans l'onglet Vente : son prix y est, ou va y arriver.
    pub shown: Option<ItemId>,
    /// Prix copiés depuis le lancement.
    pub given: u64,
}

/// Ce que contient le presse-papiers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Board {
    /// Une autre application le tient : à relire.
    Busy,
    /// Une image, des fichiers.
    Other,
    /// Vide quand il n'y a rien du tout.
    Text(String),
}

/// Le temps qu'un prix attendu arrive.
const CALM: Duration = Duration::from_secs(1);

/// Partage le presse-papiers avec le prix copié, qui passe toujours devant.
#[derive(Debug, Default)]
pub struct Clip {
    name: Option<String>,
    /// Prix copiés quand ce nom l'a été.
    given: u64,
    /// Depuis quand aucun prix n'y est, ni attendu.
    free: Option<Instant>,
    asked: bool,
    /// Le prochain nom ne prend pas la place de ce que le joueur a copié.
    shy: bool,
}

impl Clip {
    /// Le joueur vient de le demander : le nom passe devant tout.
    pub fn ask(&mut self) {
        self.asked = true;
    }
    /// Le prochain changement ne vient ni d'un clic ni d'un achat : ce que le joueur a copié reste.
    pub fn shy(&mut self) {
        self.shy = true;
    }

    /// Faut-il copier ce nom maintenant ? `spent` : objet dont il ne reste rien à vendre, son prix ne sert plus. `board` : ce
    /// que contient le presse-papiers, lu seulement si un prix a pris la place du nom.
    pub fn wants(&mut self, name: &str, price: Price, spent: impl Fn(ItemId) -> bool, board: impl FnOnce() -> Board, now: Instant) -> bool {
        if self.asked {
            return true;
        }
        if price.held.into_iter().chain(price.shown).any(|item| !spent(item)) {
            self.free = None;
            return false;
        }
        let free = *self.free.get_or_insert(now);
        if self.name.as_deref() != Some(name) {
            if !self.shy {
                return true;
            }
            let board = board();
            if board == Board::Busy {
                return false;
            }
            self.shy = false;
            if matches!(&board, Board::Text(text) if text.is_empty() || Some(text) == self.name.as_ref()) {
                return true;
            }
            // Ce que le joueur a copié reste jusqu'à l'objet suivant.
            (self.name, self.given) = (Some(name.into()), price.given);
            return false;
        }
        if price.given == self.given {
            return false;
        }
        if price.held.is_some() {
            return true;
        }
        if now.saturating_duration_since(free) < CALM {
            return false;
        }
        match board() {
            // Le prix a été retiré : la place est libre.
            Board::Text(text) if text.is_empty() => true,
            Board::Busy => {
                self.free = Some(now);
                false
            }
            // Le joueur a copié autre chose : à lui de reprendre le nom.
            _ => {
                self.given = price.given;
                false
            }
        }
    }

    pub fn wrote(&mut self, name: &str, given: u64) {
        *self = Self { name: Some(name.into()), given, ..Self::default() };
    }

    /// Fin de la tournée. Rend le nom à retirer, s'il est encore là.
    pub fn end(&mut self) -> Option<String> {
        std::mem::take(self).name
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trades::{TradeChange, Trades};

    const NOW: i64 = 1_000_000;

    struct Bench {
        shop: Workshop,
        dir: tempfile::TempDir,
    }
    fn bench() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        Bench { shop: Workshop::open(dir.path()).0, dir }
    }
    impl Bench {
        /// À acheter, avec les prix de ses lots.
        fn want(&mut self, name: &str, quantity: u64, offers: &[(u32, u64)]) -> ItemId {
            let id = self.shop.catalog.named(name).unwrap().id;
            self.shop.set_basket(id, quantity);
            self.shop.exact(id, &offers.iter().map(|(l, p)| (*l, Some(*p))).collect(), None, NOW).unwrap();
            id
        }
    }
    fn names(b: &Buying, shop: &Workshop) -> Vec<String> {
        b.legs(shop, NOW).into_iter().map(|l| l.item.name).collect()
    }
    fn lots(leg: &Leg) -> Vec<(u32, u64, Option<u64>)> {
        leg.lots.iter().map(|p| (p.size, p.count, p.price)).collect()
    }

    #[test]
    fn un_hdv_apres_l_autre_et_le_plus_court_d_abord() {
        let mut b = bench();
        b.want("Fer", 124, &[(1, 60), (10, 500), (100, 4000)]);
        b.want("Sable Fin", 10, &[(10, 500)]);
        b.want("Rune Fo", 3, &[(1, 90)]);
        // Jamais vu : gros lots d'abord, comme le jeu.
        b.want("Orge", 30, &[]);
        let tour = Buying::start(&b.shop, NOW);
        assert_eq!(names(&tour, &b.shop), ["Rune Fo", "Sable Fin", "Orge", "Fer"]);
        let legs = tour.legs(&b.shop, NOW);
        assert_eq!((lots(&legs[3]), legs[3].total, legs[3].estimated), (vec![(100, 1, Some(4000)), (10, 2, Some(500)), (1, 4, Some(60))], Some(5240), false));
        assert_eq!((lots(&legs[2]), legs[2].total, legs[2].estimated), (vec![(10, 3, None)], None, true));
    }
    #[test]
    fn un_achat_vu_fait_avancer_une_seule_fois() {
        let mut b = bench();
        let iron = b.want("Fer", 120, &[(10, 500), (100, 4000)]);
        let sand = b.want("Sable Fin", 200, &[(100, 500)]);
        b.shop.set_stock(iron, 10);
        let mut tour = Buying::start(&b.shop, NOW);
        assert_eq!(names(&tour, &b.shop), ["Fer", "Sable Fin"]);
        // Le jeu met le stock à jour, puis annonce l'achat.
        b.shop.set_stock(iron, 110);
        tour.settle(&b.shop);
        assert_eq!(tour.bought(&b.shop, iron, 100), Some(110));
        tour.settle(&b.shop);
        assert_eq!(tour.first(&b.shop, NOW).map(|l| (l.quantity, lots(&l))), Some((10, vec![(10, 1, Some(500))])), "le reste seulement");
        // Lu dans le chat, sans stock à jour.
        assert_eq!(tour.bought(&b.shop, iron, 10), Some(120));
        tour.settle(&b.shop);
        assert_eq!(names(&tour, &b.shop), ["Sable Fin"]);
        assert_eq!(tour.bought(&b.shop, iron, 10), None, "déjà fini");
        // Le stock montre qu'il en a déjà assez, même sans achat vu.
        b.shop.set_stock(sand, 500);
        tour.settle(&b.shop);
        assert!(tour.first(&b.shop, NOW).is_none(), "finie toute seule");
    }
    #[test]
    fn l_hdv_d_un_autre_serveur_met_les_courses_en_pause() {
        let mut b = bench();
        // Serveur pas encore connu au départ : le premier vu est le bon.
        let iron = b.want("Fer", 100, &[(100, 4000)]);
        b.want("Sable Fin", 100, &[(100, 500)]);
        let mut tour = Buying::start(&b.shop, NOW);
        b.shop.from(295, true);
        tour.settle(&b.shop);
        b.shop.from(352, true);
        b.shop.replace_stock(&[(iron, 500)].into());
        tour.settle(&b.shop);
        assert_eq!(tour.bought(&b.shop, iron, 100), None, "acheté là-bas");
        assert_eq!(tour.legs(&b.shop, NOW).iter().map(|l| l.quantity).collect::<Vec<_>>(), [100, 100]);
        b.shop.from(295, true);
        b.shop.replace_stock(&Default::default());
        tour.settle(&b.shop);
        assert_eq!(names(&tour, &b.shop), ["Fer", "Sable Fin"]);
        assert_eq!(tour.bought(&b.shop, iron, 100), Some(100));
        tour.settle(&b.shop);
        assert_eq!(names(&tour, &b.shop), ["Sable Fin"]);
    }
    #[test]
    fn passer_et_garder_la_liste_du_depart() {
        let mut b = bench();
        let sub = b.shop.catalog.named("Substrat de Fascine").unwrap().id;
        b.want("Sable Fin", 1, &[(1, 5)]);
        b.shop.set_basket(sub, 1);
        b.shop.apply(crate::workshop::Change::Force { item: sub, way: Some(cost::Force::Buy) });
        let mut tour = Buying::start(&b.shop, NOW);
        assert_eq!(names(&tour, &b.shop), ["Sable Fin", "Substrat de Fascine"]);
        tour.take(sub);
        assert_eq!(names(&tour, &b.shop), ["Substrat de Fascine", "Sable Fin"]);
        tour.take(b.shop.catalog.named("Sable Fin").unwrap().id);
        tour.skip();
        // Le calcul préfère maintenant le fabriquer : la tournée ne change pas d'avis en route.
        b.shop.apply(crate::workshop::Change::Force { item: sub, way: None });
        tour.settle(&b.shop);
        assert_eq!(names(&tour, &b.shop), ["Substrat de Fascine"]);
        tour.skip();
        tour.skip();
        assert!(tour.legs(&b.shop, NOW).is_empty());
    }
    #[test]
    fn prix_moyen_et_vieux_prix_sont_dits() {
        let mut b = bench();
        let iron = b.want("Fer", 30, &[]);
        b.shop.exact(iron, &BTreeMap::new(), Some(60), NOW).unwrap();
        let tour = Buying::start(&b.shop, NOW);
        let leg = tour.first(&b.shop, NOW + 2 * 86_400).unwrap();
        assert_eq!((lots(&leg), leg.total, leg.estimated, leg.old), (vec![(10, 3, Some(600))], Some(1800), true, true));
    }
    #[test]
    fn seuls_les_achats_tout_juste_ecrits_dans_le_chat_comptent() {
        let b = bench();
        let mut book = Trades::open(b.dir.path()).0;
        let chat = |quantity, minute| ChatTrade { item: 312, quantity, price: 500, bought: true, minute };
        // 0 h 01 : une ligne de 23 h 59 vient d'être écrite, celle de 22 h était là avant.
        let (local, now) = (100 * 86_400 + 60, 100 * 86_400);
        let lines = [chat(10, 1439), chat(100, 1320), ChatTrade { bought: false, ..chat(1, 0) }];
        book.apply(TradeChange::Buy { item: 312, quantity: 7, price: 500 }, 0, now).unwrap();
        book.follow_chat(&lines, "Kiwi-Bleu", 0, now, local).unwrap();
        assert_eq!(just_bought(book.all(), &lines, local), [(312, 10)]);
    }

    /// Ce que `stash::sales` rend.
    fn row(b: &Bench, name: &str, quantity: u64, lots: &[(u32, u64)], value: u64) -> Row {
        let item = b.shop.view_id(b.shop.catalog.named(name).unwrap().id).unwrap();
        Row { item, quantity, outlet: crate::workshop::Outlet::Sell, value, lots: lots.to_vec(), estimated: lots.is_empty(), old: false, careful: false, craft: None, coef: None, demand: None, jets: Vec::new(), places: Vec::new() }
    }
    type Step = (String, u64, Vec<(u32, u64)>, u64);
    fn tour(sell: &Selling) -> Vec<Step> {
        sell.list.iter().map(|s| (s.item.name.clone(), s.quantity, s.lots.clone(), s.value)).collect()
    }

    #[test]
    fn vendre_lot_par_lot_puis_passer_au_suivant() {
        let b = bench();
        let rows = vec![row(&b, "Sable Fin", 30, &[], 900), row(&b, "Fer", 124, &[(100, 1), (10, 2), (1, 4)], 12_400)];
        let (iron, sand) = (rows[1].item.id, rows[0].item.id);
        let mut sell = Selling::start("Kiwi-Bleu", rows, None, &b.shop);
        assert_eq!(tour(&sell)[0], ("Fer".into(), 124, vec![(100, 1), (10, 2), (1, 4)], 12_400), "le plus de valeur d'abord");
        assert_eq!(tour(&sell)[1].2, [(10, 3)]);
        assert!(!sell.listed("Prune", iron, 100), "le prix de Prune sert encore");
        assert!(sell.listed("Kiwi-Bleu", iron, 100));
        sell.settle(|_, i| if i == iron { 124 } else { 30 });
        assert_eq!(tour(&sell)[0], ("Fer".into(), 24, vec![(10, 2), (1, 4)], 2400));
        sell.settle(|_, i| if i == iron { 24 } else { 30 });
        assert_eq!(tour(&sell)[0].1, 24, "le même lot ne compte pas deux fois");
        // Il laisse les 24 derniers.
        let mut other = sell.clone();
        other.listed("Kiwi-Bleu", sand, 10);
        assert_eq!(tour(&other), [("Sable Fin".to_string(), 20, vec![(10, 2)], 600)]);
        sell.skip();
        assert_eq!(tour(&sell)[0].0, "Sable Fin");
        sell.settle(|_, _| 0);
        assert!(sell.list.is_empty(), "finie toute seule");
    }
    #[test]
    fn le_reste_n_est_laisse_que_si_l_onglet_vente_se_ferme() {
        let b = bench();
        let iron = b.shop.catalog.named("Fer").unwrap().id;
        let start = Instant::now();
        // Une image par quart de seconde.
        let look = |sell: &mut Selling, from: u64, to: u64, shown: Option<ItemId>| (from * 4..to * 4).for_each(|k| sell.tab(shown, start + Duration::from_millis(250 * k)));
        let new = || Selling::start("Kiwi-Bleu", vec![row(&b, "Fer", 124, &[(100, 1), (10, 2), (1, 4)], 12_400), row(&b, "Sable Fin", 30, &[], 900)], None, &b.shop);
        let left = |sell: &Selling| (tour(sell)[0].0.clone(), tour(sell)[0].1);
        // Objet jamais reconnu, ou prix copié coupé.
        let mut sell = new();
        look(&mut sell, 0, 10, None);
        sell.listed("Kiwi-Bleu", iron, 100);
        look(&mut sell, 10, 60, None);
        assert_eq!(left(&sell), ("Fer".into(), 24), "les autres lots restent à vendre");
        // L'onglet a montré un autre objet, jamais celui-ci.
        look(&mut sell, 60, 61, Some(1));
        look(&mut sell, 61, 80, None);
        assert_eq!(left(&sell), ("Fer".into(), 24));
        // Fermé avant toute vente.
        let mut sell = new();
        look(&mut sell, 0, 5, Some(iron));
        look(&mut sell, 5, 20, None);
        assert_eq!(left(&sell), ("Fer".into(), 124));
        look(&mut sell, 20, 25, Some(iron));
        sell.listed("Kiwi-Bleu", iron, 100);
        look(&mut sell, 25, 27, None);
        assert_eq!(left(&sell), ("Fer".into(), 24), "mal lu un instant");
        look(&mut sell, 27, 28, Some(iron));
        // Un autre personnage passe devant.
        let mut away = sell.clone();
        look(&mut away, 28, 29, None);
        away.blind();
        look(&mut away, 29, 60, None);
        assert_eq!(left(&away), ("Fer".into(), 24));
        look(&mut sell, 28, 33, None);
        assert_eq!(left(&sell), ("Sable Fin".into(), 30), "vu, puis fermé");
    }
    #[test]
    fn la_vente_suit_le_personnage_devant() {
        let b = bench();
        let rows = || vec![row(&b, "Fer", 100, &[(100, 1)], 500), row(&b, "Sable Fin", 10, &[(10, 1)], 90)];
        let mut sell = Selling::start("Kiwi-Bleu", rows(), None, &b.shop);
        sell.skip();
        assert!(!sell.follow("Mangue", Vec::new(), &b.shop));
        assert_eq!((sell.who(), sell.list.len()), ("Kiwi-Bleu", 1), "Mangue n'a rien à vendre");
        assert!(sell.follow("Prune", rows(), &b.shop));
        assert_eq!((sell.who(), sell.list.len()), ("Prune", 2));
        assert!(sell.take(b.shop.catalog.named("Sable Fin").unwrap().id));
        assert_eq!(tour(&sell)[0].0, "Sable Fin", "demandé d'abord");
        assert!(!sell.take(b.shop.catalog.named("Cuivre").unwrap().id), "elle n'en a pas");
        assert!(sell.follow("Kiwi-Bleu", rows(), &b.shop));
        assert_eq!(tour(&sell)[0].0, "Sable Fin", "ce qui a été passé ne revient pas");
    }
    #[test]
    fn un_objet_demande_se_vend_avant_de_suivre_un_autre_personnage() {
        let b = bench();
        let rows = || vec![row(&b, "Fer", 100, &[(100, 1)], 500), row(&b, "Sable Fin", 10, &[(10, 1)], 90)];
        let sand = b.shop.catalog.named("Sable Fin").unwrap().id;
        let ask = || {
            let mut sell = Selling::start("Prune", rows(), None, &b.shop);
            assert!(!sell.ask(b.shop.catalog.named("Cuivre").unwrap().id) && !sell.waits());
            assert!(sell.ask(sand) && sell.waits());
            assert!(!sell.follow("Kiwi-Bleu", rows(), &b.shop), "Prune a l'objet demandé");
            assert!(sell.follow("Prune", rows(), &b.shop), "son stock plus récent compte");
            assert_eq!((sell.who(), tour(&sell)[0].0.as_str()), ("Prune", "Sable Fin"));
            sell
        };
        // Passé, tout mis en vente, ou remplacé par un autre choix : la tournée suit de nouveau.
        for done in [Selling::skip as fn(&mut Selling), |s| { let first = s.list[0].item.id; s.settle(|_, i| if i == first { 0 } else { 100 }) }, |s| { s.take(s.list[1].item.id); }] {
            let mut sell = ask();
            done(&mut sell);
            assert!(!sell.waits() && sell.follow("Kiwi-Bleu", rows(), &b.shop));
        }
    }
    #[test]
    fn un_stock_plus_recent_refait_la_liste_sans_perdre_l_objet_en_cours() {
        let b = bench();
        let iron = b.shop.catalog.named("Fer").unwrap().id;
        let mut sell = Selling::start("Kiwi-Bleu", vec![row(&b, "Orge", 10, &[], 999), row(&b, "Fer", 110, &[(100, 1), (10, 1)], 500)], None, &b.shop);
        sell.skip();
        sell.listed("Kiwi-Bleu", iron, 100);
        // Il en a gagné depuis, et du blé.
        assert!(sell.follow("Kiwi-Bleu", vec![row(&b, "Orge", 10, &[], 999), row(&b, "Blé", 200, &[], 900), row(&b, "Fer", 30, &[], 90)], &b.shop));
        assert_eq!(tour(&sell).iter().map(|s| (s.0.as_str(), s.1)).collect::<Vec<_>>(), [("Fer", 30), ("Blé", 200)], "ce qui a été passé ne revient pas");
        assert!(sell.list[0].started);
        assert!(sell.follow("Kiwi-Bleu", Vec::new(), &b.shop));
        assert_eq!(sell.list.len(), 2, "rien à en dire : la liste reste");
    }
    #[test]
    fn ce_qu_un_craft_vend_mieux_est_garde() {
        let b = bench();
        let recipe = b.shop.catalog.recipe(b.shop.catalog.named("Anneau Ouroboulos").unwrap().id).unwrap();
        let (scale, count) = recipe.ingredients[0];
        let name = &b.shop.catalog.item(scale).unwrap().name;
        let better = |ready| Some(crate::stash::Better { id: recipe.item, name: String::new(), profit: 9, ready, demand: None });
        let whole = count * 2 + 10;
        let sell = Selling::start("Kiwi-Bleu", vec![Row { craft: better(2), ..row(&b, name, whole, &[(1, whole)], whole * 10) }], None, &b.shop);
        assert_eq!(tour(&sell), [(name.clone(), 10, vec![(10, 1)], 100)]);
        let none = Selling::start("Kiwi-Bleu", vec![Row { craft: better(9), ..row(&b, name, count * 9, &[], 100) }], None, &b.shop);
        assert!(none.list.is_empty());
        // Demandé par le joueur, il se vend, même quand le stock arrive ensuite.
        let rows = || vec![Row { craft: better(9), ..row(&b, name, count * 9, &[], 100) }];
        let mut asked = Selling::start("Kiwi-Bleu", rows(), Some(scale), &b.shop);
        assert!(asked.ask(scale) && asked.follow("Kiwi-Bleu", rows(), &b.shop));
        assert_eq!(tour(&asked)[0].1, count * 9);
    }

    /// Presse-papiers et prix copié, comme en jeu.
    struct Desk {
        clip: Clip,
        price: Price,
        text: String,
        /// Autre chose que du texte.
        board: Option<Board>,
        start: Instant,
    }
    impl Desk {
        fn new() -> Self {
            Self { clip: Clip::default(), price: Price::default(), text: String::new(), board: None, start: Instant::now() }
        }
        fn turn(&mut self, name: &str, ms: u64) {
            self.spent(name, ms, &[]);
        }
        fn spent(&mut self, name: &str, ms: u64, spent: &[ItemId]) {
            if self.clip.wants(name, self.price, |i| spent.contains(&i), || self.board.clone().unwrap_or_else(|| Board::Text(self.text.clone())), self.start + Duration::from_millis(ms)) {
                self.clip.wrote(name, self.price.given);
                (self.text, self.board, self.price.held) = (name.into(), None, None);
            }
        }
        fn price(&mut self, item: ItemId, text: &str) {
            self.price = Price { held: Some(item), shown: Some(item), given: self.price.given + 1 };
            self.text = text.into();
        }
    }

    #[test]
    fn le_prix_copie_passe_devant_et_le_nom_revient_apres() {
        let mut d = Desk::new();
        d.turn("Fer", 0);
        assert_eq!(d.text, "Fer");
        d.price(7, "499");
        for ms in [100, 5000] {
            d.turn("Fer", ms);
            assert_eq!(d.text, "499");
        }
        d.turn("Orge", 5100);
        assert_eq!(d.text, "499", "même pour un nouveau nom");
        // Un clic retire le prix, le suivant arrive.
        (d.price.held, d.text) = (None, String::new());
        d.turn("Fer", 5200);
        assert_eq!(d.text, "", "un prix est attendu");
        d.price.shown = None;
        d.turn("Fer", 5300);
        assert_eq!(d.text, "", "peut-être seulement caché");
        d.turn("Fer", 6400);
        assert_eq!(d.text, "Fer");
    }
    #[test]
    fn ce_que_le_joueur_copie_reste() {
        let mut d = Desk::new();
        d.turn("Fer", 0);
        d.text = "Bonjour".into();
        d.turn("Fer", 5000);
        assert_eq!(d.text, "Bonjour");
        d.price(7, "499");
        (d.price.held, d.price.shown, d.text) = (None, None, "Bonjour".into());
        for ms in [5100, 9000, 12_000] {
            d.turn("Fer", ms);
            assert_eq!(d.text, "Bonjour");
        }
        d.turn("Orge", 12_100);
        assert_eq!(d.text, "Orge", "un achat vient d'être vu : c'est le suivant qu'il lui faut");
        assert_eq!(d.clip.end().as_deref(), Some("Orge"));
        assert_eq!(d.clip.end(), None);
    }
    #[test]
    fn changer_de_personnage_n_efface_pas_ce_que_le_joueur_a_copie() {
        let mut d = Desk::new();
        d.turn("Fer", 0);
        d.clip.shy();
        d.turn("Orge", 100);
        assert_eq!(d.text, "Orge");
        d.text = "Bonjour".into();
        d.clip.shy();
        for ms in [200, 5000] {
            d.turn("Blé", ms);
            assert_eq!(d.text, "Bonjour");
        }
        d.turn("Fer", 5100);
        assert_eq!(d.text, "Fer", "une vente vue, elle, donne le suivant");
    }
    #[test]
    fn une_image_copiee_reste_jusqu_a_l_objet_suivant() {
        let mut d = Desk::new();
        d.turn("Fer", 0);
        d.clip.shy();
        d.board = Some(Board::Busy);
        d.turn("Orge", 100);
        assert_eq!(d.text, "Fer", "occupé : repris au prochain pas");
        d.board = Some(Board::Other);
        for ms in [200, 5000] {
            d.turn("Orge", ms);
            assert_eq!(d.board, Some(Board::Other), "l'image du joueur reste");
        }
        d.turn("Blé", 5100);
        assert_eq!((d.text.as_str(), &d.board), ("Blé", &None), "le suivant arrive");
        // Copiée à la place d'un prix, elle reste aussi.
        d.price(7, "499");
        (d.price.held, d.price.shown, d.board) = (None, None, Some(Board::Other));
        for ms in [5200, 9000, 12_000] {
            d.turn("Blé", ms);
        }
        assert_eq!(d.board, Some(Board::Other));
    }
    #[test]
    fn demande_par_le_joueur_ou_prix_qui_ne_sert_plus() {
        let mut d = Desk::new();
        d.price(7, "499");
        d.clip.ask();
        d.turn("Fer", 0);
        assert_eq!(d.text, "Fer", "le bouton passe devant");
        d.price(7, "498");
        d.spent("Fer", 100, &[7]);
        assert_eq!(d.text, "Fer", "tout est en vente : ce prix ne sert plus");
        d.price(8, "12");
        d.spent("Fer", 200, &[7]);
        assert_eq!(d.text, "12");
    }
    #[test]
    fn prix_a_revoir_un_par_un() {
        let mut b = bench();
        let [iron, fo, sand, orge, ga] = ["Fer", "Rune Fo", "Sable Fin", "Orge", "Rune Ga Pa"].map(|n| b.shop.catalog.named(n).unwrap().id);
        b.shop.exact(iron, &[(10, Some(505))].into(), None, NOW - 3 * 86_400).unwrap();
        b.shop.exact(fo, &BTreeMap::new(), Some(90), NOW).unwrap();
        let mut tour = Round::Check(Checking::start(&b.shop, &[iron, fo, sand, iron, orge, ga, 0], NOW));
        let left = |tour: &Round, shop: &Workshop| tour.legs(shop, NOW).into_iter().map(|l| l.item.id).collect::<Vec<_>>();
        let turn = |tour: &mut Round, shop: &Workshop| {
            tour.settle(shop, |_, _| 0);
            left(tour, shop)
        };
        assert_eq!(turn(&mut tour, &b.shop), [iron, sand, orge, fo, ga], "un HDV après l'autre, une seule fois chacun");
        let legs = tour.legs(&b.shop, NOW);
        assert_eq!((legs[0].total, legs[0].old, legs[0].estimated), (Some(51), true, false), "le dernier prix vu, à l'unité");
        assert_eq!((legs[1].total, legs[3].total, legs[3].estimated), (None, Some(90), true));
        // Un prix moyen lu au passage ne dit rien des offres.
        b.shop.exact(iron, &BTreeMap::new(), Some(52), NOW + 5).unwrap();
        assert_eq!(turn(&mut tour, &b.shop)[0], iron);
        b.shop.exact(iron, &[(1, Some(60))].into(), None, NOW + 9).unwrap();
        assert_eq!(turn(&mut tour, &b.shop), [sand, orge, fo, ga], "son prix vient d'arriver");
        // Personne n'en vend : rien n'est noté, mais le joueur a regardé.
        let Round::Check(check) = &mut tour else { unreachable!() };
        check.looked(&b.shop, orge, 0);
        tour.take(ga);
        assert_eq!(turn(&mut tour, &b.shop), [ga, sand, fo]);
        tour.skip();
        assert_eq!(turn(&mut tour, &b.shop), [sand, fo]);
        assert_eq!((tour.purpose(), tour.who()), (Purpose::Check, None));
    }
    #[test]
    fn prix_a_revoir_en_pause_devant_l_hdv_d_un_autre_serveur() {
        let mut b = bench();
        let iron = b.shop.catalog.named("Fer").unwrap().id;
        b.shop.from(295, true);
        let mut tour = Checking::start(&b.shop, &[iron], NOW);
        b.shop.from(296, true).exact(iron, &[(1, Some(60))].into(), None, NOW + 9).unwrap();
        tour.looked(&b.shop, iron, 296);
        tour.settle(&b.shop);
        assert_eq!(tour.list.len(), 1);
        b.shop.from(295, true);
        // Un personnage sans serveur choisi, ou d'un autre serveur, regarde le même objet.
        for world in [0, 296] {
            tour.looked(&b.shop, iron, world);
        }
        assert_eq!(tour.list.len(), 1);
        tour.looked(&b.shop, iron, 295);
        assert!(tour.list.is_empty());
    }
}
