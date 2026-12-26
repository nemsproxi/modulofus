//! Quoi faire de ce qu'on possède : vendre, briser ou fabriquer avec, du plus rentable au moins rentable.

use crate::catalog::ItemId;
use crate::crush::{Coef, Crushed, Crusher, Trust};
use crate::demand::{Demand, Demands};
use crate::fair::{self, Fair};
use crate::prices::Offer;
use crate::stock::Place;
use crate::todo::{given, Offering};
use crate::workshop::{IdeaFilter, ItemView, Outlet, Workshop};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const SHOWN: usize = 60;
/// Lots d'une même taille mis en vente pour un objet : au-delà, les places manquent et le prix baisse.
const MOST: u64 = 50;

/// Craft faisable tout de suite, qui rapporte plus que vendre l'ingrédient.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Better {
    pub id: ItemId,
    pub name: String,
    /// Bénéfice par fabrication, l'ingrédient compté à sa valeur, et nombre de fabrications possibles.
    pub profit: i64,
    pub ready: u64,
    pub demand: Option<Demand>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Row {
    pub item: ItemView,
    pub quantity: u64,
    pub outlet: Outlet,
    /// Kamas reçus, taxe déduite.
    pub value: u64,
    /// Taille de lot et nombre de lots, pour une vente.
    pub lots: Vec<(u32, u64)>,
    /// D'après le prix moyen, sans offre vue.
    pub estimated: bool,
    pub old: bool,
    /// En vente bien au-dessus du prix moyen : le calcul prend un prix plus prudent.
    pub careful: bool,
    pub craft: Option<Better>,
    /// À briser : le coefficient compté. À vendre : un coefficient trop vieux, qui rendait peut-être le brisage meilleur.
    pub coef: Option<Coef>,
    /// Comment partent ceux que le joueur a déjà mis en vente.
    pub demand: Option<Demand>,
    /// À vendre : ce que valent les jets de chaque exemplaire, les plus chers d'abord.
    pub jets: Vec<Fair>,
    pub places: Vec<Place>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stash {
    pub rows: Vec<Row>,
    pub more: usize,
    /// Valeur de tout, lignes non montrées comprises.
    pub total: u64,
    /// Objets dont aucun prix n'est connu.
    pub unpriced: usize,
}

/// Meilleure découpe : chaque taille de lot se vend telle quelle, ou en dix lots de la taille d'en dessous.
fn best_sale(quantity: u64, price: impl Fn(u32) -> Option<u64>) -> (u64, Vec<(u32, u64)>) {
    let (mut total, mut left, mut lots) = (0u64, quantity, BTreeMap::<u32, u64>::new());
    for size in [1000, 100, 10, 1] {
        let whole = price(size).map(|p| (p, size, 1));
        let split = if size > 1 { price(size / 10).map(|p| (p.saturating_mul(10), size / 10, 10)) } else { None };
        let mut ways: Vec<(u64, u32, u64)> = whole.into_iter().chain(split).collect();
        // À valeur égale, le moins de lots.
        ways.sort_by_key(|(value, _, pieces)| (std::cmp::Reverse(*value), *pieces));
        for (value, lot, pieces) in ways {
            let placed = lots.entry(lot).or_default();
            let count = (left / u64::from(size)).min((MOST - *placed) / pieces);
            *placed += count * pieces;
            left -= count * u64::from(size);
            total = total.saturating_add(value.saturating_mul(count));
        }
    }
    (total, lots.into_iter().rev().filter(|(_, n)| *n > 0).collect())
}

/// Un équipement aux jets connus vaut leur prix, pas celui du moins cher.
fn by_jets(sale: Row, jets: &[(u64, i64)], tax: impl Fn(u64) -> u64, old: impl Fn(i64) -> bool) -> Row {
    if jets.is_empty() {
        return sale;
    }
    let known = jets.len() as u64;
    let sold = if sale.lots.is_empty() { sale.quantity } else { sale.lots.iter().map(|(_, n)| n).sum() };
    let value = jets.iter().map(|(price, _)| tax(*price)).sum::<u64>() + sale.value / sold.max(1) * sold.saturating_sub(known);
    let all = known >= sale.quantity;
    Row { value, estimated: sale.estimated && !all, careful: sale.careful && !all, old: sale.old && !all || jets.iter().any(|(_, at)| old(*at)), ..sale }
}

/// Ce que le joueur garde.
#[derive(Clone, Debug, Default)]
pub struct Keep {
    /// Objets qu'il ne veut pas voir ici.
    pub items: BTreeSet<ItemId>,
    /// Celle du jour garde sa part.
    pub offering: Option<Offering>,
}

/// `places` : où se trouve chaque objet. `here` : personnages comptés.
pub fn stash(
    shop: &Workshop,
    crusher: &Crusher,
    keep: &Keep,
    places: impl Fn(ItemId) -> Vec<Place>,
    here: &dyn Fn(&str) -> bool,
    demands: &Demands,
    now: i64,
) -> Stash {
    let mut all = weigh(shop, crusher, keep, &shop.prefs().stock, places, here, here, demands, now);
    all.more = all.rows.len().saturating_sub(SHOWN);
    all.rows.truncate(SHOWN);
    all
}

/// Ce qu'un seul personnage peut mettre en vente, avec ce qu'il a : le plus de valeur d'abord. `near` : personnages de son
/// serveur.
#[allow(clippy::too_many_arguments)]
pub fn sales(shop: &Workshop, crusher: &Crusher, keep: &Keep, name: &str, stock: &HashMap<ItemId, u64>, near: &dyn Fn(&str) -> bool, demands: &Demands, now: i64) -> Vec<Row> {
    let stock = stock.iter().map(|(item, count)| (*item, *count)).collect();
    let mut rows = weigh(shop, crusher, keep, &stock, |_| Vec::new(), &|n| n == name, near, demands, now).rows;
    rows.retain(|r| r.outlet == Outlet::Sell);
    rows
}

/// Pas à vendre : ce qui est porté, et ce que la liste de courses et l'offrande du jour vont utiliser.
pub fn busy(shop: &Workshop, crusher: &Crusher, here: &dyn Fn(&str) -> bool, offering: Option<Offering>, now: i64) -> HashMap<ItemId, u64> {
    let mut busy: HashMap<ItemId, u64> = shop.needed(now).into_iter().collect();
    for item in crusher.worn(here) {
        *busy.entry(item).or_default() += 1;
    }
    if let Some(o) = offering {
        *busy.entry(o.item).or_default() += given(offering, o.item);
    }
    busy
}

/// Tout ce qui ne se vend pas : ce qui sert, et ce qui se brise.
pub fn unsold(shop: &Workshop, crusher: &Crusher, here: &dyn Fn(&str) -> bool, offering: Option<Offering>, now: i64) -> HashMap<ItemId, u64> {
    let mut all = busy(shop, crusher, here, offering, now);
    for c in crusher.all_owned(shop, here, now).iter().filter(|c| c.trust == Trust::Fresh && better_crushed(c)) {
        *all.entry(c.item.id).or_default() += 1;
    }
    all
}

/// Ses runes valent plus que sa vente, si le coefficient n'a pas bougé.
fn better_crushed(c: &Crushed) -> bool {
    c.trust != Trust::Unknown && c.cost.is_some_and(|sale| c.best > sale)
}

#[allow(clippy::too_many_arguments)]
fn weigh(
    shop: &Workshop,
    crusher: &Crusher,
    keep: &Keep,
    stock: &BTreeMap<ItemId, u64>,
    places: impl Fn(ItemId) -> Vec<Place>,
    here: &dyn Fn(&str) -> bool,
    near: &dyn Fn(&str) -> bool,
    demands: &Demands,
    now: i64,
) -> Stash {
    let old = |at: i64| now - at > shop.prefs().old_after * 3600;
    let busy = busy(shop, crusher, near, keep.offering, now);
    let mut worn: HashMap<ItemId, u64> = HashMap::new();
    crusher.worn(here).for_each(|item| *worn.entry(item).or_default() += 1);
    // Ce qui est réservé peut venir d'un autre personnage.
    let spare = |item: &ItemId| {
        let of = |map: &HashMap<ItemId, u64>| map.get(item).copied().unwrap_or(0);
        let own = stock.get(item).copied().unwrap_or(0);
        let all = shop.prefs().stock.get(item).copied().unwrap_or(0).max(own);
        own.saturating_sub(of(&worn)).min(all.saturating_sub(of(&busy)))
    };
    let mut better: HashMap<ItemId, Better> = HashMap::new();
    for idea in shop.ideas(&IdeaFilter { ready: true, ..IdeaFilter::default() }, |i| crusher.worth(shop, i, now), demands, now) {
        let Some(recipe) = shop.catalog.recipe(idea.item.id).filter(|r| shop.able(r)) else { continue };
        let ready = recipe.ingredients.iter().map(|(i, n)| spare(i) / (*n).max(1)).min().unwrap_or(0);
        for (ingredient, _) in recipe.ingredients.iter().filter(|_| ready > 0) {
            let new = Better { id: idea.item.id, name: idea.item.name.clone(), profit: idea.profit, ready, demand: idea.demand };
            let gain = |b: &Better| b.profit.saturating_mul(b.ready as i64);
            if better.get(ingredient).is_none_or(|known| gain(known) < gain(&new)) {
                better.insert(*ingredient, new);
            }
        }
    }
    // Exemplaires dont les runes valent plus que la vente, avec leurs vrais jets. Briser ne se défait pas : il faut un
    // coefficient récent.
    let mut crushed: HashMap<ItemId, Vec<u64>> = HashMap::new();
    let mut coefs: HashMap<ItemId, (Coef, Trust)> = HashMap::new();
    let mut jets: HashMap<ItemId, Vec<Fair>> = HashMap::new();
    for c in crusher.all_owned(shop, here, now) {
        let better = c.coef.filter(|_| better_crushed(&c));
        if better.is_none() || c.trust != Trust::Fresh {
            jets.entry(c.item.id).or_default().extend(c.fair);
        }
        let Some(coef) = better else { continue };
        coefs.insert(c.item.id, (coef, c.trust));
        if c.trust == Trust::Fresh {
            crushed.entry(c.item.id).or_default().push(c.best);
        }
    }

    let mut all = Stash::default();
    for item in stock.keys().filter(|i| !keep.items.contains(i)) {
        let (quantity, Some(view)) = (spare(item), shop.view_id(*item)) else { continue };
        if quantity == 0 {
            continue;
        }
        let row = |outlet, quantity, value| Row { item: view.clone(), quantity, outlet, value, lots: Vec::new(), estimated: false, old: false, careful: false, craft: None, coef: None, demand: None, jets: Vec::new(), places: places(*item).into_iter().filter(|p| here(&p.name)).collect() };
        let mut runes = crushed.remove(item).unwrap_or_default();
        runes.truncate(quantity as usize);
        if !runes.is_empty() {
            all.rows.push(Row { coef: coefs.get(item).map(|c| c.0), ..row(Outlet::Crush, runes.len() as u64, runes.iter().sum()) });
        }
        let quantity = quantity - runes.len() as u64;
        if quantity == 0 {
            continue;
        }
        let average = shop.average(*item);
        let offers: Vec<Offer> = shop.offers(*item).into_iter().filter(|o| !view.equipment || o.lot == 1).collect();
        // Une offre seule et hors de prix ne se vendra pas : au plus une fois et demie le prix moyen.
        let limit = |lot: u32| average.map_or(u64::MAX, |a| a.price.saturating_mul(u64::from(lot)).saturating_mul(3) / 2);
        let price = |lot: u32| offers.iter().find(|o| o.lot == lot).map(|o| shop.prefs().after_tax(o.price.saturating_sub(1).min(limit(lot))));
        let (value, lots) = best_sale(quantity, price);
        let sale = if value > 0 {
            let used = || offers.iter().filter(|o| lots.iter().any(|(lot, _)| *lot == o.lot));
            Row { lots: lots.clone(), old: used().any(|o| old(o.at)), careful: used().any(|o| o.price > limit(o.lot)), ..row(Outlet::Sell, quantity, value) }
        } else if let Some(a) = average {
            Row { estimated: true, old: old(a.at), ..row(Outlet::Sell, quantity, shop.prefs().after_tax(a.price.saturating_mul(quantity))) }
        } else {
            all.unpriced += 1;
            continue;
        };
        let jets = jets.remove(item).unwrap_or_default();
        let sale = by_jets(sale, &fair::prudent(jets.iter().copied(), quantity), |price| shop.prefs().after_tax(price), old);
        let main = sale.lots.iter().max_by_key(|(lot, n)| u64::from(*lot) * n).map(|(lot, _)| u64::from(*lot));
        let demand = main.map_or_else(|| demands.item(*item), |lot| demands.near(*item, lot));
        let coef = coefs.get(item).filter(|c| c.1 == Trust::Old).map(|c| c.0);
        all.rows.push(Row { craft: better.remove(item), coef, demand, jets: fair::sorted(jets), ..sale });
    }
    all.rows.sort_by(|a, b| b.value.cmp(&a.value).then_with(|| a.item.name.cmp(&b.item.name)));
    all.total = all.rows.iter().map(|r| r.value).sum();
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crush::Own;
    use crate::workshop::Change;

    const NOW: i64 = 1_000_000;

    struct Bench {
        shop: Workshop,
        mill: Crusher,
        keep: Keep,
        _dir: tempfile::TempDir,
    }
    impl Bench {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let mut shop = Workshop::open(dir.path()).0;
            shop.apply(Change::Tax(0));
            Self { shop, mill: Crusher::open(dir.path()), keep: Keep::default(), _dir: dir }
        }
        fn id(&self, name: &str) -> ItemId {
            self.shop.catalog.named(name).unwrap().id
        }
        fn has(&mut self, name: &str, count: u64, offers: &[(u32, u64)], average: Option<u64>) -> ItemId {
            let id = self.id(name);
            self.shop.set_stock(id, count);
            self.shop.exact(id, &offers.iter().map(|(l, p)| (*l, Some(*p))).collect::<BTreeMap<_, _>>(), average, NOW).unwrap();
            id
        }
        fn stash(&self, kept: &[ItemId]) -> Stash {
            stash(&self.shop, &self.mill, &Keep { items: kept.iter().copied().collect(), ..self.keep.clone() }, |_| Vec::new(), &|_| true, &Demands::default(), NOW)
        }
    }

    #[test]
    fn decoupe_realiste() {
        let price = |lot: u32| BTreeMap::from([(1, 60), (10, 500), (100, 7000)]).get(&lot).copied();
        assert_eq!(best_sale(235, price), (2 * 7000 + 3 * 600 + 5 * 60, vec![(100, 2), (1, 35)]));
        assert_eq!(best_sale(1000, price), (70_000, vec![(100, 10)]));
        // Mille ventes à l'unité ne tiennent pas dans un HDV.
        assert_eq!(best_sale(1000, |lot| (lot == 1).then_some(60)), (3000, vec![(1, 50)]));
        assert_eq!(best_sale(900, |lot| BTreeMap::from([(1, 60), (100, 5000)]).get(&lot).copied()), (45_000, vec![(100, 9)]));
        assert_eq!(best_sale(80, price), (5 * 600 + 3 * 500, vec![(10, 3), (1, 50)]));
        assert_eq!(best_sale(5, |lot| (lot == 10).then_some(60)), (0, vec![]));
    }
    #[test]
    fn du_plus_rentable_au_moins_rentable() {
        let mut b = Bench::new();
        let iron = b.has("Fer", 230, &[(100, 5001), (10, 401)], None);
        let sand = b.has("Sable Fin", 10, &[], Some(900));
        let wheat = b.has("Blé", 100, &[(100, 100_001)], Some(10));
        let pearl = b.id("Orge");
        b.shop.set_stock(pearl, 5);
        let s = b.stash(&[]);
        let row = |i: usize| (s.rows[i].item.id, s.rows[i].value, s.rows[i].lots.clone(), s.rows[i].estimated, s.rows[i].careful);
        assert_eq!(row(0), (iron, 11_200, vec![(100, 2), (10, 3)], false, false));
        assert_eq!(row(1), (sand, 9000, vec![], true, false));
        assert_eq!(row(2), (wheat, 1500, vec![(100, 1)], false, true), "une offre hors de prix ne compte pas pour elle-même");
        assert_eq!((s.unpriced, s.total), (1, 21_700));
        let s = b.stash(&[iron]);
        assert_eq!((s.rows.len(), s.total), (2, 10_500), "ce que le joueur garde ne compte plus");
    }
    #[test]
    fn ce_qui_est_porte_ou_reserve_n_est_pas_a_vendre() {
        let mut b = Bench::new();
        let ring = b.has("Anneau Ouroboulos", 2, &[(1, 40_001)], None);
        let own = |uid, worn| Own { uid, item: ring, effects: vec![(118, 25)], worn };
        b.mill.set_worn("Kiwi-Bleu", &[own(1, true)], NOW).unwrap();
        let scale = b.has("Écailles d'Ouroboulos", 20, &[(1, 801)], None);
        assert_eq!(b.stash(&[]).rows.iter().map(|r| (r.item.id, r.quantity)).collect::<Vec<_>>(), [(ring, 1), (scale, 20)]);
        let need = b.shop.catalog.recipe(ring).unwrap().ingredients.iter().find(|(i, _)| *i == scale).unwrap().1;
        b.shop.set_basket(ring, 1);
        assert_eq!(b.stash(&[]).rows.iter().find(|r| r.item.id == scale).unwrap().quantity, 20 - need);
        // Demandé tel quel.
        b.shop.set_basket(ring, 0);
        b.shop.set_basket(scale, 15);
        assert_eq!(b.stash(&[]).rows.iter().find(|r| r.item.id == scale).unwrap().quantity, 5);
        b.shop.set_basket(scale, 0);
        b.keep.offering = Some(Offering { item: scale, quantity: 4, reward: 10, heads: 3 });
        assert_eq!(b.stash(&[]).rows.iter().find(|r| r.item.id == scale).unwrap().quantity, 8, "trois personnages font l'offrande");
    }
    #[test]
    fn un_personnage_ne_vend_que_ce_qu_il_a() {
        let mut b = Bench::new();
        let ring = b.has("Anneau Ouroboulos", 3, &[(1, 40_001)], None);
        let iron = b.has("Fer", 1000, &[(100, 5001), (10, 401)], None);
        let own = |uid, worn| Own { uid, item: ring, effects: vec![(118, 25)], worn };
        b.mill.set_worn("Prune", &[own(1, true)], NOW).unwrap();
        let of = |b: &Bench, name: &str, has: &[(ItemId, u64)]| {
            let rows = sales(&b.shop, &b.mill, &b.keep, name, &has.iter().copied().collect(), &|_| true, &Demands::default(), NOW);
            rows.into_iter().map(|r| (r.item.id, r.quantity, r.lots)).collect::<Vec<_>>()
        };
        assert_eq!(of(&b, "Prune", &[(ring, 1), (iron, 120)]), [(iron, 120, vec![(100, 1), (10, 2)])], "elle porte son anneau");
        assert_eq!(of(&b, "Kiwi-Bleu", &[(ring, 2), (iron, 10)]), [(ring, 2, vec![(1, 2)]), (iron, 10, vec![(10, 1)])]);
        // À deux, ils ont plus que ce qui est réservé : le reste se vend, chez l'un ou chez l'autre.
        b.shop.set_stock(iron, 220);
        b.shop.set_basket(iron, 130);
        assert_eq!(of(&b, "Prune", &[(iron, 120)]), [(iron, 90, vec![(10, 9)])]);
        assert_eq!(of(&b, "Kiwi-Bleu", &[(iron, 30)]), [(iron, 30, vec![(10, 3)])]);
        b.shop.set_stock(iron, 130);
        assert!(of(&b, "Prune", &[(iron, 100)]).is_empty());
    }
    #[test]
    fn briser_quand_les_runes_valent_plus() {
        let mut b = Bench::new();
        let ring = b.has("Anneau Ouroboulos", 3, &[(1, 101)], None);
        b.has("Rune Fo", 0, &[(1, 1000)], None);
        let own = |uid, force| Own { uid, item: ring, effects: vec![(118, force)], worn: false };
        b.mill.set_gear("Kiwi-Bleu", vec![own(1, 25), own(2, 25), own(3, 25)]).unwrap();
        assert!(b.stash(&[]).rows.iter().all(|r| r.outlet == Outlet::Sell), "coefficient inconnu");
        b.mill.set_coef(ring, Some(100.0), NOW).unwrap();
        b.shop.set_stock(ring, 2);
        let s = b.stash(&[]);
        assert_eq!((s.rows.len(), s.rows[0].outlet, s.rows[0].quantity), (1, Outlet::Crush, 2), "jamais plus que le stock");
        assert!(s.rows[0].value > 200);
        assert_eq!(unsold(&b.shop, &b.mill, &|_| true, None, NOW)[&ring], 3, "ni pour les prix qui bougent");
        assert_eq!(s.rows[0].coef.map(|c| c.at), Some(NOW));
        // Relevé avant-hier : l'objet se vend, et la ligne dit que le brisage est à vérifier.
        b.mill.set_coef(ring, Some(100.0), NOW - 2 * 86_400).unwrap();
        let s = b.stash(&[]);
        assert_eq!((s.rows.len(), s.rows[0].outlet, s.rows[0].coef.map(|c| c.at)), (1, Outlet::Sell, Some(NOW - 2 * 86_400)));
        b.mill.set_coef(ring, Some(100.0), NOW - 8 * 86_400).unwrap();
        assert!(b.stash(&[]).rows[0].coef.is_none());
    }
    #[test]
    fn les_jets_de_chaque_exemplaire_a_vendre() {
        use crate::wire::Stall;
        let mut b = Bench::new();
        let ring = b.has("Anneau Ouroboulos", 3, &[(1, 30_001)], None);
        let own = |uid, force, worn| Own { uid, item: ring, effects: vec![(118, force)], worn };
        let gear = vec![own(1, 25, false), own(2, 1, false), own(3, 24, false), own(4, 25, true)];
        b.mill.set_worn("Prune", &gear, NOW).unwrap();
        b.mill.set_gear("Prune", gear).unwrap();
        assert!(b.stash(&[]).rows[0].jets.is_empty(), "annonces jamais vues");
        let stall = |price, force| Stall { price, effects: vec![(118, force)] };
        let stalls = [stall(30_001, 1), stall(31_000, 1), stall(45_001, 25), stall(46_000, 25)];
        let board = fair::Board::new(&b.mill, ring, &stalls, [], None, NOW);
        b.mill.note(0, ring, &board, &|_| true, NOW).unwrap();
        let jets = |b: &Bench| b.stash(&[]).rows[0].jets.iter().map(|f| f.price).collect::<Vec<_>>();
        assert_eq!(jets(&b), [Some(45_000), Some(30_000)], "un prix par valeur, les plus chers d'abord");
        // Trois à vendre, sans celui qu'elle porte : deux bons et un mauvais.
        b.shop.set_stock(ring, 4);
        assert_eq!(b.stash(&[]).rows[0].value, 45_000 * 2 + 30_000);
        b.shop.set_stock(ring, 3);
        assert_eq!(b.stash(&[]).rows[0].value, 45_000 + 30_000, "le meilleur est peut-être celui qui n'y est plus");
        b.shop.set_stock(ring, 6);
        assert_eq!(b.stash(&[]).rows[0].value, 45_000 * 2 + 30_000 * 3, "jets inconnus : le moins cher");
        // Une seule annonce aussi bonne : son prix se montre, il ne compte pas.
        let board = fair::Board::new(&b.mill, ring, &stalls[..3], [], None, NOW);
        b.mill.note(0, ring, &board, &|_| true, NOW).unwrap();
        assert_eq!((jets(&b), b.stash(&[]).rows[0].value), (vec![Some(45_000), Some(30_000)], 30_000 * 5));
    }
    #[test]
    fn de_beaux_jets_ne_se_brisent_pas_au_prix_du_moins_cher() {
        use crate::wire::Stall;
        let mut b = Bench::new();
        let ring = b.has("Anneau Ouroboulos", 2, &[(1, 101)], None);
        b.has("Rune Fo", 0, &[(1, 1000)], None);
        b.mill.set_coef(ring, Some(10.0), NOW).unwrap();
        let own = |uid, force| Own { uid, item: ring, effects: vec![(118, force)], worn: false };
        b.mill.set_gear("Kiwi-Bleu", vec![own(1, 25), own(2, 15)]).unwrap();
        let runes = b.stash(&[]).rows[0].value;
        assert_eq!((b.stash(&[]).rows.len(), b.stash(&[]).rows[0].outlet), (1, Outlet::Crush), "les runes valent plus que 100 kamas");
        let stall = |price, force| Stall { price, effects: vec![(118, force)] };
        let stalls = [stall(101, 15), stall(102, 15), stall(103, 15), stall(runes + 1, 15), stall(runes + 1, 25), stall(runes + 2, 25)];
        let board = fair::Board::new(&b.mill, ring, &stalls, [], Some(runes), NOW);
        b.mill.note(0, ring, &board, &|_| true, NOW).unwrap();
        let rows = b.stash(&[]).rows;
        assert_eq!(rows.iter().map(|r| (r.outlet, r.quantity)).collect::<Vec<_>>(), [(Outlet::Sell, 1), (Outlet::Crush, 1)], "le beau se vend, l'autre se brise");
        assert_eq!(rows[0].value, runes);
    }
    #[test]
    fn comment_part_le_lot_conseille() {
        use crate::demand::Verdict;
        let mut b = Bench::new();
        let iron = b.has("Fer", 230, &[(100, 5001), (10, 401)], None);
        let mut book = crate::trades::Trades::open(b._dir.path()).0;
        for uid in 0..3 {
            let lot = |uid, quantity| crate::wire::Listing { uid, item: iron, quantity, price: 9, left: crate::wire::SALE_LASTS };
            book.listed(&lot(uid, 100), "Kiwi-Bleu|1", 0, NOW - 9 * 86_400).unwrap();
            book.listed(&lot(uid + 10, 10), "Kiwi-Bleu|1", 0, NOW - 86_400).unwrap();
            book.sold("Kiwi-Bleu", iron, 10, 9, NOW - 80_000).unwrap();
        }
        let demands = Demands::read(book.all(), NOW);
        let s = stash(&b.shop, &b.mill, &b.keep, |_| Vec::new(), &|_| true, &demands, NOW);
        let d = s.rows[0].demand.unwrap();
        assert_eq!((s.rows[0].lots[0].0, d.lot, d.verdict), (100, 100, Verdict::Slow), "les lots de 100 restent en vente, ceux de 10 partent");
        assert!(b.stash(&[]).rows[0].demand.is_none());
    }
    #[test]
    fn un_craft_rapporte_plus_que_l_ingredient() {
        let mut b = Bench::new();
        let ring = b.id("Anneau Ouroboulos");
        for (item, count) in b.shop.catalog.recipe(ring).unwrap().ingredients.clone() {
            b.shop.set_stock(item, count * 2);
            b.shop.exact(item, &BTreeMap::from([(1, Some(10))]), None, NOW).unwrap();
        }
        b.shop.exact(ring, &BTreeMap::from([(1, Some(50_000))]), None, NOW).unwrap();
        let s = b.stash(&[]);
        assert!(!s.rows.is_empty());
        for row in &s.rows {
            let craft = row.craft.as_ref().unwrap();
            assert_eq!((craft.id, craft.ready), (ring, 2));
            assert!(craft.profit > 0);
        }
        // Pas à garder pour un métier trop bas.
        let (job, level) = b.shop.catalog.recipe(ring).map(|r| (r.job, r.level)).unwrap();
        b.shop.apply(Change::JobLevel { job, level: level - 1 });
        assert!(b.stash(&[]).rows.iter().all(|r| r.craft.is_none()));
        b.shop.apply(Change::JobLevel { job, level });
        // Tout est déjà pris par la liste de courses.
        b.shop.set_basket(ring, 2);
        assert!(b.stash(&[]).rows.is_empty());
    }
}
