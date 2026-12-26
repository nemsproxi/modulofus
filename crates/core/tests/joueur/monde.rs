//! Le vrai monde, que l'appli ne voit que par ses messages : sacs, banques, lots, autres vendeurs, acheteurs.

use modulofus_core::catalog::{Catalog, ItemId};
use modulofus_core::crush::Own;
use modulofus_core::prices::LOTS;
use modulofus_core::trades::fee;
use modulofus_core::wire::SALE_LASTS;
use std::collections::BTreeMap;
use std::sync::Arc;

pub const DAY: i64 = 86_400;
/// Ressources : nom, prix habituel à l'unité.
const RAW: [(&str, u64); 11] = [
    ("Fer", 42), ("Cuivre", 95), ("Bronze", 140), ("Blé", 18), ("Orge", 60), ("Ortie", 33), ("Bois de Frêne", 25), ("Laine Céleste", 900),
    ("Rune Cha", 3000), ("Rune Vi", 40), ("Cendres Éternelles", 1500),
];
/// Fabrications : nom, prix habituel en pour cent du prix de ses ingrédients.
const MADE: [(&str, u64); 7] = [("Ferrite", 150), ("Aluminite", 135), ("Ébonite", 160), ("Michette", 190), ("Fougasse", 260), ("Slipwaïï", 180), ("La Cape S'loque", 125)];

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 16
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    pub fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
    pub fn pick<T: Copy>(&mut self, list: &[T]) -> Option<T> {
        (!list.is_empty()).then(|| list[self.below(list.len() as u64) as usize])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fate {
    Open,
    Sold,
    /// Repris par le joueur.
    Taken,
    /// Rendu après 28 jours.
    Back,
}

#[derive(Clone, Debug)]
pub struct Lot {
    pub uid: u64,
    pub who: usize,
    pub item: ItemId,
    pub quantity: u64,
    pub price: u64,
    pub ends: i64,
    pub fees: u64,
    pub fate: Fate,
    pub closed: i64,
    /// Le message de sa vente n'est pas encore parti.
    pub untold: bool,
    /// L'appli a manqué un message qui en parlait.
    pub missed: bool,
}

pub struct Hero {
    pub name: &'static str,
    pub account: usize,
    pub world: u16,
    pub bag: BTreeMap<ItemId, u64>,
    pub gear: Vec<Own>,
    pub kamas: u64,
}

#[derive(Default)]
pub struct Bank {
    pub items: BTreeMap<ItemId, u64>,
    pub kamas: u64,
}

pub struct Land {
    pub catalog: Arc<Catalog>,
    pub rng: Rng,
    pub heroes: Vec<Hero>,
    pub banks: Vec<Bank>,
    pub lots: Vec<Lot>,
    /// Le moins cher des autres vendeurs, par serveur, objet et taille de lot.
    rivals: BTreeMap<(u16, ItemId, u32), u64>,
    /// Prix d'une unité ce jour-là, et le nombre de jours qui restent à une flambée ou à une chute.
    level: BTreeMap<(u16, ItemId), (u64, u64, u64)>,
    pub goods: Vec<ItemId>,
    usual: BTreeMap<ItemId, u64>,
    uid: u64,
}

impl Land {
    pub fn new(seed: u64) -> Self {
        let catalog = Catalog::shared();
        let id = |name: &str| catalog.named(name).unwrap_or_else(|| panic!("{name}")).id;
        let mut usual: BTreeMap<ItemId, u64> = RAW.iter().map(|(name, price)| (id(name), *price)).collect();
        for (name, part) in MADE {
            let cost: u64 = catalog.recipe(id(name)).unwrap().ingredients.iter().map(|(i, n)| usual[i] * n).sum();
            usual.insert(id(name), cost * part / 100);
        }
        let hero = |name, account, world| Hero { name, account, world, bag: BTreeMap::new(), gear: Vec::new(), kamas: 400_000 };
        let heroes = vec![hero("Kiwi-Bleu", 0, 295), hero("Prune", 0, 295), hero("Mangue", 1, 295), hero("Olive", 2, 290)];
        let mut land = Self {
            goods: usual.keys().copied().collect(),
            rng: Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            heroes, banks: (0..3).map(|_| Bank::default()).collect(), lots: Vec::new(), rivals: BTreeMap::new(), level: BTreeMap::new(), usual, uid: 1000, catalog,
        };
        for h in 0..land.heroes.len() {
            for item in land.goods.clone() {
                if land.gear(item) {
                    continue;
                }
                let (bag, bank) = (land.rng.below(130), land.rng.below(400));
                *land.heroes[h].bag.entry(item).or_default() += bag;
                let account = land.heroes[h].account;
                *land.banks[account].items.entry(item).or_default() += bank;
            }
            // Le reste de sa banque, qui ne bouge pas.
            let others: Vec<ItemId> = land.catalog.items().skip(300 + h * 7).step_by(11).take(60).map(|i| i.id).filter(|i| !land.goods.contains(i)).collect();
            for item in others {
                let (count, account) = (1 + land.rng.below(300), land.heroes[h].account);
                *land.banks[account].items.entry(item).or_default() += count;
            }
            // Ce qu'il porte.
            for (at, name) in ["Slipwaïï", "La Cape S'loque", "Camaïneux"].into_iter().enumerate() {
                let item = land.catalog.named(name).unwrap().id;
                let own = land.copy(item, true);
                if at < 2 || h == 0 {
                    land.heroes[h].gear.push(own);
                }
            }
        }
        land.market();
        land
    }

    pub fn id(&self, name: &str) -> ItemId {
        self.catalog.named(name).unwrap().id
    }
    pub fn gear(&self, item: ItemId) -> bool {
        self.catalog.item(item).unwrap().equipment
    }
    fn copy(&mut self, item: ItemId, worn: bool) -> Own {
        self.uid += 1;
        let effects = if self.catalog.item(item).unwrap().name == "Slipwaïï" { vec![(123, 11 + self.rng.below(5) as u32), (125, 11 + self.rng.below(5) as u32)] } else { vec![(118, 4 + self.rng.below(3) as u32)] };
        Own { uid: self.uid, item, effects, worn }
    }
    /// HDV où se vend un objet.
    pub fn place(&self, item: ItemId) -> u64 {
        let i = self.catalog.item(item).unwrap();
        if i.equipment { 1 } else if i.kind.starts_with("Rune") { 2 } else if i.kind == "Pain" { 3 } else { 4 }
    }

    // --- Ce que possèdent les personnages ---

    pub fn bag(&self, h: usize, item: ItemId) -> u64 {
        self.heroes[h].bag.get(&item).copied().unwrap_or(0) + self.heroes[h].gear.iter().filter(|o| o.item == item).count() as u64
    }
    pub fn bank(&self, h: usize, item: ItemId) -> u64 {
        self.banks[self.heroes[h].account].items.get(&item).copied().unwrap_or(0)
    }
    pub fn worn(&self, h: usize, item: ItemId) -> u64 {
        self.heroes[h].gear.iter().filter(|o| o.worn && o.item == item).count() as u64
    }
    pub fn near(&self, world: u16) -> Vec<usize> {
        (0..self.heroes.len()).filter(|h| self.heroes[*h].world == world).collect()
    }
    /// Tout ce que ce serveur contient de cet objet, sauf en vente.
    pub fn total(&self, world: u16, item: ItemId) -> u64 {
        let near = self.near(world);
        let mut accounts: Vec<usize> = near.iter().map(|h| self.heroes[*h].account).collect();
        accounts.dedup();
        near.iter().map(|h| self.bag(*h, item)).sum::<u64>() + accounts.iter().map(|a| self.banks[*a].items.get(&item).copied().unwrap_or(0)).sum::<u64>()
    }
    pub fn give(&mut self, h: usize, item: ItemId, count: u64) {
        if self.gear(item) {
            for _ in 0..count {
                let own = self.copy(item, false);
                self.heroes[h].gear.push(own);
            }
        } else {
            *self.heroes[h].bag.entry(item).or_default() += count;
        }
    }
    /// Mis en banque.
    pub fn store(&mut self, h: usize, item: ItemId, count: u64) {
        if !self.gear(item) && self.bag(h, item) >= count {
            *self.heroes[h].bag.get_mut(&item).unwrap() -= count;
            *self.banks[self.heroes[h].account].items.entry(item).or_default() += count;
        }
    }
    /// Le sac d'abord, puis la banque. Jamais ce qui est porté.
    pub fn take(&mut self, h: usize, item: ItemId, mut count: u64) -> bool {
        if self.gear(item) {
            for _ in 0..count {
                let Some(at) = self.heroes[h].gear.iter().position(|o| o.item == item && !o.worn) else { return false };
                self.heroes[h].gear.remove(at);
            }
            return true;
        }
        if self.bag(h, item) + self.bank(h, item) < count {
            return false;
        }
        let account = self.heroes[h].account;
        for side in [&mut self.heroes[h].bag, &mut self.banks[account].items] {
            let had = side.entry(item).or_default();
            let used = count.min(*had);
            *had -= used;
            count -= used;
        }
        true
    }

    // --- HDV ---

    fn lot_price(&self, world: u16, item: ItemId, lot: u32) -> u64 {
        // Un gros lot coûte un peu moins à l'unité.
        let part = [100, 97, 94, 92][LOTS.iter().position(|l| *l == lot).unwrap()];
        (self.level[&(world, item)].0 * u64::from(lot) * part / 100).max(1)
    }
    /// Un jour passe : les prix bougent, les autres vendeurs aussi.
    pub fn market(&mut self) {
        for world in [295, 290] {
            for item in self.goods.clone() {
                let usual = self.usual[&item] * if world == 290 { 160 } else { 100 } / 100;
                let (_, mut part, mut days) = self.level.get(&(world, item)).copied().unwrap_or((0, 100, 0));
                if days == 0 {
                    // De temps en temps, une flambée ou une chute de quelques jours.
                    (part, days) = if self.rng.chance(4) { ([60, 65, 145, 150][self.rng.below(4) as usize], 3 + self.rng.below(4)) } else { (96 + self.rng.below(9), 1) };
                }
                self.level.insert((world, item), ((usual * part / 100).max(1), part, days - 1));
                for lot in LOTS.into_iter().take(if self.gear(item) { 1 } else { 4 }) {
                    let fair = self.lot_price(world, item, lot);
                    let mut price = (fair * (97 + self.rng.below(7)) / 100).max(1);
                    // Passé devant le joueur, le plus souvent de presque rien.
                    if let Some(own) = self.own(world, item, lot).filter(|own| *own <= price && *own * 100 > fair * 80) {
                        if self.rng.chance(50) {
                            price = own - (own * self.rng.below(6) / 100).max(1).min(own - 1);
                        }
                    }
                    if self.rng.chance(4) { self.rivals.remove(&(world, item, lot)) } else { self.rivals.insert((world, item, lot), price) };
                }
            }
        }
    }
    pub fn usual(&self, world: u16, item: ItemId) -> u64 {
        self.usual[&item] * if world == 290 { 160 } else { 100 } / 100
    }
    /// Prix moyen que le jeu donne : il suit de loin.
    pub fn average(&self, world: u16, item: ItemId) -> u64 {
        (self.usual(world, item) * 2 + self.level[&(world, item)].0) / 3
    }
    /// Le moins cher des lots du joueur.
    pub fn own(&self, world: u16, item: ItemId, lot: u32) -> Option<u64> {
        self.lots.iter().filter(|l| l.fate == Fate::Open && self.heroes[l.who].world == world && (l.item, l.quantity) == (item, u64::from(lot))).map(|l| l.price).min()
    }
    pub fn rival(&self, world: u16, item: ItemId, lot: u32) -> Option<u64> {
        self.rivals.get(&(world, item, lot)).copied()
    }
    pub fn offers(&self, world: u16, item: ItemId) -> BTreeMap<u32, Option<u64>> {
        LOTS.into_iter().map(|lot| (lot, self.rival(world, item, lot).into_iter().chain(self.own(world, item, lot)).min())).collect()
    }
    /// Prix payé à un autre vendeur. Le suivant demande un peu plus.
    pub fn buy(&mut self, h: usize, item: ItemId, lot: u32) -> Option<u64> {
        let key = (self.heroes[h].world, item, lot);
        let price = self.rivals.get(&key).copied().filter(|p| *p <= self.heroes[h].kamas)?;
        self.heroes[h].kamas -= price;
        self.rivals.insert(key, price + price.div_ceil(200));
        self.give(h, item, u64::from(lot));
        Some(price)
    }
    pub fn list(&mut self, h: usize, item: ItemId, lot: u32, price: u64, tax: u64, now: i64) -> Option<Lot> {
        let fees = fee(price, tax);
        if self.heroes[h].kamas < fees || !self.take(h, item, u64::from(lot)) {
            return None;
        }
        self.heroes[h].kamas -= fees;
        self.uid += 1;
        let new = Lot { uid: self.uid, who: h, item, quantity: u64::from(lot), price, ends: now + SALE_LASTS, fees, fate: Fate::Open, closed: 0, untold: false, missed: false };
        self.lots.push(new.clone());
        Some(new)
    }
    /// Ventes et retours jusqu'à maintenant. `share` : part d'un jour écoulée, en pour cent.
    pub fn pass(&mut self, from: i64, now: i64) {
        let mut list = std::mem::take(&mut self.lots);
        for lot in list.iter_mut().filter(|l| l.fate == Fate::Open) {
            let world = self.heroes[lot.who].world;
            let rival = self.rival(world, lot.item, lot.quantity as u32).unwrap_or(u64::MAX);
            let daily = if lot.price <= rival { 45 } else if lot.price * 100 <= rival.saturating_mul(106) { 12 } else { 2 };
            let at = from + self.rng.below((now - from).max(1) as u64) as i64;
            if self.rng.below(DAY as u64 * 100) < daily * (now - from) as u64 && at < lot.ends {
                (lot.fate, lot.closed, lot.untold) = (Fate::Sold, at, true);
                self.banks[self.heroes[lot.who].account].kamas += lot.price;
            } else if now >= lot.ends {
                (lot.fate, lot.closed) = (Fate::Back, lot.ends);
                if self.gear(lot.item) {
                    let own = self.copy(lot.item, false);
                    self.heroes[lot.who].gear.push(own);
                } else {
                    *self.banks[self.heroes[lot.who].account].items.entry(lot.item).or_default() += lot.quantity;
                }
            }
        }
        self.lots = list;
    }
}
