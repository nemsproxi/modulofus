//! Fournée du jour : quoi fabriquer aujourd'hui et combien, sans noyer l'HDV ni vider la bourse. Seulement d'après des prix
//! récents que le joueur a vus lui-même : un prix moyen, ancien ou venu d'un autre joueur ne fait dépenser personne.

use crate::catalog::{ItemId, Recipe};
use crate::cost::Cost;
use crate::demand::{Demand, Demands, Verdict};
use crate::trades::{State, Trade};
use crate::workshop::{ItemView, Workshop};
use serde::Serialize;
use std::cmp::Reverse;

/// Fabrications proposées, et candidats essayés avant de s'arrêter.
const MOST: usize = 5;
const TRIES: usize = 60;
/// Bénéfice minimum, en pour cent du coût : moins, un prix qui bouge le mange.
const WORTH: i64 = 10;

/// Objet à fabriquer pour le vendre par lots de `lot`.
#[derive(Clone, Debug, Serialize)]
pub struct Pick {
    pub item: ItemView,
    pub quantity: u64,
    pub lot: u32,
    /// Vente après taxe, moins le coût, ton stock compté à sa valeur.
    pub profit: i64,
    pub demand: Option<Demand>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Batch {
    pub picks: Vec<Pick>,
    /// À acheter pour tout faire, une fois servi dans le stock.
    pub outlay: u64,
    pub profit: i64,
}

/// Lots que l'HDV absorbe sans attendre, d'après les ventes du joueur. Un objet jamais vendu s'essaie avec un seul.
fn room(demand: Option<&Demand>) -> u64 {
    match demand.map(|d| d.verdict) {
        Some(Verdict::Quick) => 3,
        Some(Verdict::Steady) => 2,
        Some(Verdict::Unsure) | None => 1,
        Some(Verdict::Slow) => 0,
    }
}

/// `trades` : journal du marché suivi. `purse` : kamas à ne pas dépasser. Ce qui est déjà dans les courses n'est pas proposé.
pub fn batch(shop: &Workshop, trades: &[Trade], demands: &Demands, purse: Option<u64>, now: i64) -> Batch {
    let prefs = shop.prefs();
    let calc = shop.calc();
    let fresh = |at: i64| now - at <= prefs.old_after * 3600;
    let sure = |c: &Cost| c.complete() && !c.shared && !c.estimated && !c.suspicious && c.oldest.is_none_or(fresh);
    // Déjà en vente ou dans les sacs : autant de moins à fabriquer.
    let waiting = |item: ItemId| {
        let listed: u64 = trades.iter().filter(|t| t.item == item && t.state == State::Listed).map(|t| t.quantity).sum();
        listed + prefs.stock.get(&item).copied().unwrap_or(0)
    };
    let pick = |recipe: &Recipe| {
        let (item, view) = (recipe.item, shop.view_id(recipe.item)?);
        let usual = shop.average(item).map(|a| a.price);
        let ways = shop.offers(item).into_iter().filter(|o| !o.shared && fresh(o.at) && !shop.suspicious(item, o.lot) && (o.lot == 1 || !view.equipment));
        let ways = ways.filter_map(|offer| {
            let lot = u64::from(offer.lot);
            let demand = demands.near(item, lot);
            let quantity = (room(demand.as_ref()) * lot).saturating_sub(waiting(item)) / lot * lot;
            let cost = calc.craft(item, quantity).filter(|c| quantity > 0 && sure(c))?;
            // Une offre seule et hors de prix ne se vendra pas : au plus une fois et demie le prix moyen.
            let price = usual.map_or(offer.price, |u| offer.price.min(u.saturating_mul(lot).saturating_mul(3) / 2));
            let profit = (prefs.after_tax(price.saturating_sub(1)) * (quantity / lot)) as i64 - cost.total as i64;
            (profit > 0 && profit.saturating_mul(100) >= (cost.total as i64).saturating_mul(WORTH)).then_some((profit, offer.lot, quantity, demand))
        });
        let (profit, lot, quantity, demand) = ways.max_by_key(|(profit, lot, ..)| (*profit, Reverse(*lot)))?;
        Some(Pick { item: view, quantity, lot, profit, demand })
    };
    let wanted = |r: &&Recipe| calc.can_craft(r) && !prefs.basket.contains_key(&r.item);
    let mut list: Vec<Pick> = shop.catalog.recipes().filter(wanted).filter_map(pick).collect();
    list.sort_by(|a, b| (Demand::rank(a.demand.as_ref()), Reverse(a.profit), &a.item.name).cmp(&(Demand::rank(b.demand.as_ref()), Reverse(b.profit), &b.item.name)));
    // Les courses déjà prévues prennent leur part du stock.
    let mut targets: Vec<(ItemId, u64)> = prefs.basket.iter().map(|(i, n)| (*i, *n)).collect();
    let before = calc.plan(&targets, &prefs.stock).total;
    let mut batch = Batch::default();
    for pick in list.into_iter().take(TRIES) {
        targets.push((pick.item.id, pick.quantity));
        let outlay = calc.plan(&targets, &prefs.stock).total.saturating_sub(before);
        if purse.is_some_and(|p| outlay > p) {
            targets.pop();
            continue;
        }
        batch.outlay = outlay;
        batch.profit += pick.profit;
        batch.picks.push(pick);
        if batch.picks.len() == MOST {
            break;
        }
    }
    batch
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prices::Offer;
    use crate::trades::Trades;
    use crate::wire::{Listing, SALE_LASTS};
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
            batch(&self.shop, self.book.all(), &Demands::read(self.book.all(), NOW), purse, NOW)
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
        let late = |now| batch(&b.shop, &[], &Demands::default(), None, now).picks.len();
        assert_eq!((late(NOW + 23 * 3600), late(NOW + 25 * 3600)), (1, 0), "prix anciens");
        let mut b = Bench::new();
        let theirs = HashMap::from([(b.shop.market(), HashMap::from([((b.ring, 1), Offer { lot: 1, price: 110_000, at: NOW + 9000, shared: true })]))]);
        b.shop.set_shared(theirs);
        assert_eq!(b.shop.offers(b.ring)[0].price, 110_000);
        assert!(batch(&b.shop, &[], &Demands::default(), None, NOW + 9000).picks.is_empty(), "un autre joueur ne décide pas de ce que tu fabriques");
        let first = b.shop.catalog.recipe(b.ring).unwrap().ingredients[0].0;
        let theirs = HashMap::from([(b.shop.market(), HashMap::from([((first, 1), Offer { lot: 1, price: 250, at: NOW + 9000, shared: true })]))]);
        b.shop.set_shared(theirs);
        assert!(batch(&b.shop, &[], &Demands::default(), None, NOW + 9000).picks.is_empty(), "ni de ce que ça te coûte");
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
        b.shop.set_basket(b.ring, 1);
        assert!(b.get(None).picks.is_empty(), "déjà dans les courses");
    }
}
