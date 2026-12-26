//! Brisage : ce que rapportent les runes d'un objet, et quand ça vaut le coup.
//!
//! Formule des joueurs, vérifiée par d'autres projets sur près de mille brisages : chaque ligne pèse
//! 3 × poids × valeur × niveau / 200 + 1. Ce poids, multiplié par le coefficient, donne le nombre de runes.
//! Avec un focus, la ligne choisie garde son poids et reçoit la moitié de celui des autres.
//!
//! Le coefficient bouge en quelques heures : il baisse à chaque brisage, par n'importe quel joueur, et remonte quand
//! personne ne brise. La règle, partout la même :
//! - moins d'un jour : il compte tel quel, et sert à conseiller d'acheter, de fabriquer ou de briser ;
//! - d'un jour à une semaine : il ne conseille plus rien. Le module Brisage le compte encore, à 100 % au plus ;
//! - au-delà : comme s'il n'avait jamais été relevé.

use crate::catalog::ItemId;
use crate::fair::{Board, Fair, Rate};
use crate::prices::{World, MAX_PRICE};
use crate::files;
use crate::workshop::{ItemView, Workshop};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

const SHOWN: usize = 60;
const FRESH: i64 = 86_400;
const FORGOTTEN: i64 = 7 * 86_400;
const REWRITE: i64 = 600;
/// PA, PM, portée, invocations : au-delà de ce poids par point, un acheteur le cherche pour lui-même.
const BIG: f64 = 30.0;
/// Victimes, usure, date d'échange, noms, apparences : propres à un exemplaire, sans rapport avec ses jets.
const ASIDE: [u32; 10] = [720, 812, 983, 985, 987, 988, 990, 1151, 1152, 1176];
/// Lié au personnage ou au compte : il ne se vend pas.
const BOUND: [u32; 2] = [981, 982];

#[derive(Deserialize)]
struct Raw {
    runes: Vec<(u32, String, f64, Vec<u32>)>,
    items: HashMap<ItemId, Vec<u32>>,
    /// Effet qui retire, et poids d'un point.
    malus: Vec<(u32, f64)>,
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
    #[serde(deserialize_with = "files::moment")]
    pub at: i64,
}

/// Ce que vaut un coefficient, d'après son âge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Trust {
    Fresh,
    /// Relevé il y a plus d'un jour : compté à 100 % au plus.
    Old,
    /// Jamais relevé, ou il y a trop longtemps.
    Unknown,
}

impl Coef {
    fn trust(&self, now: i64) -> Trust {
        match now - self.at {
            age if age < FRESH => Trust::Fresh,
            age if age < FORGOTTEN => Trust::Old,
            _ => Trust::Unknown,
        }
    }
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
    /// Le dernier relevé, même trop vieux pour compter.
    pub coef: Option<Coef>,
    pub trust: Trust,
    /// Coefficient utilisé : le dernier relevé s'il compte encore, ou 100 %.
    pub used: f64,
    pub lines: Vec<CrushLine>,
    /// Kamas après taxe sans focus.
    pub plain: u64,
    /// Meilleur choix : nom de la caractéristique, ou `None` s'il vaut mieux ne rien choisir.
    pub focus: Option<String>,
    pub best: u64,
    /// Ce que coûte l'objet, ou ce qu'on perd à ne pas le vendre, jets compris.
    pub cost: Option<u64>,
    /// Gain au coefficient utilisé, s'il a été relevé.
    pub profit: Option<i64>,
    /// Coefficient à partir duquel briser rapporte.
    pub break_even: Option<f64>,
    /// Runes dont le prix est inconnu.
    pub missing: usize,
    /// Ce que valent ses jets, pour un exemplaire possédé.
    #[serde(skip)]
    pub fair: Option<Fair>,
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

/// Ce que valaient ces jets sur ce serveur. Le numéro d'un exemplaire change en passant par la banque, pas ses jets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Valued {
    world: World,
    item: ItemId,
    effects: Vec<(u32, u32)>,
    fair: Fair,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    coefs: BTreeMap<ItemId, Coef>,
    /// Serveur de jeu où chaque coefficient a été relevé, s'il est connu.
    #[serde(rename = "serveurs")]
    coef_worlds: BTreeMap<ItemId, World>,
    /// Équipements de chaque personnage.
    gear: BTreeMap<String, Vec<Own>>,
    /// Ce que porte chaque personnage, même ce qui ne se brise pas.
    #[serde(default, rename = "tenues")]
    worn: BTreeMap<String, (i64, Vec<Own>)>,
    /// Prix de ses jets, d'après les dernières annonces vues.
    #[serde(rename = "prix")]
    fairs: Vec<Valued>,
}

fn possible(coef: f64) -> bool {
    (0.0..=100_000.0).contains(&coef)
}

impl Saved {
    /// Un fichier abîmé peut contenir n'importe quel nombre.
    fn sane(mut self) -> Self {
        self.coefs.retain(|_, c| possible(c.value));
        self.fairs.retain(|v| v.fair.price.is_none_or(|p| p <= MAX_PRICE));
        self
    }
}

pub struct Crusher {
    kinds: BTreeMap<u32, Kind>,
    items: HashMap<ItemId, Vec<(u32, u32, u32)>>,
    malus: HashMap<u32, f64>,
    saved: Saved,
    path: PathBuf,
    writable: bool,
    /// Dernier enregistrement des prix des jets.
    written: i64,
    /// À afficher au lancement.
    pub warning: Option<String>,
}

fn weight(unit: f64, value: f64, level: u16) -> f64 {
    ((3.0 * unit * value * f64::from(level) / 200.0 + 1.0) * 100.0).round() / 100.0
}

/// Gains du plus grand au plus petit, ceux d'un vieux coefficient après, puis coefficients inconnus, puis pertes.
fn order(trust: Trust, gain: Option<i64>) -> (u8, i64) {
    match gain.filter(|_| trust != Trust::Unknown) {
        Some(g) if g > 0 => (u8::from(trust == Trust::Old), -g),
        None => (2, 0),
        Some(g) => (3, -g),
    }
}

impl Crusher {
    pub fn open(dir: &Path) -> Self {
        let raw: Raw = serde_json::from_str(include_str!("../data/brisage.json")).expect("données de brisage fournies");
        let sizes = |list: &[u32]| list.as_chunks::<2>().0.iter().map(|&[points, id]| (points, id)).collect();
        let kinds = raw.runes.into_iter().map(|(effect, name, unit, list)| (effect, Kind { name, unit, sizes: sizes(&list) })).collect();
        let items = raw.items.into_iter().map(|(id, l)| (id, l.as_chunks::<3>().0.iter().map(|&[e, a, b]| (e, a, b)).collect())).collect();
        let path = dir.join("brisage.json");
        // Des mois de coefficients : un fichier bloqué un instant par un antivirus ne doit pas les effacer.
        let loaded = files::load(&path, |t| serde_json::from_str(t).map_err(|_| "Le fichier du brisage est abîmé.".to_string()));
        Self { kinds, items, malus: raw.malus.into_iter().collect(), saved: loaded.value.map(Saved::sane).unwrap_or_default(), path, writable: loaded.writable, written: 0, warning: loaded.warning }
    }

    fn save(&self) -> Result<(), String> {
        if !self.writable {
            return Err("Brisage non enregistré : son fichier était inaccessible au lancement.".into());
        }
        files::save(&self.path, &self.saved).map_err(|e| format!("Brisage non enregistré : {e}"))
    }

    pub fn breakable(&self, item: ItemId) -> bool {
        self.items.contains_key(&item)
    }

    /// `None` : oublie le coefficient.
    pub fn set_coef(&mut self, item: ItemId, value: Option<f64>, at: i64) -> Result<(), String> {
        match value {
            Some(value) if possible(value) => {
                self.saved.coefs.insert(item, Coef { value, at });
            }
            Some(_) => return Err("Coefficient impossible.".into()),
            None => {
                self.saved.coefs.remove(&item);
            }
        }
        self.save()
    }

    /// Relevé sur ce serveur de jeu : il ne vaut pas ailleurs. Zéro : partout.
    pub fn set_coef_in(&mut self, world: World, item: ItemId, value: Option<f64>, at: i64) -> Result<(), String> {
        if world == 0 { self.saved.coef_worlds.remove(&item) } else { self.saved.coef_worlds.insert(item, world) };
        self.set_coef(item, value, at)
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

    /// Exemplaires portés par les personnages retenus par `here`.
    fn worn_by<'a>(&'a self, here: &'a dyn Fn(&str) -> bool) -> impl Iterator<Item = &'a Own> {
        self.saved.worn.iter().filter(|(name, _)| here(name)).flat_map(|(_, (_, gear))| gear)
    }
    pub fn worn<'a>(&'a self, here: &'a dyn Fn(&str) -> bool) -> impl Iterator<Item = ItemId> + 'a {
        self.worn_by(here).map(|o| o.item)
    }
    /// D'autres personnages que ceux-là ont aussi des équipements à briser.
    pub fn elsewhere(&self, here: &dyn Fn(&str) -> bool) -> bool {
        self.saved.gear.iter().any(|(name, gear)| !here(name) && gear.iter().any(|o| !o.worn))
    }

    /// Qualité d'un jet, d'après le poids de ses lignes : 1 pour un jet parfait, plus avec un exotique ou un over.
    pub fn quality(&self, item: ItemId, effects: &[(u32, u32)]) -> Option<f64> {
        let unit = |e: &u32| self.kinds.get(e).map_or(0.0, |k| k.unit);
        let perfect: f64 = self.items.get(&item)?.iter().map(|(e, a, b)| unit(e) * f64::from(*a.max(b))).sum();
        let real: f64 = effects.iter().map(|(e, v)| unit(e) * f64::from(*v)).sum();
        (perfect > 0.0).then(|| real / perfect)
    }

    /// Pour comparer deux exemplaires. `None` : ses jets ne se pèsent pas, comme un trophée, ou il est lié.
    pub fn rate(&self, item: ItemId, effects: &[(u32, u32)]) -> Option<Rate> {
        let unit = |e: u32| self.kinds.get(&e).map(|k| k.unit);
        let perfect: f64 = self.items.get(&item)?.iter().map(|(e, a, b)| unit(*e).unwrap_or(0.0) * f64::from(*a.max(b))).sum();
        if perfect <= 0.0 || effects.iter().any(|(e, _)| BOUND.contains(e)) {
            return None;
        }
        let mut rate = Rate { weight: 0.0, big: Vec::new(), special: Vec::new() };
        for (e, v) in effects {
            match (unit(*e), self.malus.get(e)) {
                (Some(unit), _) => {
                    rate.weight += unit * f64::from(*v);
                    if unit >= BIG && *v > 0 {
                        rate.big.push((*e, *v));
                    }
                }
                (None, Some(unit)) => rate.weight -= unit * f64::from(*v),
                (None, None) if ASIDE.contains(e) => {}
                (None, None) => rate.special.push((*e, *v)),
            }
        }
        rate.weight /= perfect;
        rate.special.sort_unstable();
        Some(rate)
    }

    /// Exemplaires de cet objet qu'a ce personnage, portés compris.
    pub fn copies(&self, name: &str, item: ItemId) -> Vec<&Own> {
        self.saved.gear.get(name).into_iter().flatten().filter(|o| o.item == item).collect()
    }

    /// Des annonces de cet objet viennent d'arriver : note ce que valent les jets de ceux que le joueur possède. `here` :
    /// personnages de ce serveur. Vrai si quelque chose a changé.
    pub fn note(&mut self, world: World, item: ItemId, board: &Board, here: &dyn Fn(&str) -> bool, now: i64) -> Result<bool, String> {
        let owned = self.saved.gear.iter().filter(|(name, _)| here(name)).flat_map(|(_, gear)| gear).filter(|o| o.item == item);
        let mut new: Vec<Valued> = Vec::new();
        for own in owned {
            if new.iter().any(|v| v.effects == own.effects) {
                continue;
            }
            let Some(rate) = self.rate(item, &own.effects) else { continue };
            new.push(Valued { world, item, effects: own.effects.clone(), fair: board.worth(&rate) });
        }
        let same = |v: &Valued| (v.world, v.item) == (world, item);
        let before: Vec<Valued> = self.saved.fairs.iter().filter(|v| same(v)).cloned().collect();
        if new.is_empty() && before.is_empty() {
            return Ok(false);
        }
        let alike = |(a, b): (&Valued, &Valued)| a.effects == b.effects && a.fair == Fair { at: a.fair.at, ..b.fair };
        let changed = before.len() != new.len() || !before.iter().zip(&new).all(alike);
        self.saved.fairs.retain(|v| !same(v) && now - v.fair.at < FORGOTTEN);
        self.saved.fairs.extend(new);
        // Le même objet s'ouvre souvent plusieurs fois de suite : le fichier n'attend pas une date à la minute près.
        if changed || now - self.written >= REWRITE {
            self.written = now;
            self.save()?;
        }
        Ok(changed)
    }

    /// Ce que valaient ces jets aux dernières annonces vues.
    pub fn fair(&self, world: World, item: ItemId, effects: &[(u32, u32)], now: i64) -> Option<Fair> {
        let known = self.saved.fairs.iter().find(|v| (v.world, v.item) == (world, item) && v.effects == effects);
        known.map(|v| v.fair).filter(|f| now - f.at < FORGOTTEN)
    }

    /// Exemplaires que ces personnages peuvent vendre. Ceux d'un même compte partagent leur banque : un exemplaire ne compte
    /// qu'une fois, et pas du tout si l'un d'eux le porte.
    fn free<'a>(&'a self, here: &'a dyn Fn(&str) -> bool) -> impl Iterator<Item = &'a Own> {
        let mut seen: HashSet<u64> = self.worn_by(here).map(|o| o.uid).collect();
        let all = self.saved.gear.iter().filter(|(name, _)| here(name)).flat_map(|(_, gear)| gear);
        all.filter(|o| !o.worn).filter(move |o| seen.insert(o.uid))
    }

    /// Prix des jets de chaque exemplaire à vendre, là où ses annonces ont été vues.
    pub fn valued(&self, world: World, here: &dyn Fn(&str) -> bool, now: i64) -> Vec<(ItemId, Fair)> {
        if self.saved.fairs.is_empty() {
            return Vec::new();
        }
        self.free(here).filter_map(|o| Some((o.item, self.fair(world, o.item, &o.effects, now)?))).collect()
    }

    /// Jets en clair, les plus lourds d'abord.
    pub fn describe(&self, effects: &[(u32, u32)]) -> Vec<String> {
        let mut list: Vec<(f64, String)> =
            effects.iter().filter_map(|(e, v)| self.kinds.get(e).map(|k| (k.unit * f64::from(*v), format!("{v} {}", k.name)))).collect();
        list.sort_by(|a, b| b.0.total_cmp(&a.0));
        list.into_iter().map(|(_, text)| text).collect()
    }

    /// Coefficient relevé sur le marché suivi.
    fn coef(&self, shop: &Workshop, item: ItemId) -> Option<Coef> {
        let world = self.saved.coef_worlds.get(&item).copied().unwrap_or(0);
        self.saved.coefs.get(&item).copied().filter(|_| world == 0 || shop.market() == 0 || world == shop.market())
    }

    /// Coefficient assez récent pour conseiller quelque chose.
    fn fresh(&self, shop: &Workshop, item: ItemId, now: i64) -> Option<Coef> {
        self.coef(shop, item).filter(|c| c.trust(now) == Trust::Fresh)
    }

    /// Valeur des runes de cet exemplaire, si le coefficient de l'objet est récent.
    pub fn runes(&self, shop: &Workshop, item: ItemId, effects: &[(u32, u32)], now: i64) -> Option<(u64, Coef)> {
        let coef = self.fresh(shop, item, now)?;
        let effects: Vec<(u32, f64)> = effects.iter().map(|(e, v)| (*e, f64::from(*v))).collect();
        self.judge(shop, item, &effects, None, now).map(|c| (c.best, coef))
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
    fn judge(&self, shop: &Workshop, item: ItemId, effects: &[(u32, f64)], cost: Option<u64>, now: i64) -> Option<Crushed> {
        let view = shop.view_id(item)?;
        let coef = self.coef(shop, item);
        let trust = coef.map_or(Trust::Unknown, |c| c.trust(now));
        let used = match trust {
            Trust::Fresh => coef.map_or(100.0, |c| c.value),
            Trust::Old => coef.map_or(100.0, |c| c.value.min(100.0)),
            Trust::Unknown => 100.0,
        };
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
            trust,
            used,
            lines,
            plain: (plain * used / 100.0) as u64,
            focus: best.1.map(String::from),
            best: earned,
            cost,
            profit: cost.filter(|_| trust != Trust::Unknown).map(|c| earned as i64 - c as i64),
            break_even: cost.filter(|_| best.0 > 0.0).map(|c| c as f64 / best.0 * 100.0),
            missing,
            fair: None,
        })
    }

    /// Un objet, avec des jets moyens, au moins cher entre le craft et l'achat.
    pub fn sheet(&self, shop: &Workshop, item: ItemId, now: i64) -> Option<Crushed> {
        let effects: Vec<(u32, f64)> = self.items.get(&item)?.iter().map(|(e, a, b)| (*e, f64::from(a + b) / 2.0)).collect();
        self.judge(shop, item, &effects, shop.acquire(item), now)
    }

    /// Valeur des runes d'un objet neuf, si son coefficient est récent.
    pub fn worth(&self, shop: &Workshop, item: ItemId, now: i64) -> Option<(u64, Coef)> {
        let coef = self.fresh(shop, item, now)?;
        self.sheet(shop, item, now).map(|c| (c.best, coef))
    }

    /// Bénéfice en le fabriquant pour le briser, compté comme dans les idées de craft.
    pub fn gain(&self, shop: &Workshop, item: ItemId, now: i64) -> Option<i64> {
        let (runes, _) = self.worth(shop, item, now)?;
        Some(runes as i64 - shop.found(item, now)?.craft? as i64)
    }

    /// Comme `worth`, sauf si le prix d'une de ses runes vient d'un autre joueur.
    pub fn sure(&self, shop: &Workshop, item: ItemId, now: i64) -> Option<(u64, Coef)> {
        let lent = |rune: ItemId| shop.offers(rune).iter().min_by_key(|o| o.price.saturating_mul(1000) / u64::from(o.lot.max(1))).is_some_and(|o| o.shared);
        let mut runes = self.items.get(&item)?.iter().filter_map(|(e, ..)| self.kinds.get(e)).map(|k| k.sizes[0].1);
        self.worth(shop, item, now).filter(|_| !runes.any(lent))
    }

    /// Objets à fabriquer ou acheter pour les briser. D'abord ceux dont le coefficient est connu, puis ceux qui
    /// demandent le plus petit coefficient.
    pub fn ranking(&self, shop: &Workshop, now: i64) -> Vec<Crushed> {
        let mut list: Vec<Crushed> = self.items.keys().filter_map(|i| self.sheet(shop, *i, now)).filter(|c| c.break_even.is_some()).collect();
        list.sort_by(|a, b| {
            let need = |c: &Crushed| c.break_even.unwrap_or(f64::MAX);
            order(a.trust, a.profit).cmp(&order(b.trust, b.profit)).then(need(a).total_cmp(&need(b))).then_with(|| a.item.name.cmp(&b.item.name))
        });
        list.truncate(SHOWN);
        list
    }

    /// Équipements des personnages retenus par `here`, avec leurs vrais jets, comparés à leur vente en HDV.
    pub fn owned(&self, shop: &Workshop, here: &dyn Fn(&str) -> bool, now: i64) -> Vec<Crushed> {
        let mut list = self.all_owned(shop, here, now);
        list.truncate(SHOWN);
        list
    }

    /// Comme `owned`, sans limite.
    pub fn all_owned(&self, shop: &Workshop, here: &dyn Fn(&str) -> bool, now: i64) -> Vec<Crushed> {
        let judge = |o: &Own| {
            let effects: Vec<(u32, f64)> = o.effects.iter().map(|(e, v)| (*e, f64::from(*v))).collect();
            let fair = self.fair(shop.market(), o.item, &o.effects, now);
            // Briser ne se défait pas : même un prix peu sûr compte contre.
            let sale = shop.resale(o.item).max(fair.and_then(|f| f.price).map(|p| shop.prefs().after_tax(p)));
            self.judge(shop, o.item, &effects, sale, now).map(|c| Crushed { fair, ..c })
        };
        let mut list: Vec<Crushed> = self.free(here).filter_map(judge).collect();
        let gain = |c: &Crushed| c.best as i64 - c.cost.unwrap_or(0) as i64;
        let known = |c: &Crushed| order(c.trust, Some(gain(c)));
        list.sort_by(|a, b| known(a).cmp(&known(b)).then(gain(b).cmp(&gain(a))).then_with(|| a.item.name.cmp(&b.item.name)));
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
        let list = b.crusher.ranking(&b.shop, 1000);
        assert!(list.iter().all(|c| c.profit.is_none_or(|p| p > 0)), "des pertes passent devant des objets à essayer");
        assert!(list.iter().any(|c| c.coef.is_none()));
        // Un gain connu passe avant ceux qui supposent 100 %.
        let ring = b.id("Anneau Ouroboulos");
        b.price("Anneau Ouroboulos", 1, 10);
        b.crusher.saved.coefs.insert(ring, Coef { value: 100.0, at: 0 });
        let gear = ids[200..400].iter().chain([&ring]).enumerate().map(|(i, id)| Own { uid: i as u64, item: *id, effects: vec![(FORCE, 90)], worn: false });
        b.crusher.set_gear("Kiwi", gear.collect()).unwrap();
        assert_eq!(b.crusher.owned(&b.shop, &|_| true, 1000)[0].item.id, ring);
    }
    #[test]
    fn banque_partagee_et_objets_portes() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        let own = |uid, worn| Own { uid, item: ring, effects: vec![(FORCE, 20)], worn };
        b.crusher.set_gear("Kiwi", vec![own(1, false), own(2, true)]).unwrap();
        b.crusher.set_gear("Prune", vec![own(1, false), own(3, false)]).unwrap();
        assert_eq!(b.crusher.owned(&b.shop, &|_| true, 1000).len(), 2, "le même exemplaire compte une fois, l'objet porté jamais");
    }
    #[test]
    fn les_objets_d_un_autre_serveur_ne_comptent_pas() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        let own = |uid, worn| Own { uid, item: ring, effects: vec![(FORCE, 20)], worn };
        b.crusher.set_gear("Kiwi", vec![own(1, false), own(2, false)]).unwrap();
        b.crusher.set_gear("Mangue", vec![own(3, false)]).unwrap();
        b.crusher.set_worn("Mangue", &[own(2, true)], 5).unwrap();
        let count = |here: &dyn Fn(&str) -> bool| (b.crusher.owned(&b.shop, here, 1000).len(), b.crusher.worn(here).count(), b.crusher.elsewhere(here));
        assert_eq!(count(&|name| name == "Kiwi"), (2, 0, true), "les numéros d'un autre serveur ne disent rien des siens");
        assert_eq!(count(&|_| true), (2, 1, false));
    }
    #[test]
    fn le_prix_de_ses_jets_est_garde_quelques_jours() {
        use crate::wire::Stall;
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        let own = |uid, force, worn| Own { uid, item: ring, effects: vec![(FORCE, force)], worn };
        b.crusher.set_gear("Kiwi", vec![own(1, 25, false), own(2, 1, false), own(4, 25, true)]).unwrap();
        b.crusher.set_gear("Mangue", vec![own(3, 25, false)]).unwrap();
        let kiwi: &dyn Fn(&str) -> bool = &|name| name == "Kiwi";
        let board = |b: &Bench, good: u64, at| {
            let stall = |price, force| Stall { price, effects: vec![(FORCE, force)] };
            Board::new(&b.crusher, ring, &[stall(10_000, 1), stall(11_000, 1), stall(good, 25), stall(good + 1, 25)], [], None, at)
        };
        let prices = |b: &Bench, world, who: &dyn Fn(&str) -> bool, now| {
            let mut list: Vec<_> = b.crusher.valued(world, who, now).into_iter().map(|(item, f)| (item, f.solid(), f.at)).collect();
            list.sort();
            list
        };
        let first = board(&b, 40_000, 1000);
        assert!(b.crusher.note(295, ring, &first, kiwi, 1000).unwrap());
        assert_eq!(prices(&b, 295, kiwi, 1100), [(ring, Some(9_999), 1000), (ring, Some(39_999), 1000)], "chacun le sien, sans celui qu'il porte");
        assert!(prices(&b, 1, kiwi, 1100).is_empty(), "un autre serveur");
        // Les mêmes annonces un peu plus tard : seule la date change.
        let same = board(&b, 40_000, 1200);
        assert!(!b.crusher.note(295, ring, &same, kiwi, 1200).unwrap());
        assert_eq!(prices(&b, 295, kiwi, 1200)[1], (ring, Some(39_999), 1200));
        let new = board(&b, 45_000, 1300);
        assert!(b.crusher.note(295, ring, &new, kiwi, 1300).unwrap());
        b.crusher = Crusher::open(b._dir.path());
        assert_eq!(prices(&b, 295, kiwi, 1300)[1], (ring, Some(44_999), 1300), "gardé d'une fois à l'autre");
        assert!(prices(&b, 295, kiwi, 1300 + FORGOTTEN).is_empty(), "trop vieux");
        // Il ne l'a plus : rien à garder.
        b.crusher.set_gear("Kiwi", vec![]).unwrap();
        assert!(b.crusher.note(295, ring, &new, kiwi, 1300).unwrap() && b.crusher.saved.fairs.is_empty());
    }
    #[test]
    fn un_objet_equipe_ensuite_n_est_plus_propose() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        let own = |uid, worn| Own { uid, item: ring, effects: vec![(FORCE, 20)], worn };
        // Kiwi l'a vu en banque, puis Prune le porte.
        b.crusher.set_gear("Kiwi", vec![own(1, false), own(2, false)]).unwrap();
        b.crusher.set_worn("Prune", &[own(1, true)], 5).unwrap();
        assert_eq!(b.crusher.owned(&b.shop, &|_| true, 1000).len(), 1);
    }
    #[test]
    fn tenue_portee() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        let own = |uid, worn| Own { uid, item: ring, effects: vec![(FORCE, 20)], worn };
        b.crusher.set_worn("Kiwi", &[own(1, true), own(3, false)], 50).unwrap();
        assert_eq!(b.crusher.saved.worn["Kiwi"].1.len(), 1);
        // Un inventaire sans tenue, celui d'une banque par exemple, n'efface rien.
        b.crusher.set_worn("Kiwi", &[], 60).unwrap();
        assert_eq!(b.crusher.saved.worn["Kiwi"].0, 50);
    }
    #[test]
    fn le_meme_gain_que_dans_les_idees() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        b.price("Rune Fo", 1, 100_000);
        b.price("Anneau Ouroboulos", 1, 50);
        let parts: Vec<ItemId> = b.shop.catalog.recipe(ring).unwrap().ingredients.iter().map(|(i, _)| *i).collect();
        for part in parts {
            b.shop.set_price(part, 1, Some(100), 1000).unwrap();
        }
        assert_eq!(b.crusher.gain(&b.shop, ring, 1000), None, "coefficient jamais relevé : rien de sûr à montrer");
        b.crusher.saved.coefs.insert(ring, Coef { value: 100.0, at: 1000 });
        let ideas = b.shop.ideas(&crate::workshop::IdeaFilter::default(), |i| b.crusher.worth(&b.shop, i, 1000), &crate::demand::Demands::read(&[], 1000), 1000);
        let idea = ideas.iter().find(|i| i.item.id == ring).unwrap();
        assert_eq!(idea.outlet, crate::workshop::Outlet::Crush);
        assert_eq!(b.crusher.gain(&b.shop, ring, 1000), Some(idea.profit));
    }
    #[test]
    fn focus_seuil_et_gain() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        b.price("Rune Fo", 100, 10_000);
        b.price("Rune Vi", 1, 10);
        b.price("Anneau Ouroboulos", 1, 5000);
        let s = b.crusher.sheet(&b.shop, ring, 1000).unwrap();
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
        let s = b.crusher.sheet(&b.shop, ring, 1000).unwrap();
        assert!(s.profit.unwrap().abs() <= 1, "{:?}", s.profit);
        b.crusher.set_coef(ring, Some(need * 2.0), 6).unwrap();
        assert!((b.crusher.sheet(&b.shop, ring, 1000).unwrap().profit.unwrap() - 5000).abs() <= 1);
        assert_eq!(b.crusher.ranking(&b.shop, 1000)[0].item.id, ring);
        assert!(b.crusher.set_coef(ring, Some(f64::NAN), 6).is_err());
        b.crusher.set_coef(ring, None, 6).unwrap();
        assert!(b.crusher.sheet(&b.shop, ring, 1000).unwrap().coef.is_none());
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
        let list = b.crusher.owned(&b.shop, &|_| true, 1000);
        assert_eq!(list.len(), 2, "la ressource ne se brise pas, le compte inconnu est remplacé");
        assert_eq!((list[0].best, list[1].best), ((31.0 * 98.0) as u64, (26.2 * 98.0) as u64), "le meilleur jet d'abord");
        assert_eq!(list[0].cost, Some(980), "ce que donnerait sa vente");
        b.crusher.forget(2).unwrap();
        assert_eq!(b.crusher.owned(&b.shop, &|_| true, 1000).len(), 1);
    }
    #[test]
    fn un_vieux_coefficient_ne_passe_pas_pour_un_frais() {
        let mut b = bench();
        let (ring, gelano) = (b.id("Anneau Ouroboulos"), b.id("Gelano"));
        b.price("Rune Fo", 1, 100);
        b.price("Anneau Ouroboulos", 1, 10);
        b.crusher.set_coef(ring, Some(400.0), 1000).unwrap();
        let hour = 3600;
        let get = |b: &Bench, hours: i64| b.crusher.sheet(&b.shop, ring, 1000 + hours * hour).unwrap();
        let fresh = get(&b, 23);
        assert_eq!((fresh.trust, fresh.used), (Trust::Fresh, 400.0));
        assert_eq!(b.crusher.worth(&b.shop, ring, 1000 + 23 * hour).map(|w| (w.0, w.1.at)), Some((fresh.best, 1000)));
        // Un jour : montré, compté avec prudence, mais il ne conseille plus rien.
        let old = get(&b, 24);
        assert_eq!((old.trust, old.used, old.coef.unwrap().value), (Trust::Old, 100.0, 400.0));
        assert!(old.best.abs_diff(fresh.best / 4) <= 1 && old.profit.is_some());
        assert!(b.crusher.worth(&b.shop, ring, 1000 + 24 * hour).is_none());
        assert!(b.crusher.runes(&b.shop, ring, &[(FORCE, 25)], 1000 + 24 * hour).is_none());
        // Une semaine : comme inconnu, mais le relevé reste visible.
        let gone = get(&b, 7 * 24);
        assert_eq!((gone.trust, gone.used, gone.profit, gone.coef.is_some()), (Trust::Unknown, 100.0, None, true));
        // Un petit coefficient ne remonte pas tout seul à 100 %.
        b.crusher.set_coef(ring, Some(30.0), 1000).unwrap();
        assert_eq!(get(&b, 48).used, 30.0);
        // Un petit gain sûr passe avant un gros gain d'il y a deux jours, qui passe avant un inconnu.
        let now = 1000 + 48 * hour;
        let own = |uid, item, force| Own { uid, item, effects: vec![(FORCE, force)], worn: false };
        b.price("Gelano", 1, 10);
        let hat = b.id("Cape Ouroboulos");
        b.crusher.set_gear("Kiwi", vec![own(1, ring, 90), own(2, gelano, 1), own(3, hat, 90)]).unwrap();
        b.crusher.set_coef(ring, Some(400.0), 1000).unwrap();
        b.crusher.set_coef(gelano, Some(100.0), now).unwrap();
        assert_eq!(b.crusher.owned(&b.shop, &|_| true, now).iter().map(|c| c.item.id).collect::<Vec<_>>(), [gelano, ring, hat]);
    }
    #[test]
    fn une_rune_au_prix_d_un_autre_ne_decide_pas() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        b.price("Rune Fo", 1, 100);
        b.crusher.set_coef(ring, Some(400.0), 1000).unwrap();
        assert!(b.crusher.sure(&b.shop, ring, 1000).is_some_and(|s| Some(s.0) == b.crusher.worth(&b.shop, ring, 1000).map(|w| w.0)));
        let theirs = |lot, price| crate::prices::Offer { lot, price, at: 90_000, shared: true };
        // Un lot plus cher que le sien ne sert pas au calcul.
        b.shop.set_shared([(0, [((b.id("Rune Fo"), 10), theirs(10, 1500))].into())].into());
        assert!(b.crusher.sure(&b.shop, ring, 1000).is_some());
        b.shop.set_shared([(0, [((b.id("Rune Vi"), 1), theirs(1, 900))].into())].into());
        assert!(b.crusher.worth(&b.shop, ring, 1000).is_some() && b.crusher.sure(&b.shop, ring, 1000).is_none());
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
    fn un_coefficient_ne_vaut_que_sur_son_serveur() {
        let mut b = bench();
        let ring = b.shop.catalog.named("Anneau Ouroboulos").unwrap().id;
        let rune = b.shop.catalog.named("Rune Fo").unwrap().id;
        b.shop.set_price(rune, 1, Some(1000), 100).unwrap();
        b.shop.from(295, true);
        b.crusher.set_coef_in(290, ring, Some(300.0), 100).unwrap();
        let known = |b: &Bench| (b.crusher.worth(&b.shop, ring, 100).is_some(), b.crusher.sheet(&b.shop, ring, 100).unwrap().coef.is_some());
        assert_eq!(known(&b), (false, false));
        b.shop.from(290, true);
        assert_eq!(known(&b), (true, true));
        // Même après un redémarrage.
        b.crusher = Crusher::open(b._dir.path());
        assert_eq!(known(&b), (true, true));
        b.shop.from(295, true);
        assert_eq!(known(&b), (false, false));
        b.crusher.set_coef_in(295, ring, Some(80.0), 100).unwrap();
        assert_eq!(known(&b), (true, true));
    }
    #[test]
    fn retrouve_ses_coefficients() {
        let mut b = bench();
        let ring = b.id("Anneau Ouroboulos");
        b.crusher.set_coef(ring, Some(52.91), 7).unwrap();
        assert_eq!(Crusher::open(b._dir.path()).saved.coefs[&ring], Coef { value: 52.91, at: 7 });
    }
}
