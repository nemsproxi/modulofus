//! Objets suivis, vus nettement sous leur prix habituel ou sous le prix choisi par le joueur. Un signal dit d'aller voir :
//! il ne fixe jamais un prix. Une offre déjà montrée ne fait plus signe.

use crate::catalog::ItemId;
use crate::files;
use crate::prices::{Offer, World, LOTS};
use crate::relist;
use crate::trades::Trade;
use crate::workshop::{ItemView, Workshop};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub(crate) const DAY: i64 = 86_400;
/// Une bonne affaire vue il y a plus longtemps est sans doute partie.
pub(crate) const FRESH: i64 = 3 * 3600;
/// « Nettement » : au plus cette part du prix habituel, en pour cent.
pub(crate) const CLEARLY: u64 = 75;
pub(crate) const MONTH: i64 = 30 * DAY;
/// Jours différents où le prix a été vu, pour parler d'habitude.
const DAYS: usize = 3;

#[derive(Clone, Debug, Serialize)]
pub struct Signal {
    pub item: ItemView,
    pub lot: u32,
    /// Prix du lot entier, comme `usual` et `goal`.
    pub price: u64,
    pub at: i64,
    /// Vu par un autre joueur.
    pub shared: bool,
    pub usual: Option<u64>,
    /// Prix choisi par le joueur.
    pub goal: Option<u64>,
    /// Pas encore montré au joueur.
    pub new: bool,
}

/// Le moins cher de chaque jour avant celui-ci, sur un mois. Un seul prix par jour : une soirée passée en HDV ne fait pas une
/// habitude.
pub(crate) fn days(shop: &Workshop, item: ItemId, lot: u32, before: i64) -> BTreeMap<i64, u64> {
    let today = before.div_euclid(DAY);
    let mut days: BTreeMap<i64, u64> = BTreeMap::new();
    for r in shop.history(item).iter().filter(|r| r.lot == lot && before - r.at < MONTH && r.at.div_euclid(DAY) < today) {
        if let Some(price) = r.price {
            days.entry(r.at.div_euclid(DAY)).and_modify(|p| *p = price.min(*p)).or_insert(price);
        }
    }
    days
}

/// Prix du milieu, s'il a été vu assez de jours pour parler d'habitude.
pub(crate) fn habit(days: &BTreeMap<i64, u64>) -> Option<u64> {
    let mut prices: Vec<u64> = days.values().copied().collect();
    prices.sort_unstable();
    (prices.len() >= DAYS).then(|| prices[(prices.len() - 1) / 2])
}

/// Prix habituel de ce lot : celui du moins cher, jour après jour. Sans assez de jours, le prix moyen du jeu.
fn usual(shop: &Workshop, item: ItemId, lot: u32, before: i64) -> Option<u64> {
    let seen = habit(&days(shop, item, lot, before));
    // Le prix moyen d'un équipement mélange tous les jets : le moins cher est presque toujours loin dessous.
    let gear = shop.catalog.item(item).is_some_and(|i| i.equipment);
    let average = shop.average(item).filter(|a| !gear && before - a.at < MONTH).map(|a| a.price.saturating_mul(u64::from(lot)));
    seen.into_iter().chain(average).min()
}

/// Prix à l'unité sous lequel cet objet fait signe tout seul, si son prix habituel est connu.
pub fn threshold(shop: &Workshop, item: ItemId, now: i64) -> Option<u64> {
    LOTS.iter().find_map(|&lot| Some((usual(shop, item, lot, now)?.saturating_mul(CLEARLY) / 100 / u64::from(lot)).max(1)))
}

pub(crate) fn cheaper(a: (u32, u64), b: (u32, u64)) -> bool {
    u128::from(a.1) * u128::from(b.0) < u128::from(b.1) * u128::from(a.0)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Told {
    /// Offres montrées : lot, prix, et quand elles ont été vues pour la dernière fois.
    offers: Vec<(u32, u64, i64)>,
    /// La moins chère montrée depuis que l'objet est bon marché.
    low: Option<(u32, u64)>,
}

pub struct Watch {
    told: BTreeMap<World, BTreeMap<ItemId, Told>>,
    path: PathBuf,
    writable: bool,
}

impl Watch {
    /// Abîmé, ce fichier ne coûte qu'un signal de trop : rien à dire au joueur.
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("guet.json");
        let loaded = files::load(&path, |t| serde_json::from_str(t).map_err(|e| e.to_string()));
        Self { told: loaded.value.unwrap_or_default(), path, writable: loaded.writable }
    }

    /// Objets suivis à saisir, la plus forte baisse d'abord. `trades` : journal du marché suivi, pour écarter ses propres
    /// lots. `shown` : le joueur a la liste sous les yeux.
    pub fn look(&mut self, shop: &Workshop, trades: &[Trade], shown: bool, now: i64) -> Vec<Signal> {
        let before = self.told.clone();
        let told = self.told.entry(shop.market()).or_default();
        told.retain(|item, _| shop.prefs().followed.contains(item));
        let mut list = Vec::new();
        for &id in &shop.prefs().followed {
            let Some(item) = shop.view_id(id) else { continue };
            let offers: Vec<Offer> = shop.offers(id).into_iter().filter(|o| now - o.at < FRESH && (!item.equipment || o.lot == 1) && !relist::mine(trades, id, o)).collect();
            let goal = |o: &Offer| shop.prefs().alerts.get(&id).map(|unit| unit.saturating_mul(u64::from(o.lot)));
            let limit = |o: &Offer| goal(o).or_else(|| Some(usual(shop, id, o.lot, o.at)?.saturating_mul(CLEARLY) / 100));
            let good = offers.iter().filter(|o| limit(o).is_some_and(|l| o.price <= l));
            let best = good.copied().reduce(|a, b| if cheaper((b.lot, b.price), (a.lot, a.price)) { b } else { a });
            let mut memory = told.remove(&id).unwrap_or_default();
            memory.offers.retain(|(_, _, at)| now - at < MONTH);
            if let Some(o) = best {
                let same = memory.offers.iter_mut().find(|(lot, price, _)| (*lot, *price) == (o.lot, o.price));
                // Un vendeur qui passe d'un kama sous l'autre ne refait pas signe : il faut une nouvelle baisse d'un dixième.
                let new = same.is_none() && memory.low.is_none_or(|(lot, price)| cheaper((o.lot, o.price.saturating_mul(10)), (lot, price.saturating_mul(9).saturating_add(1))));
                match same {
                    // Noté une fois par jour, pas à chaque passage.
                    Some(known) if o.at - known.2 > DAY => known.2 = o.at,
                    Some(_) => {}
                    None if shown => memory.offers.push((o.lot, o.price, o.at)),
                    None => {}
                }
                if shown && memory.low.is_none_or(|low| cheaper((o.lot, o.price), low)) {
                    memory.low = Some((o.lot, o.price));
                }
                list.push(Signal { item, lot: o.lot, price: o.price, at: o.at, shared: o.shared, usual: usual(shop, id, o.lot, o.at), goal: goal(&o), new });
            } else if !offers.is_empty() {
                // Revenu à un prix normal : la prochaine baisse sera une nouvelle.
                memory.low = None;
            }
            if memory != Told::default() {
                told.insert(id, memory);
            }
        }
        if self.told != before && self.writable {
            // Au pire, l'offre refera signe après un redémarrage.
            let _ = files::save(&self.path, &self.told);
        }
        let part = |s: &Signal| s.usual.or(s.goal).filter(|p| *p > 0).map_or(100, |p| s.price.saturating_mul(100) / p);
        list.sort_by(|a, b| part(a).cmp(&part(b)).then_with(|| a.item.name.cmp(&b.item.name)));
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trades::Trades;
    use crate::wire::{Listing, SALE_LASTS};
    use crate::workshop::Change;
    use std::collections::HashMap;

    const NOW: i64 = 1000 * DAY + 12 * 3600;

    struct Bench {
        shop: Workshop,
        watch: Watch,
        book: Trades,
        iron: ItemId,
        dir: tempfile::TempDir,
    }
    fn bench() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let mut shop = Workshop::open(dir.path()).0;
        let iron = shop.catalog.named("Fer").unwrap().id;
        shop.follow(iron, true);
        Bench { watch: Watch::open(dir.path()), book: Trades::open(dir.path()).0, iron, shop, dir }
    }
    impl Bench {
        fn see(&mut self, item: ItemId, lot: u32, price: u64, at: i64) {
            self.shop.exact(item, &BTreeMap::from([(lot, Some(price))]), None, at).unwrap();
        }
        /// Vu à ce prix pendant quatre jours.
        fn habit(&mut self, item: ItemId, lot: u32, price: u64) {
            (1..5).rev().for_each(|d| self.see(item, lot, price, NOW - d * DAY));
        }
        fn look(&mut self, shown: bool, now: i64) -> Vec<Signal> {
            self.watch.look(&self.shop, self.book.all(), shown, now)
        }
        /// Prix et nouveauté.
        fn brief(&mut self, shown: bool, now: i64) -> Vec<(u64, bool)> {
            self.look(shown, now).iter().map(|s| (s.price, s.new)).collect()
        }
    }

    #[test]
    fn nettement_sous_le_prix_habituel() {
        let mut b = bench();
        let iron = b.iron;
        b.see(iron, 100, 100, NOW - 60);
        assert!(b.look(false, NOW).is_empty(), "sans habitude, rien à comparer");
        b.habit(iron, 100, 4000);
        b.see(iron, 100, 3001, NOW - 50);
        assert!(b.look(false, NOW).is_empty(), "un quart de moins, pas avant");
        b.see(iron, 100, 3000, NOW - 40);
        let s = b.look(false, NOW);
        assert_eq!((s.len(), s[0].price, s[0].usual, s[0].goal, s[0].shared), (1, 3000, Some(4000), None, false));
        assert_eq!(threshold(&b.shop, iron, NOW), Some(30));
        assert!(b.look(false, NOW + FRESH).is_empty(), "sans doute vendu depuis");
        b.shop.follow(iron, false);
        assert!(b.look(false, NOW).is_empty(), "seulement les objets suivis");
    }
    #[test]
    fn une_offre_ne_fait_signe_qu_une_fois() {
        let mut b = bench();
        let iron = b.iron;
        b.habit(iron, 100, 4000);
        b.see(iron, 100, 2500, NOW);
        assert_eq!(b.brief(false, NOW), [(2500, true)]);
        assert_eq!(b.brief(true, NOW), [(2500, true)], "toujours nouvelle tant qu'elle n'a pas été montrée");
        assert_eq!(b.brief(false, NOW), [(2500, false)]);
        // Relue plus tard, même après un redémarrage.
        b.see(iron, 100, 2500, NOW + 3000);
        b.watch = Watch::open(b.dir.path());
        assert_eq!(b.brief(false, NOW + 3000), [(2500, false)]);
        // Un vendeur passe juste dessous, puis un vrai coup de baisse.
        b.see(iron, 100, 2499, NOW + 3100);
        assert_eq!(b.brief(false, NOW + 3100), [(2499, false)]);
        b.see(iron, 100, 2250, NOW + 3200);
        assert_eq!(b.brief(true, NOW + 3200), [(2250, true)]);
        // Prix normal, puis la même offre relue : toujours pas de second signal. Une autre, oui.
        b.see(iron, 100, 4000, NOW + 3300);
        assert!(b.look(false, NOW + 3300).is_empty());
        b.see(iron, 100, 2500, NOW + 3400);
        assert_eq!(b.brief(false, NOW + 3400), [(2500, false)]);
        b.see(iron, 100, 2400, NOW + 3500);
        assert_eq!(b.brief(false, NOW + 3500), [(2400, true)]);
    }
    #[test]
    fn le_prix_du_joueur_remplace_l_habitude() {
        let mut b = bench();
        let iron = b.iron;
        b.see(iron, 100, 3500, NOW);
        b.shop.apply(Change::Alert { item: iron, price: Some(35) });
        let s = b.look(false, NOW);
        assert_eq!((s[0].goal, s[0].usual), (Some(3500), None));
        b.habit(iron, 100, 9000);
        b.shop.apply(Change::Alert { item: iron, price: Some(34) });
        assert!(b.look(false, NOW).is_empty(), "il attend moins cher que ça");
        b.shop.apply(Change::Alert { item: iron, price: None });
        assert_eq!(b.look(false, NOW).len(), 1);
        b.shop.apply(Change::Alert { item: iron, price: Some(1) });
        b.shop.follow(iron, false);
        assert!(b.shop.prefs().alerts.is_empty());
    }
    #[test]
    fn un_prix_partage_fait_signe_mais_pas_ses_propres_lots() {
        let mut b = bench();
        let iron = b.iron;
        b.habit(iron, 100, 4000);
        let theirs = Offer { lot: 100, price: 2000, at: NOW - 60, shared: true };
        b.shop.set_shared(HashMap::from([(0, HashMap::from([((iron, 100), theirs)]))]));
        assert!(b.look(false, NOW)[0].shared);
        // Vu ensuite par ses propres personnages : la même offre.
        b.look(true, NOW);
        b.see(iron, 100, 2000, NOW + 10);
        assert_eq!(b.brief(false, NOW + 10), [(2000, false)]);
        b.see(iron, 100, 1500, NOW + 20);
        b.book.listed(&Listing { uid: 1, item: iron, quantity: 100, price: 1500, left: SALE_LASTS }, "Kiwi-Bleu|1", 200, NOW + 15).unwrap();
        assert!(b.look(false, NOW + 20).is_empty(), "c'est lui qui le vend");
    }
    #[test]
    fn le_prix_moyen_sert_pour_une_ressource_pas_pour_un_equipement() {
        let mut b = bench();
        let (iron, ring) = (b.iron, b.shop.catalog.named("Anneau Ouroboulos").unwrap().id);
        b.shop.follow(ring, true);
        for (item, lot, price) in [(iron, 10, 300), (ring, 1, 300)] {
            b.shop.exact(item, &BTreeMap::from([(lot, Some(price))]), Some(50), NOW).unwrap();
        }
        b.shop.exact(ring, &BTreeMap::new(), Some(40_000), NOW + 1).unwrap();
        let s = b.look(false, NOW + 1);
        assert_eq!((s.len(), s[0].item.id, s[0].usual), (1, iron, Some(500)));
        b.habit(ring, 1, 41_000);
        assert_eq!(b.look(false, NOW + 1)[0].item.id, ring, "la plus forte baisse d'abord");
    }
}
