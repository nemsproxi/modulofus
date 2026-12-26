//! « Prix qui bougent » : ce que le joueur possède et qui a nettement monté, à vendre maintenant ; ce qui lui sert souvent et
//! qui a nettement baissé, pour faire le plein. « Nettement » et « d'habitude » sont ceux des objets suivis. Un signal dit
//! d'aller voir, jamais quel prix mettre, et ne vient jamais du relevé d'un autre joueur.

use crate::catalog::ItemId;
use crate::files;
use crate::prices::{Offer, World, AVERAGE, LOTS};
use crate::relist;
use crate::trades::{State, Trade};
use crate::watch::{cheaper, days, habit, CLEARLY, DAY, FRESH, MONTH};
use crate::workshop::{ItemView, Workshop};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const SHOWN: usize = 5;
/// Déjà montré, un signal reste encore ce temps-là dans la liste, puis se tait.
const STAYS: i64 = 12 * 3600;
/// En dessous de tant de kamas en jeu, il ne vaut pas le détour.
const LEAST: u64 = 1000;

/// Prix d'un objet qui a bougé.
#[derive(Clone, Debug, Serialize)]
pub struct Move {
    pub item: ItemView,
    /// Monté : à vendre. Sinon, baissé : à acheter.
    pub up: bool,
    /// Taille du lot. Zéro : prix moyen à l'unité.
    pub lot: u32,
    /// Prix du lot entier, comme `usual`.
    pub price: u64,
    pub usual: u64,
    pub at: i64,
    /// Combien il peut en vendre, ou combien il lui en manque pour un mois.
    pub count: u64,
    /// Ce que l'écart représente sur cette quantité.
    pub stake: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Told {
    up: bool,
    lot: u32,
    price: u64,
    /// Montré pour la première fois.
    #[serde(deserialize_with = "files::moment")]
    at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Memory {
    told: BTreeMap<ItemId, Told>,
    /// Prix moyen de chaque jour, pour les objets du joueur. Le jeu ne donne que celui du moment.
    averages: BTreeMap<ItemId, BTreeMap<i64, u64>>,
}

pub struct Moves {
    worlds: BTreeMap<World, Memory>,
    path: PathBuf,
    writable: bool,
}

/// Prix du moment et prix habituel d'une même taille de lot.
#[derive(Clone, Copy)]
struct Level {
    lot: u32,
    price: u64,
    usual: u64,
    at: i64,
}

impl Level {
    /// `past` : prix des jours d'avant.
    fn new(lot: u32, price: u64, at: i64, past: &BTreeMap<i64, u64>) -> Option<(Self, bool)> {
        let usual = habit(past).filter(|u| *u > 0)?;
        let level = Self { lot, price, usual, at };
        // Un prix qui fait ça souvent ne bouge pas : c'est son habitude. Les derniers jours d'affilée sont le même mouvement.
        let same = |p: &&u64| Self { price: **p, ..level }.moved() == level.moved();
        let new = level.moved().is_some() && past.values().rev().skip_while(same).filter(same).count() < 2;
        Some((level, new))
    }
    /// Vrai : monté d'un tiers. Faux : baissé d'un quart.
    fn moved(&self) -> Option<bool> {
        let part = |a: u64, b: u64| u128::from(a) * 100 <= u128::from(b) * u128::from(CLEARLY);
        if part(self.usual, self.price) {
            Some(true)
        } else {
            part(self.price, self.usual).then_some(false)
        }
    }
    /// Revenu à moins d'un dixième du prix habituel.
    fn calm(&self) -> bool {
        self.price.abs_diff(self.usual).saturating_mul(10) <= self.usual
    }
    fn unit(&self, price: u64) -> u64 {
        price / u64::from(self.lot.max(1))
    }
}

/// Ce que le joueur utilise en un mois : ce qu'il achète régulièrement, et les ingrédients de ce qu'il vend, suit ou prévoit
/// de fabriquer.
fn needs(shop: &Workshop, trades: &[Trade], now: i64) -> BTreeMap<ItemId, u64> {
    let mut needs: BTreeMap<ItemId, u64> = BTreeMap::new();
    let recent = || trades.iter().filter(|t| now - t.at < MONTH);
    let mut bought: BTreeMap<ItemId, (usize, u64)> = BTreeMap::new();
    for t in recent().filter(|t| t.state == State::Bought) {
        let seen = bought.entry(t.item).or_default();
        *seen = (seen.0 + 1, seen.1 + t.quantity);
    }
    needs.extend(bought.iter().filter(|(_, (times, _))| *times > 1).map(|(item, (_, count))| (*item, *count)));
    let mut crafts: BTreeMap<ItemId, u64> = BTreeMap::new();
    for t in recent().filter(|t| t.state != State::Bought) {
        *crafts.entry(t.item).or_default() += t.quantity;
    }
    for (item, count) in &mut crafts {
        // Acheté puis remis en vente, ou d'un métier qu'il n'a pas : il ne l'a pas fabriqué.
        let resold = bought.get(item).map_or(0, |(_, n)| *n);
        let able = shop.catalog.recipe(*item).is_none_or(|r| shop.prefs().job_levels.get(&r.job).is_none_or(|level| *level >= r.level));
        *count = if able { count.saturating_sub(resold) } else { 0 };
    }
    for (item, count) in shop.prefs().followed.iter().map(|i| (*i, 1)).chain(shop.prefs().basket.iter().map(|(i, n)| (*i, *n))) {
        *crafts.entry(item).or_default() += count;
    }
    for (craft, count) in crafts {
        let mut used = BTreeMap::new();
        for (item, n) in shop.catalog.recipe(craft).map_or(&[][..], |r| &r.ingredients) {
            *used.entry(*item).or_insert(0) += n * count;
        }
        for (item, n) in used {
            let known = needs.entry(item).or_default();
            // Acheté pour ce craft : le même besoin ne compte pas deux fois.
            *known = (*known).max(n);
        }
    }
    needs
}

impl Moves {
    /// Abîmé, ce fichier ne coûte que quelques jours d'habitude : rien à dire au joueur.
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("mouvements.json");
        let loaded = files::load(&path, |t| serde_json::from_str(t).map_err(|e| e.to_string()));
        Self { worlds: loaded.value.unwrap_or_default(), path, writable: loaded.writable }
    }

    /// Le jeu vient de donner ses prix moyens : garde ceux des objets du joueur. À appeler une fois par liste reçue.
    pub fn note(&mut self, shop: &Workshop, trades: &[Trade], now: i64) {
        let before = self.worlds.clone();
        let memory = self.worlds.entry(shop.market()).or_default();
        let stock = shop.prefs().stock.iter().map(|(i, n)| (*i, *n));
        for (item, count) in stock.chain(needs(shop, trades, now)) {
            if let Some(a) = shop.average(item).filter(|a| a.price.saturating_mul(count) >= LEAST) {
                memory.averages.entry(item).or_default().insert(a.at.div_euclid(DAY), a.price);
            }
        }
        let oldest = (now - MONTH).div_euclid(DAY);
        memory.averages.retain(|_, days| {
            days.retain(|day, _| *day > oldest);
            !days.is_empty()
        });
        self.save(&before);
    }

    /// Les prix qui ont bougé, le plus de kamas en jeu d'abord. `spare` : combien il en possède sans en avoir besoin. `shown` :
    /// le joueur a la liste sous les yeux.
    pub fn look(&mut self, shop: &Workshop, trades: &[Trade], spare: impl Fn(ItemId) -> u64, shown: bool, now: i64) -> Vec<Move> {
        let before = self.worlds.clone();
        let memory = self.worlds.entry(shop.market()).or_default();
        let mut list: Vec<(Move, bool)> = Vec::new();
        let owned = shop.prefs().stock.keys().map(|i| (*i, true, spare(*i)));
        // Ce qu'il a déjà n'est pas à acheter.
        let short = |id: ItemId, need: u64| need.saturating_sub(shop.prefs().stock.get(&id).copied().unwrap_or(0));
        // Un objet suivi qui baisse fait déjà signe au-dessus.
        let needed = needs(shop, trades, now).into_iter().filter(|(i, _)| !shop.prefs().followed.contains(i)).map(|(i, n)| (i, false, short(i, n)));
        for (id, up, count) in owned.chain(needed).filter(|(.., count)| *count > 0) {
            let past = memory.averages.get(&id);
            let Some((level, new)) = level(shop, trades, id, up, past, now) else { continue };
            if level.calm() {
                // La prochaine fois sera une nouvelle.
                memory.told.remove(&id);
            }
            if !new || level.moved() != Some(up) {
                continue;
            }
            let told = memory.told.get(&id).filter(|t| t.up == up);
            // Un dixième plus loin que la dernière fois.
            let further = |t: &Told| {
                let (now, then) = ((level.lot.max(1), level.price), (t.lot.max(1), t.price));
                if up { cheaper((then.0, then.1.saturating_mul(11)), (now.0, now.1.saturating_mul(10))) } else { cheaper((now.0, now.1.saturating_mul(10)), (then.0, then.1.saturating_mul(9))) }
            };
            let fresh = told.is_none_or(further);
            let stake = level.unit(level.price.abs_diff(level.usual).saturating_mul(count));
            if stake < LEAST || !fresh && told.is_some_and(|t| now - t.at >= STAYS) {
                continue;
            }
            let Some(item) = shop.view_id(id) else { continue };
            list.push((Move { item, up, lot: level.lot, price: level.price, usual: level.usual, at: level.at, count, stake }, fresh));
        }
        list.sort_by(|(a, _), (b, _)| (Reverse(a.stake), &a.item.name).cmp(&(Reverse(b.stake), &b.item.name)));
        list.truncate(SHOWN);
        for (m, _) in list.iter().filter(|(_, fresh)| shown && *fresh) {
            memory.told.insert(m.item.id, Told { up: m.up, lot: m.lot, price: m.price, at: now });
        }
        memory.told.retain(|_, t| now - t.at < MONTH);
        self.save(&before);
        list.into_iter().map(|(m, _)| m).collect()
    }

    fn save(&self, before: &BTreeMap<World, Memory>) {
        if self.writable && self.worlds != *before {
            // Au pire, un signal revient après un redémarrage.
            let _ = files::save(&self.path, &self.worlds);
        }
    }
}

/// Où en est ce prix, et s'il est vraiment nouveau. Une offre vue par ses personnages passe avant le prix moyen.
fn level(shop: &Workshop, trades: &[Trade], id: ItemId, up: bool, averages: Option<&BTreeMap<i64, u64>>, now: i64) -> Option<(Level, bool)> {
    let gear = shop.catalog.item(id)?.equipment;
    // Un équipement qui baisse a surtout de mauvais jets.
    if gear && !up {
        return None;
    }
    let sizes = LOTS.into_iter().rev().filter(|lot| !gear || *lot == 1);
    let average = shop.average(id);
    let recent = if up { shop.prefs().old_after * 3600 } else { FRESH };
    let last = |lot: u32| {
        let own = shop.history(id).iter().rev().find(|r| r.lot == lot)?;
        let offer = Offer { lot, price: own.price?, at: own.at, shared: false };
        (now - own.at < recent && !shop.suspicious(id, lot) && !relist::mine(trades, id, &offer)).then_some(offer)
    };
    let seen: Vec<Offer> = sizes.filter_map(last).collect();
    let judge = |o: &Offer| {
        // Monté, il doit l'être resté toute la journée : le moins cher vient peut-être seulement d'être acheté.
        let today = shop.history(id).iter().filter(|r| r.lot == o.lot && r.at.div_euclid(DAY) == o.at.div_euclid(DAY)).filter_map(|r| r.price).min();
        Level::new(o.lot, if up { today? } else { o.price }, o.at, &days(shop, id, o.lot, o.at))
    };
    if let Some(mut known) = seen.iter().find_map(judge) {
        // Vu seulement pendant une flambée, son prix d'habitude serait trop haut.
        if let Some(a) = average.filter(|a| !up && now - a.at < MONTH) {
            known.0.usual = known.0.usual.min(a.price.saturating_mul(u64::from(known.0.lot)));
        }
        // Seul et hors de prix, il ne se vendra pas.
        let alone = average.is_some_and(|a| known.0.unit(known.0.price) > a.price.saturating_mul(3) / 2);
        return (!up || !alone).then_some(known);
    }
    let a = average.filter(|a| now - a.at < DAY)?;
    let mut past = days(shop, id, AVERAGE, a.at);
    past.extend(averages.into_iter().flatten().filter(|(day, _)| **day < a.at.div_euclid(DAY)).map(|(d, p)| (*d, *p)));
    let known = Level::new(AVERAGE, a.price, a.at, &past)?;
    // Une offre du jour qui dit le contraire a raison.
    let against = |o: &Offer| {
        let usual = (1, known.0.usual);
        if up { !cheaper(usual, (o.lot, o.price)) } else { !cheaper((o.lot, o.price), usual) }
    };
    (!seen.iter().any(against)).then_some(known)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trades::{TradeChange, Trades};
    use crate::wire::{Listing, SALE_LASTS};
    use crate::workshop::Change;
    use std::collections::HashMap;

    const NOW: i64 = 1000 * DAY + 12 * 3600;

    struct Bench {
        shop: Workshop,
        moves: Moves,
        book: Trades,
        iron: ItemId,
        dir: tempfile::TempDir,
    }
    impl Bench {
        /// 500 fers en stock, vus à 4 000 le lot de 100 pendant quatre jours.
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let shop = Workshop::open(dir.path()).0;
            let iron = shop.catalog.named("Fer").unwrap().id;
            let mut b = Self { moves: Moves::open(dir.path()), book: Trades::open(dir.path()).0, iron, shop, dir };
            b.shop.set_stock(iron, 500);
            (1..5).rev().for_each(|d| b.see(100, 4000, NOW - d * DAY));
            b
        }
        fn see(&mut self, lot: u32, price: u64, at: i64) {
            self.shop.exact(self.iron, &BTreeMap::from([(lot, Some(price))]), None, at).unwrap();
        }
        /// Prix moyens reçus à la connexion. Il en faut plusieurs d'accord avec ceux connus pour être crus.
        fn averages(&mut self, price: u64, at: i64) {
            let items: Vec<ItemId> = self.shop.search("anneau", false).iter().take(6).map(|i| i.id).collect();
            for item in &items {
                self.shop.exact(*item, &BTreeMap::new(), Some(500), at).unwrap();
            }
            let list: Vec<(ItemId, u64)> = items.into_iter().map(|i| (i, 500)).chain([(self.iron, price)]).collect();
            assert!(self.shop.averages(&list, at).unwrap());
            self.moves.note(&self.shop, self.book.all(), at);
        }
        /// Achète régulièrement du fer.
        fn buys(&mut self) {
            self.shop.set_stock(self.iron, 0);
            for d in [3, 9] {
                self.book.apply(TradeChange::Buy { item: self.iron, quantity: 500, price: 20_000 }, 200, NOW - d * DAY).unwrap();
            }
        }
        /// Monté, taille du lot, prix, quantité, kamas en jeu.
        fn look(&mut self, shown: bool, now: i64) -> Vec<(bool, u32, u64, u64, u64)> {
            let spare = |i: ItemId| self.shop.prefs().stock.get(&i).copied().unwrap_or(0);
            self.moves.look(&self.shop, self.book.all(), spare, shown, now).iter().map(|m| (m.up, m.lot, m.price, m.count, m.stake)).collect()
        }
    }

    #[test]
    fn monte_sur_ce_qu_il_possede() {
        let mut b = Bench::new();
        b.see(100, 5000, NOW);
        assert!(b.look(false, NOW).is_empty(), "un quart de plus, ça arrive");
        b.see(100, 5400, NOW + 700);
        assert!(b.look(false, NOW + 700).is_empty(), "le moins cher vient seulement d'être acheté");
        b.see(100, 5400, NOW + DAY);
        assert_eq!(b.look(false, NOW + DAY), [(true, 100, 5400, 500, 7000)]);
        b.shop.set_stock(b.iron, 50);
        assert!(b.look(false, NOW + DAY).is_empty(), "700 kamas ne valent pas le détour");
        b.shop.set_stock(b.iron, 0);
        assert!(b.look(false, NOW + DAY).is_empty(), "rien à vendre");
    }
    #[test]
    fn baisse_sur_ce_qu_il_achete_souvent() {
        let mut b = Bench::new();
        b.shop.set_stock(b.iron, 0);
        b.see(100, 3000, NOW);
        assert!(b.look(false, NOW).is_empty(), "il ne s'en sert pas");
        b.buys();
        assert_eq!(b.look(false, NOW), [(false, 100, 3000, 1000, 10_000)]);
        assert!(b.look(false, NOW + FRESH).is_empty(), "sans doute vendu depuis");
        b.shop.follow(b.iron, true);
        assert!(b.look(false, NOW).is_empty(), "déjà dans les objets suivis");
    }
    #[test]
    fn revenu_au_prix_moyen_apres_une_flambee_n_est_pas_une_affaire() {
        let mut b = Bench::new();
        b.buys();
        b.see(100, 3000, NOW);
        // Il ne l'avait vu que pendant la flambée.
        let average = |b: &mut Bench, price| b.shop.exact(b.iron, &BTreeMap::new(), Some(price), NOW).unwrap();
        average(&mut b, 31);
        assert!(b.look(false, NOW).is_empty());
        average(&mut b, 45);
        assert_eq!(b.look(false, NOW).len(), 1);
    }
    #[test]
    fn les_ingredients_de_ce_qu_il_vend_comptent() {
        let mut b = Bench::new();
        let ring = b.shop.catalog.named("Anneau Ouroboulos").unwrap().id;
        let (part, count) = b.shop.catalog.recipe(ring).unwrap().ingredients[0];
        b.iron = part;
        (0..5).rev().for_each(|d| b.see(1, if d > 0 { 9000 } else { 6000 }, NOW - d * DAY));
        assert!(b.look(false, NOW).is_empty());
        b.book.listed(&Listing { uid: 1, item: ring, quantity: 1, price: 90_000, left: SALE_LASTS }, "Prune|1", 200, NOW - DAY).unwrap();
        assert_eq!(b.look(false, NOW), [(false, 1, 6000, count, 3000 * count)]);
    }
    #[test]
    fn ce_qu_il_a_deja_n_est_pas_a_acheter() {
        let mut b = Bench::new();
        b.see(100, 3000, NOW);
        b.buys();
        b.shop.set_stock(b.iron, 400);
        assert_eq!(b.look(false, NOW), [(false, 100, 3000, 600, 6000)]);
        b.shop.set_stock(b.iron, 1000);
        assert!(b.look(false, NOW).is_empty(), "de quoi tenir un mois");
    }
    #[test]
    fn revendu_ou_hors_de_son_metier_n_est_pas_fabrique() {
        let mut b = Bench::new();
        let ring = b.shop.catalog.named("Anneau Ouroboulos").unwrap().id;
        let recipe = b.shop.catalog.recipe(ring).unwrap().clone();
        let (part, count) = recipe.ingredients[0];
        b.iron = part;
        (0..5).rev().for_each(|d| b.see(1, if d > 0 { 9000 } else { 6000 }, NOW - d * DAY));
        for uid in 0..3 {
            b.book.listed(&Listing { uid, item: ring, quantity: 1, price: 90_000 + uid, left: SALE_LASTS }, "Prune|1", 200, NOW - DAY).unwrap();
        }
        assert_eq!(b.look(false, NOW)[0].3, 3 * count);
        b.book.apply(TradeChange::Buy { item: ring, quantity: 1, price: 50_000 }, 200, NOW - 2 * DAY).unwrap();
        assert_eq!(b.look(false, NOW)[0].3, 2 * count, "un des trois était acheté");
        b.shop.apply(Change::JobLevel { job: recipe.job, level: recipe.level - 1 });
        assert!(b.look(false, NOW).is_empty(), "son métier ne le permet pas");
        b.shop.apply(Change::JobLevel { job: recipe.job, level: recipe.level });
        assert_eq!(b.look(false, NOW)[0].3, 2 * count);
    }
    #[test]
    fn un_meme_signal_ne_revient_pas() {
        let mut b = Bench::new();
        b.see(100, 5400, NOW);
        for _ in 0..2 {
            assert_eq!(b.look(true, NOW).len(), 1);
        }
        assert_eq!(b.look(true, NOW + STAYS - 1).len(), 1, "encore sous les yeux le temps d'une soirée");
        b.moves = Moves::open(b.dir.path());
        assert!(b.look(true, NOW + STAYS).is_empty(), "puis plus jamais");
        // Nettement plus haut le lendemain : c'est une nouvelle.
        b.see(100, 5900, NOW + DAY);
        assert!(b.look(true, NOW + DAY).is_empty());
        b.see(100, 6000, NOW + 2 * DAY);
        assert_eq!(b.look(true, NOW + 2 * DAY).len(), 1, "le même mouvement, un dixième plus loin");
        // Redevenu normal, puis remonté.
        let later = NOW + 40 * DAY;
        for d in 0..6 {
            b.see(100, if d < 5 { 4000 } else { 5400 }, later + d * DAY);
            assert_eq!(b.look(true, later + d * DAY).len(), usize::from(d == 5));
        }
    }
    #[test]
    fn un_prix_qui_saute_tout_le_temps_ne_bouge_pas() {
        let mut b = Bench::new();
        for (d, price) in [(9, 5500), (7, 5600), (6, 4000)] {
            // Ajoutés après coup : l'historique se range par date.
            b.see(100, price, NOW - d * DAY);
        }
        b.see(100, 5400, NOW);
        assert!(b.look(false, NOW).is_empty());
    }
    #[test]
    fn trois_jours_au_moins() {
        let mut b = Bench::new();
        b.shop.set_stock(b.iron, 0);
        b.iron = b.shop.catalog.named("Cuivre").unwrap().id;
        b.shop.set_stock(b.iron, 500);
        for d in [2, 1] {
            (0..4).for_each(|i| b.see(100, 4000, NOW - d * DAY + i * 700));
        }
        b.see(100, 5400, NOW);
        assert!(b.look(false, NOW).is_empty());
    }
    #[test]
    fn les_prix_moyens_du_jeu_suffisent() {
        let mut b = Bench::new();
        // Aucune offre vue depuis des jours, seulement la connexion.
        (0..5).rev().for_each(|d| b.averages(if d > 0 { 40 } else { 56 }, NOW - d * DAY));
        b.moves = Moves::open(b.dir.path());
        assert_eq!(b.look(false, NOW), [(true, 0, 56, 500, 8000)]);
        b.see(10, 380, NOW);
        assert!(b.look(false, NOW).is_empty(), "l'offre du jour dit le contraire");
    }
    #[test]
    fn ni_seul_et_hors_de_prix_ni_a_lui_ni_d_un_autre_joueur() {
        let mut b = Bench::new();
        b.see(100, 9000, NOW);
        b.shop.exact(b.iron, &BTreeMap::new(), Some(41), NOW).unwrap();
        assert!(b.look(false, NOW).is_empty(), "plus du double du prix moyen");
        let mut b = Bench::new();
        let theirs = Offer { lot: 100, price: 5400, at: NOW, shared: true };
        b.shop.set_shared(HashMap::from([(0, HashMap::from([((b.iron, 100), theirs)]))]));
        assert!(b.look(false, NOW).is_empty());
        b.see(100, 5400, NOW);
        assert_eq!(b.look(false, NOW).len(), 1);
        b.book.listed(&Listing { uid: 1, item: b.iron, quantity: 100, price: 5400, left: SALE_LASTS }, "Kiwi-Bleu|1", 200, NOW - 60).unwrap();
        assert!(b.look(false, NOW).is_empty(), "c'est son propre lot");
    }
    #[test]
    fn un_autre_serveur_a_ses_propres_habitudes() {
        let mut b = Bench::new();
        (0..5).rev().for_each(|d| b.averages(if d > 0 { 40 } else { 56 }, NOW - d * DAY));
        b.shop.apply(Change::Tax(200));
        b.shop.from(295, true);
        assert!(b.moves.worlds[&0].averages.contains_key(&b.iron));
        b.moves.note(&b.shop, b.book.all(), NOW);
        assert!(b.moves.worlds[&295].averages.values().all(|d| d.len() == 1));
    }
}
