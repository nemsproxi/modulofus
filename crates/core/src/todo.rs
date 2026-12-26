//! « Que faire maintenant » : une seule liste, toutes sources réunies, de ce qui rapporte le plus de kamas pour le moins de
//! gestes. Chaque source donne au plus une ligne, et un objet n'apparaît que dans une seule.
//!
//! Quand deux sources se contredisent, la plus prudente gagne : les ventes déjà engagées d'abord, puis ce qui fait rentrer
//! des kamas, puis ce qui en dépense.

use crate::batch::on_sale;
use crate::catalog::ItemId;
use crate::demand::Verdict;
use crate::fair::{prudent, Fair};
use crate::moves::Move;
use crate::relist;
use crate::round::greedy;
use crate::trades::Trade;
use crate::watch::Signal;
use crate::workshop::{Idea, ItemView, Outlet, Workshop};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BTreeSet;

const SHOWN: usize = 5;
/// En dessous, ça ne vaut pas d'ouvrir l'HDV.
pub(crate) const LEAST: u64 = 1000;
/// Fabrications comptées, avec ce qui attend déjà : au-delà, le prix baisse avant d'avoir tout vendu.
const BATCH: u64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Lots bientôt rendus, ou déjà revenus.
    Back,
    /// Ventes dépassées, où changer le prix vaut la taxe.
    Behind,
    /// À vendre tant que c'est haut.
    Sell,
    Craft,
    /// Fabriquer puis briser.
    Crush,
    Almanax,
    Buy,
}

#[derive(Clone, Debug, Serialize)]
pub struct Step {
    pub kind: Kind,
    /// Le plus gros de la ligne.
    pub item: ItemView,
    /// Lots, fabrications ou objets.
    pub count: u64,
    /// Autres objets concernés.
    pub others: usize,
    /// Kamas à encaisser, ou gagnés pour un craft, un achat ou une offrande. `None` : pas chiffrable, ou rien à y gagner.
    pub value: Option<u64>,
    /// Pour un achat ou une vente : écart avec le prix habituel, en pour cent.
    pub swing: Option<i64>,
    /// Kamas espérés par geste.
    #[serde(skip)]
    score: u64,
}

/// Offrande du jour, donnée par le calendrier de l'interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Offering {
    pub item: ItemId,
    /// Pour un personnage, comme la récompense.
    pub quantity: u64,
    pub reward: u64,
    /// Personnages qui ne l'ont pas encore faite.
    pub heads: u64,
}

/// Combien l'offrande du jour prendra de cet objet.
pub fn given(offering: Option<Offering>, item: ItemId) -> u64 {
    offering.filter(|o| o.item == item).map_or(0, |o| o.quantity.saturating_mul(o.heads))
}

pub struct Sources<'a> {
    /// Toutes les ventes à revoir.
    pub review: &'a [relist::Line],
    /// Journal du marché suivi.
    pub trades: &'a [Trade],
    pub moves: &'a [Move],
    /// Crafts faisables sans rien acheter.
    pub ideas: &'a [Idea],
    pub signals: &'a [Signal],
    pub offering: Option<Offering>,
    /// Ce que valent les jets de ses équipements à vendre.
    pub jets: &'a [(ItemId, Fair)],
}

/// Kamas espérés par geste : une vente dépassée ou un achat à revendre n'est jamais sûr.
fn score(value: u64, chance: u64, steps: u64) -> u64 {
    value.saturating_mul(chance) / 100 / steps.max(1)
}

/// Les ventes à reprendre, en une ligne, avec le nombre de lots concernés de chacune.
fn sales(kind: Kind, lines: &[(&relist::Line, usize)], tax: impl Fn(u64) -> u64) -> Option<Step> {
    let worth = |(l, lots): &(&relist::Line, usize)| tax(l.put.filter(|_| kind == Kind::Behind).unwrap_or(l.price)).saturating_mul(*lots as u64);
    let (top, _) = lines.iter().max_by_key(|l| worth(l))?;
    let count = lines.iter().map(|(_, lots)| *lots as u64).sum();
    let value = lines.iter().map(worth).sum();
    let items: BTreeSet<ItemId> = lines.iter().map(|(l, _)| l.item.id).collect();
    Some(Step { kind, item: top.item.clone(), count, others: items.len() - 1, value: Some(value), swing: None, score: score(value, 50, 1 + count) })
}

fn swing(price: u64, usual: u64) -> Option<i64> {
    (usual > 0).then(|| ((price as f64 / usual as f64 - 1.0) * 100.0).round() as i64)
}

pub fn rank(shop: &Workshop, from: &Sources, now: i64) -> Vec<Step> {
    let tax = |price: u64| shop.prefs().after_tax(price);
    let mut steps: Vec<Step> = Vec::new();

    let back: Vec<_> = from.review.iter().map(|l| (l, l.ending)).filter(|(_, lots)| *lots > 0).collect();
    // Un prix à mettre n'est donné que s'il est sûr, et que l'écart dépasse la taxe.
    let behind: Vec<_> = from.review.iter().filter(|l| l.rival.is_some() && l.put.is_some()).map(|l| (l, l.count - l.ending)).filter(|(_, lots)| *lots > 0).collect();
    steps.extend(sales(Kind::Back, &back, tax));
    steps.extend(sales(Kind::Behind, &behind, tax));
    // Ce qui ne part pas ne se fabrique pas, ne se rachète pas, et n'est pas si haut qu'il en a l'air.
    let stuck: BTreeSet<ItemId> = from.review.iter().map(|l| l.item.id).collect();

    let high: Vec<&Move> = from.moves.iter().filter(|m| m.up).collect();
    // Il en faut aujourd'hui pour l'offrande.
    let sold = |m: &&&Move| !stuck.contains(&m.item.id) && given(from.offering, m.item.id) == 0;
    steps.extend(high.iter().filter(sold).map(|m| {
        let size = u64::from(m.lot.max(1));
        // Un équipement vaut d'abord ce que valent ses jets.
        let jets = prudent(from.jets.iter().filter(|(item, _)| *item == m.item.id).map(|(_, f)| *f), m.count);
        let rest = m.price.saturating_mul(m.count - jets.len() as u64) / size;
        let value = tax(jets.iter().map(|(price, _)| price).sum::<u64>().saturating_add(rest));
        // Un prix moyen ne dit pas la taille des lots.
        let lots = if m.lot == 0 { greedy(m.count, m.item.equipment).iter().map(|(_, n)| n).sum() } else { m.count.div_ceil(size) };
        Step { kind: Kind::Sell, item: m.item.clone(), count: m.count, others: 0, value: Some(value), swing: swing(m.price, m.usual), score: score(value, 70, 2 + lots) }
    }).max_by_key(|s| s.score));

    let falls = |id: ItemId| from.moves.iter().any(|m| !m.up && m.item.id == id);
    let list = shop.shopping(now);
    // Fabrications possibles une fois servies l'offrande et la liste de courses, sauf pour l'objet lui-même.
    let free = |id: ItemId| {
        let taken = |part: ItemId| {
            let crafts = list.craft.iter().filter(|c| c.item.id != id).filter_map(|c| Some((c.quantity, shop.catalog.recipe(c.item.id)?)));
            let used: u64 = crafts.flat_map(|(times, r)| r.ingredients.iter().filter(|(i, _)| *i == part).map(move |(_, n)| n * times)).sum();
            let asked = shop.prefs().basket.get(&part).copied().unwrap_or(0);
            used + asked + given(from.offering, part)
        };
        let left = |part: ItemId| shop.prefs().stock.get(&part).copied().unwrap_or(0).saturating_sub(taken(part));
        shop.catalog.recipe(id).and_then(|r| r.ingredients.iter().map(|(i, n)| left(*i) / (*n).max(1)).min()).unwrap_or(0)
    };
    let craft = |i: &Idea| {
        let slow = i.demand.is_some_and(|d| d.verdict == Verdict::Slow);
        let sure = !i.old && !i.estimated && !i.careful && !slow && i.ready > 0;
        // Un ingrédient au plus haut se vend tel quel.
        let recipe = shop.catalog.recipe(i.item.id).filter(|r| shop.able(r))?;
        let better = recipe.ingredients.iter().any(|(id, _)| high.iter().any(|m| m.item.id == *id));
        // Le relevé d'un autre joueur ne décide de rien.
        let lent = i.shared || shop.offers(i.item.id).iter().any(|o| o.shared);
        if !sure || better || lent || relist::blind(shop, from.trades, recipe) || stuck.contains(&i.item.id) || falls(i.item.id) {
            return None;
        }
        // Brisé, il n'attend pas d'acheteur.
        let sold = i.outlet == Outlet::Sell;
        let waiting = if sold { shop.prefs().stock.get(&i.item.id).copied().unwrap_or(0) + on_sale(from.trades, i.item.id, now) } else { 0 };
        let count = i.ready.min(free(i.item.id)).min(BATCH.saturating_sub(waiting));
        if count == 0 {
            return None;
        }
        let value = u64::try_from(i.profit).ok()?.saturating_mul(count);
        let known = i.outlet == Outlet::Crush || i.demand.is_some_and(|d| d.verdict != Verdict::Unsure);
        let kind = if i.outlet == Outlet::Crush { Kind::Crush } else { Kind::Craft };
        Some(Step { kind, item: i.item.clone(), count, others: 0, value: Some(value), swing: None, score: score(value, if known { 90 } else { 50 }, 4 + count) })
    };
    let craft = from.ideas.iter().filter_map(craft).max_by_key(|s| s.score);
    let used: BTreeSet<ItemId> = craft.iter().map(|s| s.item.id).chain(high.iter().map(|m| m.item.id)).collect();
    steps.extend(craft);

    // Un équipement pas cher a surtout de mauvais jets.
    let cheap = from.signals.iter().filter(|s| !s.shared && !s.item.equipment).filter_map(|s| Some((&s.item, s.price, s.usual?, u64::from(s.lot), tax(s.usual?).checked_sub(s.price)?)));
    let stock = from.moves.iter().filter(|m| !m.up).map(|m| (&m.item, m.price, m.usual, m.count, m.stake));
    let buys = cheap.chain(stock).filter(|(item, ..)| !stuck.contains(&item.id) && !used.contains(&item.id));
    steps.extend(buys.map(|(item, price, usual, count, gain)| {
        Step { kind: Kind::Buy, item: item.clone(), count, others: 0, value: Some(gain), swing: swing(price, usual), score: score(gain, 60, 3) }
    }).max_by_key(|s| s.score));

    steps.retain(|s| s.value.is_some_and(|v| v >= LEAST));
    steps.extend(from.offering.and_then(|o| gift(shop, o, now)));
    steps.sort_by_key(|s| Reverse(s.score));
    steps.truncate(SHOWN);
    steps
}

/// L'offrande se fait aussi pour sa quête : sans bénéfice, elle reste, à la fin.
fn gift(shop: &Workshop, o: Offering, now: i64) -> Option<Step> {
    let item = shop.view_id(o.item).filter(|_| o.heads > 0)?;
    let count = o.quantity.saturating_mul(o.heads);
    let missing = count.saturating_sub(shop.prefs().stock.get(&o.item).copied().unwrap_or(0));
    let cost = if missing == 0 { Some(0) } else { shop.costs(&[(o.item, missing)], now).pop().flatten().filter(|c| c.missing == 0 && !c.shared).map(|c| c.total) };
    let value = cost.and_then(|c| o.reward.saturating_mul(o.heads).checked_sub(c)).filter(|v| *v > 0);
    Some(Step { kind: Kind::Almanax, item, count, others: 0, value, swing: None, score: score(value.unwrap_or(0), 100, 2 + 3 * o.heads) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demand::Demands;
    use crate::prices::Offer;
    use crate::watch::DAY;
    use crate::workshop::IdeaFilter;
    use std::collections::{BTreeMap, HashMap};

    const NOW: i64 = 1000 * DAY;

    struct Bench {
        shop: Workshop,
        review: Vec<relist::Line>,
        trades: Vec<Trade>,
        moves: Vec<Move>,
        signals: Vec<Signal>,
        offering: Option<Offering>,
        jets: Vec<(ItemId, Fair)>,
        iron: ItemId,
        ring: ItemId,
        _dir: tempfile::TempDir,
    }
    impl Bench {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let shop = Workshop::open(dir.path()).0;
            let id = |name: &str| shop.catalog.named(name).unwrap().id;
            Self { iron: id("Fer"), ring: id("Anneau Ouroboulos"), review: vec![], trades: vec![], moves: vec![], signals: vec![], offering: None, jets: vec![], shop, _dir: dir }
        }
        fn item(&self, id: ItemId) -> ItemView {
            self.shop.view_id(id).unwrap()
        }
        /// Vente en cours à revoir : un rival, un prix à mettre, un retour prévu.
        fn sale(&mut self, id: ItemId, price: u64, count: usize, put: Option<u64>, ends_in: Option<i64>) {
            let rival = Some(Offer { lot: 100, price: price - 1000, at: NOW, shared: false });
            let ending = if ends_in.is_some_and(|d| d <= 1) { count } else { 0 };
            self.review.push(relist::Line { item: self.item(id), lot: 100, price, count, sellers: BTreeSet::new(), rival, slow: None, ends_in, ending, above: None, put, too_low: put.is_none() });
        }
        fn moved(&mut self, id: ItemId, up: bool) {
            let (price, usual) = if up { (6000, 4000) } else { (3000, 4000) };
            self.moves.push(Move { item: self.item(id), up, lot: 100, price, usual, at: NOW, count: 1000, stake: price.abs_diff(usual) * 10 });
        }
        fn cheap(&mut self, id: ItemId, shared: bool) {
            self.signals.push(Signal { item: self.item(id), lot: 100, price: 20_000, at: NOW, shared, usual: Some(40_000), goal: None, new: true });
        }
        /// De quoi fabriquer des anneaux tout de suite, avec bénéfice.
        fn craftable(&mut self, times: u64) {
            for (item, n) in self.shop.catalog.recipe(self.ring).unwrap().ingredients.clone() {
                self.shop.exact(item, &BTreeMap::from([(1, Some(10))]), None, NOW).unwrap();
                self.shop.set_stock(item, n * times);
            }
            self.shop.exact(self.ring, &BTreeMap::from([(1, Some(40_000))]), None, NOW).unwrap();
        }
        fn rank(&self) -> Vec<Step> {
            let ideas = self.shop.ideas(&IdeaFilter { ready: true, ..Default::default() }, |_| None, &Demands::default(), NOW);
            rank(&self.shop, &Sources { review: &self.review, trades: &self.trades, moves: &self.moves, ideas: &ideas, signals: &self.signals, offering: self.offering, jets: &self.jets }, NOW)
        }
        fn kinds(&self) -> Vec<Kind> {
            self.rank().iter().map(|s| s.kind).collect()
        }
    }

    #[test]
    fn une_ligne_par_source_et_cinq_au_plus() {
        let mut b = Bench::new();
        assert!(b.rank().is_empty());
        let other = |b: &Bench, name: &str| b.shop.catalog.named(name).unwrap().id;
        let (coal, copper, bronze, sand) = (other(&b, "Bois de Frêne"), other(&b, "Cuivre"), other(&b, "Bronze"), other(&b, "Sable Fin"));
        b.sale(b.iron, 50_000, 2, Some(45_000), None);
        b.sale(coal, 90_000, 1, Some(80_000), None);
        b.sale(copper, 70_000, 1, None, Some(1));
        b.moved(bronze, true);
        b.cheap(sand, false);
        b.craftable(3);
        b.offering = Some(Offering { item: 2275, quantity: 1, reward: 900, heads: 1 });
        let steps = b.rank();
        assert_eq!(steps.len(), 5);
        let behind = steps.iter().find(|s| s.kind == Kind::Behind).unwrap();
        assert_eq!((behind.count, behind.others, behind.value), (3, 1, Some(2 * 44_100 + 78_400)), "taxe déduite");
        assert_eq!(behind.item.id, b.iron, "la plus grosse somme");
        assert_eq!(steps.iter().find(|s| s.kind == Kind::Back).unwrap().item.id, copper);
        assert!(steps.iter().all(|s| s.kind != Kind::Almanax), "sans prix connu, l'offrande passe après");
        assert!(steps.windows(2).all(|w| w[0].score >= w[1].score));
    }
    #[test]
    fn un_equipement_a_vendre_vaut_ses_jets() {
        let mut b = Bench::new();
        let up = Move { item: b.item(b.ring), up: true, lot: 1, price: 30_000, usual: 20_000, at: NOW, count: 2, stake: 20_000 };
        b.moves.push(up);
        assert_eq!(b.rank()[0].value, Some(58_800), "deux au moins cher, taxe déduite");
        b.jets = vec![(b.ring, Fair { price: Some(45_000), sure: true, ..Fair::default() }), (b.iron, Fair { price: Some(9), sure: true, ..Fair::default() })];
        assert_eq!(b.rank()[0].value, Some(73_500));
    }
    #[test]
    fn un_seul_lot_qui_revient_ne_compte_pas_pour_tous() {
        let mut b = Bench::new();
        b.sale(b.iron, 5000, 39, Some(4500), Some(1));
        b.review[0].ending = 1;
        let steps = b.rank();
        assert_eq!(steps.iter().map(|s| (s.kind, s.count, s.value)).collect::<Vec<_>>(), [(Kind::Behind, 38, Some(38 * 4410)), (Kind::Back, 1, Some(4900))]);
    }
    #[test]
    fn un_craft_au_dessus_de_son_niveau_ne_se_propose_pas() {
        let mut b = Bench::new();
        b.craftable(3);
        let (job, level) = b.shop.catalog.recipe(b.ring).map(|r| (r.job, r.level)).unwrap();
        b.shop.apply(crate::workshop::Change::JobLevel { job, level });
        assert_eq!(b.kinds(), [Kind::Craft]);
        b.shop.apply(crate::workshop::Change::JobLevel { job, level: level - 1 });
        assert!(b.kinds().is_empty());
    }
    #[test]
    fn ce_qui_attend_deja_d_etre_vendu_ne_se_refabrique_pas() {
        let mut b = Bench::new();
        b.craftable(30);
        let count = |b: &Bench| b.rank().first().map(|s| s.count);
        assert_eq!(count(&b), Some(10));
        b.shop.set_stock(b.ring, 4);
        let mut book = crate::trades::Trades::open(b._dir.path()).0;
        for uid in 0..3 {
            book.listed(&crate::wire::Listing { uid, item: b.ring, quantity: 1, price: 40_000, left: 9 * DAY }, "Prune|1", 200, NOW).unwrap();
        }
        b.trades = book.all().to_vec();
        assert_eq!(count(&b), Some(3), "quatre dans les sacs, trois en vente");
        b.shop.set_stock(b.ring, 9);
        assert_eq!(count(&b), None);
    }
    #[test]
    fn son_propre_lot_trop_bas_ne_dit_pas_ce_que_coute_l_ingredient() {
        let mut b = Bench::new();
        b.craftable(3);
        let part = b.shop.catalog.recipe(b.ring).unwrap().ingredients[0].0;
        let mut book = crate::trades::Trades::open(b._dir.path()).0;
        book.listed(&crate::wire::Listing { uid: 1, item: part, quantity: 1, price: 10, left: 9 * DAY }, "Prune|1", 200, NOW - 60).unwrap();
        b.trades = book.all().to_vec();
        b.shop.exact(part, &BTreeMap::new(), Some(11), NOW).unwrap();
        assert_eq!(b.kinds(), [Kind::Craft], "au prix du marché");
        b.shop.exact(part, &BTreeMap::new(), Some(30), NOW + 700).unwrap();
        assert!(b.kinds().is_empty(), "le vendeur suivant demande bien plus");
        b.trades.clear();
        assert_eq!(b.kinds(), [Kind::Craft], "l'annonce d'un autre se prend à ce prix");
    }
    #[test]
    fn les_kamas_par_geste_decident() {
        let mut b = Bench::new();
        let coal = b.shop.catalog.named("Bois de Frêne").unwrap().id;
        // Quarante petits lots à reprendre un par un, ou un craft tout prêt.
        b.sale(coal, 5000, 40, Some(4500), None);
        b.craftable(3);
        assert_eq!(b.kinds(), [Kind::Craft, Kind::Behind]);
        assert!(b.rank()[1].value > b.rank()[0].value);
    }
    #[test]
    fn un_ecart_qui_ne_vaut_pas_la_taxe_ou_un_piege_ne_dit_rien() {
        let mut b = Bench::new();
        b.sale(b.iron, 50_000, 1, None, None);
        assert!(b.rank().is_empty(), "le moins cher est anormal : mieux vaut attendre");
        b.review.clear();
        b.sale(b.iron, 50_000, 1, None, Some(2));
        assert!(b.rank().is_empty(), "après-demain, on verra");
    }
    #[test]
    fn en_cas_de_desaccord_le_plus_prudent_gagne() {
        // Déjà en vente et dépassé : ni à revendre au plus haut, ni à racheter, ni à fabriquer.
        let mut b = Bench::new();
        b.sale(b.iron, 50_000, 1, Some(45_000), None);
        b.moved(b.iron, true);
        b.cheap(b.iron, false);
        assert_eq!(b.kinds(), [Kind::Behind]);
        b.review.clear();
        assert_eq!(b.kinds(), [Kind::Sell], "monté pour de bon : pas à acheter non plus");
        let mut b = Bench::new();
        b.craftable(3);
        assert_eq!(b.kinds(), [Kind::Craft]);
        b.sale(b.ring, 40_000, 1, None, None);
        assert!(b.kinds().is_empty(), "le précédent ne part pas");
        b.review.clear();
        let part = b.shop.catalog.recipe(b.ring).unwrap().ingredients[0].0;
        b.moved(part, true);
        assert_eq!(b.kinds(), [Kind::Sell], "l'ingrédient est au plus haut");
        b.moves.clear();
        b.moved(b.ring, false);
        assert!(!b.kinds().contains(&Kind::Craft), "l'objet fabriqué baisse");
        // Ce qu'il faut pour l'offrande du jour ne se vend pas.
        let mut b = Bench::new();
        b.moved(b.iron, true);
        b.offering = Some(Offering { item: b.iron, quantity: 5, reward: 10, heads: 1 });
        assert_eq!(b.kinds(), [Kind::Almanax]);
    }
    #[test]
    fn un_prix_vu_par_un_autre_ne_decide_de_rien() {
        let mut b = Bench::new();
        b.cheap(b.iron, true);
        assert!(b.rank().is_empty());
        b.craftable(1);
        let theirs = Offer { lot: 1, price: 60_000, at: NOW + 3000, shared: true };
        b.shop.set_shared(HashMap::from([(0, HashMap::from([((b.ring, 1), theirs)]))]));
        assert!(b.rank().is_empty());
    }
    #[test]
    fn un_ingredient_au_prix_d_un_autre_ne_lance_pas_de_craft() {
        // Un ingrédient, puis un ingrédient d'ingrédient.
        for deep in [false, true] {
            let mut b = Bench::new();
            b.craftable(1);
            let part = b.shop.catalog.recipe(b.ring).unwrap().ingredients.iter().map(|(i, _)| *i).find(|i| !deep || b.shop.catalog.recipe(*i).is_some()).unwrap();
            let mut item = part;
            if deep {
                b.shop.exact(part, &BTreeMap::from([(1, Some(5000))]), None, NOW).unwrap();
                let below = b.shop.catalog.recipe(part).unwrap().ingredients.clone();
                below.iter().for_each(|(i, _)| { b.shop.exact(*i, &BTreeMap::from([(1, Some(10))]), None, NOW - DAY / 2).unwrap(); });
                item = below[0].0;
            }
            assert_eq!(b.kinds(), [Kind::Craft]);
            let theirs = Offer { lot: 1, price: 9, at: NOW + 3000, shared: true };
            b.shop.set_shared(HashMap::from([(0, HashMap::from([((item, 1), theirs)]))]));
            assert!(b.kinds().is_empty(), "{deep}");
            // Une offrande à acheter au prix d'un autre : aucun gain annoncé.
            b.offering = Some(Offering { item, quantity: 1, reward: 9000, heads: 1 });
            b.shop.set_stock(item, 0);
            assert_eq!(b.rank()[0].value, None);
        }
    }
    #[test]
    fn un_achat_a_revendre_paie_la_taxe() {
        let mut b = Bench::new();
        b.cheap(b.iron, false);
        assert_eq!(b.rank()[0].value, Some(19_200));
        // Sous le prix choisi par le joueur, mais la taxe prend plus que l'écart.
        b.signals[0].price = 39_000;
        b.signals[0].goal = Some(39_500);
        assert_eq!(b.rank().iter().map(|s| s.value).collect::<Vec<_>>(), []);
        b.moved(b.iron, false);
        assert_eq!(b.rank()[0].value, Some(10_000), "un ingrédient n'est pas revendu");
    }
    #[test]
    fn un_prix_moyen_monte_se_vend_en_gros_lots() {
        let mut b = Bench::new();
        let coal = b.shop.catalog.named("Bois de Frêne").unwrap().id;
        b.moves.push(Move { item: b.item(b.iron), up: true, lot: 0, price: 60, usual: 40, at: NOW, count: 10_000, stake: 200_000 });
        // Dix mises en vente à 58 800, contre une petite vente dépassée.
        b.sale(coal, 30_000, 1, Some(29_000), None);
        assert_eq!(b.kinds(), [Kind::Sell, Kind::Behind]);
        b.moves[0].item = b.item(b.ring);
        assert_eq!(b.kinds(), [Kind::Behind, Kind::Sell], "un équipement se vend un par un");
    }
    #[test]
    fn un_craft_laisse_ce_que_l_offrande_et_les_courses_utilisent() {
        let mut b = Bench::new();
        b.craftable(5);
        let parts = b.shop.catalog.recipe(b.ring).unwrap().ingredients.clone();
        let count = |b: &Bench| b.rank().iter().find(|s| s.kind == Kind::Craft).map(|s| s.count);
        assert_eq!(count(&b), Some(5));
        // Un peu plus d'une recette part en offrande.
        b.offering = Some(Offering { item: parts[0].0, quantity: parts[0].1 + 1, reward: 10, heads: 1 });
        assert_eq!(count(&b), Some(3));
        b.offering = b.offering.map(|o| Offering { heads: 0, ..o });
        assert_eq!(count(&b), Some(5), "déjà faite");
        // La liste demande une ressource telle quelle.
        let raw = parts.iter().find(|(i, _)| b.shop.catalog.recipe(*i).is_none()).unwrap();
        b.shop.set_basket(raw.0, raw.1 * 4);
        assert_eq!(count(&b), Some(1));
        b.shop.set_basket(raw.0, 0);
        // Elle demande un autre objet qui se fait avec.
        let ring = b.ring;
        let other = b.shop.catalog.recipes().find(|r| r.item != ring && r.ingredients.iter().any(|(i, n)| *i == raw.0 && *n <= raw.1 * 5)).unwrap().item;
        b.shop.set_basket(other, 1000);
        assert_eq!(count(&b), None);
        b.shop.set_basket(other, 0);
        // Elle demande cet objet même : ses ingrédients sont là pour lui.
        b.shop.set_basket(ring, 5);
        assert_eq!(count(&b), Some(5));
    }
    #[test]
    fn l_offrande_du_jour_compte_ce_qui_manque() {
        let mut b = Bench::new();
        b.shop.exact(b.iron, &BTreeMap::from([(1, Some(100))]), None, NOW).unwrap();
        b.shop.set_stock(b.iron, 5);
        b.offering = Some(Offering { item: b.iron, quantity: 10, reward: 3000, heads: 2 });
        assert_eq!(b.rank().iter().map(|s| (s.kind, s.count, s.value)).collect::<Vec<_>>(), [(Kind::Almanax, 20, Some(4500))]);
        b.offering = Some(Offering { reward: 10, ..b.offering.unwrap() });
        assert_eq!(b.rank()[0].value, None, "à perte : pas de gain annoncé, mais la quête reste");
        b.offering = Some(Offering { heads: 0, ..b.offering.unwrap() });
        assert!(b.rank().is_empty(), "déjà faite");
    }
}
