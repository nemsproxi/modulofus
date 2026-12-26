//! Atelier : réunit catalogue, prix et préférences, et prépare ce que l'interface affiche.

use crate::almanax::{self, Perk};
use crate::catalog::{Catalog, Item, ItemId, JobId, Recipe};
use crate::crush::Coef;
use crate::demand::{Demand, Demands};
use crate::cost::{Calculator, Cost, Force, Way, BASE_JOB};
use crate::files;
use crate::jobs::{level_up, Candidate, MAX_LEVEL};
use crate::prices::{AVERAGE, Journal, LOTS, MAX_PRICE, Offer, Reading, Source, World, ELSEWHERE};
use crate::screen::{Kind, Seen};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Le coût d'un craft est comparé sur une série, pour tenir compte des lots.
const BATCH: u64 = 10;
const MAX_QUANTITY: u64 = 100_000;
const MAX_CAP: u64 = 999;
const SEARCH_LIMIT: usize = 12;
const TO_CHECK_LIMIT: usize = 12;
/// Objets du stock dont le prix est à garder à jour.
const DEAREST: usize = 10;
/// Un objet regardé dans l'HDV n'est plus à revoir pendant ce temps, même si personne n'en vend.
const LOOKED: i64 = 4 * 3600;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct JobGoal {
    pub job: JobId,
    pub from: u16,
    pub to: u16,
    pub resale: bool,
    pub cap: u64,
    /// Pourcentage d'XP en plus.
    pub bonus: u64,
    /// Prix demandé par un vendeur de pack métier. 0 : aucun.
    pub pack: u64,
}

impl Default for JobGoal {
    fn default() -> Self {
        Self { job: 16, from: 1, to: 20, resale: true, cap: 30, bonus: 0, pack: 0 }
    }
}

/// Ce que le joueur a dit fabriqué, en attendant de le voir dans le stock d'un personnage.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Declared {
    made: BTreeMap<ItemId, u64>,
    /// Ingrédients déjà retirés du stock, que le jeu compte encore.
    used: BTreeMap<ItemId, u64>,
    at: i64,
}

/// Dernières fabrications sorties de la liste, pour revenir en arrière.
#[derive(Default)]
struct Made {
    /// Ce qui a quitté la liste.
    basket: BTreeMap<ItemId, u64>,
    made: BTreeMap<ItemId, u64>,
    used: BTreeMap<ItemId, u64>,
    /// Fabriqué d'un côté, utilisé de l'autre : le jeu n'y verra aucun changement.
    level: BTreeMap<ItemId, u64>,
    /// Vues dans le jeu, sans que le joueur le dise.
    seen: bool,
    at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs {
    pub followed: Vec<ItemId>,
    /// Prix à l'unité sous lequel un objet suivi fait signe. Sans lui, c'est nettement sous son prix habituel.
    pub alerts: BTreeMap<ItemId, u64>,
    /// Objets à fabriquer, et combien.
    pub basket: BTreeMap<ItemId, u64>,
    pub stock: BTreeMap<ItemId, u64>,
    /// Quantité produite par fabrication, quand ce n'est pas 1.
    pub yields: BTreeMap<ItemId, u64>,
    pub forced: BTreeMap<ItemId, Force>,
    /// En centièmes de pour cent : 200 = 2 %.
    pub tax: u64,
    /// Âge en heures à partir duquel un prix est signalé.
    pub old_after: i64,
    pub only_my_jobs: bool,
    pub job_levels: BTreeMap<JobId, u16>,
    pub server: String,
    pub job: JobGoal,
    /// L'Almanax est compté à part de `job.bonus`.
    pub almanax: bool,
    /// Niveaux de départ et visé des métiers déjà regardés.
    pub goals: BTreeMap<JobId, (u16, u16)>,
    /// Serveur de jeu du marché suivi.
    pub world: World,
    pub declared: Declared,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            followed: Vec::new(),
            alerts: BTreeMap::new(),
            basket: BTreeMap::new(),
            stock: BTreeMap::new(),
            yields: BTreeMap::new(),
            forced: BTreeMap::new(),
            tax: 200,
            old_after: 24,
            only_my_jobs: false,
            job_levels: BTreeMap::new(),
            server: String::new(),
            job: JobGoal::default(),
            almanax: false,
            goals: BTreeMap::new(),
            world: 0,
            declared: Declared::default(),
        }
    }
}

/// Un seul réglage à la fois : deux fenêtres ne peuvent pas s'écraser l'une l'autre.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    Tax(u64),
    OldAfter(i64),
    OnlyMyJobs(bool),
    JobLevel { job: JobId, level: u16 },
    /// Quantité produite par fabrication.
    Makes { item: ItemId, count: u64 },
    Goal(GoalChange),
    /// `None` : le moins cher des deux.
    Force { item: ItemId, way: Option<Force> },
    /// `None` : d'après le prix habituel.
    Alert { item: ItemId, price: Option<u64> },
    ClearBasket,
    ClearStock,
    /// Vidé par erreur. Ce qui est arrivé depuis reste comme il est.
    RestoreBasket(BTreeMap<ItemId, u64>),
    RestoreStock(BTreeMap<ItemId, u64>),
    /// Toute la liste est fabriquée.
    Made,
    /// Finalement non, qu'il l'ait dit ou que le jeu l'ait laissé croire.
    Unmake,
    /// Il est passé à la suite : plus rien à défaire.
    Forget,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GoalChange {
    pub job: Option<JobId>,
    pub from: Option<u16>,
    pub to: Option<u16>,
    pub resale: Option<bool>,
    pub cap: Option<u64>,
    pub bonus: Option<u64>,
    pub pack: Option<u64>,
}

/// Tout ce que contient l'atelier, pour l'export.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Backup {
    pub prefs: Prefs,
    pub prices: Vec<Reading>,
}

impl Prefs {
    /// Ramène chaque nombre d'un fichier abîmé, ou retouché à la main, à ce que l'appli accepte elle-même.
    fn sane(mut self) -> Self {
        [&mut self.basket, &mut self.stock, &mut self.yields, &mut self.declared.made, &mut self.declared.used].into_iter().flat_map(|m| m.values_mut()).for_each(|n| *n = (*n).min(MAX_QUANTITY));
        self.alerts.values_mut().for_each(|p| *p = (*p).min(MAX_PRICE));
        self.job_levels.values_mut().for_each(|level| *level = (*level).min(MAX_LEVEL));
        self.goals.values_mut().for_each(|(from, to)| (*from, *to) = ((*from).min(MAX_LEVEL), (*to).min(MAX_LEVEL)));
        (self.tax, self.old_after) = (self.tax.min(10_000), self.old_after.clamp(1, 8760));
        (self.job.cap, self.job.bonus) = (self.job.cap.min(MAX_CAP), self.job.bonus.min(500));
        self
    }

    /// Avant d'être compté tout seul, le bonus de l'Almanax se tapait à la main : gardé, il compterait deux fois. Vrai s'il a
    /// été retiré.
    fn once(&mut self) -> bool {
        !std::mem::replace(&mut self.almanax, true) && std::mem::take(&mut self.job.bonus) > 0
    }

    /// Ce que rapporte une vente, taxe déduite.
    pub fn after_tax(&self, price: u64) -> u64 {
        (u128::from(price) * u128::from(10_000 - self.tax.min(10_000)) / 10_000) as u64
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

/// Gros lot acheté pour être revendu en plus petits lots.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Split {
    pub item: ItemView,
    pub buy: Offer,
    pub sell: Offer,
    /// Taxe déduite.
    pub gain: u64,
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
    pub surplus: u64,
    pub suspicious: bool,
    pub uncompared: bool,
    pub blocked: bool,
    /// Repose sur le prix d'un autre joueur.
    #[serde(skip)]
    pub shared: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineView {
    pub item: ItemView,
    pub quantity: u64,
    pub cost: CostView,
    pub forced: Option<Force>,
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
    pub price_suspicious: bool,
    pub decision: Decision,
    pub saving: Option<i64>,
    pub profit: Option<i64>,
    /// Bénéfice par rapport au coût, en centièmes de pour cent.
    pub margin: Option<i64>,
    pub offers: Vec<Offer>,
    pub average: Option<Offer>,
    pub to_verify: Vec<u32>,
    pub followed: bool,
    /// Prix à l'unité choisi par le joueur pour être prévenu, et celui qui sert sinon.
    pub alert: Option<u64>,
    pub alert_auto: Option<u64>,
    pub in_basket: u64,
    pub makes: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BasketLine {
    pub item: ItemView,
    pub quantity: u64,
    /// Faux si les métiers du joueur ne permettent pas de le fabriquer.
    pub feasible: bool,
    /// Le joueur a choisi de l'acheter.
    pub buying: bool,
    /// Prix d'achat, s'il vaut mieux acheter ou si le craft n'est pas chiffrable.
    pub buy_price: Option<u64>,
    /// Économie faite en achetant.
    pub saving: Option<u64>,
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
    pub suspicious: bool,
    pub stock: BTreeMap<ItemId, u64>,
    /// Stock qui n'apparaît ni dans les achats ni dans les fabrications.
    pub in_stock: Vec<BasketLine>,
    /// Autres objets en stock, trop nombreux pour être montrés.
    pub more_stock: usize,
    /// Ce qui vient d'être fabriqué. `seen` : d'après le jeu, à dire au joueur.
    pub made: Vec<BasketLine>,
    pub seen: bool,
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
    pub steps: Vec<StepView>,
    pub reached: u16,
    pub cost: u64,
    pub resale: u64,
    pub resale_estimated: bool,
    pub old: bool,
    pub estimated: bool,
    pub suspicious: bool,
    /// Recettes utilisables écartées faute de prix.
    pub incomplete: usize,
    pub to_check: Vec<ToCheck>,
    /// Bonus de l'Almanax. Son XP est comptée s'il est du jour.
    pub perk: Option<Perk>,
}

/// Quelles recettes classer.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Filter {
    pub job: Option<JobId>,
    pub min: u16,
    pub max: u16,
}

impl Default for Filter {
    fn default() -> Self {
        Self { job: None, min: 1, max: MAX_LEVEL }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CraftRow {
    pub item: ItemView,
    pub job: String,
    pub cost: u64,
    pub price: u64,
    pub profit: i64,
    /// En centièmes de pour cent du coût.
    pub margin: i64,
    pub estimated: bool,
    pub old: bool,
    pub suspicious: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllCrafts {
    /// Les meilleurs bénéfices d'abord.
    pub rows: Vec<CraftRow>,
    /// Nombre de recettes complètes, y compris celles qui ne sont pas montrées.
    pub complete: usize,
    pub incomplete: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    Missing,
    Suspicious,
    /// Jamais vu en HDV : seul son prix moyen est connu.
    Average,
    /// Vu seulement par un autre joueur.
    Shared,
    Old,
}

/// Prix à revoir.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub item: ItemView,
    pub reason: Reason,
    /// Nombre d'objets suivis, à fabriquer ou à vendre qui en dépendent.
    pub uses: usize,
    pub at: Option<i64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pasted {
    pub found: Vec<BasketLine>,
    /// Combien le joueur en a déjà, pour ceux qu'il a.
    pub owned: BTreeMap<ItemId, u64>,
    /// Lignes sans objet correspondant.
    pub unknown: Vec<String>,
}

/// Ce que montre la petite fenêtre au survol d'un objet.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Glance {
    pub id: ItemId,
    pub name: String,
    pub craftable: bool,
    /// Coût d'un exemplaire, si tous les prix sont connus.
    pub craft: Option<u64>,
    pub craft_estimated: bool,
    /// Ingrédients sans prix.
    pub missing: usize,
    /// Offre la moins chère de l'HDV, à l'unité.
    pub market: Option<u64>,
    pub market_at: Option<i64>,
    pub average: Option<u64>,
    pub old: bool,
}

/// Image, prix, stock et bénéfice d'un objet trouvé par la recherche.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Found {
    pub id: ItemId,
    pub icon: u32,
    /// Offre la moins chère à l'unité, sinon le prix moyen.
    pub market: Option<u64>,
    pub average: Option<u64>,
    pub craft: Option<u64>,
    pub profit: Option<i64>,
    pub stock: u64,
}

/// Que faire de l'objet une fois fabriqué.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Outlet {
    Sell,
    Crush,
}

/// Craft proposé.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Idea {
    pub item: ItemView,
    pub job: String,
    pub outlet: Outlet,
    /// Valeur de tous les ingrédients, stock compris.
    pub cost: u64,
    /// Ce qu'il reste à payer avec le stock.
    pub outlay: u64,
    /// Vente ou runes, taxe déduite.
    pub income: u64,
    pub profit: i64,
    /// En centièmes de pour cent du coût.
    pub margin: i64,
    /// Nombre de fabrications possibles sans rien acheter.
    pub ready: u64,
    /// Repose au moins en partie sur des prix moyens.
    pub estimated: bool,
    pub old: bool,
    /// Le prix de l'objet ou d'un ingrédient vient d'un autre joueur.
    #[serde(skip)]
    pub shared: bool,
    /// Vendu bien au-dessus du prix moyen : le calcul prend un prix plus prudent.
    pub careful: bool,
    /// Coefficient compté, si l'objet est à briser.
    pub coef: Option<Coef>,
    /// Comment se vendent ceux du joueur. `None` : jamais vendu, ou à briser.
    pub demand: Option<Demand>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IdeaSort {
    #[default]
    Profit,
    Margin,
    /// Ce qui part bien d'abord, ce qui reste en vente à la fin.
    Selling,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct IdeaFilter {
    pub sort: IdeaSort,
    /// Seulement ce qui se fabrique sans rien acheter.
    pub ready: bool,
    /// Dépense maximale par objet.
    pub budget: Option<u64>,
    /// Seulement les objets dont l'offre HDV a été vue.
    pub real: bool,
}

/// Un prix relu identique est réenregistré après ce délai, pour rester daté sans gonfler le journal.
const REFRESH: i64 = 600;
/// Un prix douteux se confirme bien avant, mais pas du même coup d'œil.
const AGAIN: i64 = 5;

const CRAFTS_SHOWN: usize = 100;
const STOCK_SHOWN: usize = 15;

/// Au-delà, ce que le joueur a dit fabriqué n'est plus attendu dans le stock.
const UNSEEN: i64 = 12 * 3600;
/// Le temps de revenir sur une fabrication.
const RECENT: i64 = 3600;

pub struct Workshop {
    pub catalog: Arc<Catalog>,
    journal: Journal,
    prefs: Prefs,
    path: PathBuf,
    dirty: bool,
    writable: bool,
    /// Serveur de jeu du personnage dont viennent les prochains relevés.
    seen_in: World,
    /// Prix moyens surprenants, et l'heure de leur dernière lecture.
    doubt: HashMap<ItemId, (u64, i64)>,
    /// Dernière fois que l'HDV d'un objet a été regardé, par serveur de jeu.
    looked: HashMap<(World, ItemId), i64>,
    now: i64,
    last: Option<Made>,
}

impl Workshop {
    pub fn open(dir: &Path) -> (Self, Option<String>) {
        Self::open_at(dir, i64::MAX)
    }

    /// Ouvre l'atelier. Le second résultat est un avertissement à afficher.
    pub fn open_at(dir: &Path, now: i64) -> (Self, Option<String>) {
        let path = dir.join("atelier.json");
        let loaded = files::load(&path, |text| {
            serde_json::from_str::<Prefs>(text).map_err(|_| "Le fichier de l'atelier est abîmé.".to_string())
        });
        let mut warning = loaded.warning;
        let prices = dir.join("prix.jsonl");
        let mut prefs = loaded.value.unwrap_or_default().sane();
        let dirty = prefs.once();
        let mut journal = Journal::open_in(&prices, now, prefs.world).unwrap_or_else(|e| {
            let text = format!("Historique des prix inaccessible : {e}");
            warning = Some(warning.take().map_or(text.clone(), |w| format!("{w} {text}")));
            Journal::empty(&prices)
        });
        journal.set_world(prefs.world);
        (Self { catalog: Catalog::shared(), journal, seen_in: prefs.world, prefs, path, dirty, writable: loaded.writable, doubt: HashMap::new(), looked: HashMap::new(), now: 0, last: None }, warning)
    }

    /// Heure du PC, qui a pu être corrigée depuis les derniers relevés.
    pub fn clock(&mut self, now: i64) {
        self.journal.clock(now);
        self.now = now;
    }

    pub fn prefs(&self) -> &Prefs {
        &self.prefs
    }

    pub fn change(&mut self, f: impl FnOnce(&mut Prefs)) {
        f(&mut self.prefs);
        self.dirty = true;
    }

    pub fn apply(&mut self, change: Change) {
        match change {
            Change::Made => return self.finish(),
            Change::Unmake => return self.unmake(),
            // Vidée par le joueur, la liste n'est pas fabriquée.
            Change::Forget | Change::ClearBasket => self.last = None,
            _ => {}
        }
        self.change(|p| match change {
            Change::Made | Change::Unmake | Change::Forget => {}
            Change::Tax(tax) => p.tax = tax.min(10_000),
            Change::OldAfter(hours) => p.old_after = hours.clamp(1, 8760),
            Change::OnlyMyJobs(on) => p.only_my_jobs = on,
            Change::JobLevel { job, level: 0 } => {
                p.job_levels.remove(&job);
            }
            Change::JobLevel { job, level } => {
                let level = level.min(MAX_LEVEL);
                let raised = p.job_levels.insert(job, level).unwrap_or(0) < level;
                // Monté ici, il l'est aussi dans Métiers. Corrigé vers le bas, rien n'y change.
                let seen = if job == p.job.job { Some((&mut p.job.from, &mut p.job.to)) } else { p.goals.get_mut(&job).map(|(from, to)| (from, to)) };
                if let Some((from, to)) = seen.filter(|(from, _)| raised && **from < level) {
                    *from = level;
                    *to = if *to > level { *to } else { next_goal(level) };
                }
            }
            Change::Makes { item, count: 0 | 1 } => {
                p.yields.remove(&item);
            }
            Change::Makes { item, count } => {
                p.yields.insert(item, count.min(MAX_QUANTITY));
            }
            Change::Goal(g) => {
                // Chaque métier garde ses niveaux : changer de métier ne demande rien à retaper.
                if let Some(job) = g.job.filter(|job| *job != p.job.job) {
                    p.goals.insert(p.job.job, (p.job.from, p.job.to));
                    let level = || p.job_levels.get(&job).copied().unwrap_or(1).max(1);
                    (p.job.from, p.job.to) = p.goals.get(&job).copied().unwrap_or_else(|| (level(), next_goal(level())));
                    p.job.job = job;
                }
                p.job.from = g.from.unwrap_or(p.job.from).clamp(1, MAX_LEVEL);
                p.job.to = g.to.unwrap_or(p.job.to).clamp(1, MAX_LEVEL);
                if g.from.is_some() && g.to.is_none() && p.job.to <= p.job.from {
                    p.job.to = next_goal(p.job.from);
                }
                p.job.resale = g.resale.unwrap_or(p.job.resale);
                p.job.cap = g.cap.unwrap_or(p.job.cap).clamp(1, MAX_CAP);
                p.job.bonus = g.bonus.unwrap_or(p.job.bonus).min(500);
                p.job.pack = g.pack.unwrap_or(p.job.pack);
            }
            Change::Force { item, way: Some(way) } => {
                p.forced.insert(item, way);
            }
            Change::Force { item, way: None } => {
                p.forced.remove(&item);
            }
            Change::Alert { item, price } => set(&mut p.alerts, item, price.unwrap_or(0).min(MAX_PRICE)),
            Change::ClearBasket => p.basket.clear(),
            Change::ClearStock => {
                p.stock.clear();
                p.declared.used.clear();
            }
            Change::RestoreBasket(old) => give_back(&mut p.basket, old),
            Change::RestoreStock(old) => give_back(&mut p.stock, old),
        });
    }

    pub fn backup(&self) -> Backup {
        Backup { prefs: self.prefs.clone(), prices: self.journal.all() }
    }

    /// Reprend les préférences et ajoute les prix qui manquent, ou ne change rien.
    pub fn restore(&mut self, backup: Backup) -> Result<(), String> {
        let known: std::collections::HashSet<(ItemId, u32, i64, World)> = self.readings().iter().map(|r| (r.item, r.lot, r.at, r.world)).collect();
        // Un prix impossible n'empêche pas de reprendre les autres.
        let new = |r: &Reading| crate::prices::possible(r).is_ok() && !known.contains(&(r.item, r.lot, r.at, r.world));
        let prices: Vec<Reading> = backup.prices.into_iter().filter(new).collect();
        let before = self.prefs.clone();
        self.change(|p| {
            *p = backup.prefs.sane();
            p.once();
        });
        let done = self.save().and_then(|()| self.journal.record_all(&prices));
        if done.is_err() {
            self.change(|p| *p = before);
            let _ = self.save();
        }
        self.journal.set_world(self.prefs.world);
        done
    }

    /// Métiers à monter, par ordre alphabétique. « Base » n'a pas de niveau.
    pub fn jobs(&self) -> Vec<(JobId, String)> {
        let used = |job: &JobId| *job != BASE_JOB && self.catalog.recipes().any(|r| r.job == *job);
        let mut jobs: Vec<(JobId, String)> =
            self.catalog.jobs.iter().filter(|(id, _)| used(id)).map(|(id, n)| (*id, n.clone())).collect();
        jobs.sort_by_key(|(_, name)| crate::catalog::fold(name));
        jobs
    }

    fn makes(&self, item: ItemId) -> u64 {
        self.prefs.yields.get(&item).copied().unwrap_or(1).max(1)
    }

    /// Enregistre les préférences si elles ont changé. Les prix le sont à chaque lecture.
    pub fn save(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        if !self.writable {
            return Err("Atelier non enregistré : son fichier était inaccessible au lancement.".into());
        }
        files::save(&self.path, &self.prefs).map_err(|e| format!("L'atelier n'a pas pu être enregistré : {e}"))?;
        self.dirty = false;
        Ok(())
    }

    pub fn follow(&mut self, item: ItemId, on: bool) {
        self.change(|p| {
            p.followed.retain(|i| *i != item);
            if on {
                p.followed.push(item);
            } else {
                p.alerts.remove(&item);
            }
        });
    }

    pub fn set_basket(&mut self, item: ItemId, quantity: u64) {
        if quantity == 0 {
            // Retiré par le joueur : la liste n'est pas « toute fabriquée ».
            self.last = None;
        }
        self.change(|p| set(&mut p.basket, item, quantity.min(MAX_QUANTITY)));
    }

    pub fn set_stock(&mut self, item: ItemId, quantity: u64) {
        self.change(|p| {
            set(&mut p.stock, item, quantity.min(MAX_QUANTITY));
            p.declared.used.remove(&item);
        });
        // Redit depuis : revenir en arrière n'y touche plus.
        if let Some(last) = &mut self.last {
            last.level.remove(&item);
        }
    }

    pub fn set_price(&mut self, item: ItemId, lot: u32, price: Option<u64>, now: i64) -> Result<(), String> {
        self.journal.record(Reading { item, lot, price, at: now, source: Source::Manual, world: self.prefs.world })
    }

    /// Enregistre les prix lus à l'écran. Rend vrai s'il y a du nouveau.
    pub fn observe(&mut self, seen: &Seen, now: i64) -> Result<bool, String> {
        let average = seen.average.or(self.journal.average(seen.item).map(|o| o.price));
        // Un chiffre perdu ou en trop donne un prix sans rapport avec le prix moyen du jeu.
        let likely = |lot: u32, price: u64| {
            average.is_none_or(|a| price <= a.saturating_mul(u64::from(lot)).saturating_mul(50) && price.saturating_mul(50) >= a * u64::from(lot))
        };
        let read = seen.offers.iter().map(|(lot, price)| (*lot, *price)).chain(seen.average.map(|p| (AVERAGE, Some(p))));
        let mut new = false;
        if seen.kind == Kind::Market {
            self.looked.insert((self.seen_in, seen.item), now);
        }
        // Le stock suit ce que le jeu affiche. Inutile de retenir zéro pour un objet jamais compté.
        if let Some(owned) = seen.owned.filter(|n| *n != self.prefs.stock.get(&seen.item).copied().unwrap_or(0)) {
            self.set_stock(seen.item, owned);
            new = true;
        }
        for (lot, price) in read {
            if price.is_some_and(|p| lot != AVERAGE && !likely(lot, p)) {
                continue;
            }
            let last = self.journal.history(seen.item).iter().rev().find(|r| r.lot == lot).copied();
            let known = last.and_then(|r| r.price);
            // Un prix moyen ne bouge pas autant d'un coup : il doit être relu une autre fois pour être cru.
            let jump = |(old, new): &(u64, u64)| lot == AVERAGE && (*new > old.saturating_mul(4) || new.saturating_mul(4) < *old);
            if let Some((_, new)) = known.zip(price).filter(jump) {
                if self.doubt.insert(seen.item, (new, now)).is_none_or(|(p, at)| p != new || now - at < 5) {
                    continue;
                }
            }
            // Liste d'équipements défilée : la première offre n'est plus à l'écran.
            let gear = self.catalog.item(seen.item).is_some_and(|i| i.equipment);
            if gear && lot == 1 && last.is_some_and(|r| now - r.at < 300) && known.zip(price).is_some_and(|(old, new)| new > old) {
                continue;
            }
            if last.is_some_and(|r| r.price == price && now - r.at < REFRESH) || (last.is_none() && price.is_none()) {
                continue;
            }
            self.journal.record(Reading { item: seen.item, lot, price, at: now, source: Source::Screen, world: self.seen_in })?;
            new = true;
        }
        Ok(new)
    }

    /// Prix à l'unité de l'offre la plus avantageuse, ou prix moyen.
    pub fn cheapest(&self, item: ItemId) -> Option<f64> {
        let unit = |o: &Offer| o.price as f64 / f64::from(o.lot.max(1));
        let offers = self.journal.known(item);
        offers.iter().map(unit).min_by(f64::total_cmp).or_else(|| self.journal.average(item).map(|o| o.price as f64))
    }

    /// Dernières offres connues, une par taille de lot.
    pub fn offers(&self, item: ItemId) -> Vec<Offer> {
        self.journal.offers(item)
    }

    /// Les offres que le joueur a vues lui-même.
    pub fn own_offers(&self, item: ItemId) -> Vec<Offer> {
        self.journal.own(item).to_vec()
    }

    /// Un chiffre perdu ou en trop, sans doute.
    pub fn suspicious(&self, item: ItemId, lot: u32) -> bool {
        self.journal.suspicious(item, lot)
    }

    /// Prix moyen à l'unité.
    pub fn average(&self, item: ItemId) -> Option<Offer> {
        self.journal.average(item)
    }

    /// Le moins cher entre fabriquer et acheter un exemplaire, si on sait le chiffrer.
    pub fn acquire(&self, item: ItemId) -> Option<u64> {
        let calc = self.calc();
        let feasible = self.catalog.recipe(item).is_some_and(|r| calc.can_craft(r));
        let craft = calc.craft(item, 1).filter(|c| feasible && c.complete()).map(|c| c.total);
        craft.into_iter().chain(self.unit_price(item).map(|(o, _)| o.price)).min()
    }

    /// Ce que rapporterait la vente d'un exemplaire, taxe déduite.
    pub fn resale(&self, item: ItemId) -> Option<u64> {
        self.unit_price(item).map(|(o, _)| self.prefs.after_tax(o.price))
    }

    /// Lots à redécouper avec bénéfice, d'après les prix vus depuis `since`. Dix lots de revente au plus.
    pub fn splits(&self, since: i64) -> Vec<Split> {
        let mut list: Vec<Split> = Vec::new();
        for item in self.journal.priced() {
            let offers: Vec<Offer> = self.journal.known(item).iter().copied().filter(|o| o.at >= since && !self.journal.suspicious(item, o.lot)).collect();
            let gain = |buy: &Offer, sell: &Offer| {
                let count = u64::from(buy.lot / sell.lot.max(1));
                let earned = self.prefs.after_tax(sell.price.saturating_sub(1)) * count;
                (2..=10).contains(&count).then(|| earned.saturating_sub(buy.price)).filter(|g| *g * 10 > buy.price)
            };
            let pairs = offers.iter().flat_map(|b| offers.iter().filter_map(move |s| Some((b, s, gain(b, s)?))));
            if let (Some((buy, sell, gain)), Some(view)) = (pairs.max_by_key(|p| p.2), self.view_id(item)) {
                list.push(Split { item: view, buy: *buy, sell: *sell, gain });
            }
        }
        list.sort_by(|a, b| b.gain.cmp(&a.gain).then_with(|| a.item.name.cmp(&b.item.name)));
        list.truncate(40);
        list
    }

    /// À appeler avant `observe`, `exact` ou `averages` : le serveur de jeu du personnage. `looking` : le joueur regarde ce
    /// marché, et tous les calculs passent sur lui.
    pub fn from(&mut self, world: World, looking: bool) -> &mut Self {
        self.seen_in = if world == 0 && self.prefs.world != 0 { ELSEWHERE } else { world };
        if looking && world != 0 && world != self.prefs.world {
            self.change(|p| p.world = world);
            self.journal.set_world(world);
            self.doubt.clear();
        }
        self
    }

    /// Marché sur lequel portent les calculs. Zéro : inconnu.
    pub fn market(&self) -> World {
        self.prefs.world
    }

    pub fn readings(&self) -> Vec<Reading> {
        self.journal.all()
    }
    /// Relevés du joueur depuis une date, pour les partager.
    pub fn readings_since(&self, from: i64) -> Vec<Reading> {
        self.journal.since(from)
    }

    pub fn set_shared(&mut self, offers: HashMap<World, HashMap<(ItemId, u32), Offer>>) {
        self.journal.set_shared(offers);
    }

    /// Prix exacts reçus par le jeu.
    pub fn exact(&mut self, item: ItemId, offers: &BTreeMap<u32, Option<u64>>, average: Option<u64>, now: i64) -> Result<bool, String> {
        let gear = self.catalog.item(item).is_some_and(|i| i.equipment);
        let mut new = false;
        if !offers.is_empty() {
            self.looked.insert((self.seen_in, item), now);
        }
        for (lot, price) in offers.iter().map(|(l, p)| (*l, *p)).chain(average.map(|p| (AVERAGE, Some(p)))) {
            let last = self.journal.history(item).iter().rev().find(|r| r.lot == lot);
            // Un équipement ne se vend qu'à l'unité : ses autres lots n'ont pas à être notés vides.
            let pointless = last.is_none() && price.is_none() || gear && lot > 1;
            let wait = if self.journal.suspicious(item, lot) { AGAIN } else { REFRESH };
            if pointless || last.is_some_and(|r| r.price == price && now - r.at < wait) {
                continue;
            }
            self.journal.record(Reading { item, lot, price, at: now, source: Source::Network, world: self.seen_in })?;
            new = true;
        }
        Ok(new)
    }

    /// Prix moyens de tous les objets. Refusés s'ils n'ont rien à voir avec ceux déjà relevés : c'était une autre liste.
    pub fn averages(&mut self, list: &[(ItemId, u64)], now: i64) -> Result<bool, String> {
        if self.seen_in == ELSEWHERE {
            return Ok(false);
        }
        let known = |id: ItemId| self.journal.average(id).or_else(|| self.journal.offers(id).into_iter().find(|o| o.lot == 1));
        let pairs: Vec<(u64, u64)> = list.iter().filter_map(|(id, price)| Some((known(*id)?.price, *price))).collect();
        let near = pairs.iter().filter(|(a, b)| *a <= b.saturating_mul(5) && *b <= a.saturating_mul(5)).count();
        if pairs.len() < 5 || near * 2 < pairs.len() {
            return Ok(false);
        }
        self.journal.set_averages(list.iter().copied(), now, self.seen_in)?;
        Ok(true)
    }

    /// Remplace tout le stock par ce que le jeu annonce. Seuls les objets utiles aux crafts sont gardés.
    pub fn replace_stock(&mut self, stock: &HashMap<ItemId, u64>) -> bool {
        let useful = |(id, n): (&ItemId, &u64)| (*n > 0 && self.catalog.item(*id).is_some()).then_some((*id, (*n).min(MAX_QUANTITY)));
        let mut stock: BTreeMap<ItemId, u64> = stock.iter().filter_map(useful).collect();
        self.expire();
        self.prefs.declared.used.iter().for_each(|(item, count)| take(&mut stock, *item, *count));
        let new = stock != self.prefs.stock;
        if new {
            self.change(|p| p.stock = stock);
        }
        new
    }

    /// Un personnage revient avec des objets de la liste, et des ingrédients en moins : ils sont fabriqués, et quittent la liste.
    /// Sans ça, elle demanderait de tout racheter. `change` : ce qu'il a en plus, ou en moins, depuis son dernier stock.
    pub fn made(&mut self, change: impl Fn(ItemId) -> i64) {
        self.expire();
        // Ce que le joueur a déjà dit fabriqué n'est pas une nouvelle fabrication, et ne se retire qu'une fois.
        let mut told: BTreeMap<ItemId, i64> = BTreeMap::new();
        let mut settle = |map: &mut BTreeMap<ItemId, u64>, sign: i64| {
            map.retain(|item, left| {
                let seen = u64::try_from(change(*item).saturating_mul(sign)).unwrap_or(0).min(*left);
                *told.entry(*item).or_default() += sign * seen as i64;
                *left -= seen;
                *left > 0
            });
        };
        let mut declared = std::mem::take(&mut self.prefs.declared);
        settle(&mut declared.made, 1);
        settle(&mut declared.used, -1);
        self.change(|p| p.declared = declared);
        let change = |item: ItemId| change(item).saturating_sub(told.get(&item).copied().unwrap_or(0));
        let done = |(item, asked): (&ItemId, &u64)| {
            let more = u64::try_from(change(*item)).ok().filter(|n| *n > 0 && self.prefs.forced.get(item) != Some(&Force::Buy))?;
            let crafts = more.div_ceil(self.makes(*item));
            // Un seul suffit : les autres étaient peut-être à un autre personnage. Le joueur le voit, et peut se dédire.
            let used = self.catalog.recipe(*item)?.ingredients.iter().any(|(part, n)| change(*part) <= 0i64.saturating_sub_unsigned(n.saturating_mul(crafts)));
            used.then_some((*item, more.min(*asked)))
        };
        let list: BTreeMap<ItemId, u64> = self.prefs.basket.iter().filter_map(done).collect();
        if list.is_empty() {
            return;
        }
        self.change(|p| list.iter().for_each(|(item, count)| take(&mut p.basket, *item, *count)));
        // Un personnage après l'autre : tout se défait ensemble.
        let mut last = self.last.take().filter(|l| l.seen).unwrap_or_default();
        list.iter().for_each(|(item, count)| add(&mut last.basket, *item, *count));
        (last.made, last.seen, last.at) = (last.basket.clone(), true, self.now);
        self.last = Some(last);
    }

    /// Le joueur dit avoir tout fabriqué : la liste se vide, et ce qui a servi quitte le stock. Un sous-craft fait puis utilisé ne
    /// change rien.
    fn finish(&mut self) {
        // Un deuxième clic ne doit pas faire oublier le premier.
        if self.prefs.basket.is_empty() {
            return;
        }
        self.expire();
        let basket = std::mem::take(&mut self.prefs.basket);
        let targets: Vec<(ItemId, u64)> = basket.iter().map(|(i, n)| (*i, *n)).collect();
        let crafts = self.calc().plan(&targets, &self.prefs.stock).craft;
        let mut used: BTreeMap<ItemId, u64> = BTreeMap::new();
        for (item, times) in &crafts {
            for (part, count) in self.catalog.recipe(*item).map_or(&[][..], |r| &r.ingredients) {
                add(&mut used, *part, count.saturating_mul(*times));
            }
        }
        for (item, times) in &crafts {
            let asked = basket.get(item).copied().unwrap_or(0);
            take(&mut used, *item, times.saturating_mul(self.makes(*item)).saturating_sub(asked));
        }
        used.retain(|item, n| {
            *n = (*n).min(self.prefs.stock.get(item).copied().unwrap_or(0));
            *n > 0
        });
        let made: BTreeMap<ItemId, u64> = basket.iter().filter(|(item, _)| crafts.iter().any(|(i, _)| i == *item)).map(|(i, n)| (*i, *n)).collect();
        let now = self.now;
        let mut level: BTreeMap<ItemId, u64> = BTreeMap::new();
        self.change(|p| {
            for (item, count) in &used {
                take(&mut p.stock, *item, *count);
                add(&mut p.declared.used, *item, *count);
            }
            made.iter().for_each(|(item, count)| add(&mut p.declared.made, *item, *count));
            level = p.declared.made.iter().filter_map(|(item, n)| Some((*item, *p.declared.used.get(item)?.min(n)))).collect();
            for (item, count) in &level {
                take(&mut p.declared.made, *item, *count);
                take(&mut p.declared.used, *item, *count);
                add(&mut p.stock, *item, *count);
            }
            p.declared.at = now;
        });
        self.last = Some(Made { basket, made, used, level, seen: false, at: now });
    }

    /// Le joueur se dédit. Ce que le jeu a montré depuis reste comme il est.
    fn unmake(&mut self) {
        let Some(last) = self.last.take() else { return };
        self.change(|p| {
            last.basket.iter().for_each(|(item, count)| add(&mut p.basket, *item, *count));
            for (item, count) in &last.level {
                add(&mut p.declared.made, *item, *count);
                add(&mut p.declared.used, *item, *count);
                take(&mut p.stock, *item, *count);
            }
            for (item, count) in &last.used {
                let left = p.declared.used.get(item).copied().unwrap_or(0).min(*count);
                take(&mut p.declared.used, *item, left);
                add(&mut p.stock, *item, left);
            }
            // Vus par le jeu, ils sont à `made`, qui n'a plus rien à dire.
            last.made.iter().filter(|_| !last.seen).for_each(|(item, count)| take(&mut p.declared.made, *item, *count));
        });
    }

    /// Un personnage montre son stock pour la première fois : rien ne dit ce qui a changé, mais il est juste.
    pub fn trust(&mut self) {
        if self.prefs.declared != Declared::default() {
            self.change(|p| p.declared = Declared::default());
        }
    }

    /// Dit fabriqué, mais jamais revu : le stock du jeu a sans doute raison.
    fn expire(&mut self) {
        if (self.now - self.prefs.declared.at).abs() > UNSEEN {
            self.trust();
        }
    }

    /// Résumé d'un objet pour la petite fenêtre.
    pub fn glance(&self, id: ItemId, now: i64) -> Option<Glance> {
        let item = self.catalog.item(id)?;
        let makes = self.makes(id);
        let craft = self.calc().craft(id, makes);
        let cheapest = self.journal.offers(id).into_iter().min_by_key(|o| o.price.div_ceil(u64::from(o.lot)));
        let complete = craft.as_ref().filter(|c| c.complete());
        Some(Glance {
            id,
            name: item.name.clone(),
            craftable: craft.is_some(),
            craft: complete.map(|c| c.total.div_ceil(makes)),
            craft_estimated: complete.is_some_and(|c| c.estimated),
            missing: craft.as_ref().map_or(0, |c| c.missing.len()),
            market: cheapest.map(|o| o.price.div_ceil(u64::from(o.lot))),
            market_at: cheapest.map(|o| o.at),
            average: self.journal.average(id).map(|o| o.price),
            old: self.is_old(cheapest.map(|o| o.at), now) || self.is_old(complete.and_then(|c| c.oldest), now),
        })
    }

    /// Ligne de la recherche. `profit` : craft contre vente, taxe déduite, à l'unité.
    pub fn found(&self, id: ItemId, now: i64) -> Option<Found> {
        let (icon, view) = (self.catalog.item(id)?.icon, self.glance(id, now)?);
        let profit = self.resale(id).zip(view.craft).map(|(income, cost)| income as i64 - cost as i64);
        let stock = self.prefs.stock.get(&id).copied().unwrap_or(0);
        Some(Found { id, icon, market: view.market, average: view.average, craft: view.craft, profit, stock })
    }

    pub fn history(&self, item: ItemId) -> &[Reading] {
        self.journal.history(item)
    }

    pub(crate) fn calc(&self) -> Calculator<'_> {
        let jobs = self.prefs.only_my_jobs.then_some(&self.prefs.job_levels);
        Calculator { catalog: &self.catalog, journal: &self.journal, jobs, yields: &self.prefs.yields, forced: &self.prefs.forced, own: false }
    }

    /// Faux au-dessus d'un niveau de métier donné par le joueur.
    pub(crate) fn able(&self, recipe: &Recipe) -> bool {
        self.calc().can_craft(recipe) && self.prefs.job_levels.get(&recipe.job).is_none_or(|level| *level >= recipe.level)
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

    pub fn view_id(&self, id: ItemId) -> Option<ItemView> {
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
            surplus: c.surplus,
            suspicious: c.suspicious,
            uncompared: c.uncompared,
            blocked: c.blocked,
            shared: c.shared,
        }
    }

    pub fn search(&self, text: &str, craftable: bool) -> Vec<ItemView> {
        self.catalog.search(text, craftable, SEARCH_LIMIT).into_iter().map(|i| self.view(i)).collect()
    }

    /// Prix d'une unité, et s'il s'agit d'un prix moyen.
    fn unit_price(&self, item: ItemId) -> Option<(Offer, bool)> {
        let one = self.journal.known(item).iter().copied().find(|o| o.lot == 1);
        one.map(|o| (o, false)).or_else(|| self.journal.average(item).map(|o| (o, true)))
    }

    /// Moins cher entre l'achat et la fabrication, pour des objets donnés. `None` : objet inconnu du catalogue.
    pub fn costs(&self, items: &[(ItemId, u64)], now: i64) -> Vec<Option<CostView>> {
        let calc = self.calc();
        let cost = |(id, n): &(ItemId, u64)| {
            self.catalog.item(*id).map(|_| self.cost_view(calc.cost(*id, (*n).min(MAX_QUANTITY)), now))
        };
        items.iter().map(cost).collect()
    }

    pub fn sheet(&self, id: ItemId, now: i64) -> Option<Sheet> {
        let item = self.view_id(id)?;
        let recipe = self.catalog.recipe(id);
        let calc = self.calc();
        let makes = self.makes(id);
        let ingredients = recipe.map_or(&[][..], |r| &r.ingredients).iter().filter_map(|(ingredient, quantity)| {
            let cost = self.cost_view(calc.cost(*ingredient, *quantity), now);
            Some(LineView {
                item: self.view_id(*ingredient)?,
                quantity: *quantity,
                cost,
                forced: self.prefs.forced.get(ingredient).copied(),
            })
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
            price_suspicious: price.is_some_and(|(p, _)| self.journal.suspicious(id, p.lot)),
            decision,
            saving: known.map(|(p, _)| p.price as i64 - cost),
            profit,
            margin: profit.filter(|_| cost > 0).map(|p| p * 10_000 / cost),
            offers: self.journal.offers(id),
            average: self.journal.average(id),
            to_verify: LOTS.into_iter().chain([AVERAGE]).filter(|lot| self.journal.suspicious(id, *lot)).collect(),
            followed: self.prefs.followed.contains(&id),
            alert: self.prefs.alerts.get(&id).copied(),
            alert_auto: crate::watch::threshold(self, id, now),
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

    /// Crafts qui rapportent. `crush` : valeur des runes d'un objet, taxe déduite, si son coefficient est récent.
    pub fn ideas(&self, filter: &IdeaFilter, crush: impl Fn(ItemId) -> Option<(u64, Coef)>, demands: &Demands, now: i64) -> Vec<Idea> {
        let calc = self.calc();
        let idea = |recipe: &Recipe| {
            // Le plus rapide d'abord : presque aucune recette n'a tous ses ingrédients en stock.
            let has = |(i, n): &(ItemId, u64)| self.prefs.stock.get(i).copied().unwrap_or(0) / (*n).max(1);
            let ready = recipe.ingredients.iter().map(has).min().unwrap_or(0);
            if filter.ready && ready == 0 {
                return None;
            }
            let makes = self.makes(recipe.item);
            let (offer, average) = self.unit_price(recipe.item)?;
            if average && filter.real {
                return None;
            }
            // Une offre seule et hors de prix ne se vendra pas : au plus une fois et demie le prix moyen.
            let limit = self.journal.average(recipe.item).map(|a| a.price.saturating_mul(3) / 2);
            let careful = !average && limit.is_some_and(|l| offer.price > l);
            let sale = self.prefs.after_tax(if careful { limit? } else { offer.price });
            let runes = crush(recipe.item).filter(|(v, _)| *v > sale);
            let income = runes.map_or(sale, |(v, _)| v).saturating_mul(makes);
            let cost = calc.craft(recipe.item, makes).filter(Cost::complete)?;
            let profit = income as i64 - cost.total as i64;
            if profit <= 0 {
                return None;
            }
            let outlay = calc.craft_from(recipe.item, makes, &self.prefs.stock)?;
            if filter.budget.is_some_and(|b| outlay.total > b) {
                return None;
            }
            Some(Idea {
                item: self.view_id(recipe.item)?,
                job: self.catalog.jobs.get(&recipe.job).cloned().unwrap_or_default(),
                outlet: if runes.is_some() { Outlet::Crush } else { Outlet::Sell },
                cost: cost.total,
                outlay: outlay.total,
                income,
                profit,
                margin: if cost.total > 0 { profit.saturating_mul(10_000) / cost.total as i64 } else { i64::from(i32::MAX) },
                ready,
                estimated: average || cost.estimated,
                old: self.is_old(Some(offer.at), now) || self.is_old(cost.oldest, now),
                shared: offer.shared || cost.shared,
                careful: careful && runes.is_none(),
                coef: runes.map(|(_, coef)| coef),
                demand: demands.item(recipe.item).filter(|_| runes.is_none()),
            })
        };
        let mut list: Vec<Idea> = self.catalog.recipes().filter(|r| calc.can_craft(r)).filter_map(idea).collect();
        list.sort_by(|a, b| {
            let key = |i: &Idea| if filter.sort == IdeaSort::Margin { i.margin } else { i.profit };
            let sells = |i: &Idea| if filter.sort == IdeaSort::Selling { Demand::rank(i.demand.as_ref()) } else { 0 };
            sells(a).cmp(&sells(b)).then(key(b).cmp(&key(a))).then_with(|| a.item.name.cmp(&b.item.name))
        });
        list.truncate(CRAFTS_SHOWN);
        list
    }

    /// Toutes les recettes dont les prix sont connus, triées par bénéfice.
    pub fn all_crafts(&self, filter: &Filter, now: i64) -> AllCrafts {
        let calc = self.calc();
        let (mut rows, mut incomplete) = (Vec::new(), 0);
        let wanted = |r: &&Recipe| {
            (filter.min..=filter.max).contains(&r.level) && filter.job.is_none_or(|j| j == r.job) && calc.can_craft(r)
        };
        for recipe in self.catalog.recipes().filter(wanted) {
            let sale = self.unit_price(recipe.item);
            let makes = self.makes(recipe.item);
            let cost = calc.craft(recipe.item, makes).filter(Cost::complete);
            let (Some((sale, average)), Some(cost), Some(item)) = (sale, cost, self.view_id(recipe.item)) else {
                incomplete += 1;
                continue;
            };
            let unit = cost.total.div_ceil(makes);
            let profit = self.prefs.after_tax(sale.price) as i64 - unit as i64;
            rows.push(CraftRow {
                item,
                job: self.catalog.jobs.get(&recipe.job).cloned().unwrap_or_default(),
                cost: unit,
                price: sale.price,
                profit,
                margin: if unit > 0 { profit.saturating_mul(10_000) / unit as i64 } else { 0 },
                estimated: average || cost.estimated,
                old: self.is_old(Some(sale.at), now) || self.is_old(cost.oldest, now),
                suspicious: cost.suspicious || self.journal.suspicious(recipe.item, sale.lot),
            });
        }
        let complete = rows.len();
        rows.sort_by(|a, b| b.profit.cmp(&a.profit).then_with(|| a.item.name.cmp(&b.item.name)));
        rows.truncate(CRAFTS_SHOWN);
        AllCrafts { rows, complete, incomplete }
    }

    /// Prix manquants, douteux, estimés ou vieux dont dépendent les objets suivis, la liste de courses, les meilleurs crafts du
    /// moment (`crafts`) et ce que le stock a de plus cher.
    pub fn review(&self, crafts: &[ItemId], now: i64) -> Vec<Review> {
        let calc = self.calc();
        // Combien d'objets en dépendent, et la place du premier : tout ce qu'il faut pour un craft passe avant le craft suivant.
        let mut uses: HashMap<ItemId, (usize, usize)> = self.dearest().into_iter().map(|id| (id, (1, usize::MAX))).collect();
        let mine: std::collections::BTreeSet<ItemId> = self.prefs.followed.iter().chain(self.prefs.basket.keys()).copied().collect();
        let ranked = crafts.iter().filter(|c| !mine.contains(c)).enumerate().map(|(i, c)| (i + 1, *c));
        for (place, target) in mine.iter().map(|c| (0, *c)).chain(ranked) {
            let direct = self.catalog.recipe(target).map_or(&[][..], |r| &r.ingredients).iter().map(|(i, _)| *i);
            // Un sous-craft choisi peut manquer de prix plus loin dans ses propres ingrédients.
            let deep = calc.craft(target, 1).map(|c| c.missing).unwrap_or_default();
            let all: std::collections::BTreeSet<ItemId> = std::iter::once(target).chain(direct).chain(deep).collect();
            for item in all {
                let (count, first) = uses.entry(item).or_insert((0, usize::MAX));
                (*count, *first) = (*count + 1, place.min(*first));
            }
        }
        let look = |(id, (uses, place)): (ItemId, (usize, usize))| {
            let offers = self.journal.own(id).to_vec();
            let lent = offers.is_empty() && !self.journal.known(id).is_empty();
            // Le prix moyen ne se relit pas dans l'HDV : il ne compte que faute d'offre.
            let known = if offers.is_empty() { self.journal.average(id).into_iter().collect() } else { offers.clone() };
            let looked = self.looked.get(&(self.prefs.world, id)).is_some_and(|at| now - at < LOOKED);
            let at = known.iter().map(|o| o.at).min();
            // Le classement veut un prix à l'unité pour un objet suivi.
            let unranked = self.prefs.followed.contains(&id) && self.unit_price(id).is_none();
            let reason = if lent {
                Reason::Shared
            } else if known.is_empty() || unranked {
                Reason::Missing
            } else if known.iter().any(|o| self.journal.suspicious(id, o.lot)) {
                Reason::Suspicious
            } else if offers.is_empty() {
                Reason::Average
            } else if self.is_old(at, now) {
                Reason::Old
            } else {
                return None;
            };
            if looked && reason != Reason::Suspicious {
                return None;
            }
            Some((reason >= Reason::Average, place, Review { item: self.view_id(id)?, reason, uses, at }))
        };
        let mut list: Vec<(bool, usize, Review)> = uses.into_iter().filter_map(look).collect();
        list.sort_by(|(ka, pa, a), (kb, pb, b)| {
            (ka, pa, a.reason, std::cmp::Reverse(a.uses), a.at, &a.item.name).cmp(&(kb, pb, b.reason, std::cmp::Reverse(b.uses), b.at, &b.item.name))
        });
        list.into_iter().map(|(.., r)| r).collect()
    }

    /// Ressources du stock qui valent le plus. Un équipement se vend selon ses jets : son prix se regarde avant de le vendre.
    fn dearest(&self) -> Vec<ItemId> {
        let worth = |(id, n): (&ItemId, &u64)| Some((self.unit_price(*id)?.0.price.saturating_mul(*n), *id));
        let mut list: Vec<(u64, ItemId)> =
            self.prefs.stock.iter().filter(|(id, _)| self.catalog.item(**id).is_some_and(|i| !i.equipment)).filter_map(worth).collect();
        list.sort_unstable_by(|a, b| b.cmp(a));
        list.into_iter().take(DEAREST).map(|(_, id)| id).collect()
    }

    /// Reconnaît une liste collée : une ligne par objet ou par panoplie, avec une quantité facultative.
    pub fn read_list(&self, text: &str) -> Pasted {
        let mut found: BTreeMap<usize, (ItemId, u64)> = BTreeMap::new();
        let mut unknown = Vec::new();
        let mut add = |id: ItemId, quantity: u64| {
            let place = found.iter().find(|(_, (i, _))| *i == id).map(|(k, _)| *k).unwrap_or(found.len());
            let line = found.entry(place).or_insert((id, 0));
            line.1 = line.1.saturating_add(quantity).min(MAX_QUANTITY);
        };
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let tries = readings(line);
            if let Some((item, n)) = tries.iter().find_map(|(name, n, bare)| {
                let item = self.catalog.named(name)?;
                // « Gelano 60 » dans un stuff : c'est son niveau.
                Some((item, if *bare && item.equipment && *n == u64::from(item.level) { 1 } else { *n }))
            }) {
                add(item.id, n);
            } else if let Some((set, n)) = tries.iter().find_map(|(name, n, _)| Some((self.catalog.set(name)?, *n))) {
                set.iter().for_each(|id| add(*id, n));
            } else {
                unknown.push(line.to_string());
            }
        }
        let calc = self.calc();
        let view = |(id, quantity): (ItemId, u64)| {
            let feasible = self.catalog.recipe(id).is_none_or(|r| calc.can_craft(r));
            Some(BasketLine { item: self.view_id(id)?, quantity, feasible, buying: false, buy_price: None, saving: None })
        };
        let owned = found.values().filter_map(|(id, _)| Some((*id, *self.prefs.stock.get(id)?))).collect();
        Pasted { found: found.into_values().filter_map(view).collect(), owned, unknown }
    }

    pub fn add_basket(&mut self, items: &[(ItemId, u64)]) {
        for (item, quantity) in items {
            let total = self.prefs.basket.get(item).copied().unwrap_or(0).saturating_add(*quantity);
            self.set_basket(*item, total);
        }
    }

    pub fn shopping(&self, now: i64) -> Shopping {
        let targets: Vec<(ItemId, u64)> = self.prefs.basket.iter().map(|(i, n)| (*i, *n)).collect();
        let calc = self.calc();
        let line = |(id, quantity): &(ItemId, u64)| {
            let feasible = self.catalog.recipe(*id).is_none_or(|r| calc.can_craft(r));
            let item = self.view_id(*id)?;
            Some(BasketLine { item, quantity: *quantity, feasible, buying: false, buy_price: None, saving: None })
        };
        let goal = |target: &(ItemId, u64)| {
            let mut line = line(target)?;
            let crafted = calc.craft(target.0, target.1)?;
            let bought = calc.purchase(target.0, target.1);
            line.buying = self.prefs.forced.get(&target.0) == Some(&Force::Buy);
            let cheaper = crafted.complete() && bought.total < crafted.total;
            if bought.complete() && (cheaper || !crafted.complete() || !line.feasible) {
                line.buy_price = Some(bought.total);
                line.saving = cheaper.then(|| crafted.total - bought.total);
            }
            Some(line)
        };
        let plan = calc.plan(&targets, &self.prefs.stock);
        let shown = |id: &ItemId| plan.buy.iter().any(|l| l.item == *id) || plan.craft.iter().any(|(i, _)| i == id);
        let hidden: Vec<(ItemId, u64)> =
            self.prefs.stock.iter().filter(|(id, _)| !shown(id)).map(|(id, n)| (*id, *n)).collect();
        let last = self.last.as_ref().filter(|l| (self.now - l.at).abs() < RECENT);
        Shopping {
            made: last.iter().flat_map(|l| &l.made).filter_map(|(id, n)| line(&(*id, *n))).collect(),
            seen: last.is_some_and(|l| l.seen),
            basket: targets.iter().filter_map(|t| goal(t).or_else(|| line(t))).collect(),
            craft: plan.craft.iter().filter_map(line).collect(),
            total: plan.total,
            estimated: plan.estimated,
            missing: plan.missing.len(),
            old: self.is_old(plan.oldest, now),
            suspicious: plan.suspicious,
            stock: self.prefs.stock.clone(),
            in_stock: hidden.iter().take(STOCK_SHOWN).filter_map(line).collect(),
            more_stock: hidden.len().saturating_sub(STOCK_SHOWN),
            buy: plan
                .buy
                .into_iter()
                .filter_map(|l| {
                    Some(LineView {
                        item: self.view_id(l.item)?,
                        quantity: l.quantity,
                        cost: self.cost_view(l.cost, now),
                        forced: self.prefs.forced.get(&l.item).copied(),
                    })
                })
                .collect(),
        }
    }

    /// Ce que la liste de courses prend dans le stock : des ingrédients, et ce qu'elle demande tel quel.
    pub(crate) fn needed(&self, now: i64) -> BTreeMap<ItemId, u64> {
        let mut needed: BTreeMap<ItemId, u64> = BTreeMap::new();
        for craft in self.shopping(now).craft {
            for (item, count) in self.catalog.recipe(craft.item.id).map_or(&[][..], |r| &r.ingredients) {
                *needed.entry(*item).or_default() += count.saturating_mul(craft.quantity);
            }
        }
        for (item, count) in &self.prefs.basket {
            if self.catalog.recipe(*item).is_none() || self.prefs.forced.get(item) == Some(&Force::Buy) {
                *needed.entry(*item).or_default() += count;
            }
        }
        needed
    }

    /// `today` : jour de l'Almanax. Vide : inconnu.
    pub fn job(&self, today: &str, now: i64) -> JobView {
        let goal = JobGoal {
            from: self.prefs.job.from.clamp(1, MAX_LEVEL),
            to: self.prefs.job.to.clamp(1, MAX_LEVEL),
            ..self.prefs.job.clone()
        };
        // Le métier à monter compte au niveau indiqué ici.
        let mut levels = self.prefs.job_levels.clone();
        let level = levels.entry(goal.job).or_default();
        *level = (*level).max(goal.from);
        let calc = Calculator { jobs: self.prefs.only_my_jobs.then_some(&levels), ..self.calc() };
        let useful = |r: &&Recipe| {
            r.job == goal.job && r.level < goal.to && goal.from.saturating_sub(r.level) <= 100 && r.xp_ratio != Some(0)
        };
        let (mut candidates, mut waiting) = (Vec::new(), HashMap::<ItemId, usize>::new());
        let mut incomplete = 0;
        for recipe in self.catalog.recipes().filter(useful) {
            let makes = self.makes(recipe.item);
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
        let perk = self.catalog.jobs.get(&goal.job).and_then(|name| almanax::perk(name, today));
        let gift = perk.as_ref().filter(|p| p.ahead == 0 && p.kind == almanax::Kind::Xp).map_or(0, |p| p.percent);
        let plan = level_up(goal.from, goal.to, &candidates, goal.cap.max(1), goal.bonus + gift);
        let made: Vec<(ItemId, u64)> = plan
            .steps
            .iter()
            .map(|s| (s.item, s.count * self.makes(s.item)))
            .collect();
        let total = calc.plan(&made, &BTreeMap::new());
        let sales: Vec<(ItemId, u64, Offer, bool)> = made
            .iter()
            .filter(|_| goal.resale)
            .filter_map(|(item, n)| self.unit_price(*item).map(|(offer, average)| (*item, *n, offer, average)))
            .collect();
        let oldest = total.oldest.into_iter().chain(sales.iter().map(|(_, _, o, _)| o.at)).min();
        let mut to_check: Vec<ToCheck> = waiting
            .into_iter()
            .filter_map(|(id, recipes)| Some(ToCheck { item: self.view_id(id)?, recipes }))
            .collect();
        to_check.sort_by(|a, b| b.recipes.cmp(&a.recipes).then_with(|| a.item.name.cmp(&b.item.name)));
        to_check.truncate(TO_CHECK_LIMIT);
        JobView {
            steps: plan
                .steps
                .iter()
                .filter_map(|s| Some(StepView { item: self.view_id(s.item)?, count: s.count, from: s.from, to: s.to }))
                .collect(),
            reached: plan.reached,
            cost: total.total,
            resale: sales.iter().map(|(_, n, o, _)| self.prefs.after_tax(o.price) * n).sum(),
            resale_estimated: sales.iter().any(|(.., average)| *average),
            suspicious: total.suspicious || sales.iter().any(|(i, _, o, _)| self.journal.suspicious(*i, o.lot)),
            old: self.is_old(oldest, now),
            estimated: total.estimated,
            incomplete,
            to_check,
            perk,
            goal,
        }
    }
}

impl Workshop {
    /// Ajoute le plan de métier du moment à la liste de courses.
    pub fn job_to_basket(&mut self, today: &str, now: i64) {
        for step in self.job(today, now).steps {
            let quantity = step.count * self.makes(step.item.id) + self.prefs.basket.get(&step.item.id).copied().unwrap_or(0);
            self.set_basket(step.item.id, quantity);
        }
    }
}

/// « 1000 », « 1 000 », « 1.000 », « 10k » ou « 1,5k ». Trop grand pour être gardé tel quel : ce n'est sans doute pas une quantité.
fn count(text: &str) -> Option<u64> {
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let found = match text.strip_suffix(['k', 'K']).map(str::trim_end) {
        Some(short) => {
            // « 1.500k » : mille cinq cents, ou un million et demi ?
            let (whole, part) = short.split_once([',', '.']).unwrap_or((short, "0"));
            let known = digits(whole) && digits(part) && whole.len() <= 3 && part.len() <= 2;
            known.then(|| format!("{whole}{part:0<3}").parse().ok())?
        }
        None => units(text),
    };
    found.filter(|n| (1..=MAX_QUANTITY).contains(n))
}

fn units(text: &str) -> Option<u64> {
    let groups: Vec<&str> = text.split([' ', '.', '\u{a0}', '\u{202f}']).collect();
    let digits = groups.iter().all(|g| !g.is_empty() && g.bytes().all(|b| b.is_ascii_digit()));
    let grouped = groups.len() == 1 || groups[0].len() <= 3 && groups[1..].iter().all(|g| g.len() == 3);
    groups.concat().parse().ok().filter(|_| digits && grouped)
}

const TIMES: [char; 3] = ['x', 'X', '×'];

/// Façons de lire une ligne : le nom entier d'abord, puis avec une quantité au début ou à la fin. Vrai pour un nombre nu à la
/// fin : ce peut être un niveau.
fn readings(line: &str) -> Vec<(&str, u64, bool)> {
    let line = line.trim_start_matches(['-', '*', '•', '·']).trim();
    let mut out = vec![(line, 1, false)];
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    let cuts = |text: &str| text.char_indices().map(|(at, _)| at).chain([text.len()]).filter(|at| digit(text[..*at].chars().next_back()) != digit(text[*at..].chars().next())).collect::<Vec<_>>();
    // Le nombre le plus long d'abord : « 1 000 » n'est pas un, puis « 000 ».
    let head = line.trim_start_matches(TIMES).trim_start();
    // « 10k Fer » : le k fait partie du nombre.
    let thousands = |at: usize| {
        let rest = head[at..].trim_start().strip_prefix(['k', 'K'])?;
        rest.starts_with(|c: char| c.is_whitespace() || TIMES.contains(&c)).then(|| head.len() - rest.len())
    };
    for at in cuts(head).into_iter().rev().flat_map(|at| [thousands(at), Some(at)]).flatten() {
        let Some(n) = count(&head[..at]) else { continue };
        let rest = head[at..].trim_start();
        out.push((rest.strip_prefix(TIMES).unwrap_or(rest).trim_start(), n, false));
        out.push((rest, n, false));
    }
    let end = line.trim_end_matches(')').trim_end();
    for at in cuts(end) {
        let Some(n) = count(&end[at..]) else { continue };
        let name = end[..at].trim_end_matches([' ', '\t', '(', ':']);
        // « Silex 10 » avant « Sile x10 ».
        out.push((name, n, true));
        out.push((name.trim_end_matches(TIMES).trim_end_matches([' ', '\t', '(', ':']), n, false));
        let level = ["niveau", "niv.", "niv", "nv.", "nv", "lvl"].iter().find_map(|w| {
            let cut = name.len().checked_sub(w.len()).filter(|cut| name.is_char_boundary(*cut))?;
            name[cut..].eq_ignore_ascii_case(w).then(|| name[..cut].trim_end_matches([' ', '\t', '(', ':', '-', ',']))
        });
        out.extend(level.map(|name| (name, 1, false)));
    }
    out
}

/// Palier suivant : 20, 40, 60…
fn next_goal(level: u16) -> u16 {
    ((level / 20 + 1) * 20).min(MAX_LEVEL)
}

fn set(map: &mut BTreeMap<ItemId, u64>, item: ItemId, quantity: u64) {
    if quantity == 0 {
        map.remove(&item);
    } else {
        map.insert(item, quantity);
    }
}

/// Remet ce qui manque, sans toucher à ce que le jeu ou le joueur a noté entre-temps.
fn add(map: &mut BTreeMap<ItemId, u64>, item: ItemId, count: u64) {
    if count > 0 {
        let n = map.entry(item).or_default();
        *n = n.saturating_add(count).min(MAX_QUANTITY);
    }
}
fn take(map: &mut BTreeMap<ItemId, u64>, item: ItemId, count: u64) {
    if let Some(n) = map.get_mut(&item) {
        *n = n.saturating_sub(count);
        if *n == 0 {
            map.remove(&item);
        }
    }
}
fn give_back(map: &mut BTreeMap<ItemId, u64>, old: BTreeMap<ItemId, u64>) {
    for (item, quantity) in old.into_iter().filter(|(_, n)| *n > 0) {
        map.entry(item).or_insert(quantity.min(MAX_QUANTITY));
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
    fn un_prix_vu_par_un_autre_est_a_revoir() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        b.w.follow(ring, true);
        let theirs = |b: &mut Bench, at| b.w.set_shared(HashMap::from([(b.w.market(), HashMap::from([((ring, 1), Offer { lot: 1, price: 41_000, at, shared: true })]))]));
        theirs(&mut b, 1000);
        let reason = |b: &Bench, now| b.w.review(&[], now).into_iter().find(|r| r.item.id == ring).map(|r| r.reason);
        assert_eq!(reason(&b, 1000), Some(Reason::Shared));
        // Vu par le joueur dans la journée : un relevé plus récent d'un autre n'y change rien.
        b.w.exact(ring, &[(1, Some(40_000))].into(), None, 1000).unwrap();
        theirs(&mut b, 1000 + 5 * 3600);
        assert!(b.w.offers(ring)[0].shared);
        assert_eq!(reason(&b, 1000 + 5 * 3600), None);
        assert_eq!(reason(&b, 1000 + 25 * 3600), Some(Reason::Old));
    }
    #[test]
    fn revoir_les_prix_a_une_fin() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        b.w.follow(ring, true);
        let ids = |b: &Bench, now| b.w.review(&[], now).into_iter().map(|r| r.item.id).collect::<Vec<_>>();
        let all = ids(&b, 1000);
        assert!(all.len() > 3);
        // Personne n'en vend.
        for id in &all {
            b.w.exact(*id, &[(1, None), (10, None), (100, None), (1000, None)].into(), None, 1005).unwrap();
        }
        assert!(ids(&b, 1010).is_empty());
        assert_eq!(ids(&b, 1005 + LOOKED), all, "quelques heures après, peut-être");
        // Un prix moyen vieux de trois jours ne fait pas revenir des offres relues.
        let now = 1000 + 3 * 86_400;
        for id in &all {
            b.w.exact(*id, &[(1, Some(50))].into(), Some(50), 1010).unwrap();
        }
        assert_eq!(ids(&b, now).len(), all.len());
        for id in &all {
            b.w.exact(*id, &[(1, Some(51))].into(), None, now).unwrap();
        }
        assert!(ids(&b, now + LOOKED).is_empty());
        // Regardé sur un autre serveur, il reste à revoir sur celui-ci.
        let mut b = bench();
        b.w.follow(ring, true);
        b.w.from(295, true);
        b.w.from(296, false).exact(ring, &[(1, None)].into(), None, 1000).unwrap();
        assert!(ids(&b, 1001).contains(&ring));
    }
    #[test]
    fn a_revoir_un_craft_entier_avant_le_suivant() {
        let (mut b, ring) = bench().ring();
        let (late, gelano) = (1000 + 25 * 3600, b.id("Gelano"));
        for (item, _) in b.w.catalog.recipe(gelano).unwrap().ingredients.clone().into_iter().chain([(gelano, 1), (ring, 1)]) {
            b.w.exact(item, &BTreeMap::new(), Some(500), late).unwrap();
        }
        let r = b.w.review(&[ring, gelano], late);
        let own = 1 + b.w.catalog.recipe(ring).unwrap().ingredients.len();
        assert_eq!((r[0].item.id, r[0].reason), (ring, Reason::Average));
        assert!(r[1..own].iter().all(|x| x.reason == Reason::Old), "ses ingrédients, vieux d'un jour, avant l'autre anneau");
        assert_eq!(r[own].reason, Reason::Average);
    }
    #[test]
    fn a_revoir_les_meilleurs_crafts_et_ce_que_le_stock_a_de_plus_cher() {
        let (mut b, ring) = bench().ring();
        let (sand, iron, copper) = (b.id("Sable Fin"), b.id("Fer"), b.id("Cuivre"));
        assert!(b.w.review(&[], 1000).is_empty(), "rien de suivi, rien en stock");
        // Jamais vus en HDV : le jeu ne donne que leur prix moyen.
        b.w.exact(ring, &BTreeMap::new(), Some(40_000), 1000).unwrap();
        b.w.exact(iron, &BTreeMap::new(), Some(50), 1000).unwrap();
        b.w.exact(copper, &BTreeMap::new(), Some(60), 1000).unwrap();
        let r = b.w.review(&[ring], 1000);
        assert_eq!(r.iter().map(|x| (x.item.id, x.reason)).collect::<Vec<_>>(), [(ring, Reason::Average)], "ses ingrédients viennent d'être vus");
        b.w.set_stock(iron, 500);
        b.w.set_stock(copper, 1);
        b.w.set_stock(sand, 3);
        b.w.set_stock(ring, 1);
        let stock = |b: &Bench| b.w.review(&[], 1000).into_iter().map(|x| x.item.id).collect::<Vec<_>>();
        assert_eq!(stock(&b), [copper, iron], "sans l'équipement, qui se vend selon ses jets");
        for id in b.w.catalog.items().filter(|i| !i.equipment && ![iron, copper].contains(&i.id)).map(|i| i.id).take(DEAREST).collect::<Vec<_>>() {
            b.w.exact(id, &[(1, Some(10_000))].into(), None, 1000).unwrap();
            b.w.set_stock(id, 1);
        }
        assert_eq!(stock(&b), [iron], "le cuivre ne vaut plus la peine");
    }
    #[test]
    fn fiche_de_la_maquette() {
        let (mut b, ring) = bench().ring();
        let s = b.w.sheet(ring, 1000).unwrap();
        assert_eq!((s.craft.total, s.decision), (29_900, Decision::NoPrice));
        assert!(s.craft.uncompared, "le Substrat pourrait coûter moins cher à fabriquer");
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
    fn cout_d_une_offrande() {
        let (b, _) = bench().ring();
        let c = b.w.costs(&[(b.id("Sable Fin"), 3), (4_000_000, 1)], 1000);
        assert_eq!(c[0].as_ref().unwrap().total, 180);
        assert!(c[1].is_none());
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
        b.w.apply(Change::OnlyMyJobs(true));
        assert!(!b.w.sheet(ring, 0).unwrap().feasible);
        b.w.set_basket(ring, 1);
        assert!(!b.w.shopping(0).craft[0].feasible);
        b.w.apply(Change::JobLevel { job: 16, level: 80 });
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
        assert!(s.in_stock.is_empty(), "déjà montré dans les achats");
        assert_eq!(s.buy.iter().find(|l| l.item.id == scale).unwrap().quantity, 2);
        let mut again = again;
        again.set_basket(ring, 0);
        assert!(again.shopping(1000).basket.is_empty());
    }
    #[test]
    fn le_stock_reste_visible_quand_il_suffit() {
        let (mut b, ring) = bench().ring();
        let scale = b.id("Écailles d'Ouroboulos");
        b.w.set_basket(ring, 2);
        b.w.set_stock(scale, 200);
        let s = b.w.shopping(1000);
        assert!(s.buy.iter().all(|l| l.item.id != scale));
        assert_eq!((s.in_stock[0].item.id, s.in_stock[0].quantity), (scale, 200));
        b.w.apply(Change::ClearBasket);
        assert_eq!(b.w.shopping(1000).in_stock.len(), 1, "même sans objectif");
        b.w.apply(Change::ClearStock);
        assert!(b.w.shopping(1000).in_stock.is_empty());
    }
    #[test]
    fn vide_par_erreur_et_remis() {
        let (mut b, ring) = bench().ring();
        let (scale, sand) = (b.id("Écailles d'Ouroboulos"), b.id("Sable Fin"));
        b.w.set_basket(ring, 2);
        b.w.set_stock(scale, 200);
        b.w.set_stock(sand, 7);
        let (basket, stock) = (b.w.prefs().basket.clone(), b.w.prefs().stock.clone());
        b.w.apply(Change::ClearBasket);
        b.w.apply(Change::ClearStock);
        // Le jeu a redonné une quantité entre-temps : c'est la bonne.
        b.w.set_stock(scale, 150);
        // Comme l'interface l'envoie : les numéros d'objet y sont du texte.
        let sent = |change: Change| serde_json::from_value(serde_json::to_value(change).unwrap()).unwrap();
        b.w.apply(sent(Change::RestoreBasket(basket.clone())));
        b.w.apply(sent(Change::RestoreStock(stock)));
        assert_eq!(b.w.prefs().basket, basket);
        assert_eq!(b.w.prefs().stock, [(scale, 150), (sand, 7)].into());
    }
    #[test]
    fn changements_separes_sans_s_ecraser() {
        let mut b = bench();
        b.w.apply(Change::Tax(150));
        b.w.apply(Change::Goal(GoalChange { from: Some(500), cap: Some(1_000_000), ..Default::default() }));
        b.w.apply(Change::Goal(GoalChange { to: Some(120), ..Default::default() }));
        b.w.apply(Change::JobLevel { job: 16, level: 999 });
        b.w.apply(Change::Tax(99_999));
        let p = b.w.prefs();
        assert_eq!((p.tax, p.job.to, p.job.from, p.job.cap, p.job_levels[&16]), (10_000, 120, 200, 999, 200));
        b.w.apply(Change::JobLevel { job: 16, level: 0 });
        assert!(b.w.prefs().job_levels.is_empty());
    }
    #[test]
    fn quantite_produite_modifiable() {
        let (mut b, ring) = bench().ring();
        b.w.apply(Change::Makes { item: ring, count: 2 });
        let s = b.w.sheet(ring, 1000).unwrap();
        assert_eq!((s.makes, s.craft.total), (2, 14_950));
        b.w.apply(Change::Makes { item: ring, count: 1 });
        assert!(b.w.prefs().yields.is_empty());
    }
    #[test]
    fn tous_les_crafts_rentables() {
        let (mut b, ring) = bench().ring();
        b.set("Anneau Ouroboulos", 41_500);
        let all = b.w.all_crafts(&Filter::default(), 1000);
        assert_eq!((all.rows[0].item.id, all.rows[0].profit, all.rows[0].job.as_str()), (ring, 10_770, "Bijoutier"));
        assert!(all.incomplete > 4000);
        let none = |f: Filter| b.w.all_crafts(&f, 1000).rows.is_empty();
        assert!(none(Filter { job: Some(11), ..Default::default() }));
        assert!(none(Filter { min: 81, ..Default::default() }) && none(Filter { max: 79, ..Default::default() }));
        assert!(!none(Filter { job: Some(16), min: 80, max: 80 }));
        b.w.apply(Change::OnlyMyJobs(true));
        assert!(b.w.all_crafts(&Filter::default(), 1000).rows.is_empty(), "métier insuffisant");
    }
    #[test]
    fn ligne_de_recherche() {
        let (mut b, ring) = bench().ring();
        let row = b.w.found(ring, 1000).unwrap();
        assert_eq!((row.market, row.craft, row.profit, row.stock), (None, Some(29_900), None, 0));
        b.set("Anneau Ouroboulos", 41_500);
        b.w.set_stock(ring, 3);
        let row = b.w.found(ring, 1000).unwrap();
        assert_eq!((row.market, row.profit, row.stock), (Some(41_500), Some(10_770), 3), "comme dans Bons plans, taxe déduite");
        assert!(row.icon > 0);
        assert!(b.w.found(0, 1000).is_none());
    }
    #[test]
    fn idees_de_craft() {
        let (mut b, ring) = bench().ring();
        let get = |b: &Bench, f: IdeaFilter, runes: Option<u64>| b.w.ideas(&f, |i| runes.filter(|_| i == ring).map(|v| (v, Coef { value: 90.0, at: 1000 })), &Demands::default(), 1000);
        assert!(get(&b, IdeaFilter::default(), None).iter().all(|i| i.item.id != ring), "sans prix de vente");
        b.set("Anneau Ouroboulos", 41_500);
        let first = |b: &Bench, f, runes| get(b, f, runes).into_iter().find(|i| i.item.id == ring);
        let i = first(&b, IdeaFilter::default(), None).unwrap();
        assert_eq!((i.profit, i.cost, i.outlay, i.outlet, i.ready), (10_770, 29_900, 29_900, Outlet::Sell, 0));
        // Briser rapporte plus.
        let i = first(&b, IdeaFilter::default(), Some(60_000)).unwrap();
        assert_eq!((i.outlet, i.profit), (Outlet::Crush, 30_100));
        assert_eq!(first(&b, IdeaFilter::default(), Some(5)).unwrap().outlet, Outlet::Sell);
        // Budget, stock et prix gonflé.
        let budget = |n| IdeaFilter { budget: Some(n), ..Default::default() };
        assert!(first(&b, budget(20_000), None).is_none());
        let needs = b.w.catalog.recipe(ring).unwrap().ingredients.clone();
        assert!(first(&b, IdeaFilter { ready: true, ..Default::default() }, None).is_none());
        for (item, n) in needs {
            b.w.set_stock(item, n * 2);
        }
        let i = first(&b, IdeaFilter { ready: true, budget: Some(0), ..Default::default() }, None).unwrap();
        assert_eq!((i.ready, i.outlay, i.cost, i.profit), (2, 0, 29_900, 10_770), "le stock a aussi une valeur");
        b.w.set_price(ring, AVERAGE, Some(22_000), 1000).unwrap();
        let i = first(&b, IdeaFilter::default(), None).unwrap();
        assert_eq!((i.careful, i.income), (true, 32_340), "33 000 moins la taxe");
        b.w.set_price(ring, 1, None, 1001).unwrap();
        b.w.set_price(ring, AVERAGE, Some(60_000), 1001).unwrap();
        assert!(first(&b, IdeaFilter::default(), None).unwrap().estimated);
        assert!(first(&b, IdeaFilter { real: true, ..Default::default() }, None).is_none());
    }
    #[test]
    fn ce_qui_se_vend_d_abord_sans_rien_cacher() {
        let (mut b, ring) = bench().ring();
        b.set("Anneau Ouroboulos", 41_500);
        // Un craft moins rentable que l'anneau.
        let substrate = b.id("Substrat de Fascine");
        for (item, _) in b.w.catalog.recipe(substrate).unwrap().ingredients.clone() {
            b.w.set_price(item, 1, Some(1), 1000).unwrap();
        }
        let day = 86_400;
        let now = 100 * day;
        let dir = tempfile::tempdir().unwrap();
        let mut book = crate::trades::Trades::open(dir.path()).0;
        for uid in 0..3 {
            let left = crate::wire::SALE_LASTS;
            let lot = |uid, item| crate::wire::Listing { uid, item, quantity: 1, price: 10, left };
            book.listed(&lot(uid, ring), "Kiwi-Bleu|1", 0, now - 9 * day).unwrap();
            book.listed(&lot(uid + 10, substrate), "Kiwi-Bleu|1", 0, now - day).unwrap();
            book.sold("Kiwi-Bleu", substrate, 1, 10, now - day + 60).unwrap();
        }
        let demands = Demands::read(book.all(), now);
        let order = |sort| -> Vec<ItemId> {
            b.w.ideas(&IdeaFilter { sort, ..Default::default() }, |_| None, &demands, now).iter().map(|i| i.item.id).filter(|i| [ring, substrate].contains(i)).collect()
        };
        assert_eq!(order(IdeaSort::Profit), [ring, substrate]);
        assert_eq!(order(IdeaSort::Selling), [substrate, ring], "l'anneau attend depuis 9 jours, mais reste dans la liste");
        let crushed = b.w.ideas(&IdeaFilter::default(), |i| (i == ring).then_some((90_000, Coef { value: 90.0, at: now })), &demands, now);
        assert!(crushed.iter().find(|i| i.item.id == ring).unwrap().demand.is_none(), "brisé, il ne se vend pas");
    }
    #[test]
    fn prix_a_revoir_en_priorite() {
        let (mut b, ring) = bench().ring();
        assert!(b.w.review(&[], 1000).is_empty(), "rien de suivi");
        b.w.follow(ring, true);
        let gelano = b.id("Gelano");
        b.w.set_basket(gelano, 1);
        let r = b.w.review(&[], 1000);
        assert!(r.iter().take(8).all(|x| x.reason == Reason::Missing));
        assert!(r.iter().any(|x| x.item.id == ring && x.reason == Reason::Missing), "prix de vente aussi");
        assert!(r.iter().all(|x| x.item.name != "Sable Fin"), "récent, donc absent");
        let sand = b.id("Sable Fin");
        b.w.set_price(sand, 1, Some(9000), 1001).unwrap();
        assert!(b.w.review(&[], 1001).iter().any(|x| x.item.id == sand && x.reason == Reason::Suspicious));
        let late = b.w.review(&[], 1001 + 25 * 3600);
        assert!(late.iter().any(|x| x.item.name == "Carapace du Mantiscore" && x.reason == Reason::Old));
    }
    #[test]
    fn liste_collee() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        b.w.set_stock(ring, 1);
        b.w.set_stock(b.id("Fer"), 40);
        let text = "3x Gelano\n Anneau Ouroboulos x2\nPotion inconnue\n\n10 Sable Fin\n- gelee bleuet (4)\nPanoplie du Bouftou";
        let p = b.w.read_list(text);
        let named: Vec<(&str, u64)> = p.found.iter().take(4).map(|l| (l.item.name.as_str(), l.quantity)).collect();
        assert_eq!(named, [("Gelano", 3), ("Anneau Ouroboulos", 2), ("Sable Fin", 10), ("Gelée Bleuet", 4)]);
        assert!(p.found.len() > 6, "une panoplie donne toutes ses pièces");
        assert_eq!(p.unknown, ["Potion inconnue"]);
        assert_eq!(p.owned, BTreeMap::from([(ring, 1)]), "seulement ce qui est dans la liste");
    }
    #[test]
    fn chaque_facon_d_ecrire_une_quantite() {
        let b = bench();
        for (text, name, n) in [
            ("1 000 Fer", "Fer", 1000), ("1.000 Fer", "Fer", 1000), ("Fer 1\u{202f}000", "Fer", 1000), ("Fer x10 000", "Fer", 10_000), ("Fer : 1 000", "Fer", 1000),
            ("x10 Fer", "Fer", 10), ("× 10 Fer", "Fer", 10), ("10x Fer", "Fer", 10), ("Fer\t10", "Fer", 10), ("Fer - 10", "Fer", 10), ("Fer (10)", "Fer", 10), ("Silex x3", "Silex", 3), ("Silex 3", "Silex", 3),
            ("Gelano 60", "Gelano", 1), ("Gelano (60)", "Gelano", 1), ("Gelano - Niveau 60", "Gelano", 1), ("Gelano (Niv. 60)", "Gelano", 1), ("Fer niv. 10", "Fer", 1),
            ("Gelano x60", "Gelano", 60), ("60 Gelano", "Gelano", 60), ("Gelano 3", "Gelano", 3),
        ] {
            let p = b.w.read_list(text);
            assert_eq!(p.found.iter().map(|l| (l.item.name.as_str(), l.quantity)).collect::<Vec<_>>(), [(name, n)], "{text}");
        }
        assert_eq!(b.w.read_list("Fer 10 50\nxyz").unknown.len(), 2);
    }
    #[test]
    fn milliers_abreges_dans_une_liste() {
        let b = bench();
        for (text, name, n) in [
            ("Fer 10k", "Fer", 10_000), ("Fer 1,5k", "Fer", 1500), ("Fer 1.5K", "Fer", 1500), ("Fer x10k", "Fer", 10_000), ("Fer (10 k)", "Fer", 10_000), ("Fer : 0,25k", "Fer", 250),
            ("10k Fer", "Fer", 10_000), ("1,5k x Fer", "Fer", 1500), ("x 2k Silex", "Silex", 2000),
        ] {
            let p = b.w.read_list(text);
            assert_eq!(p.found.iter().map(|l| (l.item.name.as_str(), l.quantity)).collect::<Vec<_>>(), [(name, n)], "{text}");
        }
    }
    #[test]
    fn une_quantite_douteuse_n_est_pas_lue() {
        let b = bench();
        for text in [
            "Panoplie (3/8)", "Panoplie du Bouftou (3/8)", "Panoplie du Bouftou 3 / 8", "3/8 Panoplie du Bouftou", "Gelano 2/2", "Gelano (1 / 1)", "Fer 3 sur 8",
            "Fer 1,5", "Fer 1,500", "Fer 1,255k", "Fer 1.500k", "Fer 1 000k", "Fer 0k", "Fer k", "Fer 10kk", "Fer 10-20", "Fer 0,0001k", "1,5 Fer", "Fer 999999", "Fer 200k",
        ] {
            let p = b.w.read_list(text);
            assert_eq!((p.found.len(), p.unknown), (0, vec![text.to_string()]), "{text}");
        }
    }
    #[test]
    fn ajouter_une_liste_aux_courses() {
        let (mut b, ring) = bench().ring();
        b.w.set_basket(ring, 1);
        let sand = b.id("Sable Fin");
        b.w.add_basket(&[(ring, 2), (sand, 5)]);
        assert_eq!((b.w.prefs().basket[&ring], b.w.prefs().basket[&sand]), (3, 5));
        assert_eq!(b.w.shopping(1000).buy.iter().find(|l| l.item.id == sand).unwrap().quantity, 9 + 5);
    }
    #[test]
    fn un_objectif_moins_cher_a_l_achat_le_dit_et_peut_s_acheter() {
        let (mut b, ring) = bench().ring();
        b.set("Anneau Ouroboulos", 20_000);
        b.w.set_basket(ring, 2);
        let s = b.w.shopping(1000);
        assert_eq!((s.basket[0].buy_price, s.basket[0].saving), (Some(40_000), Some(s.total - 40_000)));
        b.w.apply(Change::Force { item: ring, way: Some(Force::Buy) });
        let s = b.w.shopping(1000);
        assert_eq!((s.total, s.basket[0].buying, s.craft.len(), s.buy[0].item.id), (40_000, true, 0, ring));
    }
    #[test]
    fn revue_des_prix_caches_plus_loin() {
        let (mut b, ring) = bench().ring();
        b.w.follow(ring, true);
        let (sub, deep) = (b.id("Substrat de Fascine"), b.id("Potion de Souvenir"));
        b.w.apply(Change::Force { item: sub, way: Some(Force::Craft) });
        assert!(b.w.review(&[], 1000).iter().any(|r| r.item.id == deep && r.reason == Reason::Missing));
        b.w.set_price(ring, 10, Some(400_000), 1000).unwrap();
        let r = b.w.review(&[], 1000);
        assert!(r.iter().any(|r| r.item.id == ring && r.reason == Reason::Missing), "lot de 10 seul : pas classable");
    }
    #[test]
    fn choix_force_visible_et_annulable() {
        let (mut b, ring) = bench().ring();
        let sub = b.id("Substrat de Fascine");
        b.w.apply(Change::Force { item: sub, way: Some(Force::Craft) });
        let s = b.w.sheet(ring, 1000).unwrap();
        assert_eq!((s.ingredients[4].forced, s.craft.missing > 0), (Some(Force::Craft), true), "fabriqué, même s'il manque des prix");
        b.w.apply(Change::Force { item: sub, way: None });
        assert!(b.w.prefs().forced.is_empty());
    }
    #[test]
    fn un_bonus_tape_avant_l_almanax_automatique_est_retire_une_fois() {
        let mut b = bench();
        let old = r#"{"job":{"job":28,"from":10,"to":20,"resale":true,"cap":30,"bonus":50,"pack":0}}"#;
        std::fs::write(b.dir.path().join("atelier.json"), old).unwrap();
        let bonus = |b: &mut Bench| {
            b.w = Workshop::open(b.dir.path()).0;
            (b.w.prefs().job.bonus, b.w.prefs().job.from)
        };
        assert_eq!(bonus(&mut b), (0, 10));
        b.w.apply(Change::Goal(GoalChange { bonus: Some(30), ..Default::default() }));
        b.w.save().unwrap();
        assert_eq!(bonus(&mut b), (30, 10), "celui d'un événement, tapé depuis, reste");
        let backup = Backup { prefs: serde_json::from_str(old).unwrap(), prices: Vec::new() };
        b.w.restore(backup).unwrap();
        assert_eq!(b.w.prefs().job.bonus, 0, "un ancien export non plus ne le ramène pas");
    }
    #[test]
    fn pack_et_bonus_de_metier() {
        let (mut b, _) = bench().ring();
        b.w.apply(Change::Goal(GoalChange { bonus: Some(9999), pack: Some(500_000), resale: Some(false), ..Default::default() }));
        assert_eq!((b.w.prefs().job.bonus, b.w.prefs().job.pack), (500, 500_000));
    }
    #[test]
    fn une_autre_liste_ne_remplace_pas_les_prix_moyens() {
        let (mut b, ring) = bench().ring();
        let items: Vec<ItemId> = b.w.catalog.recipe(ring).unwrap().ingredients.iter().map(|(i, _)| *i).chain([ring]).collect();
        let real: Vec<(ItemId, u64)> = items.iter().map(|i| (*i, b.w.unit_price(*i).map_or(100, |(o, _)| o.price * 2))).collect();
        assert!(!b.w.averages(&items.iter().map(|i| (*i, 900_000_000)).collect::<Vec<_>>(), 5000).unwrap());
        assert!(!b.w.averages(&real[..1], 5000).unwrap(), "pas assez pour comparer");
        b.w.set_price(ring, 1, Some(41_500), 4000).unwrap();
        assert!(b.w.averages(&[real.clone(), vec![(ring, 40_000)]].concat(), 5000).unwrap());
        assert_eq!(b.w.glance(ring, 5000).unwrap().average, Some(40_000));
        // Un personnage sans serveur, alors qu'un marché est suivi : ses prix moyens viennent peut-être d'ailleurs.
        b.w.from(352, true);
        assert!(!b.w.from(0, false).averages(&real, 6000).unwrap());
        assert!(b.w.from(352, false).averages(&real, 6000).unwrap());
    }
    #[test]
    fn prix_et_stock_exacts() {
        let (mut b, ring) = bench().ring();
        let sand = b.id("Sable Fin");
        let offers = BTreeMap::from([(1, Some(58)), (10, Some(490)), (100, None), (1000, None)]);
        assert!(b.w.exact(sand, &offers, None, 5000).unwrap());
        assert!(!b.w.exact(sand, &offers, None, 5001).unwrap(), "rien de nouveau");
        assert_eq!(b.w.history(sand).iter().filter(|r| r.source == Source::Network).count(), 2, "les lots jamais vus ne sont pas notés vides");
        assert!(b.w.exact(ring, &BTreeMap::from([(1, Some(40_000)), (10, None)]), Some(39_000), 5000).unwrap());
        assert_eq!(b.w.glance(ring, 5000).unwrap().average, Some(39_000));
        b.w.set_stock(ring, 4);
        assert!(b.w.replace_stock(&HashMap::from([(sand, 2), (1, 7)])));
        assert_eq!(b.w.prefs().stock, BTreeMap::from([(sand, 2)]), "l'ancien stock est remplacé, l'inutile ignoré");
        assert!(!b.w.replace_stock(&HashMap::from([(sand, 2)])));
        let many: HashMap<ItemId, u64> = b.w.catalog.items().map(|i| (i.id, 1)).take(500).collect();
        b.w.replace_stock(&many);
        let s = b.w.shopping(5000);
        assert_eq!((s.in_stock.len(), s.more_stock), (15, 485));
    }
    #[test]
    fn ce_qui_est_fabrique_quitte_la_liste() {
        let (mut b, ring) = bench().ring();
        let recipe = b.w.catalog.recipe(ring).unwrap().ingredients.clone();
        let (part, n) = recipe[0];
        let told = |rings: i64, used: u64| move |item: ItemId| if item == ring { rings } else if item == part { -(used as i64) } else { 0 };
        b.w.set_basket(ring, 3);
        b.w.made(told(0, 5 * n));
        b.w.made(told(2, 0));
        b.w.made(told(2, 2 * n - 1));
        b.w.made(told(-2, 2 * n));
        assert_eq!(b.w.prefs().basket[&ring], 3, "acheté, vendu ou repris de l'HDV : rien n'est fabriqué");
        b.w.made(told(2, 2 * n));
        assert_eq!(b.w.prefs().basket[&ring], 1);
        b.w.apply(Change::Force { item: ring, way: Some(Force::Buy) });
        b.w.made(told(2, 2 * n));
        assert_eq!(b.w.prefs().basket[&ring], 1, "à acheter");
        b.w.apply(Change::Force { item: ring, way: None });
        b.w.made(told(5, 5 * n));
        assert!(b.w.prefs().basket.is_empty(), "plus que demandé");
    }
    /// De quoi faire `n` anneaux, sous-craft compris, et ce qu'il en reste ensuite.
    fn stocked(b: &mut Bench, ring: ItemId, n: u64) -> (ItemId, BTreeMap<ItemId, u64>) {
        let sub = b.id("Substrat de Fascine");
        let list = [ring, sub].map(|i| b.w.catalog.recipe(i).unwrap().ingredients.clone());
        let each = list[0].iter().find(|(i, _)| *i == sub).unwrap().1;
        let mut need: BTreeMap<ItemId, u64> = BTreeMap::new();
        list[0].iter().filter(|(i, _)| *i != sub).for_each(|(i, c)| add(&mut need, *i, c * n));
        list[1].iter().for_each(|(i, c)| add(&mut need, *i, c * each * n));
        need.iter().for_each(|(i, c)| b.w.set_stock(*i, c + 1));
        (sub, need)
    }
    #[test]
    fn tout_est_fabrique_ce_qui_a_servi_quitte_le_stock() {
        let (mut b, ring) = bench().ring();
        let (sub, need) = stocked(&mut b, ring, 2);
        let full = b.w.prefs().stock.clone();
        b.w.set_basket(ring, 2);
        assert!(b.w.shopping(0).buy.is_empty());
        b.w.apply(Change::Made);
        assert!(b.w.prefs().basket.is_empty());
        assert!(need.keys().all(|i| b.w.prefs().stock[i] == 1), "il ne reste que le surplus");
        assert!(!b.w.prefs().stock.contains_key(&sub), "fait puis utilisé");
        let s = b.w.shopping(0);
        assert_eq!((s.made.len(), s.made[0].item.id, s.made[0].quantity, s.seen), (1, ring, 2, false));
        b.w.set_basket(ring, 2);
        assert!(!b.w.shopping(0).buy.is_empty(), "la prochaine fois, il faut racheter");
        b.w.set_basket(ring, 0);
        b.w.trust();
        // Défait, sauf ce que le jeu a redit entre-temps.
        b.w.set_basket(ring, 2);
        full.iter().for_each(|(i, n)| b.w.set_stock(*i, *n));
        b.w.apply(Change::Made);
        let told = *need.keys().next().unwrap();
        b.w.set_stock(told, 7);
        b.w.set_basket(sub, 3);
        b.w.apply(Change::Unmake);
        assert_eq!(b.w.prefs().basket, [(ring, 2), (sub, 3)].into());
        assert!(full.iter().all(|(i, n)| b.w.prefs().stock[i] == if *i == told { 7 } else { *n }));
        assert_eq!(b.w.prefs().declared, Declared { at: b.w.prefs().declared.at, ..Declared::default() });
        b.w.apply(Change::Unmake);
        assert_eq!(b.w.prefs().basket[&ring], 2, "une seule fois");
    }
    #[test]
    fn dit_fabrique_le_jeu_ne_le_compte_pas_deux_fois() {
        let (mut b, ring) = bench().ring();
        let (_, need) = stocked(&mut b, ring, 2);
        let old: HashMap<ItemId, u64> = b.w.prefs().stock.iter().map(|(i, n)| (*i, *n)).collect();
        b.w.set_basket(ring, 2);
        b.w.apply(Change::Made);
        // Un autre personnage bouge : le jeu compte encore les ingrédients de celui qui a fabriqué.
        b.w.replace_stock(&old);
        assert!(need.keys().all(|i| b.w.prefs().stock[i] == 1));
        // Redemandé avant que son stock n'arrive.
        b.w.set_basket(ring, 3);
        let shift = |times: i64| { let need = need.clone(); move |i: ItemId| if i == ring { 2 * times } else { need.get(&i).map_or(0, |n| -(*n as i64) * times) } };
        b.w.made(shift(1));
        assert_eq!(b.w.prefs().basket[&ring], 3, "ceux-là étaient déjà dits");
        b.w.replace_stock(&need.keys().map(|i| (*i, 1)).collect());
        assert!(need.keys().all(|i| b.w.prefs().stock[i] == 1), "ni retirés deux fois");
        b.w.made(shift(1));
        assert_eq!(b.w.prefs().basket[&ring], 1, "les suivants comptent");
        // Jamais revu : le jeu a raison.
        b.w.apply(Change::Made);
        b.w.clock(b.w.now + UNSEEN + 1);
        b.w.replace_stock(&old);
        assert_eq!(b.w.prefs().stock.len(), old.len());
        assert!(old.iter().all(|(i, n)| b.w.prefs().stock[i] == *n));
        b.w.set_basket(ring, 1);
        b.w.apply(Change::Made);
        b.w.trust();
        assert_eq!(b.w.prefs().declared, Declared::default(), "premier stock d'un personnage");
    }
    #[test]
    fn deux_clics_sur_tout_est_fabrique_se_defont_quand_meme() {
        let (mut b, ring) = bench().ring();
        stocked(&mut b, ring, 2);
        let full = b.w.prefs().stock.clone();
        b.w.set_basket(ring, 2);
        b.w.apply(Change::Made);
        b.w.apply(Change::Made);
        b.w.apply(Change::Unmake);
        assert_eq!((&b.w.prefs().stock, b.w.prefs().basket.get(&ring)), (&full, Some(&2)));
    }
    #[test]
    fn fabrique_et_utilise_le_jeu_n_y_voit_aucun_changement() {
        let (mut b, ring) = bench().ring();
        let sub = b.id("Substrat de Fascine");
        let each = b.w.catalog.recipe(ring).unwrap().ingredients.iter().find(|(i, _)| *i == sub).unwrap().1;
        // Autant de substrats fabriqués pour eux-mêmes que l'anneau en prend dans le stock.
        b.w.set_stock(sub, each);
        b.w.set_basket(ring, 1);
        b.w.set_basket(sub, each);
        let full = b.w.prefs().stock.clone();
        b.w.apply(Change::Made);
        let left = |b: &Bench| (b.w.prefs().stock.get(&sub).copied(), b.w.prefs().declared.used.get(&sub).copied(), b.w.prefs().declared.made.get(&sub).copied());
        assert_eq!(left(&b), (Some(each), None, None));
        b.w.apply(Change::Unmake);
        assert_eq!((&b.w.prefs().stock, &b.w.prefs().declared.used, &b.w.prefs().declared.made), (&full, &BTreeMap::new(), &BTreeMap::new()));
        // En deux fois : l'anneau d'abord, les substrats ensuite.
        b.w.set_basket(sub, 0);
        b.w.apply(Change::Made);
        assert_eq!(left(&b), (None, Some(each), None));
        b.w.set_basket(sub, each);
        b.w.apply(Change::Made);
        assert_eq!(left(&b), (Some(each), None, None));
        b.w.apply(Change::Unmake);
        assert_eq!(left(&b), (None, Some(each), None), "seuls les derniers se défont");
    }
    #[test]
    fn vu_fabrique_c_est_dit_et_se_defait() {
        let (mut b, ring) = bench().ring();
        let (part, n) = b.w.catalog.recipe(ring).unwrap().ingredients[0];
        let told = |rings: i64| move |item: ItemId| if item == ring { rings } else if item == part { -(rings * n as i64) } else { 0 };
        b.w.set_basket(ring, 3);
        b.w.made(told(1));
        b.w.made(told(5));
        let s = b.w.shopping(0);
        assert_eq!((s.basket.len(), s.made[0].quantity, s.seen), (0, 3, true), "pas plus que demandé");
        b.w.apply(Change::Unmake);
        assert_eq!(b.w.prefs().basket, [(ring, 3)].into());
        assert!(b.w.shopping(0).made.is_empty());
        for gone in [Change::ClearBasket, Change::Forget] {
            b.w.set_basket(ring, 2);
            b.w.made(told(1));
            b.w.apply(gone);
            assert!(b.w.shopping(0).made.is_empty());
        }
        b.w.set_basket(ring, 2);
        b.w.made(told(1));
        b.w.set_basket(ring, 0);
        assert!(b.w.shopping(0).made.is_empty(), "retiré à la main");
        b.w.set_basket(ring, 1);
        b.w.made(told(1));
        b.w.clock(b.w.now + RECENT);
        assert!(b.w.shopping(0).made.is_empty(), "une heure après, c'est du passé");
    }
    #[test]
    fn liste_defilee_et_prix_moyen_douteux() {
        let (mut b, ring) = bench().ring();
        let seen = |average, price: Option<u64>| Seen {
            item: ring,
            average,
            offers: price.map(|p| (1, Some(p))).into_iter().collect(),
            owned: None,
            kind: Kind::Market,
            x: 0.0,
            y: 0.0,
            h: 12.0,
        };
        b.w.observe(&seen(Some(42_000), Some(41_500)), 5000).unwrap();
        assert!(!b.w.observe(&seen(None, Some(55_000)), 5010).unwrap(), "plus bas dans la liste");
        assert!(b.w.observe(&seen(None, Some(40_000)), 5020).unwrap());
        assert!(b.w.observe(&seen(None, Some(55_000)), 5400).unwrap(), "plus tard, le prix a pu monter");
        assert!(!b.w.observe(&seen(Some(4200), None), 5500).unwrap(), "dix fois moins : à relire");
        assert!(!b.w.observe(&seen(Some(4200), None), 5501).unwrap(), "même survol");
        assert!(b.w.observe(&seen(Some(4200), None), 5600).unwrap());
    }
    #[test]
    fn prix_lus_a_l_ecran() {
        let (mut b, ring) = bench().ring();
        let seen = |average, offers: &[(u32, Option<u64>)]| Seen {
            item: ring,
            average,
            offers: offers.iter().copied().collect(),
            owned: None,
            kind: Kind::Market,
            x: 0.0,
            y: 0.0,
            h: 12.0,
        };
        assert!(b.w.observe(&seen(Some(42_000), &[(1, Some(41_500)), (10, None)]), 2000).unwrap());
        let g = b.w.glance(ring, 2000).unwrap();
        assert_eq!((g.market, g.average, g.craft, g.missing, g.name.as_str()), (Some(41_500), Some(42_000), Some(29_900), 0, "Anneau Ouroboulos"));
        let count = b.w.history(ring).len();
        assert!(!b.w.observe(&seen(Some(42_000), &[(1, Some(41_500))]), 2100).unwrap(), "déjà relevé");
        assert_eq!(b.w.history(ring).len(), count);
        assert!(b.w.observe(&seen(Some(42_000), &[(1, Some(41_500))]), 2601).unwrap(), "redaté");
        // « 41 500 » amputé de ses premiers chiffres.
        assert!(!b.w.observe(&seen(None, &[(1, Some(500))]), 2602).unwrap());
        assert_eq!(b.w.glance(ring, 2602).unwrap().market, Some(41_500));
        assert!(b.w.observe(&Seen { owned: Some(3), ..seen(None, &[]) }, 2602).unwrap());
        assert_eq!(b.w.prefs().stock[&ring], 3, "stock lu dans la fiche");
        assert!(b.w.observe(&seen(None, &[(1, None)]), 2603).unwrap());
        assert_eq!(b.w.glance(ring, 2603).unwrap().market, None);
    }
    #[test]
    fn sauvegarde_et_restauration() {
        let (mut b, ring) = bench().ring();
        b.w.follow(ring, true);
        let backup = b.w.backup();
        let mut other = bench();
        let id = other.id("Sable Fin");
        other.w.set_price(id, 1, Some(60), 1000).unwrap();
        other.w.restore(backup).unwrap();
        assert_eq!(other.w.prefs().followed, [ring]);
        assert_eq!(other.w.sheet(ring, 1000).unwrap().craft.total, 29_900);
        assert_eq!(other.w.history(id).len(), 1, "un relevé déjà présent n'est pas doublé");
    }
    #[test]
    fn la_revente_du_plan_annonce_ses_prix_douteux() {
        let goal = |b: &mut Bench| b.w.apply(Change::Goal(GoalChange { from: Some(80), to: Some(81), ..Default::default() }));
        let (mut b, ring) = bench().ring();
        goal(&mut b);
        b.w.set_price(ring, 1, Some(41_500), 1000 - 30 * 3600).unwrap();
        assert!(b.w.job("", 1000).old, "prix de vente trop vieux");
        b.w.set_price(ring, 1, Some(900_000), 1000).unwrap();
        let j = b.w.job("", 1000);
        assert!(j.suspicious && !j.old);
        let (mut b, ring) = bench().ring();
        goal(&mut b);
        b.w.set_price(ring, AVERAGE, Some(41_500), 1000).unwrap();
        assert!(b.w.job("", 1000).resale_estimated);
        assert_eq!(b.w.job("", 1000).steps.len(), 1);
    }
    #[test]
    fn chaque_metier_garde_ses_niveaux() {
        let mut b = bench();
        let goal = |b: &mut Bench, change: GoalChange| {
            b.w.apply(Change::Goal(change));
            let job = &b.w.prefs().job;
            (job.job, job.from, job.to)
        };
        assert_eq!(goal(&mut b, GoalChange { from: Some(80), ..Default::default() }), (16, 80, 100), "le palier suivant, sans rien taper de plus");
        assert_eq!(goal(&mut b, GoalChange { to: Some(84), ..Default::default() }), (16, 80, 84));
        b.w.apply(Change::JobLevel { job: 26, level: 47 });
        assert_eq!(goal(&mut b, GoalChange { job: Some(26), ..Default::default() }), (26, 47, 60), "le niveau déjà dit dans Calcul");
        assert_eq!(goal(&mut b, GoalChange { job: Some(24), ..Default::default() }), (24, 1, 20));
        assert_eq!(goal(&mut b, GoalChange { job: Some(16), ..Default::default() }), (16, 80, 84), "retrouvé");
        assert_eq!(goal(&mut b, GoalChange { from: Some(200), ..Default::default() }), (16, 200, 200));
    }
    #[test]
    fn un_niveau_monte_dans_calcul_monte_aussi_dans_metiers() {
        let mut b = bench();
        b.w.apply(Change::Goal(GoalChange { from: Some(80), to: Some(84), ..Default::default() }));
        b.w.apply(Change::Goal(GoalChange { job: Some(26), from: Some(30), to: Some(70), ..Default::default() }));
        let level = |b: &mut Bench, job, level| {
            b.w.apply(Change::JobLevel { job, level });
            let p = b.w.prefs();
            if p.job.job == job { (p.job.from, p.job.to) } else { p.goals[&job] }
        };
        assert_eq!(level(&mut b, 26, 50), (50, 70), "celui qui est affiché");
        assert_eq!(level(&mut b, 16, 82), (82, 84), "un autre, déjà regardé");
        assert_eq!(level(&mut b, 16, 90), (90, 100), "objectif dépassé : le palier suivant");
        assert_eq!(level(&mut b, 16, 85), (90, 100), "jamais baissé tout seul");
        assert_eq!(level(&mut b, 16, 0), (90, 100));
        // Baissé exprès dans Métiers, pour un autre personnage : corriger Calcul vers le bas ne le remonte pas.
        assert_eq!(level(&mut b, 26, 200), (200, 200));
        b.w.apply(Change::Goal(GoalChange { from: Some(10), ..Default::default() }));
        assert_eq!(level(&mut b, 26, 190), (10, 200));
        b.w.apply(Change::JobLevel { job: 24, level: 60 });
        assert!(!b.w.prefs().goals.contains_key(&24), "jamais regardé : rien à garder");
    }
    #[test]
    fn le_bonus_de_l_almanax_se_compte_tout_seul() {
        let (mut b, _) = bench().ring();
        b.set("Anneau Ouroboulos", 41_500);
        b.w.apply(Change::Goal(GoalChange { from: Some(80), to: Some(90), ..Default::default() }));
        let count = |b: &Bench, day: &str| b.w.job(day, 1000).steps.iter().map(|s| s.count).sum::<u64>();
        let plain = count(&b, "");
        assert_eq!(count(&b, "2027-05-20"), plain, "demain seulement");
        assert_eq!(b.w.job("2027-05-20", 1000).perk.map(|p| (p.percent, p.ahead)), Some((50, 1)));
        let gift = count(&b, "2027-05-21");
        assert!(gift < plain, "{gift} et {plain}");
        b.w.apply(Change::Goal(GoalChange { bonus: Some(50), ..Default::default() }));
        assert_eq!(count(&b, ""), gift, "comme 50 % tapés à la main");
        assert!(count(&b, "2027-05-21") < gift, "un événement s'y ajoute");
        assert_eq!(count(&b, "2027-03-01"), gift, "des ingrédients économisés ne donnent pas d'XP");
        b.w.apply(Change::ClearBasket);
        b.w.job_to_basket("2027-05-21", 1000);
        assert_eq!(b.w.prefs().basket.values().sum::<u64>(), count(&b, "2027-05-21"), "les courses suivent le plan montré");
    }
    #[test]
    fn plan_de_metier_vers_les_courses() {
        let (mut b, ring) = bench().ring();
        b.set("Anneau Ouroboulos", 41_500);
        b.w.apply(Change::Makes { item: ring, count: 2 });
        b.w.apply(Change::Goal(GoalChange { from: Some(80), to: Some(82), ..Default::default() }));
        let count = b.w.job("", 1000).steps[0].count;
        b.w.set_basket(ring, 1);
        b.w.job_to_basket("", 1000);
        assert_eq!(b.w.prefs().basket[&ring], 1 + 2 * count);
    }
    #[test]
    fn une_recette_du_niveau_vise_ne_sert_a_rien() {
        let (mut b, _) = bench().ring();
        b.w.apply(Change::Goal(GoalChange { from: Some(79), to: Some(80), resale: Some(false), ..Default::default() }));
        let at_79 = b.w.job("", 1000).incomplete;
        b.w.apply(Change::Goal(GoalChange { to: Some(81), ..Default::default() }));
        assert!(b.w.job("", 1000).incomplete > at_79);
        assert!(b.w.jobs().iter().all(|(_, name)| name != "Base"));
    }
    #[test]
    fn plan_de_metier() {
        let (mut b, ring) = bench().ring();
        b.set("Anneau Ouroboulos", 41_500);
        b.w.apply(Change::Goal(GoalChange { from: Some(80), to: Some(81), ..Default::default() }));
        let j = b.w.job("", 1000);
        assert_eq!((j.steps.len(), j.steps[0].item.id, j.steps[0].count), (1, ring, 1));
        assert_eq!((j.cost, j.resale, j.reached), (29_900, 40_670, 81));
        assert!(j.incomplete > 0 && !j.to_check.is_empty());
        assert!(j.to_check.windows(2).all(|w| w[0].recipes >= w[1].recipes));
        b.w.apply(Change::Goal(GoalChange { resale: Some(false), ..Default::default() }));
        assert_eq!(b.w.job("", 1000).resale, 0);
        // Sans prix de vente connu, la recette est écartée si on compte sur la revente.
        let (mut c, _) = bench().ring();
        c.w.apply(Change::Goal(GoalChange { from: Some(80), to: Some(81), ..Default::default() }));
        assert!(c.w.job("", 1000).steps.is_empty());
        c.w.apply(Change::Goal(GoalChange { resale: Some(false), ..Default::default() }));
        assert_eq!(c.w.job("", 1000).steps.len(), 1);
    }
    #[test]
    fn les_calculs_suivent_le_marche_regarde() {
        let mut b = bench();
        let sand = b.w.search("Sable Fin", false)[0].id;
        let see = |w: &mut Workshop, world, looking, price, at| w.from(world, looking).exact(sand, &BTreeMap::from([(1, Some(price))]), None, at).unwrap();
        see(&mut b.w, 352, true, 60, 100);
        see(&mut b.w, 295, true, 600, 200);
        assert_eq!((b.w.market(), b.w.cheapest(sand)), (295, Some(600.0)));
        // Reçu en arrière-plan pour un perso d'ailleurs, ou d'un perso sans serveur : le marché suivi ne change pas.
        see(&mut b.w, 352, false, 61, 300);
        assert_eq!((b.w.market(), b.w.cheapest(sand)), (295, Some(600.0)));
        see(&mut b.w, 0, true, 5, 350);
        assert_eq!((b.w.market(), b.w.cheapest(sand)), (295, Some(600.0)));
        see(&mut b.w, 352, true, 62, 4000);
        assert_eq!((b.w.market(), b.w.cheapest(sand)), (352, Some(62.0)));
        // Un export puis un import ne double rien.
        let (backup, count) = (b.w.backup(), b.w.readings().len());
        b.w.restore(backup).unwrap();
        assert_eq!((b.w.readings().len(), b.w.market()), (count, 352));
    }
    #[test]
    fn preferences_abimees() {
        let b = bench();
        std::fs::write(b.dir.path().join("atelier.json"), "{oups").unwrap();
        let (w, warning) = Workshop::open(b.dir.path());
        assert!(warning.is_some() && w.prefs().followed.is_empty());
        assert_eq!(std::fs::read_to_string(b.dir.path().join("atelier.abime.json")).unwrap(), "{oups");
    }
    #[test]
    fn un_prix_douteux_relu_n_est_plus_douteux() {
        let dir = tempfile::tempdir().unwrap();
        let mut shop = Workshop::open(dir.path()).0;
        let ring = shop.catalog.named("Anneau Ouroboulos").unwrap().id;
        let look = |shop: &mut Workshop, price, at| shop.exact(ring, &[(1, Some(price))].into(), None, at).unwrap();
        for (price, at) in [(1000, 0), (1000, 1000), (9000, 2000)] {
            look(&mut shop, price, at);
        }
        assert!(shop.suspicious(ring, 1));
        look(&mut shop, 9000, 2001);
        assert!(shop.suspicious(ring, 1), "le même coup d'œil");
        look(&mut shop, 9000, 2100);
        assert!(!shop.suspicious(ring, 1));
        assert!(!look(&mut shop, 9000, 2200), "rien de neuf à noter");
    }
}
