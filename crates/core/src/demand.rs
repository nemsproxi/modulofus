//! « Est-ce que ça se vend ? » D'après les ventes du joueur lui-même, par objet et par taille de lot. Aucun délai n'est
//! avancé sans assez de lots suivis du début à la fin.

use crate::catalog::ItemId;
use crate::trades::{State, Trade};
use crate::wire::SALE_LASTS;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

const DAY: i64 = 86_400;
/// Au-delà, le marché a changé.
const RECENT: i64 = 90 * DAY;
/// Un lot qui attend depuis tout ce temps, ou repris après, compte comme invendu.
pub const SLOW: i64 = 7 * DAY;
const QUICK: i64 = 2 * DAY;
/// Avec moins de lots, une vente ne dit rien de la suivante.
const ENOUGH: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    /// La moitié des lots part en deux jours.
    Quick,
    /// En une semaine.
    Steady,
    /// Plus lentement, ou pas du tout.
    Slow,
    /// Trop peu de lots pour le dire.
    Unsure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Demand {
    pub lot: u64,
    /// Lots vendus depuis trois mois.
    pub sold: usize,
    /// Lots revenus sans être vendus, ou repris après une semaine d'attente.
    pub unsold: usize,
    /// Lots en vente depuis une semaine ou plus.
    pub waiting: usize,
    /// Secondes en moins desquelles la moitié des lots est partie.
    pub half: Option<i64>,
    pub verdict: Verdict,
}

impl Demand {
    /// Ce qui se vend d'abord, puis ce qu'on ne sait pas, puis ce qui reste en vente.
    pub fn rank(this: Option<&Demand>) -> u8 {
        match this.map(|d| d.verdict) {
            Some(Verdict::Quick | Verdict::Steady) => 0,
            None | Some(Verdict::Unsure) => 1,
            Some(Verdict::Slow) => 2,
        }
    }

    fn known(&self) -> bool {
        self.verdict != Verdict::Unsure
    }
}

#[derive(Default)]
struct Tally {
    sold: usize,
    unsold: usize,
    waiting: usize,
    /// Durée des ventes suivies de la mise en vente au départ.
    times: Vec<i64>,
}

impl Tally {
    fn judge(mut self, lot: u64) -> Demand {
        let failed = self.unsold + self.waiting;
        let tries = self.times.len() + failed;
        self.times.sort_unstable();
        // Un invendu est plus lent que toutes les ventes : la moitié se lit dans l'ordre, invendus à la fin.
        let half = self.times.get(tries.saturating_sub(1) / 2).copied().filter(|_| tries >= ENOUGH);
        let verdict = match half {
            Some(t) if t <= QUICK => Verdict::Quick,
            Some(t) if t <= SLOW => Verdict::Steady,
            Some(_) => Verdict::Slow,
            // Beaucoup de ventes sans délai connu : les invendus seuls ne font pas la règle.
            None if tries >= ENOUGH && failed > self.sold => Verdict::Slow,
            None => Verdict::Unsure,
        };
        Demand { lot, sold: self.sold, unsold: self.unsold, waiting: self.waiting, half, verdict }
    }
}

/// Ce que disent les ventes de chaque objet, par taille de lot.
#[derive(Default)]
pub struct Demands(HashMap<ItemId, Vec<Demand>>);

impl Demands {
    /// `trades` : journal du marché suivi.
    pub fn read<'a>(trades: impl IntoIterator<Item = &'a Trade>, now: i64) -> Self {
        let mut all: BTreeMap<(ItemId, u64), Tally> = BTreeMap::new();
        for t in trades {
            let closed = t.closed_at.unwrap_or(now);
            let age = closed - t.at;
            if now - closed > RECENT {
                continue;
            }
            let tally = all.entry((t.item, t.quantity)).or_default();
            match t.state {
                State::Sold => {
                    tally.sold += 1;
                    // Sans mise en vente connue, ou disparu à une date inconnue : vendu, mais en combien de temps ?
                    if age > 0 && !t.guessed {
                        tally.times.push(age);
                    }
                }
                State::Withdrawn if age >= SLOW => tally.unsold += 1,
                // Après 28 jours sans nouvelles, il n'est sans doute plus en vente.
                State::Listed if age >= SLOW && t.priced_at() + SALE_LASTS > now => tally.waiting += 1,
                _ => {}
            }
        }
        let mut items: HashMap<ItemId, Vec<Demand>> = HashMap::new();
        for ((item, lot), tally) in all.into_iter().filter(|(_, t)| t.sold + t.unsold + t.waiting > 0) {
            items.entry(item).or_default().push(tally.judge(lot));
        }
        Self(items)
    }

    /// Taille de lot dont on sait le plus.
    pub fn item(&self, item: ItemId) -> Option<Demand> {
        self.0.get(&item)?.iter().copied().max_by_key(|d| (d.known(), d.sold + d.unsold + d.waiting))
    }

    /// Unités vendues depuis trois mois, tous lots réunis.
    pub fn units(&self, item: ItemId) -> u64 {
        self.0.get(&item).map_or(0, |list| list.iter().map(|d| d.lot * d.sold as u64).sum())
    }

    /// Cette taille de lot, ou à défaut celle dont on sait le plus.
    pub fn near(&self, item: ItemId, lot: u64) -> Option<Demand> {
        let exact = self.0.get(&item)?.iter().copied().find(|d| d.lot == lot && d.known());
        exact.or_else(|| self.item(item))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trades::{TradeChange, Trades};
    use crate::wire::Listing;

    const NOW: i64 = 1000 * DAY;
    const IRON: ItemId = 312;

    struct Bench {
        book: Trades,
        next: u64,
        _dir: tempfile::TempDir,
    }
    fn bench() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        Bench { book: Trades::open(dir.path()).0, next: 0, _dir: dir }
    }
    impl Bench {
        /// Lot mis en vente il y a `age` secondes.
        fn list(&mut self, quantity: u64, age: i64) -> u64 {
            self.next += 1;
            let new = Listing { uid: self.next, item: IRON, quantity, price: 500 + self.next, left: SALE_LASTS };
            self.book.listed(&new, "Kiwi-Bleu|1", 200, NOW - age).unwrap();
            self.next
        }
        fn sold(&mut self, quantity: u64, age: i64, after: i64) {
            let uid = self.list(quantity, age);
            assert!(self.book.sold("Kiwi-Bleu", IRON, quantity, 500 + uid, NOW - age + after).unwrap());
        }
        fn back(&mut self, quantity: u64, age: i64, after: i64) {
            let uid = self.list(quantity, age);
            self.book.removed(uid, NOW - age + after).unwrap();
        }
        fn read(&self) -> Demands {
            Demands::read(self.book.all(), NOW)
        }
        fn item(&self) -> Demand {
            self.read().item(IRON).unwrap()
        }
    }

    #[test]
    fn trop_peu_de_ventes_ne_dit_rien() {
        let mut b = bench();
        assert!(b.read().item(IRON).is_none());
        b.sold(100, 5 * DAY, 3600);
        b.sold(100, 4 * DAY, 3600);
        assert_eq!(b.item(), Demand { lot: 100, sold: 2, unsold: 0, waiting: 0, half: None, verdict: Verdict::Unsure });
        b.sold(100, 3 * DAY, 9 * 3600);
        assert_eq!((b.item().verdict, b.item().half), (Verdict::Quick, Some(3600)));
    }
    #[test]
    fn les_invendus_comptent_autant_que_les_ventes() {
        let mut b = bench();
        // Sans ses deux invendus, cet objet passerait pour un bon plan.
        b.sold(1, 60 * DAY, 3600);
        b.back(1, 59 * DAY, 28 * DAY);
        b.back(1, 58 * DAY, 28 * DAY);
        let d = b.item();
        assert_eq!((d.sold, d.unsold, d.half, d.verdict), (1, 2, None, Verdict::Slow));
        // Un lot qui attend depuis dix jours aussi. Un lot d'hier ne dit rien.
        let mut b = bench();
        b.sold(1, 20 * DAY, 3 * DAY);
        b.sold(1, 20 * DAY, 5 * DAY);
        b.list(1, DAY);
        assert_eq!((b.item().verdict, b.item().waiting), (Verdict::Unsure, 0));
        b.list(1, 10 * DAY);
        assert_eq!((b.item().verdict, b.item().waiting, b.item().half), (Verdict::Steady, 1, Some(5 * DAY)));
        b.sold(1, 40 * DAY, 20 * DAY);
        b.sold(1, 40 * DAY, 21 * DAY);
        assert_eq!((b.item().verdict, b.item().half), (Verdict::Slow, Some(20 * DAY)));
    }
    #[test]
    fn un_lot_repris_vite_ou_oublie_ne_compte_pas() {
        let mut b = bench();
        b.back(1, 5 * DAY, 3600);
        // Plus de nouvelles depuis 40 jours : vendu ou rendu, on ne sait pas.
        b.list(1, 40 * DAY);
        b.sold(1, 200 * DAY, 3600);
        assert!(b.read().item(IRON).is_none());
    }
    #[test]
    fn une_vente_sans_mise_en_vente_connue_n_a_pas_de_delai() {
        let mut b = bench();
        for _ in 0..4 {
            let sale = crate::trades::Sale { item: IRON, quantity: 10, price: 700, line: String::new(), bought: false };
            b.book.apply(TradeChange::Sales(vec![sale]), 200, NOW - DAY).unwrap();
        }
        assert_eq!((b.item().sold, b.item().half, b.item().verdict), (4, None, Verdict::Unsure));
        for _ in 0..3 {
            b.list(10, 9 * DAY);
        }
        assert_eq!(b.item().verdict, Verdict::Unsure, "quatre vendus contre trois qui attendent");
        // Disparu alors que ModuloFus n'écoutait pas : la date de vente est inconnue.
        let mut b = bench();
        for _ in 0..3 {
            b.list(10, 6 * DAY);
        }
        b.book.listings(&[], "Kiwi-Bleu|1", 200, NOW, false).unwrap();
        assert_eq!((b.item().sold, b.item().half), (3, None));
    }
    #[test]
    fn chaque_taille_de_lot_a_sa_reponse() {
        let mut b = bench();
        for _ in 0..3 {
            b.sold(100, 9 * DAY, 3600);
            b.back(1, 9 * DAY, 8 * DAY);
        }
        b.sold(10, 9 * DAY, 60);
        let d = b.read();
        let verdict = |lot| d.near(IRON, lot).map(|d| (d.lot, d.verdict));
        assert_eq!((verdict(1), verdict(100)), (Some((1, Verdict::Slow)), Some((100, Verdict::Quick))));
        assert!(verdict(10).is_some_and(|(lot, v)| lot != 10 && v != Verdict::Unsure), "une seule vente par 10");
    }
}
