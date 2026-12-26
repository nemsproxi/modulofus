//! Ventes en cours à revoir : passées derrière un autre vendeur, invendues depuis longtemps, ou bientôt rendues.

use crate::catalog::{ItemId, Recipe};
use crate::demand::SLOW;
use crate::prices::Offer;
use crate::sell::{standing, Key, Mine, Standing};
use crate::trades::{State, Trade};
use crate::workshop::{ItemView, Workshop};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const DAY: i64 = 86_400;
const SOON: i64 = 3 * DAY;
/// Jours avant le retour : aujourd'hui ou demain.
const TOMORROW: i64 = 1;
const SHOWN: usize = 30;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub item: ItemView,
    pub lot: u64,
    pub price: u64,
    /// Lots identiques.
    pub count: usize,
    /// Personnages qui les vendent.
    pub sellers: BTreeSet<String>,
    /// Autre vendeur moins cher, vu depuis que ce prix est en place.
    pub rival: Option<Offer>,
    /// En vente à ce prix depuis tant de jours, si c'est trop long.
    pub slow: Option<i64>,
    /// Jours avant le retour du lot. Négatif : il est sans doute déjà revenu.
    pub ends_in: Option<i64>,
    /// Parmi ces lots, ceux qui reviennent d'ici demain.
    #[serde(skip)]
    pub ending: usize,
    /// De combien il dépasse le prix moyen, en pour cent.
    pub above: Option<u64>,
    /// Prix à mettre, quand il est sûr.
    pub put: Option<u64>,
    /// Le moins cher est anormalement bas : mieux vaut attendre.
    pub too_low: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Review {
    /// Les plus grosses sommes d'abord.
    pub lines: Vec<Line>,
    pub more: usize,
    /// Objets en vente dont le prix n'a pas été revu depuis longtemps.
    pub unseen: usize,
}

/// Cette offre était celle du joueur.
pub fn mine(trades: &[Trade], item: ItemId, o: &Offer) -> bool {
    let same = |own: &&Trade| own.state != State::Bought && (own.item, own.quantity, own.price) == (item, u64::from(o.lot), o.price);
    trades.iter().filter(same).any(|own| own.at <= o.at && own.closed_at.is_none_or(|closed| closed >= o.at))
}

/// Un ingrédient de cette recette n'est vu qu'au prix d'un lot du joueur, nettement sous le prix moyen. Il ne s'achète pas à
/// lui-même, et le jeu ne dit pas ce que demande le vendeur suivant.
pub(crate) fn blind(shop: &Workshop, trades: &[Trade], recipe: &Recipe) -> bool {
    recipe.ingredients.iter().any(|(id, _)| {
        let Some(average) = shop.average(*id) else { return false };
        let low = |o: &Offer| o.price.saturating_mul(10) < average.price.saturating_mul(9 * u64::from(o.lot));
        shop.offers(*id).iter().any(|o| low(o) && mine(trades, *id, o))
    })
}

/// `trades` : journal du marché suivi. `floor` : jamais sous cette part du prix moyen, en pour cent.
pub fn review(shop: &Workshop, trades: &[Trade], floor: u64, now: i64) -> Review {
    let mut all = whole(shop, trades, floor, now);
    all.more = all.lines.len().saturating_sub(SHOWN);
    all.lines.truncate(SHOWN);
    all
}

/// Toutes les lignes.
pub fn whole(shop: &Workshop, trades: &[Trade], floor: u64, now: i64) -> Review {
    let old = shop.prefs().old_after * 3600;
    let mut groups: BTreeMap<(ItemId, u64, u64), Vec<&Trade>> = BTreeMap::new();
    for t in trades.iter().filter(|t| t.state == State::Listed) {
        groups.entry((t.item, t.quantity, t.price)).or_default().push(t);
    }
    let mut unseen = BTreeSet::new();
    let mut lines = Vec::new();
    for ((id, lot, price), group) in groups {
        let Some(item) = shop.view_id(id) else { continue };
        // Le plus ancien parle pour tous.
        let since = group.iter().map(|t| t.priced_at()).min().unwrap_or(now);
        let ends = || group.iter().filter_map(|t| t.ends).map(|ends| ends - now);
        let offer = shop.offers(id).into_iter().find(|o| u64::from(o.lot) == lot);
        if now - since > old && offer.is_none_or(|o| now - o.at > old) {
            unseen.insert(id);
        }
        // Même règle que pour le prix copié : passer devant ne doit pas coûter plus que l'écart.
        let waits = |lowest: u64| {
            let own = Mine { uid: 0, key: Key { item: id, lot: lot as u32, price }, since };
            matches!(standing(id, lot as u32, lowest, &[own], shop.prefs().tax, now), Some(Standing::Behind { wait: true, .. }))
        };
        let rival = offer.filter(|o| o.at > since && o.price < price && !mine(trades, id, o) && !waits(o.price));
        let slow = Some(now - since).filter(|age| *age >= SLOW).map(|age| age / DAY);
        let ends_in = ends().min().filter(|left| *left < SOON).map(|left| left.div_euclid(DAY));
        let ending = ends().filter(|left| left.div_euclid(DAY) <= TOMORROW).count();
        if rival.is_none() && slow.is_none() && ends_in.is_none() {
            continue;
        }
        let sellers = group.iter().filter_map(|t| t.place.split('|').next()).filter(|name| !name.is_empty()).map(String::from).collect();
        let average = shop.average(id).map(|a| a.price.saturating_mul(lot)).filter(|a| *a > 0);
        let above = average.filter(|a| price > *a).map(|a| (price - a).saturating_mul(100) / a).filter(|p| *p >= 10);
        // Un prix vu par un autre joueur, ou trop vieux, dit d'aller voir. Pas quoi mettre.
        let target = match rival {
            Some(o) => (!o.shared && now - o.at <= old).then(|| (o.price - 1).max(1)),
            None => average.filter(|_| slow.is_some() && above.is_some()),
        };
        let too_low = target.zip(average).is_some_and(|(put, a)| put < a.saturating_mul(floor).div_ceil(100));
        // Un équipement vaut ce que valent ses jets.
        let put = target.filter(|_| average.is_some() && !too_low && !item.equipment);
        lines.push(Line { item, lot, price, count: group.len(), sellers, rival, slow, ends_in, ending, above, put, too_low });
    }
    let worth = |l: &Line| l.price * l.count as u64;
    lines.sort_by(|a, b| worth(b).cmp(&worth(a)).then_with(|| a.item.name.cmp(&b.item.name)));
    Review { lines, more: 0, unseen: unseen.len() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::SALE_LASTS;
    use crate::trades::Trades;
    use crate::wire::Listing;
    use std::collections::HashMap;

    const NOW: i64 = 100 * DAY;

    struct Bench {
        shop: Workshop,
        book: Trades,
        iron: ItemId,
        _dir: tempfile::TempDir,
    }
    impl Bench {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let shop = Workshop::open(dir.path()).0;
            let iron = shop.catalog.named("Fer").unwrap().id;
            Self { iron, shop, book: Trades::open(dir.path()).0, _dir: dir }
        }
        /// Lot mis à ce prix il y a `age` secondes.
        fn sell(&mut self, uid: u64, item: ItemId, quantity: u64, price: u64, age: i64) {
            let at = NOW - age;
            self.book.listed(&Listing { uid, item, quantity, price, left: SALE_LASTS }, "Kiwi-Bleu|1", 200, at).unwrap();
        }
        fn see(&mut self, item: ItemId, lot: u32, price: u64, average: Option<u64>, age: i64) {
            self.shop.exact(item, &BTreeMap::from([(lot, Some(price))]), average, NOW - age).unwrap();
        }
        fn review(&self) -> Review {
            review(&self.shop, self.book.all(), 70, NOW)
        }
    }

    #[test]
    fn un_autre_vendeur_est_passe_devant() {
        let mut b = Bench::new();
        let iron = b.iron;
        b.sell(1, iron, 100, 5000, 2 * 3600);
        b.sell(2, iron, 100, 5000, 2 * 3600);
        b.see(iron, 100, 4800, Some(50), 3 * 3600);
        assert!(b.review().lines.is_empty(), "prix lu avant la mise en vente : il est déjà pris en compte");
        b.see(iron, 100, 4700, Some(50), 3600);
        let r = b.review();
        assert_eq!((r.lines.len(), r.lines[0].count, r.lines[0].put, r.lines[0].slow), (1, 2, Some(4699), None));
        assert_eq!(r.lines[0].sellers, BTreeSet::from(["Kiwi-Bleu".to_string()]));
        // Le moins cher est un autre de ses lots, ou l'était quand il a été vu.
        b.sell(3, iron, 100, 4700, 5400);
        assert!(b.review().lines.is_empty());
        b.book.sold("Kiwi-Bleu", iron, 100, 4700, NOW - 60).unwrap();
        assert!(b.review().lines.is_empty());
        b.see(iron, 100, 2000, Some(50), 30);
        let r = b.review();
        assert_eq!((r.lines[0].put, r.lines[0].too_low), (None, true), "sous 70 % du prix moyen");
    }
    #[test]
    fn des_centaines_de_lots_ne_noient_pas_la_fenetre() {
        let mut b = Bench::new();
        let iron = b.iron;
        (0..40).for_each(|i| b.sell(i, iron, 1, 1000 + i, 9 * DAY));
        assert_eq!((b.review().lines.len(), b.review().more), (SHOWN, 40 - SHOWN));
        assert_eq!(whole(&b.shop, b.book.all(), 70, NOW).lines.len(), 40);
    }
    #[test]
    fn un_ecart_plus_petit_que_la_taxe_attend() {
        let mut b = Bench::new();
        let iron = b.iron;
        b.sell(1, iron, 100, 5000, 3600);
        b.see(iron, 100, 4999, Some(50), 60);
        assert!(b.review().lines.is_empty(), "100 kamas de taxe pour en rattraper un");
        // Rien vendu en trois jours : attendre son tour ne marche pas.
        b.sell(2, iron, 10, 500, 3 * DAY);
        b.see(iron, 10, 499, Some(50), 60);
        assert_eq!(b.review().lines.iter().map(|l| (l.lot, l.put)).collect::<Vec<_>>(), [(10, Some(498))]);
    }
    #[test]
    fn un_prix_partage_ou_trop_vieux_ne_dit_pas_quoi_mettre() {
        let mut b = Bench::new();
        let iron = b.iron;
        b.sell(1, iron, 100, 5000, 5 * DAY);
        b.see(iron, 100, 4700, Some(50), 2 * DAY);
        let r = b.review();
        assert_eq!((r.lines[0].rival.map(|o| o.price), r.lines[0].put, r.unseen), (Some(4700), None, 1));
        b.shop.apply(crate::workshop::Change::OldAfter(100));
        assert_eq!((b.review().lines[0].put, b.review().unseen), (Some(4699), 0));
        let theirs = Offer { lot: 100, price: 4600, at: NOW - 60, shared: true };
        b.shop.set_shared(HashMap::from([(0, HashMap::from([((iron, 100), theirs)]))]));
        let r = b.review();
        assert_eq!((r.lines[0].rival, r.lines[0].put), (Some(theirs), None));
    }
    #[test]
    fn invendus_et_lots_bientot_rendus() {
        let mut b = Bench::new();
        let (iron, ring) = (b.iron, b.shop.catalog.named("Anneau Ouroboulos").unwrap().id);
        b.sell(1, iron, 10, 800, 9 * DAY);
        b.see(iron, 10, 800, Some(50), 3600);
        b.sell(2, ring, 1, 40_000, 26 * DAY);
        b.see(ring, 1, 30_000, Some(35_000), 3600);
        let r = b.review();
        let (gear, metal) = (&r.lines[0], &r.lines[1]);
        assert_eq!((metal.slow, metal.above, metal.put, metal.rival), (Some(9), Some(60), Some(500), None), "ramené au prix moyen");
        assert_eq!((gear.ends_in, gear.rival.is_some(), gear.put), (Some(2), true, None), "les jets décident");
        // Un changement de prix remet tout à zéro.
        b.book.repriced(1, 500, 200, NOW - 10).unwrap();
        assert_eq!(b.review().lines.len(), 1);
        b.sell(3, iron, 1, 60, 29 * DAY);
        assert_eq!(b.review().lines[1].ends_in, Some(-1));
        // Un seul des lots identiques revient demain.
        b.sell(4, iron, 100, 5000, 26 * DAY + 12 * 3600);
        (5..10).for_each(|uid| b.sell(uid, iron, 100, 5000, 3600));
        let r = b.review();
        assert_eq!((r.lines[1].count, r.lines[1].ends_in, r.lines[1].ending), (6, Some(1), 1));
    }
}
