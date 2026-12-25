//! Atelier : réunit catalogue, prix et préférences, et prépare ce que l'interface affiche.

use crate::catalog::{Catalog, Item, ItemId, JobId, Recipe};
use crate::cost::{Calculator, Cost, Way};
use crate::jobs::{level_up, Candidate, MAX_LEVEL};
use crate::prices::{Journal, Offer, Reading, Source, AVERAGE, LOTS};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::{fs, io};

/// Le coût d'un craft est comparé sur une série, pour tenir compte des lots.
const BATCH: u64 = 10;
const SEARCH_LIMIT: usize = 12;
const TO_CHECK_LIMIT: usize = 12;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct JobGoal {
    pub job: JobId,
    pub from: u16,
    pub to: u16,
    pub resale: bool,
    pub cap: u64,
}

impl Default for JobGoal {
    fn default() -> Self {
        Self { job: 16, from: 1, to: 20, resale: true, cap: 30 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs {
    pub followed: Vec<ItemId>,
    /// Objets à fabriquer, et combien.
    pub basket: BTreeMap<ItemId, u64>,
    pub stock: BTreeMap<ItemId, u64>,
    /// Quantité produite par fabrication, quand ce n'est pas 1.
    pub yields: BTreeMap<ItemId, u64>,
    /// En centièmes de pour cent : 200 = 2 %.
    pub tax: u64,
    /// Âge en heures à partir duquel un prix est signalé.
    pub old_after: i64,
    pub only_my_jobs: bool,
    pub job_levels: BTreeMap<JobId, u16>,
    pub server: String,
    pub job: JobGoal,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            followed: Vec::new(),
            basket: BTreeMap::new(),
            stock: BTreeMap::new(),
            yields: BTreeMap::new(),
            tax: 200,
            old_after: 24,
            only_my_jobs: false,
            job_levels: BTreeMap::new(),
            server: String::new(),
            job: JobGoal::default(),
        }
    }
}

impl Prefs {
    /// Ce que rapporte une vente, taxe déduite.
    fn after_tax(&self, price: u64) -> u64 {
        price * (10_000 - self.tax.min(10_000)) / 10_000
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Decision {
    Craft,
    Buy,
    /// Il manque un prix d'ingrédient.
    Incomplete,
    /// Le prix de l'objet lui-même est inconnu.
    NoPrice,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    pub id: ItemId,
    pub name: String,
    pub level: u16,
    pub kind: String,
    pub icon: u32,
    pub equipment: bool,
    pub craftable: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CostView {
    pub total: u64,
    /// Fabriquer revient moins cher qu'acheter.
    pub craft: bool,
    pub estimated: bool,
    /// Nombre d'objets sans prix.
    pub missing: usize,
    pub old: bool,
    pub oldest: Option<i64>,
    pub lots: Vec<(u32, u64)>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineView {
    pub item: ItemView,
    pub quantity: u64,
    pub cost: CostView,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sheet {
    pub item: ItemView,
    pub craftable: bool,
    pub job: String,
    /// Faux si l'option « Seulement mes métiers » est active et que le niveau manque.
    pub feasible: bool,
    pub ingredients: Vec<LineView>,
    pub craft: CostView,
    /// Prix d'une unité : l'offre la moins chère, ou à défaut le prix moyen.
    pub price: Option<Offer>,
    pub price_estimated: bool,
    pub price_old: bool,
    pub decision: Decision,
    pub saving: Option<i64>,
    pub profit: Option<i64>,
    /// Bénéfice par rapport au coût, en centièmes de pour cent.
    pub margin: Option<i64>,
    pub offers: Vec<Offer>,
    pub average: Option<Offer>,
    pub to_verify: Vec<u32>,
    pub followed: bool,
    pub in_basket: u64,
    pub makes: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BasketLine {
    pub item: ItemView,
    pub quantity: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shopping {
    pub basket: Vec<BasketLine>,
    pub buy: Vec<LineView>,
    pub craft: Vec<BasketLine>,
    pub total: u64,
    pub estimated: bool,
    pub missing: usize,
    pub old: bool,
    pub stock: BTreeMap<ItemId, u64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepView {
    pub item: ItemView,
    pub count: u64,
    pub from: u16,
    pub to: u16,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToCheck {
    pub item: ItemView,
    /// Nombre de recettes du palier qui attendent ce prix.
    pub recipes: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobView {
    pub goal: JobGoal,
    pub jobs: Vec<(JobId, String)>,
    pub steps: Vec<StepView>,
    pub reached: u16,
    pub cost: u64,
    pub resale: u64,
    pub old: bool,
    pub estimated: bool,
    /// Recettes utilisables écartées faute de prix.
    pub incomplete: usize,
    pub to_check: Vec<ToCheck>,
}

pub struct Workshop {
    pub catalog: Catalog,
    journal: Journal,
    prefs: Prefs,
    path: PathBuf,
    dirty: bool,
}

impl Workshop {
    /// Ouvre l'atelier. Le second résultat est un avertissement à afficher.
    pub fn open(dir: &Path) -> (Self, Option<String>) {
        let path = dir.join("atelier.json");
        let mut warning = None;
        let prefs = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|_| {
                let _ = fs::rename(&path, path.with_extension("abime.json"));
                warning = Some("Le fichier de l'atelier était abîmé : suivis et liste de courses sont vides. L'ancien fichier est gardé.".into());
                Prefs::default()
            }),
            Err(e) => {
                if e.kind() != io::ErrorKind::NotFound {
                    warning = Some(format!("Atelier inaccessible : {e}"));
                }
                Prefs::default()
            }
        };
        let prices = dir.join("prix.jsonl");
        let journal = Journal::open(&prices).unwrap_or_else(|e| {
            warning = Some(format!("Historique des prix inaccessible : {e}"));
            Journal::empty(&prices)
        });
        (Self { catalog: Catalog::embedded(), journal, prefs, path, dirty: false }, warning)
    }

    pub fn prefs(&self) -> &Prefs {
        &self.prefs
    }

    pub fn change(&mut self, f: impl FnOnce(&mut Prefs)) {
        f(&mut self.prefs);
        self.dirty = true;
    }

    /// Enregistre les préférences si elles ont changé. Les prix le sont à chaque lecture.
    pub fn save(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        let draft = self.path.with_extension("tmp");
        let write = || -> io::Result<()> {
            if let Some(parent) = self.path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&draft, serde_json::to_string(&self.prefs)?)?;
            fs::rename(&draft, &self.path)
        };
        write().map_err(|e| format!("L'atelier n'a pas pu être enregistré : {e}"))?;
        self.dirty = false;
        Ok(())
    }

    pub fn follow(&mut self, item: ItemId, on: bool) {
        self.change(|p| {
            p.followed.retain(|i| *i != item);
            if on {
                p.followed.push(item);
            }
        });
    }

    pub fn set_basket(&mut self, item: ItemId, quantity: u64) {
        self.change(|p| set(&mut p.basket, item, quantity));
    }

    pub fn set_stock(&mut self, item: ItemId, quantity: u64) {
        self.change(|p| set(&mut p.stock, item, quantity));
    }

    pub fn set_price(&mut self, item: ItemId, lot: u32, price: Option<u64>, now: i64) -> Result<(), String> {
        self.journal.record(Reading { item, lot, price, at: now, source: Source::Manual })
    }

    pub fn history(&self, item: ItemId) -> &[Reading] {
        self.journal.history(item)
    }

    fn calc(&self) -> Calculator<'_> {
        let jobs = self.prefs.only_my_jobs.then_some(&self.prefs.job_levels);
        Calculator { catalog: &self.catalog, journal: &self.journal, jobs, yields: &self.prefs.yields }
    }

    fn view(&self, item: &Item) -> ItemView {
        ItemView {
            id: item.id,
            name: item.name.clone(),
            level: item.level,
            kind: item.kind.clone(),
            icon: item.icon,
            equipment: item.equipment,
            craftable: self.catalog.recipe(item.id).is_some(),
        }
    }

    fn view_id(&self, id: ItemId) -> Option<ItemView> {
        self.catalog.item(id).map(|i| self.view(i))
    }

    fn is_old(&self, at: Option<i64>, now: i64) -> bool {
        at.is_some_and(|at| now - at > self.prefs.old_after * 3600)
    }

    fn cost_view(&self, c: Cost, now: i64) -> CostView {
        CostView {
            total: c.total,
            craft: c.way == Way::Craft,
            estimated: c.estimated,
            missing: c.missing.len(),
            old: self.is_old(c.oldest, now),
            oldest: c.oldest,
            lots: c.lots,
        }
    }

    pub fn search(&self, text: &str, craftable: bool) -> Vec<ItemView> {
        self.catalog.search(text, craftable, SEARCH_LIMIT).into_iter().map(|i| self.view(i)).collect()
    }

    /// Prix d'une unité, et s'il s'agit d'un prix moyen.
    fn unit_price(&self, item: ItemId) -> Option<(Offer, bool)> {
        let one = self.journal.offers(item).into_iter().find(|o| o.lot == 1);
        one.map(|o| (o, false)).or_else(|| self.journal.average(item).map(|o| (o, true)))
    }

    pub fn sheet(&self, id: ItemId, now: i64) -> Option<Sheet> {
        let item = self.view_id(id)?;
        let recipe = self.catalog.recipe(id);
        let calc = self.calc();
        let makes = self.prefs.yields.get(&id).copied().unwrap_or(1).max(1);
        let ingredients = recipe.map_or(&[][..], |r| &r.ingredients).iter().filter_map(|(ingredient, quantity)| {
            let cost = self.cost_view(calc.cost(*ingredient, *quantity), now);
            Some(LineView { item: self.view_id(*ingredient)?, quantity: *quantity, cost })
        });
        // Une fabrication complète, ramenée à une unité.
        let mut craft = calc.craft(id, makes).unwrap_or_else(|| calc.purchase(id, 1));
        if recipe.is_some() {
            craft.total = craft.total.div_ceil(makes);
        }
        let price = self.unit_price(id);
        let decision = match (recipe, craft.complete(), price) {
            (None, ..) => Decision::Buy,
            (_, false, _) => Decision::Incomplete,
            (_, _, None) => Decision::NoPrice,
            (_, _, Some((p, _))) if craft.total < p.price => Decision::Craft,
            _ => Decision::Buy,
        };
        let known = price.filter(|_| recipe.is_some() && craft.complete());
        let cost = craft.total as i64;
        let profit = known.map(|(p, _)| self.prefs.after_tax(p.price) as i64 - cost);
        Some(Sheet {
            craftable: recipe.is_some(),
            job: recipe.and_then(|r| self.catalog.jobs.get(&r.job)).cloned().unwrap_or_default(),
            feasible: recipe.is_none_or(|r| calc.can_craft(r)),
            ingredients: ingredients.collect(),
            craft: self.cost_view(craft, now),
            price: price.map(|(p, _)| p),
            price_estimated: price.is_some_and(|(_, estimated)| estimated),
            price_old: self.is_old(price.map(|(p, _)| p.at), now),
            decision,
            saving: known.map(|(p, _)| p.price as i64 - cost),
            profit,
            margin: profit.filter(|_| cost > 0).map(|p| p * 10_000 / cost),
            offers: self.journal.offers(id),
            average: self.journal.average(id),
            to_verify: LOTS.into_iter().chain([AVERAGE]).filter(|lot| self.journal.suspicious(id, *lot)).collect(),
            followed: self.prefs.followed.contains(&id),
            in_basket: self.prefs.basket.get(&id).copied().unwrap_or(0),
            makes,
            item,
        })
    }

    /// Objets suivis, du plus grand bénéfice au plus petit, les incomplets à la fin.
    pub fn ranking(&self, now: i64) -> Vec<Sheet> {
        let mut sheets: Vec<Sheet> = self.prefs.followed.iter().filter_map(|id| self.sheet(*id, now)).collect();
        sheets.sort_by_key(|s| (s.profit.is_none(), std::cmp::Reverse(s.profit)));
        sheets
    }

    pub fn shopping(&self, now: i64) -> Shopping {
        let targets: Vec<(ItemId, u64)> = self.prefs.basket.iter().map(|(i, n)| (*i, *n)).collect();
        let line = |(id, quantity): &(ItemId, u64)| Some(BasketLine { item: self.view_id(*id)?, quantity: *quantity });
        let plan = self.calc().plan(&targets, &self.prefs.stock);
        Shopping {
            basket: targets.iter().filter_map(line).collect(),
            craft: plan.craft.iter().filter_map(line).collect(),
            total: plan.total,
            estimated: plan.estimated,
            missing: plan.missing.len(),
            old: self.is_old(plan.oldest, now),
            stock: self.prefs.stock.clone(),
            buy: plan
                .buy
                .into_iter()
                .filter_map(|l| {
                    Some(LineView { item: self.view_id(l.item)?, quantity: l.quantity, cost: self.cost_view(l.cost, now) })
                })
                .collect(),
        }
    }

    pub fn job(&self, now: i64) -> JobView {
        let goal = JobGoal {
            from: self.prefs.job.from.clamp(1, MAX_LEVEL),
            to: self.prefs.job.to.clamp(1, MAX_LEVEL),
            ..self.prefs.job.clone()
        };
        let calc = self.calc();
        let useful = |r: &&Recipe| {
            r.job == goal.job && r.level <= goal.to && goal.from.saturating_sub(r.level) <= 100 && r.xp_ratio != Some(0)
        };
        let (mut candidates, mut waiting) = (Vec::new(), HashMap::<ItemId, usize>::new());
        let mut incomplete = 0;
        for recipe in self.catalog.recipes().filter(useful) {
            let makes = self.prefs.yields.get(&recipe.item).copied().unwrap_or(1).max(1);
            let Some(cost) = calc.craft(recipe.item, BATCH * makes) else { continue };
            let mut missing = cost.missing.clone();
            let sale = self.unit_price(recipe.item).filter(|_| goal.resale);
            if goal.resale && sale.is_none() {
                missing.push(recipe.item);
            }
            if !missing.is_empty() {
                incomplete += 1;
                for item in missing {
                    *waiting.entry(item).or_default() += 1;
                }
                continue;
            }
            let resale = sale.map_or(0, |(p, _)| self.prefs.after_tax(p.price) * makes);
            let net = (cost.total / BATCH) as i64 - resale as i64;
            candidates.push(Candidate { item: recipe.item, level: recipe.level, xp_ratio: recipe.xp_ratio, net });
        }
        let plan = level_up(goal.from, goal.to, &candidates, goal.cap.max(1));
        let made: Vec<(ItemId, u64)> = plan
            .steps
            .iter()
            .map(|s| (s.item, s.count * self.prefs.yields.get(&s.item).copied().unwrap_or(1).max(1)))
            .collect();
        let total = calc.plan(&made, &BTreeMap::new());
        let resale = made.iter().filter(|_| goal.resale).filter_map(|(item, n)| {
            self.unit_price(*item).map(|(p, _)| self.prefs.after_tax(p.price) * n)
        });
        let mut to_check: Vec<ToCheck> = waiting
            .into_iter()
            .filter_map(|(id, recipes)| Some(ToCheck { item: self.view_id(id)?, recipes }))
            .collect();
        to_check.sort_by(|a, b| b.recipes.cmp(&a.recipes).then_with(|| a.item.name.cmp(&b.item.name)));
        to_check.truncate(TO_CHECK_LIMIT);
        let with_recipes = |job: &JobId| self.catalog.recipes().any(|r| r.job == *job);
        let mut jobs: Vec<(JobId, String)> =
            self.catalog.jobs.iter().filter(|(id, _)| with_recipes(id)).map(|(id, n)| (*id, n.clone())).collect();
        jobs.sort_by_key(|(_, name)| crate::catalog::fold(name));
        JobView {
            steps: plan
                .steps
                .iter()
                .filter_map(|s| Some(StepView { item: self.view_id(s.item)?, count: s.count, from: s.from, to: s.to }))
                .collect(),
            jobs,
            reached: plan.reached,
            cost: total.total,
            resale: resale.sum(),
            old: self.is_old(total.oldest, now),
            estimated: total.estimated,
            incomplete,
            to_check,
            goal,
        }
    }
}

fn set(map: &mut BTreeMap<ItemId, u64>, item: ItemId, quantity: u64) {
    if quantity == 0 {
        map.remove(&item);
    } else {
        map.insert(item, quantity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bench { w: Workshop, dir: tempfile::TempDir }
    fn bench() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        Bench { w: Workshop::open(dir.path()).0, dir }
    }
    impl Bench {
        fn id(&self, name: &str) -> ItemId {
            self.w.search(name, false).into_iter().find(|i| i.name == name).unwrap().id
        }
        fn set(&mut self, name: &str, price: u64) {
            let id = self.id(name);
            self.w.set_price(id, 1, Some(price), 1000).unwrap();
        }
        /// Prix de la maquette.
        fn ring(mut self) -> (Self, ItemId) {
            for (n, p) in [("Écailles d'Ouroboulos", 820), ("Boule de Boulépique", 1450), ("Sable Fin", 60), ("Carapace du Mantiscore", 2300), ("Substrat de Fascine", 3150)] {
                self.set(n, p);
            }
            let id = self.id("Anneau Ouroboulos");
            (self, id)
        }
    }

    #[test]
    fn fiche_de_la_maquette() {
        let (mut b, ring) = bench().ring();
        let s = b.w.sheet(ring, 1000).unwrap();
        assert_eq!((s.craft.total, s.decision), (29_900, Decision::NoPrice));
        b.set("Anneau Ouroboulos", 41_500);
        let s = b.w.sheet(ring, 1000).unwrap();
        assert_eq!((s.decision, s.saving, s.profit), (Decision::Craft, Some(11_600), Some(10_770)));
        assert_eq!(s.margin, Some(3602), "36,02 % du coût");
        assert_eq!(s.ingredients[0].cost.total, 9020);
        assert_eq!((s.job.as_str(), s.craft.old), ("Bijoutier", false));
        b.set("Anneau Ouroboulos", 20_000);
        let s = b.w.sheet(ring, 1000).unwrap();
        assert_eq!((s.decision, s.saving), (Decision::Buy, Some(-9900)));
    }
    #[test]
    fn incomplet_pas_de_decision() {
        let mut b = bench();
        b.set("Gelano", 1_000_000);
        let s = b.w.sheet(b.id("Gelano"), 1000).unwrap();
        assert_eq!((s.decision, s.saving, s.profit), (Decision::Incomplete, None, None));
        assert_eq!(s.craft.missing, 8);
    }
    #[test]
    fn prix_trop_vieux_signale() {
        let (b, ring) = bench().ring();
        assert!(!b.w.sheet(ring, 1000 + 24 * 3600).unwrap().craft.old);
        assert!(b.w.sheet(ring, 1001 + 24 * 3600).unwrap().craft.old);
    }
    #[test]
    fn fiche_d_une_ressource_sans_recette() {
        let b = bench();
        let s = b.w.sheet(b.id("Écailles d'Ouroboulos"), 0).unwrap();
        assert!(!s.craftable && s.ingredients.is_empty());
        assert!(b.w.sheet(4_000_000, 0).is_none());
    }
    #[test]
    fn metier_insuffisant_signale() {
        let (mut b, ring) = bench().ring();
        b.w.change(|p| p.only_my_jobs = true);
        assert!(!b.w.sheet(ring, 0).unwrap().feasible);
        b.w.change(|p| { p.job_levels.insert(16, 80); });
        assert!(b.w.sheet(ring, 0).unwrap().feasible);
    }
    #[test]
    fn classement_par_benefice() {
        let (mut b, ring) = bench().ring();
        b.set("Anneau Ouroboulos", 41_500);
        b.set("Gelano", 5);
        let gelano = b.id("Gelano");
        b.w.follow(gelano, true);
        b.w.follow(ring, true);
        b.w.follow(ring, true);
        let r = b.w.ranking(1000);
        assert_eq!(r.iter().map(|s| s.item.id).collect::<Vec<_>>(), [ring, gelano], "les incomplets à la fin");
        b.w.follow(ring, false);
        assert_eq!(b.w.ranking(1000).len(), 1);
    }
    #[test]
    fn preferences_et_courses_retrouvees() {
        let (mut b, ring) = bench().ring();
        b.w.follow(ring, true);
        b.w.set_basket(ring, 2);
        let scale = b.id("Écailles d'Ouroboulos");
        b.w.set_stock(scale, 20);
        assert_eq!(b.w.save(), Ok(()));
        let again = Workshop::open(b.dir.path()).0;
        assert_eq!(again.prefs().followed, [ring]);
        let s = again.shopping(1000);
        assert_eq!(s.total, 2 * 29_900 - 20 * 820);
        assert_eq!(s.basket[0].quantity, 2);
        assert_eq!(s.buy.iter().find(|l| l.item.id == scale).unwrap().quantity, 2);
        let mut again = again;
        again.set_basket(ring, 0);
        assert!(again.shopping(1000).basket.is_empty());
    }
    #[test]
    fn plan_de_metier() {
        let (mut b, ring) = bench().ring();
        b.set("Anneau Ouroboulos", 41_500);
        b.w.change(|p| p.job = JobGoal { job: 16, from: 80, to: 81, resale: true, cap: 30 });
        let j = b.w.job(1000);
        assert_eq!((j.steps.len(), j.steps[0].item.id, j.steps[0].count), (1, ring, 1));
        assert_eq!((j.cost, j.resale, j.reached), (29_900, 40_670, 81));
        assert!(j.incomplete > 0 && !j.to_check.is_empty());
        assert!(j.to_check.windows(2).all(|w| w[0].recipes >= w[1].recipes));
        b.w.change(|p| p.job.resale = false);
        assert_eq!(b.w.job(1000).resale, 0);
        // Sans prix de vente connu, la recette est écartée si on compte sur la revente.
        let (mut c, _) = bench().ring();
        c.w.change(|p| p.job = JobGoal { job: 16, from: 80, to: 81, resale: true, cap: 30 });
        assert!(c.w.job(1000).steps.is_empty());
        c.w.change(|p| p.job.resale = false);
        assert_eq!(c.w.job(1000).steps.len(), 1);
    }
    #[test]
    fn preferences_abimees() {
        let b = bench();
        std::fs::write(b.dir.path().join("atelier.json"), "{oups").unwrap();
        let (w, warning) = Workshop::open(b.dir.path());
        assert!(warning.is_some() && w.prefs().followed.is_empty());
        assert_eq!(std::fs::read_to_string(b.dir.path().join("atelier.abime.json")).unwrap(), "{oups");
    }
}
