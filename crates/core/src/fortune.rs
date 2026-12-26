//! Fortune : kamas, stock et ventes en cours de tous les personnages, et sa courbe jour par jour.

use crate::catalog::ItemId;
use crate::fair::{prudent, Fair};
use crate::files;
use crate::purse::MOST;
use crate::vault::{lying, Bank, Out};
use crate::workshop::Workshop;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const DAY: i64 = 86_400;
/// Jours relevés gardés, pas jours écoulés : une horloge en avance n'efface rien.
const KEPT: usize = 400;
const SHOWN: i64 = 90;
/// Au-delà de cette part de prix anciens, en pour cent, le total est annoncé « ≈ ».
const OLD: u64 = 5;

/// Un personnage, un jour. `None` : pas encore vu, ce qui n'est pas la même chose que zéro.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Point {
    pub kamas: Option<u64>,
    pub bag: Option<u64>,
    pub bank: Option<u64>,
    pub sale: Option<u64>,
    /// Kamas des ventes restés en banque, d'après `vault`.
    #[serde(skip_serializing_if = "none")]
    pub vault: u64,
    /// Kamas déposés en banque, d'après le joueur. Comme `unsure`, ils viennent de `vault` et ne sont pas notés ici : ce que le
    /// joueur répond plus tard vaut aussi pour les jours d'avant.
    #[serde(skip)]
    pub kept: u64,
    /// Kamas sortis du sac, déposés ou dépensés : pas dans le total, mais pas perdus non plus.
    #[serde(skip)]
    pub unsure: u64,
    /// Rang du dernier montant de kamas compté dans ce relevé. Zéro : noté par une ancienne version.
    #[serde(skip_serializing_if = "zero")]
    pub n: i64,
    /// Kamas qu'il avait quand il a été vu pour la première fois. Seulement sur son premier jour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<u64>,
    /// Une partie des prix est ancienne ou inconnue.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rough: bool,
}

fn none(n: &u64) -> bool {
    *n == 0
}

fn zero(n: &i64) -> bool {
    *n == 0
}

impl Point {
    /// Un nombre d'un fichier abîmé ferait déborder les totaux.
    fn possible(&self) -> bool {
        [self.kamas, self.bag, self.bank, self.sale, self.first, Some(self.vault)].into_iter().flatten().all(|n| n < MOST)
    }
    fn stock(&self) -> u64 {
        self.bag.unwrap_or(0) + self.bank.unwrap_or(0)
    }
    fn total(&self) -> u64 {
        self.kamas.unwrap_or(0) + self.stock() + self.sale.unwrap_or(0) + self.vault + self.kept
    }
}

/// Ce que le jeu a dit d'un personnage. `worn` : ce qu'il porte n'est pas à vendre.
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub kamas: Option<u64>,
    /// La première fois qu'il a été vu, si c'est aujourd'hui.
    pub first: Option<u64>,
    /// Sac, puis banque.
    pub stock: Option<[BTreeMap<ItemId, u64>; 2]>,
    pub worn: Vec<ItemId>,
    /// Ce que valent les jets de ses équipements à vendre.
    pub jets: Vec<(ItemId, Fair)>,
    /// Kamas demandés pour ses ventes en cours.
    pub sale: u64,
    pub vault: Bank,
}

/// Prix moyen d'abord : il bouge moins qu'une offre, et la courbe avec. Faux s'il est ancien ou vient d'un autre joueur.
fn price(shop: &Workshop, item: ItemId, sure: impl Fn(i64) -> bool) -> Option<(f64, bool)> {
    let average = shop.average(item).map(|a| (a.price as f64, sure(a.at) && !a.shared));
    average.or_else(|| {
        let offers = shop.offers(item);
        let cheapest = offers.iter().map(|o| (o.price as f64 / f64::from(o.lot.max(1)), sure(o.at) && !o.shared));
        cheapest.min_by(|a, b| a.0.total_cmp(&b.0))
    })
}

/// Valeur d'un personnage, taxe déduite, aux prix du marché suivi.
pub fn measure(shop: &Workshop, known: &Known, now: i64) -> Point {
    let (mut doubt, mut kinds, mut unpriced) = (0, 0u64, 0u64);
    let mut worn = known.worn.clone();
    let mut jets = known.jets.clone();
    let sure = |at: i64| now - at <= shop.prefs().old_after * 3600;
    let mut worth = |items: &BTreeMap<ItemId, u64>| -> u64 {
        items.iter().map(|(item, count)| {
            let before = worn.len();
            worn.retain(|w| w != item);
            let count = count.saturating_sub((before - worn.len()) as u64);
            // Les objets hors du catalogue ne se vendent pas : quêtes, apparat.
            if count == 0 || shop.catalog.item(*item).is_none() {
                return 0;
            }
            kinds += 1;
            // Un équipement vaut d'abord ce que valent ses jets.
            let good = prudent(jets.iter().filter(|(i, _)| i == item).map(|(_, f)| *f), count);
            let mut value = 0;
            for (price, at) in &good {
                let one = shop.prefs().after_tax(*price);
                value += one;
                doubt += if sure(*at) { 0 } else { one };
                // Ceux du sac ne comptent pas encore une fois en banque.
                if let Some(used) = jets.iter().position(|(i, f)| i == item && f.solid() == Some(*price)) {
                    jets.swap_remove(used);
                }
            }
            let rest = count - good.len() as u64;
            if rest == 0 {
                return value;
            }
            let Some((unit, sure)) = price(shop, *item, sure) else {
                unpriced += 1;
                return value;
            };
            let rest = shop.prefs().after_tax((unit * rest as f64) as u64);
            doubt += if sure { 0 } else { rest };
            value + rest
        }).sum()
    };
    let stock = known.stock.as_ref().map(|[bag, bank]| (worth(bag), worth(bank)));
    let sale = stock.map(|_| known.sale).or((known.sale > 0).then_some(known.sale));
    let Bank { sales, kept, unsure } = known.vault;
    let point = Point { kamas: known.kamas, bag: stock.map(|s| s.0), bank: stock.map(|s| s.1), sale, vault: sales, kept, unsure, first: known.first, n: 0, rough: false };
    // Un objet lié n'a jamais de prix : quelques-uns ne rendent pas le total douteux.
    let rough = doubt * 100 > point.total() * OLD || unpriced * 4 > kinds || stock.is_none() || known.kamas.is_none() || known.vault != Bank::default();
    Point { rough, ..point }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Day {
    /// Un instant de ce jour.
    pub at: i64,
    pub total: u64,
    pub rough: bool,
}

/// Ce que la fortune a pris depuis un autre jour.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Gain {
    pub days: i64,
    pub amount: i64,
    pub rough: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct View {
    pub total: u64,
    pub kamas: u64,
    pub stock: u64,
    pub sale: u64,
    /// Kamas sans doute en banque : ventes, et dépôts confirmés.
    pub vault: u64,
    /// Kamas sortis des sacs : le joueur dit s'ils sont en banque. Hors du total.
    pub unsure: u64,
    pub rough: bool,
    /// Du plus ancien au plus récent. Un jour sans relevé n'y est pas.
    pub curve: Vec<Day>,
    /// Depuis le dernier jour relevé, puis sur une semaine.
    pub gains: Vec<Gain>,
}

pub struct Fortune {
    path: PathBuf,
    writable: bool,
    /// Pour chaque personnage, un point par jour relevé.
    list: BTreeMap<String, BTreeMap<i64, Point>>,
}

type Points = BTreeMap<String, Point>;

impl Fortune {
    /// Le second résultat est un avertissement à afficher.
    pub fn open(dir: &Path) -> (Self, Option<String>) {
        let path = dir.join("fortune.json");
        let loaded = files::load(&path, |text| serde_json::from_str(text).map_err(|_| "La courbe de ta fortune est abîmée.".to_string()));
        let mut list: BTreeMap<String, BTreeMap<i64, Point>> = loaded.value.unwrap_or_default();
        list.values_mut().for_each(|days| days.retain(|day, point| (0..MOST as i64 / DAY).contains(day) && point.possible()));
        (Self { path, writable: loaded.writable, list }, loaded.warning)
    }

    /// Note le point du jour, qui remplace celui d'avant. Tous les personnages connus y sont : ceux d'un même compte partagent
    /// leur banque, et la dernière vue passe de l'un à l'autre.
    pub fn record(&mut self, day: i64, points: &Points) -> Result<(), String> {
        let mut new = false;
        for (name, point) in points {
            let days = self.list.entry(name.clone()).or_default();
            let known = days.range(..day).any(|(_, p)| p.kamas.is_some());
            let point = Point { first: point.first.filter(|_| !known), kept: 0, unsure: 0, ..*point };
            // Le rang seul ne vaut pas une écriture : ce qu'il compte en plus ne concerne aucun de ces personnages.
            new |= days.insert(day, point).is_none_or(|p| Point { n: point.n, ..p } != point);
            while days.len() > KEPT {
                days.pop_first();
            }
        }
        if !new || !self.writable {
            return Ok(());
        }
        files::save(&self.path, &self.list).map_err(|e| format!("Courbe de la fortune non enregistrée : {e}"))
    }

    /// Dernier point connu ce jour-là, avec ce qu'il avait alors hors de son sac.
    fn at(&self, name: &str, day: i64, outs: &[Out]) -> Option<Point> {
        let (_, point) = self.list.get(name)?.range(..=day).next_back()?;
        let [kept, unsure] = if point.n > 0 { lying(outs, name, point.n) } else { [0, 0] };
        Some(Point { kept, unsure, ..*point })
    }

    /// `points` : maintenant. `outs` : kamas sortis des sacs, d'après `vault`. `shift` : avance de l'heure du joueur sur l'heure universelle. `None` : rien n'est connu.
    pub fn view(&self, points: &Points, outs: &[Out], here: impl Fn(&str) -> bool, now: i64, shift: i64) -> Option<View> {
        if points.is_empty() {
            return None;
        }
        let today = day(now, shift);
        let names: Vec<&String> = self.list.keys().filter(|n| here(n)).collect();
        let days: BTreeSet<i64> = names.iter().flat_map(|n| self.list[*n].range(today - SHOWN..today).map(|(d, _)| *d)).collect();
        let all: Vec<&Point> = points.values().collect();
        let sum = |of: fn(&Point) -> u64| all.iter().map(|p| of(p)).sum::<u64>();
        let (total, rough) = (sum(Point::total), all.iter().any(|p| p.rough));
        let past = |d: &i64| {
            let known: Vec<Point> = names.iter().filter_map(|n| self.at(n, *d, outs)).collect();
            Day { at: d * DAY + DAY / 2 - shift, total: known.iter().map(Point::total).sum(), rough: known.iter().any(|p| p.rough) }
        };
        let mut curve: Vec<Day> = days.iter().map(past).collect();
        curve.push(Day { at: now, total, rough });
        let last = days.last().copied();
        let week = days.range(..=today - 7).next_back().copied();
        let gains = last.into_iter().chain(week.filter(|w| Some(*w) != last)).map(|d| self.gain(points, outs, d, today)).collect();
        Some(View { total, kamas: sum(|p| p.kamas.unwrap_or(0)), stock: sum(Point::stock), sale: sum(|p| p.sale.unwrap_or(0)), vault: sum(|p| p.vault + p.kept), unsure: sum(|p| p.unsure), rough, curve, gains })
    }

    /// Kamas d'un personnage ce jour-là. Pas encore vu : ceux de la première fois, s'ils sont connus.
    fn start(&self, name: &str, now: &Point, then: &Point) -> Option<u64> {
        then.kamas.or_else(|| match self.list.get(name).and_then(|days| days.values().find(|p| p.kamas.is_some())) {
            Some(oldest) => oldest.first,
            None => now.first,
        })
    }

    /// Un personnage, un sac ou une banque vus pour la première fois ne sont pas un gain.
    fn gain(&self, points: &Points, outs: &[Out], day: i64, today: i64) -> Gain {
        let diff = |now: Option<u64>, then: Option<u64>| now.zip(then).map_or(0, |(a, b)| a as i64 - b as i64);
        let (mut amount, mut bank, mut found, mut rough) = (0, 0, 0, false);
        for (name, now) in points {
            let then = self.at(name, day, outs).unwrap_or_default();
            // Sortis du sac, des kamas sont peut-être en banque : ce n'est une perte que si le joueur le dit.
            let out = |p: &Point| (p.kept + p.unsure) as i64;
            amount += self.start(name, now, &then).map_or(0, |start| diff(now.kamas, Some(start)) + out(now) - out(&then));
            amount += diff(now.bag, then.bag);
            // Une vente passe de l'HDV à la banque. Ses lots n'étaient pas connus : son argent n'est pas un gain non plus.
            let vault = now.vault as i64 - then.vault as i64;
            amount += then.sale.map_or(vault.min(0), |sale| now.sale.unwrap_or(0) as i64 - sale as i64 + vault);
            bank += diff(now.bank, then.bank);
            found += if then.bank.is_none() { now.bank.unwrap_or(0) as i64 } else { 0 };
            rough |= now.rough || then.rough;
        }
        // La banque d'un compte passe au dernier personnage qui l'a ouverte.
        Gain { days: today - day, amount: amount + bank + found.min((-bank).max(0)), rough }
    }
}

/// Numéro du jour, à l'heure du joueur.
pub fn day(at: i64, shift: i64) -> i64 {
    (at + shift).div_euclid(DAY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::purse::Purse;
    use crate::vault::{Banks, Heard, Vault};
    use crate::workshop::Change;

    /// Midi, un jour quelconque.
    const NOON: i64 = 20_000 * DAY + DAY / 2;
    const TODAY: i64 = 20_000;

    fn point(kamas: u64, bag: u64, bank: u64) -> Point {
        Point { kamas: Some(kamas), bag: Some(bag), bank: Some(bank), sale: Some(0), ..Point::default() }
    }
    fn points(list: &[(&str, Point)]) -> Points {
        list.iter().map(|(n, p)| (n.to_string(), *p)).collect()
    }
    fn open() -> (Fortune, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        (Fortune::open(dir.path()).0, dir)
    }
    fn amounts(v: &View) -> Vec<(i64, i64)> {
        v.gains.iter().map(|g| (g.days, g.amount)).collect()
    }

    #[test]
    fn valeur_d_un_personnage() {
        let dir = tempfile::tempdir().unwrap();
        let mut shop = Workshop::open(dir.path()).0;
        shop.apply(Change::Tax(1000));
        let id = |n: &str| shop.catalog.named(n).unwrap().id;
        let (iron, ring, sand, wheat) = (id("Fer"), id("Anneau Ouroboulos"), id("Sable Fin"), id("Blé"));
        shop.exact(iron, &BTreeMap::from([(1, Some(9999))]), Some(10), NOON).unwrap();
        shop.exact(ring, &BTreeMap::new(), Some(1000), NOON).unwrap();
        shop.exact(sand, &BTreeMap::from([(1, Some(60)), (10, Some(500))]), None, NOON).unwrap();
        let mut known = Known { kamas: Some(7), stock: Some([BTreeMap::from([(iron, 100), (ring, 3)]), BTreeMap::from([(sand, 20), (999_999_999, 5)])]), worn: vec![ring], jets: vec![], sale: 40, ..Known::default() };
        let fresh = Point { kamas: Some(7), bag: Some(900 + 1800), bank: Some(900), sale: Some(40), ..Point::default() };
        assert_eq!(measure(&shop, &known, NOON), fresh, "sans l'anneau porté, taxe déduite");
        assert!(measure(&shop, &known, NOON + 3 * DAY).rough, "prix anciens");
        known.stock.as_mut().unwrap()[1].insert(wheat, 8);
        assert!(!measure(&shop, &known, NOON).rough, "un seul objet sans prix sur quatre");
        let rich = measure(&shop, &Known { vault: Bank { sales: 300, kept: 200, unsure: 9 }, ..known.clone() }, NOON);
        assert_eq!((rich.total(), rich.rough), (measure(&shop, &known, NOON).total() + 500, true), "la banque n'est qu'estimée");
        known.stock = None;
        assert_eq!(measure(&shop, &known, NOON), Point { kamas: Some(7), sale: Some(40), rough: true, ..Point::default() }, "stock pas encore vu");
    }
    #[test]
    fn un_equipement_vaut_ses_jets() {
        let dir = tempfile::tempdir().unwrap();
        let mut shop = Workshop::open(dir.path()).0;
        shop.apply(Change::Tax(1000));
        let ring = shop.catalog.named("Anneau Ouroboulos").unwrap().id;
        shop.exact(ring, &BTreeMap::new(), Some(1000), NOON).unwrap();
        let fair = |price, sure| (ring, Fair { price: Some(price), sure, at: NOON, ..Fair::default() });
        let jets = vec![fair(5000, true), fair(400, true), fair(9000, false)];
        let mut known = Known { kamas: Some(0), stock: Some([BTreeMap::from([(ring, 2)]), BTreeMap::from([(ring, 3)])]), worn: vec![ring], jets, ..Known::default() };
        // Un seul à vendre dans le sac : le moins cher. Puis le bon et deux au prix moyen en banque, un prix peu sûr ne comptant pas.
        let p = measure(&shop, &known, NOON);
        assert_eq!((p.bag, p.bank, p.rough), (Some(360), Some(4500 + 1800), false));
        assert!(measure(&shop, &known, NOON + 3 * DAY).rough, "annonces anciennes");
        known.jets.clear();
        assert_eq!(measure(&shop, &known, NOON).bank, Some(2700));
    }
    #[test]
    fn un_point_par_jour_et_aucun_jour_invente() {
        let (mut f, dir) = open();
        assert_eq!(f.view(&Points::new(), &[], |_| true, NOON, 0), None);
        for (day, kamas) in [(TODAY - 9, 100), (TODAY - 3, 400), (TODAY - 3, 500), (TODAY, 800)] {
            f.record(day, &points(&[("Kiwi-Bleu", point(kamas, 50, 0))])).unwrap();
        }
        let f = Fortune::open(dir.path()).0;
        let v = f.view(&points(&[("Kiwi-Bleu", point(900, 60, 0))]), &[], |_| true, NOON, 0).unwrap();
        assert_eq!(v.curve.iter().map(|d| (day(d.at, 0), d.total)).collect::<Vec<_>>(), [(TODAY - 9, 150), (TODAY - 3, 550), (TODAY, 960)]);
        assert_eq!(amounts(&v), [(3, 410), (9, 810)], "depuis le dernier jour relevé, dit comme tel");
        assert_eq!((v.total, v.kamas, v.stock, v.sale), (960, 900, 60, 0));
        // Premier jour : rien à comparer.
        let v = open().0.view(&points(&[("Prune", point(5, 0, 0))]), &[], |_| true, NOON, 0).unwrap();
        assert_eq!((v.curve.len(), v.gains.len()), (1, 0));
    }
    #[test]
    fn une_horloge_en_avance_n_efface_pas_la_courbe() {
        let (mut f, dir) = open();
        let now = |kamas| points(&[("Kiwi-Bleu", point(kamas, 0, 0))]);
        for day in TODAY - 420..TODAY {
            f.record(day, &now(100)).unwrap();
        }
        assert_eq!(f.list["Kiwi-Bleu"].len(), 400, "les plus vieux partent");
        // Pile vide : deux jours de suite, quinze ans plus tard.
        f.record(TODAY + 5500, &now(100)).unwrap();
        f.record(TODAY + 5501, &now(100)).unwrap();
        f.record(TODAY, &now(130)).unwrap();
        let v = Fortune::open(dir.path()).0.view(&now(130), &[], |_| true, NOON, 0).unwrap();
        assert_eq!((v.curve.len(), amounts(&v)), (91, vec![(1, 30), (7, 30)]));
    }
    #[test]
    fn le_jour_change_a_minuit_pour_le_joueur() {
        assert_eq!((day(NOON + DAY / 2 - 1800, 0), day(NOON + DAY / 2 - 1800, 3600)), (TODAY, TODAY + 1));
    }
    #[test]
    fn ce_qui_est_vu_pour_la_premiere_fois_n_est_pas_gagne() {
        let (mut f, _d) = open();
        let alone = Point { kamas: Some(100), ..Point::default() };
        f.record(TODAY - 1, &points(&[("Kiwi-Bleu", alone)])).unwrap();
        let v = f.view(&points(&[("Kiwi-Bleu", point(130, 5000, 9000)), ("Prune", point(700, 0, 0))]), &[], |_| true, NOON, 0).unwrap();
        assert_eq!(amounts(&v), [(1, 30)]);
    }
    #[test]
    fn la_banque_partagee_change_de_main_sans_perte() {
        let (mut f, _d) = open();
        f.record(TODAY - 1, &points(&[("Kiwi-Bleu", point(100, 0, 9000))])).unwrap();
        let v = f.view(&points(&[("Kiwi-Bleu", point(100, 0, 0)), ("Mangue", point(50, 0, 8800))]), &[], |_| true, NOON, 0).unwrap();
        assert_eq!((v.total, amounts(&v)), (8950, vec![(1, -200)]));
        // Une mise en vente déplace de la valeur, elle n'en perd pas.
        let sold = Point { sale: Some(500), ..point(90, 0, 8500) };
        assert_eq!(amounts(&f.view(&points(&[("Kiwi-Bleu", sold)]), &[], |_| true, NOON, 0).unwrap()), [(1, -10)]);
    }
    #[test]
    fn l_argent_qui_change_seulement_de_place_n_est_ni_gagne_ni_perdu() {
        let (mut f, _d) = open();
        // En vente, vendu, retiré en partie, puis en entier.
        let steps = [(5000, 0, 100), (0, 5000, 100), (0, 2000, 3100), (0, 0, 5100)].map(|(sale, vault, kamas)| Point { sale: Some(sale), vault, ..point(kamas, 50, 0) });
        for (day, step) in (TODAY - 3..).zip(&steps[..3]) {
            f.record(day, &points(&[("Kiwi-Bleu", *step)])).unwrap();
        }
        for (day, step) in (TODAY - 3..).zip(&steps[1..]) {
            assert_eq!(f.gain(&points(&[("Kiwi-Bleu", *step)]), &[], day, TODAY).amount, 0);
        }
        let v = f.view(&points(&[("Kiwi-Bleu", steps[3])]), &[], |_| true, NOON, 0).unwrap();
        assert_eq!(v.curve.iter().map(|d| d.total).collect::<Vec<_>>(), [5150; 4]);
        // Son stock n'est plus connu, sa vente l'était.
        let sold = Point { kamas: Some(100), vault: 5000, ..Point::default() };
        assert_eq!(f.gain(&points(&[("Kiwi-Bleu", sold)]), &[], TODAY - 3, TODAY).amount, 0);
        // Un personnage vu pour la première fois n'a rien gagné.
        assert_eq!(f.gain(&points(&[("Prune", sold)]), &[], TODAY - 1, TODAY).amount, 0);
    }
    /// Kamas sortis ce jour-là, et revenus un autre jour. Dix rangs par jour, et le relevé au cinquième.
    fn out(day: i64, amount: u64, until: Option<i64>, banked: Option<bool>) -> Out {
        Out { name: "Kiwi-Bleu".into(), at: day * DAY, n: day * 10, amount, until: until.map(|day| day * 10), banked }
    }
    fn note(f: &mut Fortune, day: i64, kamas: u64) {
        f.record(day, &points(&[("Kiwi-Bleu", Point { n: day * 10 + 5, ..point(kamas, 0, 0) })])).unwrap();
    }
    fn look(f: &Fortune, outs: &[Out], kamas: u64) -> (u64, u64, Vec<(i64, i64)>, Vec<u64>) {
        let [kept, unsure] = lying(outs, "Kiwi-Bleu", i64::MAX - 1);
        let v = f.view(&points(&[("Kiwi-Bleu", Point { kept, unsure, ..point(kamas, 0, 0) })]), outs, |_| true, NOON, 0).unwrap();
        (v.vault, v.unsure, amounts(&v), v.curve.iter().map(|d| d.total).collect())
    }
    #[test]
    fn un_depot_en_banque_n_est_ni_une_perte_ni_un_gain() {
        let (mut f, dir) = open();
        note(&mut f, TODAY - 8, 6000);
        note(&mut f, TODAY - 1, 1000);
        let f = Fortune::open(dir.path()).0;
        // Le joueur n'a encore rien dit : hors du total, mais ni gagné ni perdu.
        assert_eq!(look(&f, &[out(TODAY - 1, 5000, None, None)], 1010), (0, 5000, vec![(1, 10), (8, 10)], vec![6000, 1000, 1010]));
        assert_eq!(look(&f, &[out(TODAY - 1, 5000, None, Some(true))], 1010), (5000, 0, vec![(1, 10), (8, 10)], vec![6000, 6000, 6010]), "en banque, hier aussi");
        assert_eq!(look(&f, &[out(TODAY - 1, 5000, None, Some(false))], 1010), (0, 0, vec![(1, 10), (8, -4990)], vec![6000, 1000, 1010]), "dépensés, le jour où ils sont partis");
        assert_eq!(look(&f, &[out(TODAY - 1, 5000, Some(TODAY), Some(true))], 6010), (0, 0, vec![(1, 10), (8, 10)], vec![6000, 6000, 6010]), "revenus tout seuls");
    }
    #[test]
    fn un_vieux_depot_revenu_ne_change_plus_avec_une_autre_reponse() {
        let (mut f, _d) = open();
        note(&mut f, TODAY - 8, 1000);
        note(&mut f, TODAY - 1, 6000);
        let old = out(TODAY - 8, 5000, Some(TODAY - 2), Some(true));
        assert_eq!(look(&f, &[old.clone(), out(TODAY, 300, None, None)], 5700).2, [(1, 0), (8, 0)]);
        assert_eq!(look(&f, &[old, out(TODAY, 300, None, Some(false))], 5700), (0, 0, vec![(1, -300), (8, -300)], vec![6000, 6000, 5700]), "« Non » pour les 300 du jour");
    }
    #[test]
    fn un_releve_identique_garde_son_dernier_rang() {
        let (mut f, dir) = open();
        note(&mut f, TODAY - 1, 1000);
        let path = dir.path().join("fortune.json");
        std::fs::remove_file(&path).unwrap();
        // Un autre personnage, ailleurs, a bougé depuis.
        f.record(TODAY - 1, &points(&[("Kiwi-Bleu", Point { n: TODAY * 10, ..point(1000, 0, 0) })])).unwrap();
        assert_eq!(f.list["Kiwi-Bleu"][&(TODAY - 1)].n, TODAY * 10);
        assert!(!path.exists(), "rien de neuf, rien à réécrire");
    }

    /// Les trois ensemble, comme dans l'appli.
    struct Evening {
        purse: Purse,
        vault: Vault,
        fortune: Fortune,
        homes: BTreeMap<String, u16>,
        dir: tempfile::TempDir,
    }
    impl Evening {
        fn new(homes: &[(&str, u16)], now: i64) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let homes = homes.iter().map(|(name, world)| (name.to_string(), *world)).collect();
            let vault = Vault::open(dir.path(), now, 0).0;
            Self { purse: Purse::open(dir.path(), now, 0), vault, fortune: Fortune::open(dir.path()).0, homes, dir }
        }
        fn reopen(&mut self, now: i64) {
            self.purse = Purse::open(self.dir.path(), now, 0);
            self.vault = Vault::open(self.dir.path(), now, self.purse.top()).0;
            self.fortune = Fortune::open(self.dir.path()).0;
        }
        fn points(&mut self, now: i64) -> (Points, Banks) {
            self.purse.reach(self.vault.rank());
            let moves = self.purse.moves(self.vault.since());
            let banks = self.vault.follow(Heard { trades: &[], moves: &moves, homes: &self.homes }, now).unwrap();
            let make = |(name, held): (String, crate::purse::Held)| {
                let Bank { sales, kept, unsure } = banks.by.get(&name).copied().unwrap_or_default();
                let first = held.new_on(day(now, 0), 0);
                (name, Point { first, vault: sales, kept, unsure, n: self.purse.top(), ..point(held.last, 0, 0) })
            };
            (self.purse.amounts().into_iter().map(make).collect(), banks)
        }
        fn kamas(&mut self, name: &str, kamas: u64, at: i64) {
            self.purse.record(name, kamas, at).unwrap();
        }
        /// Un relevé, comme chaque minute, et les réponses du joueur.
        fn note(&mut self, now: i64) {
            let (points, banks) = self.points(now);
            self.fortune.record(day(now, 0), &points).unwrap();
            for ask in banks.asks {
                self.vault.settle(ask.n, Some(true)).unwrap();
            }
        }
        fn view(&mut self, now: i64) -> (Vec<u64>, i64) {
            let (points, banks) = self.points(now);
            let v = self.fortune.view(&points, &banks.outs, |_| true, now, 0).unwrap();
            (v.curve.iter().map(|d| d.total / 1000).collect(), v.gains[0].amount)
        }
    }
    #[test]
    fn un_depot_repris_par_un_autre_personnage_du_compte() {
        for homes in [&[][..], &[("Kiwi-Bleu", 295), ("Prune", 295)], &[("Kiwi-Bleu", 295)]] {
            let mut e = Evening::new(homes, NOON - DAY);
            e.kamas("Kiwi-Bleu", 6_000_000, NOON - DAY);
            e.kamas("Prune", 1_000_000, NOON - DAY);
            e.note(NOON - DAY + 60);
            e.kamas("Kiwi-Bleu", 1_000_000, NOON + 5);
            e.note(NOON + 60);
            e.note(NOON + 200);
            e.kamas("Prune", 6_000_000, NOON + 1000);
            e.note(NOON + 1020);
            e.note(NOON + 1200);
            assert_eq!(e.view(NOON + 1300), (vec![7000, 7000], 0), "le soir, {homes:?}");
            for later in [NOON + DAY, NOON + DAY + 60] {
                assert_eq!(e.view(later), (vec![7000, 7000, 7000], 0), "le lendemain, {homes:?}");
                e.reopen(later);
            }
        }
    }
    #[test]
    fn une_horloge_corrigee_ne_fausse_pas_le_lendemain() {
        let mut e = Evening::new(&[], NOON - DAY);
        e.kamas("Kiwi-Bleu", 6_000_000, NOON - DAY);
        e.note(NOON - DAY + 60);
        // En avance d'une heure, puis remise à l'heure.
        e.kamas("Kiwi-Bleu", 6_000_001, NOON + 3600);
        e.note(NOON + 3660);
        e.kamas("Kiwi-Bleu", 1_000_001, NOON + 100);
        for at in [160, 300, 440, 580] {
            e.note(NOON + at);
        }
        assert_eq!(e.view(NOON + DAY), (vec![6000, 6000, 6000], 0));
    }
    #[test]
    fn un_personnage_connu_qui_rejoint_le_marche_n_a_pas_tout_gagne_hier() {
        let mut e = Evening::new(&[], NOON - 9 * DAY);
        for d in (1..9).rev() {
            e.kamas("Kiwi-Bleu", 5_000_000, NOON - d * DAY);
            e.kamas("Mangue", 60_000_000 - d as u64 * 1_000_000, NOON - d * DAY + 5);
            // Il jouait sur un autre serveur.
            let mut points = e.points(NOON - d * DAY + 60).0;
            points.remove("Mangue");
            e.fortune.record(TODAY - d, &points).unwrap();
        }
        assert_eq!(e.view(NOON).1, 0);
    }
    #[test]
    fn des_kamas_donnes_a_un_nouveau_personnage_ne_sont_pas_perdus() {
        let (mut f, dir) = open();
        f.record(TODAY - 2, &points(&[("Kiwi-Bleu", point(9000, 0, 0))])).unwrap();
        let mule = |kamas| Point { first: Some(10), ..point(kamas, 0, 0) };
        let now = points(&[("Kiwi-Bleu", point(4000, 0, 0)), ("Mangue", mule(5010))]);
        assert_eq!(f.gain(&now, &[], TODAY - 2, TODAY).amount, 0, "le jour même");
        f.record(TODAY - 1, &now).unwrap();
        f.record(TODAY, &points(&[("Kiwi-Bleu", point(4000, 0, 0)), ("Mangue", mule(5030))])).unwrap();
        let f = Fortune::open(dir.path()).0;
        assert_eq!(f.list["Mangue"].values().map(|p| p.first).collect::<Vec<_>>(), [Some(10), None], "noté une fois");
        // Plus tard, son premier montant n'est plus connu que par la courbe.
        let now = points(&[("Kiwi-Bleu", point(4000, 0, 0)), ("Mangue", Point { first: Some(777), ..point(5030, 0, 0) })]);
        assert_eq!([TODAY - 1, TODAY - 2].map(|day| f.gain(&now, &[], day, TODAY).amount), [20, 20]);
    }
    #[test]
    fn un_autre_serveur_a_sa_propre_courbe() {
        let (mut f, _d) = open();
        f.record(TODAY - 2, &points(&[("Kiwi-Bleu", point(100, 0, 0))])).unwrap();
        f.record(TODAY - 1, &points(&[("Prune", point(9, 0, 0))])).unwrap();
        let v = f.view(&points(&[("Kiwi-Bleu", point(120, 0, 0))]), &[], |n| n == "Kiwi-Bleu", NOON, 0).unwrap();
        assert_eq!((v.curve.len(), amounts(&v)), (2, vec![(2, 20)]));
    }
}
