//! Fournée du jour : quoi fabriquer aujourd'hui et combien, sans noyer l'HDV ni vider la bourse. Seulement d'après des prix
//! récents que le joueur a vus lui-même : un prix moyen, ancien ou venu d'un autre joueur ne fait dépenser personne.

use crate::catalog::{ItemId, JobId, Recipe};
use crate::cost::{Calculator, Cost, Force, Line, BASE_JOB};
use crate::demand::{Demand, Demands, Verdict};
use crate::prices::Offer;
use crate::relist::blind;
use crate::todo::{given, Offering, LEAST};
use crate::trades::{State, Trade};
use crate::wire::SALE_LASTS;
use crate::workshop::{ItemView, Workshop};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// Fabrications proposées, et candidats essayés avant de s'arrêter.
const MOST: usize = 5;
const TRIES: usize = 60;
/// Bénéfice minimum, en pour cent du coût : moins, un prix qui bouge le mange.
const WORTH: i64 = 10;

/// Lots identiques d'une ressource achetés au prix vu : au-delà, il monte.
const DEEP: u64 = 30;
/// Un objet jamais vendu ne s'essaie pas par lots plus gros.
const TRIAL: u64 = 100;

/// Courses et fournée réunies, quand les kamas du joueur ou le prix de ses courses sont inconnus.
const PRUDENT: u64 = 100_000;

/// Objet à fabriquer pour le vendre par lots de `lot`.
#[derive(Clone, Debug, Serialize)]
pub struct Pick {
    pub item: ItemView,
    pub quantity: u64,
    pub lot: u32,
    /// Vente après taxe, moins le coût, ton stock compté à sa valeur.
    pub profit: i64,
    pub demand: Option<Demand>,
    /// Métier et niveau qu'il faut, si le joueur n'a pas dit qu'il les a.
    pub job: Option<(String, u16)>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Batch {
    pub picks: Vec<Pick>,
    /// À acheter pour tout faire, une fois servi dans le stock.
    pub outlay: u64,
    pub profit: i64,
    /// Pourquoi elle est vide.
    pub lack: Option<Lack>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Lack {
    /// Il y aurait de quoi faire, mais trop cher.
    Kamas,
    /// D'après des prix anciens, moyens ou vus par d'autres : à revoir.
    Prices,
    /// Tout ce qui rapporte attend déjà d'être vendu.
    Room,
    Profit,
}

/// Unités que l'HDV absorbe sans attendre par lots de `lot`, d'après les ventes du joueur. `sold` : unités vendues en tout.
/// Trois vendus un par un ne disent pas que des lots de mille partiront.
fn room(demand: Option<&Demand>, sold: u64, lot: u64) -> u64 {
    let lots = match demand.map(|d| d.verdict) {
        Some(Verdict::Quick) => 3,
        Some(Verdict::Steady) => 2,
        Some(Verdict::Unsure) | None => 1,
        Some(Verdict::Slow) => 0,
    };
    if sold > 0 { sold.min(lots * lot) } else if lot <= TRIAL { lots * lot } else { 0 }
}

/// Unités de cet objet en vente. Un lot rendu sans être vu ne l'est plus.
pub(crate) fn on_sale(trades: &[Trade], item: ItemId, now: i64) -> u64 {
    trades.iter().filter(|t| t.item == item && t.state == State::Listed && t.priced_at() + SALE_LASTS > now).map(|t| t.quantity).sum()
}

/// Prix acceptés, et objets déjà prêts à vendre. Une fournée n'en écarte aucun : le reste sert à dire pourquoi elle est vide.
#[derive(Clone, Copy)]
struct Rules {
    /// Seulement des prix récents, vus par le joueur.
    strict: bool,
    /// Compter ce qui attend déjà.
    waits: bool,
    /// Kamas à ne pas dépasser.
    left: u64,
}

/// `trades` : journal du marché suivi. `purse` : kamas à ne pas dépasser, courses déjà prévues comprises. Ce qui
/// est dans les courses n'est pas proposé. `offering` : celle du jour garde sa part du stock.
pub fn batch(shop: &Workshop, trades: &[Trade], demands: &Demands, purse: Option<u64>, offering: Option<Offering>, now: i64) -> Batch {
    let prefs = shop.prefs();
    let stock: BTreeMap<ItemId, u64> = prefs.stock.iter().map(|(i, n)| (*i, n.saturating_sub(given(offering, *i)))).collect();
    // Le relevé d'un autre joueur, même plus récent, ne cache pas celui du joueur.
    let own = Calculator { own: true, ..shop.calc() };
    let calc = shop.calc();
    let fresh = |at: i64| now - at <= prefs.old_after * 3600;
    let sure = |c: &Cost| !c.estimated && !c.suspicious && c.oldest.is_none_or(fresh);
    // Déjà en vente ou dans les sacs : autant de moins à fabriquer.
    let waiting = |item: ItemId| on_sale(trades, item, now) + stock.get(&item).copied().unwrap_or(0);
    // Niveaux donnés dans Calcul ou dans Métiers. Un, c'est celui de départ : pas encore dit.
    let known = |job: JobId| {
        let goal = prefs.goals.get(&job).map(|g| g.0).into_iter().chain((prefs.job.job == job).then_some(prefs.job.from));
        prefs.job_levels.get(&job).copied().into_iter().chain(goal.filter(|level| *level > 1)).max()
    };
    let able = |r: &Recipe| shop.able(r);
    let pick = |recipe: &Recipe, rules: Rules| {
        let (item, view) = (recipe.item, shop.view_id(recipe.item)?);
        let usual = shop.average(item);
        let mut offers = if rules.strict { shop.own_offers(item) } else { shop.offers(item) };
        if rules.strict {
            offers.retain(|o| fresh(o.at) && !shop.suspicious(item, o.lot));
        } else if offers.is_empty() {
            offers.extend(usual.map(|u| Offer { lot: 1, ..u }));
        }
        let (sold, waits) = (demands.units(item), if rules.waits { waiting(item) } else { 0 });
        let ways = offers.into_iter().filter(|o| o.lot == 1 || !view.equipment).filter_map(|offer| {
            let lot = u64::from(offer.lot);
            let demand = demands.near(item, lot);
            // Une offre seule et hors de prix ne se vendra pas : au plus une fois et demie le prix moyen.
            let price = usual.map_or(offer.price, |u| offer.price.min(u.price.saturating_mul(lot).saturating_mul(3) / 2));
            // Moins de lots, quand les kamas manquent, ou les ingrédients au prix vu.
            (1..=room(demand.as_ref(), sold, lot).saturating_sub(waits) / lot).rev().find_map(|lots| {
                let quantity = lots * lot;
                let calc = if rules.strict { own } else { calc };
                let cost = calc.craft(item, quantity).filter(|c| c.complete() && c.deepest <= DEEP && (!rules.strict || sure(c)))?.total as i64;
                let profit = (prefs.after_tax(price.saturating_sub(1)) * lots) as i64 - cost;
                let worth = profit >= LEAST as i64 && profit.saturating_mul(100) >= cost.saturating_mul(WORTH);
                let paid = worth && (rules.left == u64::MAX || calc.craft_from(item, quantity, &stock)?.total <= rules.left);
                paid.then_some((profit, offer.lot, quantity, demand))
            })
        });
        // Jamais vendu : le plus petit lot, pour essayer.
        let (profit, lot, quantity, demand) = ways.max_by_key(|(profit, lot, ..)| (if sold > 0 { *profit } else { 0 }, Reverse(*lot)))?;
        // Ce qu'il faut fabriquer avant compte aussi.
        let steps = if rules.strict { own } else { calc }.plan(&[(item, quantity)], &stock).craft;
        let steps: Vec<&Recipe> = steps.iter().filter_map(|(i, _)| shop.catalog.recipe(*i)).collect();
        if !steps.iter().all(|r| able(r)) || rules.strict && steps.iter().any(|r| blind(shop, trades, r)) {
            return None;
        }
        let unknown = |r: &&&Recipe| r.job != BASE_JOB && known(r.job).is_none_or(|level| level < r.level);
        let job = steps.iter().rev().find(unknown).and_then(|r| Some((shop.catalog.jobs.get(&r.job)?.clone(), r.level)));
        Some(Pick { item: view, quantity, lot, profit, demand, job })
    };
    let wanted = |r: &&Recipe| able(r) && !prefs.basket.contains_key(&r.item) && prefs.forced.get(&r.item) != Some(&Force::Buy);
    // Les courses déjà prévues prennent leur part du stock et des kamas.
    let mut targets: Vec<(ItemId, u64)> = prefs.basket.iter().map(|(i, n)| (*i, *n)).collect();
    let planned = calc.plan(&targets, &stock);
    let purse = purse.map_or(PRUDENT, |p| if planned.missing.is_empty() { p } else { p.min(PRUDENT) });
    let limit = purse.saturating_sub(planned.total);
    let before = own.plan(&targets, &stock);
    let rules = Rules { strict: true, waits: true, left: limit };
    let mut list: Vec<(&Recipe, Pick)> = shop.catalog.recipes().filter(wanted).filter_map(|r| Some((r, pick(r, rules)?))).collect();
    list.sort_by(|(_, a), (_, b)| (Demand::rank(a.demand.as_ref()), Reverse(a.profit), &a.item.name).cmp(&(Demand::rank(b.demand.as_ref()), Reverse(b.profit), &b.item.name)));
    let mut batch = Batch::default();
    let mut tries = 0;
    for (recipe, _) in list {
        // Trop cher pour ce qui reste : ça ne compte pas pour un essai, sinon les crafts chers cachent les autres.
        let Some(pick) = pick(recipe, Rules { left: limit - batch.outlay, ..rules }) else { continue };
        targets.push((pick.item.id, pick.quantity));
        let plan = own.plan(&targets, &stock);
        let outlay = plan.total.saturating_sub(before.total);
        // Une ressource commune à plusieurs crafts se prend aussi au prix vu. Celles des seules courses du joueur le regardent.
        let more = |line: &Line| before.buy.iter().find(|b| b.item == line.item).is_none_or(|b| b.quantity < line.quantity);
        let deep = plan.buy.iter().any(|line| line.cost.deepest > DEEP && more(line));
        if outlay <= limit && !deep {
            batch.outlay = outlay;
            batch.profit += pick.profit;
            batch.picks.push(pick);
        } else {
            targets.pop();
        }
        tries += 1;
        if batch.picks.len() == MOST || tries == TRIES {
            break;
        }
    }
    if batch.picks.is_empty() {
        let any = |rules: Rules| shop.catalog.recipes().filter(wanted).any(|r| pick(r, rules).is_some());
        let rules = Rules { left: u64::MAX, ..rules };
        batch.lack = Some(if any(rules) {
            Lack::Kamas
        } else if any(Rules { strict: false, ..rules }) {
            Lack::Prices
        } else if any(Rules { waits: false, ..rules }) {
            Lack::Room
        } else {
            Lack::Profit
        });
    }
    batch
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trades::Trades;
    use crate::wire::Listing;
    use crate::workshop::{Change, GoalChange};
    use std::collections::HashMap;

    const NOW: i64 = 10_000_000;
    const DAY: i64 = 86_400;

    struct Bench {
        shop: Workshop,
        book: Trades,
        ring: ItemId,
        _dir: tempfile::TempDir,
    }
    impl Bench {
        /// Un anneau qui coûte 1 000 par sorte d'ingrédient et se vend 100 000.
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let mut shop = Workshop::open(dir.path()).0;
            let ring = shop.catalog.named("Anneau Ouroboulos").unwrap().id;
            for (item, n) in shop.catalog.recipe(ring).unwrap().ingredients.clone() {
                shop.set_price(item, 1, Some(1000_u64.div_ceil(n)), NOW).unwrap();
            }
            shop.set_price(ring, 1, Some(100_000), NOW).unwrap();
            Self { shop, book: Trades::open(dir.path()).0, ring, _dir: dir }
        }
        fn list(&mut self, uid: u64, item: ItemId, at: i64) {
            self.book.listed(&Listing { uid, item, quantity: 1, price: 100_000, left: SALE_LASTS }, "Kiwi-Bleu|1", 200, at).unwrap();
        }
        /// Vendu trois fois, chaque fois en `after` secondes.
        fn sells(&mut self, after: i64) {
            for uid in 1..=3 {
                self.list(uid, self.ring, NOW - 20 * DAY);
                self.book.sold("Kiwi-Bleu", self.ring, 1, 100_000, NOW - 20 * DAY + after).unwrap();
            }
        }
        fn get(&self, purse: Option<u64>) -> Batch {
            batch(&self.shop, self.book.all(), &Demands::read(self.book.all(), NOW), purse, None, NOW)
        }
        fn count(&self) -> u64 {
            self.get(None).picks.iter().filter(|p| p.item.id == self.ring).map(|p| p.quantity).sum()
        }
    }

    #[test]
    fn autant_que_ca_se_vend_moins_ce_qui_attend_deja() {
        let mut b = Bench::new();
        assert_eq!(b.count(), 1, "jamais vendu : un seul pour essayer");
        b.sells(5 * 3600);
        assert_eq!(b.count(), 2, "trop d'ingrédients à prendre un par un pour trois");
        for (item, n) in b.shop.catalog.recipe(b.ring).unwrap().ingredients.clone() {
            b.shop.set_price(item, 10, Some(9900 / n), NOW).unwrap();
        }
        assert_eq!(b.count(), 3, "part en quelques heures");
        b.list(9, b.ring, NOW - 60);
        b.shop.set_stock(b.ring, 1);
        assert_eq!(b.count(), 1, "un en vente et un dans le sac");
        b.shop.set_stock(b.ring, 2);
        assert_eq!(b.count(), 0);
        let mut b = Bench::new();
        b.sells(15 * DAY);
        assert_eq!(b.count(), 0, "reste en vente");
    }
    #[test]
    fn trois_vendus_a_l_unite_ne_font_pas_trois_mille() {
        let mut b = Bench::new();
        // Une ressource dont chaque sorte d'ingrédient coûte environ 1 000.
        let part = |b: &Bench, i: &ItemId| b.shop.catalog.recipe(*i).is_none();
        let item = b.shop.catalog.recipes().find(|r| !b.shop.view_id(r.item).unwrap().equipment && r.ingredients.iter().all(|(i, _)| part(&b, i))).unwrap().item;
        let parts = b.shop.catalog.recipe(item).unwrap().ingredients.clone();
        for (i, n) in &parts {
            b.shop.exact(*i, &[(1, Some(1000 / n + 1))].into(), None, NOW).unwrap();
        }
        b.shop.set_price(b.ring, 1, None, NOW + 1).unwrap();
        b.shop.exact(item, &[(1, Some(10_000)), (10, Some(95_000)), (100, Some(900_000)), (1000, Some(8_000_000))].into(), None, NOW).unwrap();
        let one = |b: &Bench| b.get(Some(u64::MAX)).picks.iter().map(|p| (p.item.id, p.quantity, p.lot)).collect::<Vec<_>>();
        assert_eq!(one(&b), [(item, 1, 1)], "jamais vendu : le plus petit lot");
        for uid in 1..=3 {
            b.list(uid, item, NOW - 20 * DAY);
            b.book.sold("Kiwi-Bleu", item, 1, 100_000, NOW - 20 * DAY + 3600).unwrap();
        }
        assert_eq!(one(&b), [(item, 3, 1)]);
        // Vendu par cent : mais au prix d'une seule unité, les ingrédients de cent n'y sont pas.
        for uid in 11..=13 {
            b.book.listed(&Listing { uid, item, quantity: 100, price: 900_000, left: SALE_LASTS }, "Kiwi-Bleu|1", 200, NOW - 20 * DAY).unwrap();
            b.book.sold("Kiwi-Bleu", item, 100, 900_000, NOW - 20 * DAY + 3600).unwrap();
        }
        assert!(one(&b)[0].1 < 100, "{:?}", one(&b));
        for (i, n) in &parts {
            b.shop.exact(*i, &[(1, Some(1000 / n + 1)), (100, Some(90_000 / n))].into(), None, NOW + 1).unwrap();
        }
        assert_eq!(one(&b), [(item, 300, 100)]);
    }
    #[test]
    fn un_ingredient_a_son_propre_prix_bien_trop_bas_n_est_pas_a_ce_prix() {
        let mut b = Bench::new();
        let part = b.shop.catalog.recipe(b.ring).unwrap().ingredients[0].0;
        let price = b.shop.own_offers(part)[0].price;
        b.shop.exact(part, &BTreeMap::new(), Some(price * 2), NOW).unwrap();
        assert_eq!(b.count(), 1, "celui d'un autre s'achète");
        b.book.listed(&Listing { uid: 7, item: part, quantity: 1, price, left: SALE_LASTS }, "Prune|1", 200, NOW - 60).unwrap();
        assert_eq!(b.count(), 0, "le sien, non");
    }
    #[test]
    fn seulement_des_prix_recents_que_le_joueur_a_vus() {
        let mut b = Bench::new();
        let all = b.get(None);
        assert_eq!((all.picks.len(), all.outlay), (1, 5003), "{all:?}");
        assert_eq!(all.profit, b.shop.prefs().after_tax(99_999) as i64 - all.outlay as i64);
        // Hors de prix face au prix moyen : compté une fois et demie celui-ci.
        b.shop.exact(b.ring, &Default::default(), Some(20_000), NOW).unwrap();
        assert_eq!(b.get(None).profit, b.shop.prefs().after_tax(29_999) as i64 - all.outlay as i64);
        b.shop.exact(b.ring, &Default::default(), Some(3600), NOW + 1).unwrap();
        assert!(b.get(None).picks.is_empty(), "trois cents kamas de bénéfice pour cinq mille : trop juste");
        let b = Bench::new();
        let late = |now| batch(&b.shop, &[], &Demands::default(), None, None, now).picks.len();
        assert_eq!((late(NOW + 23 * 3600), late(NOW + 25 * 3600)), (1, 0), "prix anciens");
        let mut b = Bench::new();
        let theirs = HashMap::from([(b.shop.market(), HashMap::from([((b.ring, 1), Offer { lot: 1, price: 110_000, at: NOW + 9000, shared: true })]))]);
        b.shop.set_shared(theirs);
        assert_eq!(b.shop.offers(b.ring)[0].price, 110_000);
        let late = |b: &Bench| batch(&b.shop, &[], &Demands::default(), None, None, NOW + 9000);
        assert_eq!(late(&b).profit, all.profit, "le prix vu par le joueur compte, pas celui d'un autre");
        let first = b.shop.catalog.recipe(b.ring).unwrap().ingredients[0].0;
        let theirs = HashMap::from([(b.shop.market(), HashMap::from([((first, 1), Offer { lot: 1, price: 250, at: NOW + 9000, shared: true })]))]);
        b.shop.set_shared(theirs);
        assert_eq!(late(&b).profit, all.profit, "ni ce que l'ingrédient coûterait à un autre");
        b.shop.set_price(first, 1, None, NOW + 1).unwrap();
        assert_eq!(late(&b).lack, Some(Lack::Prices), "vu par un autre seulement : à revoir d'abord");
    }
    #[test]
    fn les_crafts_trop_chers_ne_cachent_pas_les_autres() {
        let mut b = Bench::new();
        let gear = |b: &Bench, r: &Recipe| r.item != b.ring && b.shop.view_id(r.item).unwrap().equipment && r.ingredients.iter().all(|(i, _)| b.shop.catalog.recipe(*i).is_none());
        let all: Vec<(ItemId, Vec<(ItemId, u64)>)> = b.shop.catalog.recipes().filter(|r| gear(&b, r)).take(400).map(|r| (r.item, r.ingredients.clone())).collect();
        for (i, _) in all.iter().flat_map(|(_, parts)| parts) {
            b.shop.exact(*i, &[(1, Some(1000))].into(), None, NOW).unwrap();
        }
        let cost = |parts: &[(ItemId, u64)]| parts.iter().map(|(_, n)| n * 1000).sum::<u64>();
        for (item, parts) in &all {
            b.shop.exact(*item, &[(1, Some(cost(parts) * 2))].into(), None, NOW).unwrap();
        }
        let mut costs: Vec<u64> = all.iter().map(|(_, parts)| cost(parts)).collect();
        costs.sort_unstable();
        assert!(costs.iter().filter(|c| **c > costs[100]).count() > TRIES);
        let poor = b.get(Some(costs[100]));
        assert!(!poor.picks.is_empty() && poor.outlay <= costs[100], "{poor:?}");
    }
    #[test]
    fn vide_la_fournee_dit_pourquoi() {
        let mut b = Bench::new();
        assert_eq!(b.get(None).lack, None);
        assert_eq!(b.get(Some(10)).lack, Some(Lack::Kamas));
        assert_eq!(batch(&b.shop, &[], &Demands::default(), None, None, NOW + 3 * DAY).lack, Some(Lack::Prices));
        b.shop.set_stock(b.ring, 5);
        assert_eq!(b.get(None).lack, Some(Lack::Room));
        b.shop.set_stock(b.ring, 0);
        b.shop.set_price(b.ring, 1, Some(5000), NOW + 1).unwrap();
        assert_eq!(b.get(None).lack, Some(Lack::Profit));
        // Rendu depuis longtemps sans que le jeu l'ait dit : il n'attend plus.
        let mut b = Bench::new();
        b.list(1, b.ring, NOW - 60 * DAY);
        assert_eq!(b.count(), 1);
    }
    #[test]
    fn le_metier_est_dit_ou_respecte() {
        let mut b = Bench::new();
        let job = |b: &Bench| b.get(None).picks.first().map(|p| p.job.clone());
        assert_eq!(job(&b), Some(Some(("Bijoutier".into(), 80))), "niveau pas connu");
        b.shop.apply(Change::Goal(GoalChange { from: Some(90), ..Default::default() }));
        assert_eq!(job(&b), Some(None), "donné dans Métiers");
        b.shop.apply(Change::JobLevel { job: 16, level: 79 });
        b.shop.apply(Change::Goal(GoalChange { from: Some(1), ..Default::default() }));
        assert_eq!(job(&b), None, "trop bas d'après Calcul");
        b.shop.apply(Change::JobLevel { job: 16, level: 80 });
        assert_eq!(job(&b), Some(None));
    }
    #[test]
    fn un_sous_craft_trop_haut_ecarte_l_objet_et_un_metier_inconnu_est_dit() {
        let dir = tempfile::tempdir().unwrap();
        let mut shop = Workshop::open(dir.path()).0;
        let cat = shop.catalog.clone();
        let recipe = |name: &str| cat.recipe(cat.named(name).unwrap().id).unwrap();
        let (blade, metal) = (recipe("La Triste Lame"), recipe("Aluminite"));
        for (i, n) in blade.ingredients.iter().chain(&metal.ingredients).filter(|(i, _)| *i != metal.item) {
            shop.set_price(*i, 1, Some(1000_u64.div_ceil(*n)), NOW).unwrap();
        }
        shop.set_price(blade.item, 1, Some(100_000), NOW).unwrap();
        shop.apply(Change::JobLevel { job: blade.job, level: 200 });
        let get = |shop: &Workshop| batch(shop, &[], &Demands::default(), None, None, NOW);
        assert_eq!(get(&shop).picks[0].job, Some((cat.jobs[&metal.job].clone(), metal.level)), "le métier du sous-craft n'est pas connu");
        shop.apply(Change::JobLevel { job: metal.job, level: metal.level - 1 });
        assert!(get(&shop).picks.is_empty(), "trop bas");
        shop.set_stock(metal.item, 1000);
        assert_eq!(get(&shop).picks.len(), 1, "déjà en stock : rien à fabriquer avant");
        shop.set_stock(metal.item, 0);
        shop.apply(Change::JobLevel { job: metal.job, level: metal.level });
        assert_eq!(get(&shop).picks[0].job, None);
    }
    #[test]
    fn plusieurs_crafts_ne_vident_pas_le_meme_prix() {
        let dir = tempfile::tempdir().unwrap();
        let mut shop = Workshop::open(dir.path()).0;
        let cat = shop.catalog.clone();
        let mut by: BTreeMap<ItemId, Vec<&Recipe>> = BTreeMap::new();
        for r in cat.recipes().filter(|r| shop.view_id(r.item).unwrap().equipment && r.ingredients.iter().all(|(i, _)| cat.recipe(*i).is_none())) {
            for (i, _) in r.ingredients.iter().filter(|(_, n)| (20..=30).contains(n)) {
                by.entry(*i).or_default().push(r);
            }
        }
        let (part, list) = by.into_iter().max_by_key(|(_, l)| l.len()).unwrap();
        for r in list.iter().take(MOST) {
            for (i, _) in &r.ingredients {
                shop.set_price(*i, 1, Some(50), NOW).unwrap();
            }
            shop.set_price(r.item, 1, Some(100_000), NOW).unwrap();
        }
        let get = |shop: &Workshop| batch(shop, &[], &Demands::default(), None, None, NOW);
        let all = get(&shop);
        let needs = |b: &Batch| b.picks.iter().flat_map(|p| &cat.recipe(p.item.id).unwrap().ingredients).filter(|(i, _)| *i == part).map(|(_, n)| n).sum::<u64>();
        assert!((1..=DEEP).contains(&needs(&all)), "{} à prendre un par un", needs(&all));
        // Les courses du joueur, elles, ne gênent pas le reste.
        let first = all.picks[0].item.id;
        shop.set_basket(part, 500);
        assert!(!get(&shop).picks.iter().any(|p| p.item.id == first));
        shop.set_basket(part, 0);
        shop.set_basket(cat.named("Fer").unwrap().id, 500);
        shop.set_price(cat.named("Fer").unwrap().id, 1, Some(1), NOW).unwrap();
        assert_eq!(get(&shop).picks.len(), all.picks.len());
    }
    #[test]
    fn des_courses_sans_prix_rendent_prudent() {
        let dir = tempfile::tempdir().unwrap();
        let mut shop = Workshop::open(dir.path()).0;
        let (ring, iron) = (shop.catalog.named("Anneau Ouroboulos").unwrap().id, shop.catalog.named("Fer").unwrap().id);
        for (item, n) in shop.catalog.recipe(ring).unwrap().ingredients.clone() {
            shop.set_price(item, 1, Some(60_000 / n), NOW).unwrap();
        }
        shop.set_price(ring, 1, Some(3_000_000), NOW).unwrap();
        let get = |shop: &Workshop| batch(shop, &[], &Demands::default(), Some(10_000_000), None, NOW);
        assert_eq!(get(&shop).picks.len(), 1);
        shop.set_basket(iron, 5000);
        assert_eq!(get(&shop).lack, Some(Lack::Kamas), "ce qu'elles coûteront n'est pas connu");
        shop.set_price(iron, 1, Some(1), NOW).unwrap();
        assert_eq!(get(&shop).picks.len(), 1);
    }
    #[test]
    fn la_bourse_et_les_courses_comptent() {
        let mut b = Bench::new();
        let outlay = b.get(None).outlay;
        assert!(b.get(Some(outlay - 1)).picks.is_empty());
        assert_eq!(b.get(Some(outlay)).picks.len(), 1);
        let (first, n) = b.shop.catalog.recipe(b.ring).unwrap().ingredients[0];
        b.shop.set_stock(first, n);
        assert!(b.get(None).outlay < outlay, "ce que tu as déjà ne s'achète pas");
        let offering = |heads| Some(Offering { item: first, quantity: n, reward: 10, heads });
        let kept = |heads| batch(&b.shop, &[], &Demands::default(), None, offering(heads), NOW).outlay;
        assert_eq!((kept(1), kept(0)), (outlay, b.get(None).outlay), "sauf ce que l'offrande du jour prend");
        // Une ressource à 99 000 déjà dans les courses.
        let other = b.shop.catalog.named("Fer").unwrap().id;
        b.shop.set_price(other, 1, Some(9900), NOW).unwrap();
        b.shop.set_basket(other, 10);
        let outlay = b.get(Some(1_000_000)).outlay;
        assert_eq!(b.get(Some(99_000 + outlay - 1)).lack, Some(Lack::Kamas), "les courses prévues prennent déjà presque tout");
        assert_eq!(b.get(Some(99_000 + outlay)).picks.len(), 1);
        assert_eq!(b.get(None).lack, Some(Lack::Kamas), "kamas inconnus : prudence");
        b.shop.set_basket(other, 0);
        assert_eq!(b.get(None).picks.len(), 1);
        b.shop.set_basket(b.ring, 1);
        assert!(b.get(None).picks.is_empty(), "déjà dans les courses");
        b.shop.set_basket(b.ring, 0);
        b.shop.apply(Change::Force { item: b.ring, way: Some(Force::Buy) });
        assert!(b.get(None).picks.is_empty(), "la liste l'achèterait tout fait");
    }
}
