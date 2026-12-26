//! Coût d'un achat ou d'un craft.

use crate::catalog::{Catalog, ItemId, JobId, Recipe};
use crate::prices::{Journal, Offer, AVERAGE, LOTS};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Purchase {
    pub total: u64,
    /// Quantité obtenue, surplus compris.
    pub quantity: u64,
    /// (taille du lot, nombre de lots), du plus grand au plus petit.
    pub lots: Vec<(u32, u64)>,
}

/// Combinaison de lots la moins chère qui couvre `need`.
///
/// Chaque taille de lot divise la suivante. Un grand lot est donc soit inutile, soit pris autant de fois
/// qu'il entre dans le besoin, soit une fois de plus pour couvrir le reste.
pub fn buy(offers: &[Offer], need: u64) -> Option<Purchase> {
    let offers = &offers[..offers.len().min(LOTS.len())];
    let best = combine(offers, need)?;
    let lots = offers.iter().zip(best.counts).rev().filter(|(_, count)| *count > 0).map(|(o, count)| (o.lot, count));
    Some(Purchase { total: best.total, quantity: best.quantity, lots: lots.collect() })
}

/// Nombre de lots de chaque offre. Sans rien allouer : un classement de crafts en compare des dizaines de milliers.
#[derive(Clone, Copy, Default)]
struct Combo {
    total: u64,
    quantity: u64,
    counts: [u64; LOTS.len()],
}

fn combine(offers: &[Offer], need: u64) -> Option<Combo> {
    if need == 0 {
        return Some(Combo::default());
    }
    let (big, small) = offers.split_last()?;
    let size = u64::from(big.lot);
    let with = |count: u64, rest: Option<Combo>| {
        rest.map(|mut c| {
            c.counts[small.len()] = count;
            c.total = c.total.saturating_add(count.saturating_mul(big.price));
            c.quantity = c.quantity.saturating_add(count.saturating_mul(size));
            c
        })
    };
    let (fits, rest) = (need / size, need % size);
    if small.is_empty() {
        return with(fits + u64::from(rest > 0), Some(Combo::default()));
    }
    // À égalité, le premier l'emporte. Un choix pareil au précédent n'est pas recalculé.
    let better = |a: Option<Combo>, b: Option<Combo>| match (a, b) {
        (Some(a), Some(b)) => Some(if (b.total, b.quantity) < (a.total, a.quantity) { b } else { a }),
        (a, b) => a.or(b),
    };
    let mut best = combine(small, need);
    if fits > 0 {
        best = better(best, with(fits, combine(small, rest)));
    }
    if rest > 0 {
        best = better(best, with(fits + 1, Some(Combo::default())));
    }
    best
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Buy,
    Craft,
    Unknown,
}

/// Choix imposé par le joueur pour un ingrédient.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Force {
    Buy,
    Craft,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cost {
    pub total: u64,
    pub way: Way,
    /// Repose sur un prix moyen, faute d'offre relevée.
    pub estimated: bool,
    /// Date du plus vieux prix utilisé.
    pub oldest: Option<i64>,
    /// Objets sans aucun prix. Le total est alors incomplet.
    pub missing: Vec<ItemId>,
    pub lots: Vec<(u32, u64)>,
    /// Unités achetées en trop, faute de plus petit lot intéressant.
    pub surplus: u64,
    /// Un prix utilisé est très différent des précédents.
    pub suspicious: bool,
    /// Un prix utilisé vient d'un autre joueur.
    pub shared: bool,
    /// Un sous-craft n'a pas pu être comparé : il manque des prix d'ingrédients.
    pub uncompared: bool,
    /// Un sous-craft serait moins cher, mais les métiers du joueur ne le permettent pas.
    pub blocked: bool,
    /// Lots identiques à acheter, au plus, pour une même ressource. Rien ne dit que l'HDV en a autant à ce prix.
    pub deepest: u64,
}

impl Cost {
    pub fn complete(&self) -> bool {
        self.missing.is_empty()
    }

    fn empty(way: Way) -> Self {
        Self {
            total: 0,
            way,
            estimated: false,
            oldest: None,
            missing: Vec::new(),
            lots: Vec::new(),
            surplus: 0,
            suspicious: false,
            shared: false,
            uncompared: false,
            blocked: false,
            deepest: 0,
        }
    }

    fn add(&mut self, other: &Cost) {
        self.total = self.total.saturating_add(other.total);
        self.estimated |= other.estimated;
        self.suspicious |= other.suspicious;
        self.shared |= other.shared;
        self.uncompared |= other.uncompared;
        self.blocked |= other.blocked;
        self.deepest = self.deepest.max(other.deepest);
        self.oldest = self.oldest.into_iter().chain(other.oldest).min();
        for item in &other.missing {
            if !self.missing.contains(item) {
                self.missing.push(*item);
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Line {
    pub item: ItemId,
    pub quantity: u64,
    pub cost: Cost,
}

/// Liste de courses.
#[derive(Clone, Debug)]
pub struct Plan {
    pub buy: Vec<Line>,
    /// (objet, nombre de fabrications), dans l'ordre où les faire.
    pub craft: Vec<(ItemId, u64)>,
    pub total: u64,
    pub estimated: bool,
    pub suspicious: bool,
    pub oldest: Option<i64>,
    pub missing: Vec<ItemId>,
}

/// « Base » regroupe les recettes que tout le monde peut faire : elle n'a pas de niveau.
pub const BASE_JOB: JobId = 1;

#[derive(Clone, Copy)]
pub struct Calculator<'a> {
    pub catalog: &'a Catalog,
    pub journal: &'a Journal,
    /// Niveaux de métier du joueur. `None` : tous les sous-crafts sont permis.
    pub jobs: Option<&'a BTreeMap<JobId, u16>>,
    /// Quantité produite par fabrication, quand ce n'est pas 1.
    pub yields: &'a BTreeMap<ItemId, u64>,
    pub forced: &'a BTreeMap<ItemId, Force>,
    /// Seulement les offres vues par le joueur lui-même.
    pub own: bool,
}

impl Calculator<'_> {
    pub fn can_craft(&self, recipe: &Recipe) -> bool {
        recipe.job == BASE_JOB || self.jobs.is_none_or(|jobs| jobs.get(&recipe.job).is_some_and(|level| *level >= recipe.level))
    }

    fn crafts(&self, item: ItemId, quantity: u64) -> u64 {
        quantity.div_ceil(self.yields.get(&item).copied().unwrap_or(1).max(1))
    }

    /// Achat seul, au prix des lots ou à défaut au prix moyen.
    pub fn purchase(&self, item: ItemId, quantity: u64) -> Cost {
        let offers = if self.own { self.journal.own(item) } else { self.journal.known(item) };
        let mut cost = Cost::empty(Way::Buy);
        if let Some(p) = buy(&offers, quantity) {
            let used = |o: &&Offer| p.lots.iter().any(|(lot, _)| *lot == o.lot);
            cost.oldest = offers.iter().filter(used).map(|o| o.at).min();
            cost.shared = offers.iter().filter(used).any(|o| o.shared);
            cost.suspicious = p.lots.iter().any(|(lot, _)| self.journal.suspicious(item, *lot));
            cost.total = p.total;
            cost.surplus = p.quantity.saturating_sub(quantity);
            cost.deepest = p.lots.iter().map(|(_, n)| *n).max().unwrap_or(0);
            cost.lots = p.lots;
        } else if let Some(average) = self.journal.average(item) {
            cost.total = average.price.saturating_mul(quantity);
            cost.estimated = true;
            cost.suspicious = self.journal.suspicious(item, AVERAGE);
            cost.oldest = Some(average.at);
        } else {
            cost.way = Way::Unknown;
            cost.missing.push(item);
        }
        cost
    }

    /// Fabrication, chaque ingrédient étant acheté ou fabriqué selon le moins cher.
    /// `None` si l'objet n'a pas de recette.
    pub fn craft(&self, item: ItemId, quantity: u64) -> Option<Cost> {
        self.craft_with(item, quantity, &|_| 0)
    }

    /// Ce qu'il reste à payer pour fabriquer, une fois servi dans le stock.
    pub fn craft_from(&self, item: ItemId, quantity: u64, stock: &BTreeMap<ItemId, u64>) -> Option<Cost> {
        self.craft_with(item, quantity, &|i| stock.get(&i).copied().unwrap_or(0))
    }

    /// Comme `craft`, en déduisant de chaque ingrédient ce que `owned` annonce.
    fn craft_with(&self, item: ItemId, quantity: u64, owned: &dyn Fn(ItemId) -> u64) -> Option<Cost> {
        let recipe = self.catalog.recipe(item)?;
        let crafts = self.crafts(item, quantity);
        let mut cost = Cost::empty(Way::Craft);
        for (ingredient, count) in &recipe.ingredients {
            cost.add(&self.cost(*ingredient, count.saturating_mul(crafts).saturating_sub(owned(*ingredient))));
        }
        Some(cost)
    }

    /// Le moins cher entre l'achat et la fabrication.
    pub fn cost(&self, item: ItemId, quantity: u64) -> Cost {
        self.cost_with(item, quantity, &|_| 0)
    }

    fn cost_with(&self, item: ItemId, quantity: u64, owned: &dyn Fn(ItemId) -> u64) -> Cost {
        let mut bought = self.purchase(item, quantity);
        let Some(recipe) = self.catalog.recipe(item).filter(|_| quantity > 0) else { return bought };
        let forced = self.forced.get(&item);
        if forced == Some(&Force::Buy) {
            return bought;
        }
        let Some(crafted) = self.craft_with(item, quantity, owned) else { return bought };
        if forced == Some(&Force::Craft) && self.can_craft(recipe) {
            return crafted;
        }
        let better = crafted.complete() && (!bought.complete() || crafted.total < bought.total);
        if better && self.can_craft(recipe) {
            return crafted;
        }
        bought.blocked = better;
        bought.uncompared = !crafted.complete() && bought.complete() && self.can_craft(recipe);
        bought
    }

    /// Réunit plusieurs crafts : les quantités sont additionnées avant de choisir les lots.
    /// Le stock sert aux ingrédients, pas aux objets demandés.
    pub fn plan(&self, targets: &[(ItemId, u64)], stock: &BTreeMap<ItemId, u64>) -> Plan {
        let mut wanted: HashMap<ItemId, u64> = HashMap::new();
        for (item, quantity) in targets {
            *wanted.entry(*item).or_default() += quantity;
        }
        let mut needs: HashMap<ItemId, u64> = HashMap::new();
        let mut plan =
            Plan { buy: Vec::new(), craft: Vec::new(), total: 0, estimated: false, suspicious: false, oldest: None, missing: Vec::new() };
        let mut sum = Cost::empty(Way::Buy);
        for item in self.parents_first(targets) {
            let need = needs.get(&item).copied().unwrap_or(0).saturating_sub(stock.get(&item).copied().unwrap_or(0));
            let mut crafted = wanted.get(&item).copied().unwrap_or(0);
            let mut need = need;
            let bought = self.catalog.recipe(item).is_none() || self.forced.get(&item) == Some(&Force::Buy);
            if crafted > 0 && bought {
                // Une ressource demandée directement, ou un objet que le joueur préfère acheter : il s'achète, moins ce qui est en stock.
                let all = needs.get(&item).copied().unwrap_or(0).saturating_add(crafted);
                need = all.saturating_sub(stock.get(&item).copied().unwrap_or(0));
                crafted = 0;
            }
            if need > 0 {
                // Ce qui reste du stock une fois servis les objets déjà traités.
                let owned = |i: ItemId| {
                    let has = stock.get(&i).copied().unwrap_or(0);
                    has.saturating_sub(needs.get(&i).copied().unwrap_or(0))
                };
                let cost = self.cost_with(item, need, &owned);
                if cost.way == Way::Craft {
                    crafted += need;
                } else {
                    sum.add(&cost);
                    plan.buy.push(Line { item, quantity: need, cost });
                }
            }
            if let Some(recipe) = self.catalog.recipe(item).filter(|_| crafted > 0) {
                let crafts = self.crafts(item, crafted);
                plan.craft.push((item, crafts));
                for (ingredient, count) in &recipe.ingredients {
                    let need = needs.entry(*ingredient).or_default();
                    *need = need.saturating_add(count.saturating_mul(crafts));
                }
            }
        }
        plan.craft.reverse();
        Plan { total: sum.total, estimated: sum.estimated, suspicious: sum.suspicious, oldest: sum.oldest, missing: sum.missing, ..plan }
    }

    /// Tous les objets concernés, chacun placé avant ses ingrédients.
    fn parents_first(&self, targets: &[(ItemId, u64)]) -> Vec<ItemId> {
        fn visit(catalog: &Catalog, item: ItemId, seen: &mut HashSet<ItemId>, out: &mut Vec<ItemId>) {
            if !seen.insert(item) {
                return;
            }
            for (ingredient, _) in catalog.recipe(item).map_or(&[][..], |r| &r.ingredients) {
                visit(catalog, *ingredient, seen, out);
            }
            out.push(item);
        }
        let (mut seen, mut out) = (HashSet::new(), Vec::new());
        for (item, _) in targets {
            visit(self.catalog, *item, &mut seen, &mut out);
        }
        out.reverse();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prices::{Reading, Source};
    use std::collections::BTreeMap;

    fn offers(list: &[(u32, u64)]) -> Vec<Offer> {
        list.iter().map(|&(lot, price)| Offer { lot, price, at: 0, shared: false }).collect()
    }
    fn total(list: &[(u32, u64)], need: u64) -> Option<(u64, u64)> {
        buy(&offers(list), need).map(|p| (p.total, p.quantity))
    }

    #[test]
    fn combine_les_lots_les_moins_chers() {
        let l = [(1, 120), (10, 1000), (100, 9000)];
        assert_eq!(total(&l, 7), Some((840, 7)));
        assert_eq!(total(&l, 9), Some((1000, 10)), "un lot de 10 coûte moins que 9 unités");
        assert_eq!(total(&l, 23), Some((2360, 23)));
        assert_eq!(total(&l, 95), Some((9000, 100)));
        assert_eq!(buy(&offers(&l), 123).unwrap().lots, vec![(100, 1), (10, 2), (1, 3)]);
        assert_eq!(total(&[(10, 1000), (100, 20_000)], 100), Some((10_000, 100)), "un gros lot trop cher est évité");
        assert_eq!(total(&[(100, 500)], 3), Some((500, 100)));
        assert_eq!(total(&[], 3), None);
        assert_eq!(total(&l, 0), Some((0, 0)));
    }
    #[test]
    fn aussi_bon_que_la_recherche_complete() {
        // Comparaison avec un calcul exhaustif sur des prix variés.
        let mut seed = 7u64;
        let mut next = |max| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) % max + 1 };
        for _ in 0..200 {
            let l = [(1, next(150)), (10, next(1500)), (100, next(15_000))];
            let need = next(260);
            let mut best = vec![0u64; need as usize + 1];
            for n in 1..=need as usize {
                best[n] = l.iter().map(|&(lot, p)| best[n.saturating_sub(lot as usize)] + p).min().unwrap();
            }
            assert_eq!(total(&l, need).unwrap().0, best[need as usize], "{l:?} pour {need}");
        }
    }

    /// Prix unitaires de la maquette, pour l'Anneau Ouroboulos.
    struct Bench { catalog: Catalog, journal: Journal, _dir: tempfile::TempDir }
    impl Bench {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let journal = Journal::open(&dir.path().join("p")).unwrap();
            let mut b = Self { catalog: Catalog::embedded(), journal, _dir: dir };
            for (name, price) in [("Écailles d'Ouroboulos", 820), ("Boule de Boulépique", 1450), ("Sable Fin", 60), ("Carapace du Mantiscore", 2300), ("Substrat de Fascine", 3900)] {
                b.set(name, 1, price);
            }
            b
        }
        fn id(&self, name: &str) -> ItemId {
            let found = self.catalog.search(name, false, 1)[0];
            assert_eq!(found.name, name);
            found.id
        }
        fn set(&mut self, name: &str, lot: u32, price: u64) {
            let item = self.id(name);
            self.journal.record(Reading { item, lot, price: Some(price), at: 50, source: Source::Manual, world: 0 }).unwrap();
        }
        fn calc(&self) -> Calculator<'_> {
            Calculator { catalog: &self.catalog, journal: &self.journal, jobs: None, yields: &EMPTY, forced: &FREE, own: false }
        }
        /// Donne à chaque ingrédient du Substrat un prix de `price` pour la quantité voulue.
        fn substrat_ingredients(&mut self, price: u64) -> u64 {
            let id = self.id("Substrat de Fascine");
            let list = self.catalog.recipe(id).unwrap().ingredients.clone();
            for (item, _) in &list {
                self.journal.record(Reading { item: *item, lot: 1, price: Some(price), at: 40, source: Source::Manual, world: 0 }).unwrap();
            }
            list.iter().map(|(_, n)| n * price).sum()
        }
    }
    static EMPTY: BTreeMap<ItemId, u64> = BTreeMap::new();
    static FREE: BTreeMap<ItemId, Force> = BTreeMap::new();

    #[test]
    fn cout_sans_sous_craft() {
        let b = Bench::new();
        let c = b.calc().craft(b.id("Anneau Ouroboulos"), 1).unwrap();
        // 11 × 820 + 2 × 1450 + 3 × 60 + 5 × 2300 + 2 × 3900
        assert_eq!((c.total, c.complete(), c.estimated), (31_400, true, false));
        assert_eq!(c.oldest, Some(50));
    }
    #[test]
    fn sous_craft_moins_cher() {
        let mut b = Bench::new();
        let unit = b.substrat_ingredients(1);
        assert!(unit < 3900);
        let ring = b.id("Anneau Ouroboulos");
        let c = b.calc().craft(ring, 1).unwrap();
        assert_eq!(c.total, 31_400 - 7800 + 2 * unit);
        assert_eq!(c.oldest, Some(40));
        assert_eq!(b.calc().cost(b.id("Substrat de Fascine"), 2).way, Way::Craft);
        // Plus cher à fabriquer : on achète.
        b.substrat_ingredients(100_000);
        assert_eq!(b.calc().craft(ring, 1).unwrap().total, 31_400);
    }
    #[test]
    fn signale_un_prix_douteux_jusque_dans_les_sous_crafts() {
        let mut b = Bench::new();
        let ring = b.id("Anneau Ouroboulos");
        assert!(!b.calc().craft(ring, 1).unwrap().suspicious);
        b.set("Écailles d'Ouroboulos", 1, 8);
        assert!(b.calc().craft(ring, 1).unwrap().suspicious);
        assert!(b.calc().plan(&[(ring, 1)], &EMPTY).suspicious);
        let mut b = Bench::new();
        b.substrat_ingredients(100);
        assert!(!b.calc().craft(ring, 1).unwrap().suspicious);
        b.substrat_ingredients(1);
        assert!(b.calc().craft(ring, 1).unwrap().suspicious, "douteux dans le sous-craft");
    }
    #[test]
    fn sous_craft_non_compare_faute_de_prix() {
        let mut b = Bench::new();
        let sub = b.id("Substrat de Fascine");
        assert!(b.calc().cost(sub, 1).uncompared);
        assert!(b.calc().craft(b.id("Anneau Ouroboulos"), 1).unwrap().uncompared);
        b.substrat_ingredients(1);
        assert_eq!(b.calc().cost(sub, 1).way, Way::Craft, "comparé, et moins cher");
        assert!(!b.calc().cost(b.id("Écailles d'Ouroboulos"), 1).uncompared, "pas de recette");
    }
    #[test]
    fn surplus_annonce() {
        let mut b = Bench::new();
        b.set("Gelée Bleuet", 100, 5000);
        let c = b.calc().cost(b.id("Gelée Bleuet"), 11);
        assert_eq!((c.total, c.surplus), (5000, 89));
    }
    #[test]
    fn nombres_enormes_sans_debordement() {
        let b = Bench::new();
        let c = b.calc().craft(b.id("Anneau Ouroboulos"), u64::MAX / 2).unwrap();
        assert_eq!(c.total, u64::MAX);
    }
    #[test]
    fn stock_d_ingredients_compte_pour_choisir_le_sous_craft() {
        let mut b = Bench::new();
        // Fabriquer coûterait plus cher que 3900, mais tout est déjà en stock.
        b.substrat_ingredients(100_000);
        let (ring, sub) = (b.id("Anneau Ouroboulos"), b.id("Substrat de Fascine"));
        let stock: BTreeMap<_, _> = b.catalog.recipe(sub).unwrap().ingredients.iter().map(|(i, _)| (*i, 1000)).collect();
        let p = b.calc().plan(&[(ring, 1)], &stock);
        assert_eq!(p.craft[0], (sub, 2));
        assert_eq!(p.total, 31_400 - 7800);
    }
    #[test]
    fn metier_de_base_sans_niveau() {
        let b = Bench::new();
        let none = BTreeMap::new();
        let calc = Calculator { jobs: Some(&none), ..b.calc() };
        assert!(b.catalog.recipes().filter(|r| r.job == BASE_JOB).all(|r| calc.can_craft(r)));
    }
    #[test]
    fn sous_craft_moins_cher_mais_hors_de_portee() {
        let mut b = Bench::new();
        b.substrat_ingredients(1);
        let sub = b.id("Substrat de Fascine");
        let none = BTreeMap::new();
        assert!(Calculator { jobs: Some(&none), ..b.calc() }.cost(sub, 1).blocked);
        assert!(!b.calc().cost(sub, 1).blocked);
    }
    #[test]
    fn choix_force_par_le_joueur() {
        let mut b = Bench::new();
        let unit = b.substrat_ingredients(1);
        let (ring, sub) = (b.id("Anneau Ouroboulos"), b.id("Substrat de Fascine"));
        let force = |way| BTreeMap::from([(sub, way)]);
        let buy = force(Force::Buy);
        let calc = Calculator { forced: &buy, ..b.calc() };
        assert_eq!((calc.cost(sub, 2).total, calc.craft(ring, 1).unwrap().total), (7800, 31_400));
        assert!(!calc.cost(sub, 2).uncompared);
        b.substrat_ingredients(1);
        b.substrat_ingredients(100_000);
        let craft = force(Force::Craft);
        let calc = Calculator { forced: &craft, ..b.calc() };
        assert_eq!((calc.cost(sub, 1).way, calc.cost(sub, 1).total), (Way::Craft, unit * 100_000));
        assert_eq!(calc.plan(&[(ring, 1)], &EMPTY).craft[0].0, sub);
    }
    #[test]
    fn une_ressource_demandee_directement_s_achete() {
        let b = Bench::new();
        let sand = b.id("Sable Fin");
        let p = b.calc().plan(&[(sand, 5)], &BTreeMap::from([(sand, 2)]));
        assert_eq!((p.buy[0].quantity, p.total), (3, 180));
    }
    #[test]
    fn seulement_mes_metiers() {
        let mut b = Bench::new();
        let unit = b.substrat_ingredients(1);
        let sub = b.id("Substrat de Fascine");
        let r = b.catalog.recipe(sub).unwrap().clone();
        let cost = |level: u16| {
            let jobs = BTreeMap::from([(r.job, level)]);
            Calculator { jobs: Some(&jobs), ..b.calc() }.cost(sub, 1).total
        };
        assert_eq!(cost(r.level), unit);
        assert_eq!(cost(r.level - 1), 3900);
        let none = BTreeMap::new();
        assert_eq!(Calculator { jobs: Some(&none), ..b.calc() }.cost(sub, 1).total, 3900);
    }
    #[test]
    fn prix_moyen_estime_et_prix_manquant() {
        let mut b = Bench::new();
        let (gelano, bleuet) = (b.id("Gelano"), b.id("Gelée Bleuet"));
        let c = b.calc().craft(gelano, 1).unwrap();
        assert!(!c.complete() && c.missing.contains(&bleuet));
        b.set("Gelée Bleuet", AVERAGE, 10);
        let c = b.calc().cost(bleuet, 50);
        assert_eq!((c.total, c.estimated, c.complete()), (500, true, true));
        assert_eq!(b.calc().craft(bleuet, 1).is_none(), b.catalog.recipe(bleuet).is_none());
    }
    #[test]
    fn recette_qui_en_produit_plusieurs() {
        let b = Bench::new();
        let ring = b.id("Anneau Ouroboulos");
        let yields = BTreeMap::from([(ring, 3)]);
        let calc = Calculator { yields: &yields, ..b.calc() };
        assert_eq!(calc.craft(ring, 3).unwrap().total, 31_400);
        assert_eq!(calc.craft(ring, 4).unwrap().total, 62_800);
    }

    #[test]
    fn liste_de_courses_additionne_avant_de_compter_les_lots() {
        let mut b = Bench::new();
        b.set("Sable Fin", 10, 100);
        let (ring, sand, scale) = (b.id("Anneau Ouroboulos"), b.id("Sable Fin"), b.id("Écailles d'Ouroboulos"));
        let stock = BTreeMap::from([(scale, 30)]);
        let p = b.calc().plan(&[(ring, 3)], &stock);
        let line = |id| p.buy.iter().find(|l| l.item == id).unwrap();
        // 9 sables : un lot de 10 à 100 plutôt que 9 × 60.
        assert_eq!((line(sand).quantity, line(sand).cost.total), (9, 100));
        // 33 écailles, 30 en stock.
        assert_eq!((line(scale).quantity, line(scale).cost.total), (3, 2460));
        assert_eq!(p.craft, vec![(ring, 3)]);
        assert_eq!(p.total, 100 + 2460 + 6 * 1450 + 15 * 2300 + 6 * 3900);
        assert!(p.missing.is_empty());
    }
    #[test]
    fn liste_de_courses_avec_sous_craft_dans_le_bon_ordre() {
        let mut b = Bench::new();
        let unit = b.substrat_ingredients(1);
        let (ring, sub) = (b.id("Anneau Ouroboulos"), b.id("Substrat de Fascine"));
        // Un substrat demandé en plus de ceux de l'anneau, et un déjà en stock.
        let p = b.calc().plan(&[(ring, 2), (sub, 1)], &BTreeMap::from([(sub, 1)]));
        assert_eq!(p.craft, vec![(sub, 4), (ring, 2)], "les sous-crafts d'abord");
        assert!(p.buy.iter().all(|l| l.item != sub));
        assert_eq!(p.total, 2 * (31_400 - 7800) + 4 * unit);
    }
}
