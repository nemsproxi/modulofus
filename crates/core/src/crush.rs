//! Brisage : ce que rapportent les runes d'un objet, et quand ça vaut le coup.
//!
//! Formule des joueurs, vérifiée par d'autres projets sur près de mille brisages : chaque ligne pèse
//! 3 × poids × valeur × niveau / 200 + 1. Ce poids, multiplié par le coefficient, donne le nombre de runes.
//! Avec un focus, la ligne choisie garde son poids et reçoit la moitié de celui des autres.

use crate::catalog::ItemId;
use crate::files;
use crate::workshop::{ItemView, Workshop};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

const SHOWN: usize = 60;

#[derive(Deserialize)]
struct Raw {
    runes: Vec<(u32, String, f64, Vec<u32>)>,
    items: HashMap<ItemId, Vec<u32>>,
}

/// Runes d'une caractéristique, de la plus petite à la plus grande.
struct Kind {
    name: String,
    /// Poids d'un point.
    unit: f64,
    /// Points donnés par la rune, et son numéro.
    sizes: Vec<(u32, ItemId)>,
}

/// Coefficient d'un objet, en pour cent, au dernier brisage.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Coef {
    pub value: f64,
    pub at: i64,
}

/// Exemplaire possédé, avec ses vrais jets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Own {
    pub uid: u64,
    pub item: ItemId,
    pub effects: Vec<(u32, u32)>,
    /// Porté par le personnage.
    #[serde(default)]
    pub worn: bool,
}

/// Ce que porte un personnage.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Outfit {
    pub account: String,
    /// Quand elle a été reçue.
    pub at: i64,
    /// Niveau du meilleur objet : le personnage a au moins celui-là.
    pub level: u16,
    pub items: Vec<ItemId>,
    /// Total de chaque caractéristique.
    pub effects: BTreeMap<u32, u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CrushLine {
    /// Caractéristique, « Force ».
    pub name: String,
    pub rune: String,
    /// Runes obtenues en moyenne, sans focus puis en la choisissant.
    pub quantity: f64,
    pub focused: f64,
    /// Kamas après taxe, en choisissant cette ligne. `None` : prix inconnu.
    pub value: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Crushed {
    pub item: ItemView,
    pub coef: Option<Coef>,
    /// Coefficient utilisé : le dernier connu, ou 100 %.
    pub used: f64,
    pub lines: Vec<CrushLine>,
    /// Kamas après taxe sans focus.
    pub plain: u64,
    /// Meilleur choix : nom de la caractéristique, ou `None` s'il vaut mieux ne rien choisir.
    pub focus: Option<String>,
    pub best: u64,
    /// Ce que coûte l'objet, ou ce qu'on perd à ne pas le vendre.
    pub cost: Option<u64>,
    /// Gain au coefficient connu.
    pub profit: Option<i64>,
    /// Coefficient à partir duquel briser rapporte.
    pub break_even: Option<f64>,
    /// Runes dont le prix est inconnu.
    pub missing: usize,
}

/// Trois petites runes en font une plus grande.
#[derive(Clone, Debug, Serialize)]
pub struct Fusion {
    pub from: String,
    pub to: String,
    /// Prix des trois petites, et vente de la grande après taxe.
    pub cost: u64,
    pub value: u64,
    pub gain: i64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    coefs: BTreeMap<ItemId, Coef>,
    /// Équipements de chaque personnage.
    gear: BTreeMap<String, Vec<Own>>,
    /// Ce que porte chaque personnage, même ce qui ne se brise pas.
    #[serde(default, rename = "tenues")]
    worn: BTreeMap<String, (i64, Vec<Own>)>,
}

pub struct Crusher {
    kinds: BTreeMap<u32, Kind>,
    items: HashMap<ItemId, Vec<(u32, u32, u32)>>,
    saved: Saved,
    path: PathBuf,
}

fn weight(unit: f64, value: f64, level: u16) -> f64 {
    ((3.0 * unit * value * f64::from(level) / 200.0 + 1.0) * 100.0).round() / 100.0
}

/// Gains sûrs du plus grand au plus petit, puis coefficients inconnus, puis pertes sûres.
fn order(gain: Option<i64>) -> (u8, i64) {
    match gain {
        Some(g) if g > 0 => (0, -g),
        None => (1, 0),
        Some(g) => (2, -g),
    }
}

impl Crusher {
    pub fn open(dir: &Path) -> Self {
        let raw: Raw = serde_json::from_str(include_str!("../data/brisage.json")).expect("données de brisage fournies");
        let sizes = |list: &[u32]| list.as_chunks::<2>().0.iter().map(|&[points, id]| (points, id)).collect();
        let kinds = raw.runes.into_iter().map(|(effect, name, unit, list)| (effect, Kind { name, unit, sizes: sizes(&list) })).collect();
        let items = raw.items.into_iter().map(|(id, l)| (id, l.as_chunks::<3>().0.iter().map(|&[e, a, b]| (e, a, b)).collect())).collect();
        let path = dir.join("brisage.json");
        // Abîmé ou absent : tout se remplit de nouveau en jouant.
        let saved = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { kinds, items, saved, path }
    }

    fn save(&self) -> Result<(), String> {
        files::save(&self.path, &self.saved).map_err(|e| format!("Brisage non enregistré : {e}"))
    }

    pub fn breakable(&self, item: ItemId) -> bool {
        self.items.contains_key(&item)
    }

    /// `None` : oublie le coefficient.
    pub fn set_coef(&mut self, item: ItemId, value: Option<f64>, at: i64) -> Result<(), String> {
        match value {
            Some(value) if value.is_finite() && (0.0..=100_000.0).contains(&value) => {
                self.saved.coefs.insert(item, Coef { value, at });
            }
            Some(_) => return Err("Coefficient impossible.".into()),
            None => {
                self.saved.coefs.remove(&item);
            }
        }
        self.save()
    }

    pub fn set_gear(&mut self, account: &str, gear: Vec<Own>) -> Result<(), String> {
        let gear: Vec<Own> = gear.into_iter().filter(|o| self.breakable(o.item)).collect();
        if !account.is_empty() {
            self.saved.gear.remove("");
        }
        if self.saved.gear.get(account) == Some(&gear) {
            return Ok(());
        }
        self.saved.gear.insert(account.into(), gear);
        self.save()
    }

    pub fn outfits(&self, shop: &Workshop) -> Vec<Outfit> {
        let outfit = |(account, (at, worn)): (&String, &(i64, Vec<Own>))| {
            let mut effects = BTreeMap::new();
            for (effect, value) in worn.iter().flat_map(|o| &o.effects) {
                *effects.entry(*effect).or_default() += u64::from(*value);
            }
            let level = worn.iter().filter_map(|o| shop.catalog.item(o.item)).map(|i| i.level).max().unwrap_or(1);
            Outfit { account: account.clone(), at: *at, level, items: worn.iter().map(|o| o.item).collect(), effects }
        };
        self.saved.worn.iter().map(outfit).collect()
    }

    /// Qualité d'un jet, d'après le poids de ses lignes : 1 pour un jet parfait, plus avec un exotique ou un over.
    pub fn quality(&self, item: ItemId, effects: &[(u32, u32)]) -> Option<f64> {
        let unit = |e: &u32| self.kinds.get(e).map_or(0.0, |k| k.unit);
        let perfect: f64 = self.items.get(&item)?.iter().map(|(e, a, b)| unit(e) * f64::from(*a.max(b))).sum();
        let real: f64 = effects.iter().map(|(e, v)| unit(e) * f64::from(*v)).sum();
        (perfect > 0.0).then(|| real / perfect)
    }

    /// Jets en clair, les plus lourds d'abord.
    pub fn describe(&self, effects: &[(u32, u32)]) -> Vec<String> {
        let mut list: Vec<(f64, String)> =
            effects.iter().filter_map(|(e, v)| self.kinds.get(e).map(|k| (k.unit * f64::from(*v), format!("{v} {}", k.name)))).collect();
        list.sort_by(|a, b| b.0.total_cmp(&a.0));
        list.into_iter().map(|(_, text)| text).collect()
    }

    /// Runes que donnerait cet exemplaire, si le coefficient de l'objet est connu.
    pub fn runes(&self, shop: &Workshop, item: ItemId, effects: &[(u32, u32)]) -> Option<u64> {
        self.saved.coefs.get(&item)?;
        let effects: Vec<(u32, f64)> = effects.iter().map(|(e, v)| (*e, f64::from(*v))).collect();
        self.judge(shop, item, &effects, None).map(|c| c.best)
    }

    /// Tenue d'un personnage. Une liste vide ne dit rien : elle n'efface pas la dernière connue.
    pub fn set_worn(&mut self, account: &str, gear: &[Own], at: i64) -> Result<(), String> {
        let worn: Vec<Own> = gear.iter().filter(|o| o.worn).cloned().collect();
        if worn.is_empty() {
            return Ok(());
        }
        if !account.is_empty() {
            self.saved.worn.remove("");
        }
        self.saved.worn.insert(account.into(), (at, worn));
        self.save()
    }

    /// Objet qui vient d'être brisé.
    pub fn forget(&mut self, uid: u64) -> Result<(), String> {
        self.saved.gear.values_mut().for_each(|g| g.retain(|o| o.uid != uid));
        self.save()
    }

    /// Prix de vente d'une rune, taxe déduite, d'après l'offre la moins chère à l'unité.
    fn price(&self, shop: &Workshop, rune: ItemId) -> Option<f64> {
        shop.cheapest(rune).map(|p| p * (1.0 - shop.prefs().tax.min(10_000) as f64 / 10_000.0))
    }

    /// Bilan d'un objet. `effects` : valeur de chaque ligne. `cost` : ce qu'il coûte ou se vendrait.
    fn judge(&self, shop: &Workshop, item: ItemId, effects: &[(u32, f64)], cost: Option<u64>) -> Option<Crushed> {
        let view = shop.view_id(item)?;
        let coef = self.saved.coefs.get(&item).copied();
        let used = coef.map_or(100.0, |c| c.value);
        let weights: Vec<(&Kind, f64)> =
            effects.iter().filter(|(_, v)| *v > 0.0).filter_map(|(e, v)| self.kinds.get(e).map(|k| (k, weight(k.unit, *v, view.level)))).collect();
        if weights.is_empty() {
            return None;
        }
        let all: f64 = weights.iter().map(|(_, w)| w).sum();
        let mut plain = 0.0;
        let mut missing = 0;
        // Valeurs au coefficient 100 % : tout est proportionnel.
        let mut best: (f64, Option<&str>) = (0.0, None);
        let mut lines = Vec::new();
        for (kind, w) in &weights {
            let (points, rune) = kind.sizes[0];
            let count = |w: f64| w / (kind.unit * f64::from(points));
            let price = self.price(shop, rune);
            missing += usize::from(price.is_none());
            let focused = w + (all - w) / 2.0;
            let value = price.map(|p| p * count(focused));
            plain += price.unwrap_or(0.0) * count(*w);
            if let Some(value) = value.filter(|v| *v > best.0) {
                best = (value, Some(&kind.name));
            }
            lines.push(CrushLine {
                name: kind.name.clone(),
                rune: shop.catalog.item(rune).map(|i| i.name.clone()).unwrap_or_default(),
                quantity: count(*w) * used / 100.0,
                focused: count(focused) * used / 100.0,
                value: value.map(|v| (v * used / 100.0) as u64),
            });
        }
        if plain >= best.0 {
            best = (plain, None);
        }
        let earned = (best.0 * used / 100.0) as u64;
        Some(Crushed {
            item: view,
            coef,
            used,
            lines,
            plain: (plain * used / 100.0) as u64,
            focus: best.1.map(String::from),
            best: earned,
            cost,
            profit: coef.and(cost).map(|c| earned as i64 - c as i64),
            break_even: cost.filter(|_| best.0 > 0.0).map(|c| c as f64 / best.0 * 100.0),
            missing,
        })
    }

    /// Un objet, avec des jets moyens, au moins cher entre le craft et l'achat.
    pub fn sheet(&self, shop: &Workshop, item: ItemId) -> Option<Crushed> {
        let effects: Vec<(u32, f64)> = self.items.get(&item)?.iter().map(|(e, a, b)| (*e, f64::from(a + b) / 2.0)).collect();
        self.judge(shop, item, &effects, shop.acquire(item))
    }

    /// Valeur des runes d'un objet neuf, si son coefficient est connu.
    pub fn worth(&self, shop: &Workshop, item: ItemId) -> Option<u64> {
        self.saved.coefs.get(&item)?;
        self.sheet(shop, item).map(|c| c.best)
    }

    /// Objets à fabriquer ou acheter pour les briser. D'abord ceux dont le coefficient est connu, puis ceux qui
    /// demandent le plus petit coefficient.
    pub fn ranking(&self, shop: &Workshop) -> Vec<Crushed> {
        let mut list: Vec<Crushed> = self.items.keys().filter_map(|i| self.sheet(shop, *i)).filter(|c| c.break_even.is_some()).collect();
        list.sort_by(|a, b| {
            let need = |c: &Crushed| c.break_even.unwrap_or(f64::MAX);
            order(a.profit).cmp(&order(b.profit)).then(need(a).total_cmp(&need(b))).then_with(|| a.item.name.cmp(&b.item.name))
        });
        list.truncate(SHOWN);
        list
    }

    /// Équipements possédés, avec leurs vrais jets, comparés à leur vente en HDV.
    pub fn owned(&self, shop: &Workshop) -> Vec<Crushed> {
        let judge = |o: &Own| {
            let effects: Vec<(u32, f64)> = o.effects.iter().map(|(e, v)| (*e, f64::from(*v))).collect();
            self.judge(shop, o.item, &effects, shop.resale(o.item))
        };
        // Les personnages d'un même compte partagent leur banque : un exemplaire ne compte qu'une fois, et pas du tout si l'un
        // d'eux le porte.
        let mut seen: HashSet<u64> = self.saved.worn.values().flat_map(|(_, worn)| worn.iter().map(|o| o.uid)).collect();
        let free = self.saved.gear.values().flatten().filter(|o| !o.worn);
        let mut list: Vec<Crushed> = free.filter(|o| seen.insert(o.uid)).filter_map(judge).collect();
        let gain = |c: &Crushed| c.best as i64 - c.cost.unwrap_or(0) as i64;
        let known = |c: &Crushed| order(c.coef.map(|_| gain(c)));
        list.sort_by(|a, b| known(a).cmp(&known(b)).then(gain(b).cmp(&gain(a))).then_with(|| a.item.name.cmp(&b.item.name)));
        list.truncate(SHOWN);
        list
    }

    pub fn fusions(&self, shop: &Workshop) -> Vec<Fusion> {
        let name = |id: ItemId| shop.catalog.item(id).map(|i| i.name.clone()).unwrap_or_default();
        let pairs = self.kinds.values().flat_map(|k| k.sizes.windows(2).map(|w| (w[0].1, w[1].1)));
        let mut list: Vec<Fusion> = pairs
            .filter_map(|(small, big)| {
                let (cost, value) = ((shop.cheapest(small)? * 3.0).ceil() as u64, self.price(shop, big)? as u64);
                Some(Fusion { from: name(small), to: name(big), cost, value, gain: value as i64 - cost as i64 })
            })
            .collect();
        list.sort_by_key(|f| std::cmp::Reverse(f.gain));
        list
    }

    /// Runes dont le prix est inconnu, les plus courantes d'abord : à ouvrir en HDV.
    pub fn unpriced(&self, shop: &Workshop) -> Vec<String> {
        let common = |effect: &u32| self.items.values().filter(|l| l.iter().any(|(e, _, _)| e == effect)).count();
        let mut list: Vec<(usize, String)> = self
            .kinds
            .iter()
            .filter(|(_, k)| shop.cheapest(k.sizes[0].1).is_none())
            .filter_map(|(e, k)| Some((common(e), shop.catalog.item(k.sizes[0].1)?.name.clone())))
            .collect();
        list.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        list.into_iter().map(|(_, name)| name).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bench {
        shop: Workshop,
        crusher: Crusher,
        _dir: tempfile::TempDir,
    }
    fn bench() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let mut shop = Workshop::open(dir.path()).0;
        shop.apply(crate::workshop::Change::Tax(200));
        Bench { shop, crusher: Crusher::open(dir.path()), _dir: dir }
    }
    impl Bench {
        fn id(&self, name: &str) -> ItemId {
            self.shop.catalog.named(name).unwrap_or_else(|| panic!("{name}")).id
        }
        fn price(&mut self, name: &str, lot: u32, price: u64) {
            let id = self.id(name);
            self.shop.set_price(id, lot, Some(price), 1000).unwrap();
        }
    }
    const FORCE: u32 = 118;
    const VITA: u32 = 125;

    #[test]
    fn poids_d_une_ligne() {
        // Niveau 200, 60 de force : 3 × 1 × 60 × 200 / 200 + 1.
        assert_eq!(weight(1.0, 60.0, 200), 181.0);
        assert_eq!(weight(0.2, 25.5, 80), 7.12);
    }
    #[test]
    fn donnees_du_jeu() {
        let b = bench();
        let ring = b.id("Anneau Ouroboulos");
        assert_eq!(b.crusher.items[&ring][..2], [(VITA, 21, 30), (FORCE, 21, 25)]);
        assert_eq!(b.crusher.kinds[&FORCE].sizes.iter().map(|s| s.0).collect::<Vec<_>>(), [1, 3, 10]);
        assert!(!b.crusher.breakable(b.id("Sable Fin")));
        for (effect, kind) in &b.crusher.kinds {
            assert!(kind.unit > 0.0 && !kind.name.is_empty() && !kind.name.contains(['#', '{']), "{effect} {}", kind.name);
            assert!(kind.sizes.iter().all(|(_, id)| b.shop.catalog.item(*id).is_some()));
        }
    }
    #[test]
    fn les_gains_surs_d_abord_et_les_pertes_a_la_fin() {
        let mut b = bench();
        let ids: Vec<ItemId> = b.crusher.items.keys().copied().collect();
        for rune in ["Rune Fo", "Rune Vi", "Rune Ine", "Rune Cha", "Rune Age", "Rune Sa"] {
            b.price(rune, 1, 100);
        }
        for id in &ids[..200] {
            b.shop.set_price(*id, 1, Some(50_000_000), 1000).unwrap();
            b.crusher.saved.coefs.insert(*id, Coef { value: 1.0, at: 0 });
        }
        for id in &ids[200..400] {
            b.shop.set_price(*id, 1, Some(5000), 1000).unwrap();
        }
        let list = b.crusher.ranking(&b.shop);
        assert!(list.iter().all(|c| c.profit.is_none_or(|p| p > 0)), "des pertes passent devant des objets à essayer");
        assert!(list.iter().any(|c| c.coef.is_none()));
        // Un gain connu passe avant ceux qui supposent 100 %.
        let ring = b.id("Anneau Ouroboulos");
        b.price("Anneau Ouroboulos", 1, 10);
        b.crusher.saved.coefs.insert(ring, Coef { value: 100.0, at: 0 });
        let gear = ids[200..400].iter().chain([&ring]).enumerate().map(|(i, id)| Own { uid: i as u64, item: *id, effects: vec![(FORCE, 90)], worn: false });
        b.crusher.set_gear("Kiwi", gear.collect()).unwrap();
        assert_eq!(b.crusher.owned(&b.shop)[0].item.id, ring);
    }
    #[test]
    fn banque_partagee_et_objets_portes() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        let own = |uid, worn| Own { uid, item: ring, effects: vec![(FORCE, 20)], worn };
        b.crusher.set_gear("Kiwi", vec![own(1, false), own(2, true)]).unwrap();
        b.crusher.set_gear("Prune", vec![own(1, false), own(3, false)]).unwrap();
        assert_eq!(b.crusher.owned(&b.shop).len(), 2, "le même exemplaire compte une fois, l'objet porté jamais");
    }
    #[test]
    fn un_objet_equipe_ensuite_n_est_plus_propose() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        let own = |uid, worn| Own { uid, item: ring, effects: vec![(FORCE, 20)], worn };
        // Kiwi l'a vu en banque, puis Prune le porte.
        b.crusher.set_gear("Kiwi", vec![own(1, false), own(2, false)]).unwrap();
        b.crusher.set_worn("Prune", &[own(1, true)], 5).unwrap();
        assert_eq!(b.crusher.owned(&b.shop).len(), 1);
    }
    #[test]
    fn tenue_portee() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        let own = |uid, item, effects: &[(u32, u32)], worn| Own { uid, item, effects: effects.to_vec(), worn };
        // Un trophée ne se brise pas, mais il compte.
        let gear = vec![own(1, ring, &[(FORCE, 20)], true), own(2, 13_829, &[(FORCE, 60), (115, 6)], true), own(3, ring, &[(FORCE, 25)], false)];
        b.crusher.set_worn("Kiwi", &gear, 50).unwrap();
        let o = &b.crusher.outfits(&b.shop)[0];
        assert_eq!((o.account.as_str(), o.items.len(), o.effects[&FORCE], o.effects[&115]), ("Kiwi", 2, 80, 6));
        assert!(o.level >= 80);
        // Un inventaire sans tenue, celui d'une banque par exemple, n'efface rien.
        b.crusher.set_worn("Kiwi", &[], 60).unwrap();
        assert_eq!(b.crusher.outfits(&b.shop).len(), 1);
    }
    #[test]
    fn focus_seuil_et_gain() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        b.price("Rune Fo", 100, 10_000);
        b.price("Rune Vi", 1, 10);
        b.price("Anneau Ouroboulos", 1, 5000);
        let s = b.crusher.sheet(&b.shop, ring).unwrap();
        // Force : 23 × 3 × 80 / 200 + 1 = 28,6. Avec la moitié du reste, seule la rune de force compte.
        let force = s.lines.iter().find(|l| l.name == "Force").unwrap();
        assert!((force.quantity - 28.6).abs() < 0.01 && force.focused > force.quantity, "{force:?}");
        assert_eq!(s.focus.as_deref(), Some("Force"));
        assert_eq!(s.best, (force.focused * 98.0) as u64, "100 kamas la rune, moins 2 % de taxe");
        assert_eq!((s.used, s.coef, s.profit, s.cost), (100.0, None, None, Some(5000)));
        let need = s.break_even.unwrap();
        assert_eq!(s.missing, s.lines.len() - 2);
        // Au coefficient du seuil, le gain est nul.
        b.crusher.set_coef(ring, Some(need), 5).unwrap();
        let s = b.crusher.sheet(&b.shop, ring).unwrap();
        assert!(s.profit.unwrap().abs() <= 1, "{:?}", s.profit);
        b.crusher.set_coef(ring, Some(need * 2.0), 6).unwrap();
        assert!((b.crusher.sheet(&b.shop, ring).unwrap().profit.unwrap() - 5000).abs() <= 1);
        assert_eq!(b.crusher.ranking(&b.shop)[0].item.id, ring);
        assert!(b.crusher.set_coef(ring, Some(f64::NAN), 6).is_err());
        b.crusher.set_coef(ring, None, 6).unwrap();
        assert!(b.crusher.sheet(&b.shop, ring).unwrap().coef.is_none());
    }
    #[test]
    fn mes_equipements_avec_leurs_vrais_jets() {
        let mut b = bench();
        let (ring, sand) = (b.id("Anneau Ouroboulos"), b.id("Sable Fin"));
        b.price("Rune Fo", 1, 100);
        b.price("Anneau Ouroboulos", 1, 1000);
        let own = |uid, item, force| Own { uid, item, effects: vec![(FORCE, force), (99_999, 5)], worn: false };
        b.crusher.set_gear("", vec![own(9, ring, 1)]).unwrap();
        b.crusher.set_gear("Kiwi", vec![own(1, ring, 21), own(2, ring, 25), own(3, sand, 9)]).unwrap();
        let list = b.crusher.owned(&b.shop);
        assert_eq!(list.len(), 2, "la ressource ne se brise pas, le compte inconnu est remplacé");
        assert_eq!((list[0].best, list[1].best), ((31.0 * 98.0) as u64, (26.2 * 98.0) as u64), "le meilleur jet d'abord");
        assert_eq!(list[0].cost, Some(980), "ce que donnerait sa vente");
        b.crusher.forget(2).unwrap();
        assert_eq!(b.crusher.owned(&b.shop).len(), 1);
    }
    #[test]
    fn fusion_et_prix_manquants() {
        let mut b = bench();
        b.price("Rune Fo", 10, 1000);
        b.price("Rune Pa Fo", 1, 500);
        let f = &b.crusher.fusions(&b.shop)[0];
        assert_eq!((f.from.as_str(), f.to.as_str(), f.cost, f.value, f.gain), ("Rune Fo", "Rune Pa Fo", 300, 490, 190));
        let unknown = b.crusher.unpriced(&b.shop);
        assert!(unknown[..3].contains(&"Rune Vi".to_string()) && !unknown.contains(&"Rune Fo".to_string()), "{:?}", &unknown[..3]);
    }
    #[test]
    fn retrouve_ses_coefficients() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        b.crusher.set_coef(ring, Some(52.91), 7).unwrap();
        assert_eq!(Crusher::open(b._dir.path()).saved.coefs[&ring], Coef { value: 52.91, at: 7 });
    }
}
