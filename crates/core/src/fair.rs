//! Ce que vaut un équipement d'après ses jets : 1 kama sous l'annonce la moins chère qui est au moins aussi bonne.
//!
//! Aussi bonne : le même poids de jets à 3 % près, les malus en moins, et au moins autant de PA, PM, portée et invocations, même
//! exotiques. Un effet à part, légendaire par exemple, doit être le même des deux côtés : sinon, rien ne se compare.
//!
//! Dans le doute, aucun prix : une annonce sans rapport avec le prix moyen et les autres annonces ne prouve rien.

use crate::catalog::ItemId;
use crate::crush::{Crusher, Own};
use crate::sell::Advice;
use crate::wire::Stall;
use crate::workshop::Workshop;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// INTERRUPTEUR. `true` : dans l'onglet Vente, c'est le prix des jets égaux qui est copié quand il est connu et nettement plus
/// haut. `false` : il est seulement montré, et 1 kama sous le moins cher reste copié.
pub const COPIED: bool = false;

/// Deux jets aussi bons à ce point près se valent.
const CLOSE: f64 = 0.03;
/// Au-delà de ce multiple du prix moyen, ou des autres annonces, le prix demandé ne prouve rien. Le second, quand une seule
/// annonce le demande.
const ABSURD: u64 = 5;
const ALONE: u64 = 3;
/// Tant de fois moins que la suivante et que le prix moyen : une erreur ou un piège.
const TRAP: u64 = 3;
const CHASM: u64 = 10;
/// Écart avec le prix copié à partir duquel ça vaut d'être dit, en pour cent.
const CLEAR: u64 = 15;
/// Plusieurs exemplaires dont les prix sont aussi proches, en pour cent : peu importe lequel est à l'écran.
const SAME: u64 = 10;
/// Un prix moyen plus vieux ne juge plus rien.
const USUAL: i64 = 7 * 86_400;
/// Dans l'onglet Vente, des annonces plus vieilles ne comptent pas.
pub const LIVE: i64 = 180;

/// Jets d'un exemplaire, prêts à être comparés à ceux d'un autre exemplaire du même objet.
#[derive(Clone, Debug, PartialEq)]
pub struct Rate {
    /// Part du poids d'un jet parfait, malus déduits.
    pub(crate) weight: f64,
    /// PA, PM, portée, invocations : rien d'autre ne les remplace.
    pub(crate) big: Vec<(u32, u32)>,
    /// Effets qui ne se pèsent pas.
    pub(crate) special: Vec<(u32, u32)>,
}

impl Rate {
    /// Au moins aussi bon que l'autre.
    pub fn covers(&self, other: &Self) -> bool {
        let has = |(effect, value): &(u32, u32)| self.big.iter().any(|(e, v)| e == effect && v >= value);
        self.weight >= other.weight - CLOSE && self.special == other.special && other.big.iter().all(has)
    }
}

/// `price` absent : inconnu, faute d'annonce aussi bonne ou de prix crédible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fair {
    pub price: Option<u64>,
    /// Une deuxième annonce aussi bonne demande à peu près autant : de quoi compter ce prix dans un total.
    pub sure: bool,
    /// Annonces au moins aussi bonnes, et moins bonnes.
    pub better: usize,
    pub worse: usize,
    /// Quand ces annonces ont été reçues.
    #[serde(deserialize_with = "crate::files::moment")]
    pub at: i64,
}

impl Fair {
    /// Prix assez sûr pour un total.
    pub fn solid(&self) -> Option<u64> {
        self.price.filter(|_| self.sure)
    }
    /// Nettement plus que ce prix-là.
    pub fn above(&self, price: u64) -> bool {
        self.price.is_some_and(|p| p.saturating_mul(100) >= price.saturating_mul(100 + CLEAR))
    }
}

/// Prix moyen donné par le jeu à ce joueur. Celui d'un autre joueur ne décide de rien.
pub fn usual(shop: &Workshop, item: ItemId, now: i64) -> Option<u64> {
    shop.average(item).filter(|a| !a.shared && now - a.at < USUAL).map(|a| a.price)
}

/// Annonces d'un objet, sans celles du joueur.
pub struct Board {
    /// De la moins chère à la plus chère.
    list: Vec<(u64, Rate)>,
    average: Option<u64>,
    at: i64,
}

impl Board {
    /// `own` : prix des ventes du joueur pour cet objet. `average` : jamais celui d'un autre joueur.
    pub fn new(crusher: &Crusher, item: ItemId, stalls: &[Stall], own: impl IntoIterator<Item = u64>, average: Option<u64>, at: i64) -> Self {
        let mut own: Vec<u64> = own.into_iter().collect();
        let mut mine = |price: u64| own.iter().position(|p| *p == price).map(|i| own.swap_remove(i)).is_some();
        let mut list: Vec<(u64, Rate)> = stalls.iter().filter(|s| !mine(s.price)).filter_map(|s| Some((s.price, crusher.rate(item, &s.effects)?))).collect();
        list.sort_by_key(|(price, _)| *price);
        Self { list, average: average.filter(|a| *a > 0), at }
    }

    /// Bien trop bas face au prix moyen.
    fn low(&self, price: u64) -> bool {
        self.average.is_some_and(|usual| price.saturating_mul(TRAP) < usual)
    }
    /// Prix du milieu des autres annonces, sans celles qui sont bien trop basses ni les `baits` premières.
    fn middle(&self, but: usize, baits: usize) -> Option<u64> {
        let from = self.list.partition_point(|(price, _)| self.low(*price)).max(baits);
        let left = (self.list.len() - from).checked_sub(usize::from(but >= from))?;
        let at = from + left.checked_sub(1)? / 2;
        self.list.get(at + usize::from(but >= from && at >= but)).map(|(price, _)| *price)
    }

    pub fn worth(&self, mine: &Rate) -> Fair {
        let good: Vec<usize> = (0..self.list.len()).filter(|i| self.list[*i].1.covers(mine)).collect();
        let worse = self.list.iter().filter(|(_, r)| !r.covers(mine) && mine.covers(r)).count();
        let price = |i: &usize| self.list[*i].0;
        // Une ou deux annonces bien trop basses devant toutes les autres, alors que leurs jets les valent : des pièges. De mauvais
        // jets, eux, sont vraiment moins chers.
        let bait = |n: &usize| self.list.get(*n).is_some_and(|next| {
            let (last, rate) = &self.list[n - 1];
            if !rate.covers(&next.1) {
                return false;
            }
            // Sans prix moyen, de mauvais jets peuvent valoir trois fois moins : il faut un gouffre.
            if self.average.is_some() { self.low(*last) && last.saturating_mul(TRAP) < next.0 } else { last.saturating_mul(CHASM) < next.0 }
        });
        let baits = [2, 1].into_iter().find(bait).unwrap_or(0);
        // Une erreur ou un piège : bien trop bas, et personne d'aussi bon ne demande un prix proche.
        let trap = |at: usize| good.get(at + 1).is_some_and(|next| price(&good[at]).saturating_mul(TRAP) < price(next)) && (self.average.is_none() || self.low(price(&good[at])));
        let mut honest = (0..good.len()).skip_while(|at| good[*at] < baits || trap(*at)).map(|at| good[at]);
        let first = honest.next();
        let sure = first.zip(honest.next()).is_some_and(|(a, b)| price(&b) <= price(&a).saturating_mul(2));
        let price = first.and_then(|ref i| {
            let most = if sure { ABSURD } else { ALONE };
            let limit = self.average.into_iter().chain(self.middle(*i, baits)).min()?.saturating_mul(most);
            (price(i) <= limit).then(|| price(i).saturating_sub(1).max(1))
        });
        Fair { price, sure: sure && price.is_some(), better: good.len(), worse, at: self.at }
    }
}

/// Les plus chers d'abord, chaque prix une fois.
pub fn sorted(mut list: Vec<Fair>) -> Vec<Fair> {
    list.sort_by_key(|f| std::cmp::Reverse(f.price));
    list.dedup_by_key(|f| f.price);
    list
}

/// Prix assez sûrs de `count` exemplaires à vendre, et leur date. Les moins chers d'abord : le meilleur est peut-être celui qu'il
/// garde.
pub fn prudent(jets: impl IntoIterator<Item = Fair>, count: u64) -> Vec<(u64, i64)> {
    let mut list: Vec<(u64, i64)> = jets.into_iter().filter_map(|f| Some((f.solid()?, f.at))).collect();
    list.sort_unstable();
    list.truncate(usize::try_from(count).unwrap_or(usize::MAX));
    list
}

/// Personnages dont le jeu vient de donner tous les exemplaires, et objets arrivés depuis sans que leurs jets soient connus.
#[derive(Default)]
pub struct Bags(HashMap<String, HashSet<ItemId>>);

impl Bags {
    pub fn told(&mut self, name: &str) {
        self.0.insert(name.into(), HashSet::new());
    }
    /// Acheté, ou repris de l'HDV. `None` : on ne sait pas quoi.
    pub fn joined(&mut self, name: &str, item: Option<ItemId>) {
        match item {
            Some(item) => drop(self.0.get_mut(name).map(|new| new.insert(item))),
            None => drop(self.0.remove(name)),
        }
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn knows(&self, name: &str, item: ItemId) -> bool {
        !name.is_empty() && self.0.get(name).is_some_and(|new| !new.contains(&item))
    }
}

/// Prix de l'exemplaire montré par l'onglet Vente. L'écran ne dit pas lequel c'est : tous ceux du sac et des ventes doivent valoir
/// à peu près autant. `held` : combien ce personnage en a. `sales` : prix de ses ventes de cet objet.
pub fn shown(crusher: &Crusher, item: ItemId, name: &str, held: u64, sales: &[u64], stalls: &[Stall], board: &Board) -> Option<Fair> {
    let copies = crusher.copies(name, item);
    // Un exemplaire sans jets connus est peut-être celui de l'écran.
    if held > copies.len() as u64 {
        return None;
    }
    let mut seen: Vec<&[(u32, u32)]> = copies.into_iter().filter(|o: &&Own| !o.worn).map(|o| &o.effects[..]).collect();
    for price in sales {
        let before = seen.len();
        // Un autre vendeur au même prix : les deux comptent.
        seen.extend(stalls.iter().filter(|s| s.price == *price).map(|s| &s.effects[..]));
        if seen.len() == before {
            return None;
        }
    }
    let mut prices = Vec::new();
    for effects in seen {
        let fair = board.worth(&crusher.rate(item, effects)?);
        prices.push((fair.price?, fair));
    }
    let (least, fair) = prices.iter().min_by_key(|(price, _)| *price)?;
    let most = prices.iter().map(|(price, _)| *price).max()?;
    (most.saturating_mul(100) <= least.saturating_mul(100 + SAME)).then_some(*fair)
}

/// Prix à copier : voir `COPIED`.
pub fn chosen(advice: Advice, fair: Option<&Fair>) -> Advice {
    let better = advice.price().zip(fair).filter(|(price, fair)| fair.above(*price)).and_then(|(_, fair)| fair.price);
    better.map_or(advice, Advice::Put)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;

    const NOW: i64 = 1_000_000;
    const FORCE: u32 = 118;
    const VITA: u32 = 125;
    const PM: u32 = 128;
    const LESS_FORCE: u32 = 157;

    struct Bench {
        mill: Crusher,
        ring: ItemId,
        _dir: tempfile::TempDir,
    }
    fn bench() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        Bench { mill: Crusher::open(dir.path()), ring: Catalog::shared().named("Anneau Ouroboulos").unwrap().id, _dir: dir }
    }
    /// L'anneau donne au mieux 25 en force et 25 en vitalité.
    fn stall(price: u64, force: u32) -> Stall {
        Stall { price, effects: vec![(FORCE, force), (VITA, 25)] }
    }
    fn with(price: u64, more: (u32, u32)) -> Stall {
        Stall { price, effects: vec![(FORCE, 25), (VITA, 25), more] }
    }
    impl Bench {
        fn board(&self, stalls: &[Stall], average: Option<u64>) -> Board {
            Board::new(&self.mill, self.ring, stalls, [], average, NOW)
        }
        fn rate(&self, effects: &[(u32, u32)]) -> Rate {
            self.mill.rate(self.ring, effects).unwrap()
        }
        fn worth(&self, force: u32, stalls: &[Stall], average: Option<u64>) -> Fair {
            self.board(stalls, average).worth(&self.rate(&stall(0, force).effects))
        }
        fn own(&self, uid: u64, force: u32, worn: bool) -> Own {
            Own { uid, item: self.ring, effects: stall(0, force).effects, worn }
        }
    }

    #[test]
    fn un_kama_sous_la_moins_chere_des_annonces_aussi_bonnes() {
        let b = bench();
        let stalls = [stall(30_000, 5), stall(32_000, 8), stall(45_001, 24), stall(47_000, 25)];
        assert_eq!(b.worth(24, &stalls, Some(35_000)), Fair { price: Some(45_000), sure: true, better: 2, worse: 2, at: NOW });
        assert_eq!(b.worth(5, &stalls, Some(35_000)).price, Some(29_999), "un mauvais jet vaut le moins cher");
        let fair = b.worth(24, &stalls, Some(35_000));
        assert!(fair.above(29_999) && fair.above(39_130) && !fair.above(39_131), "à partir de 15 %");
    }
    #[test]
    fn inconnu_sans_annonce_aussi_bonne() {
        let b = bench();
        assert_eq!(b.worth(25, &[stall(30_000, 5), stall(32_000, 8)], Some(35_000)), Fair { worse: 2, at: NOW, ..Fair::default() });
        assert_eq!(b.worth(25, &[], Some(35_000)).price, None);
    }
    #[test]
    fn un_prix_absurde_ne_prouve_rien() {
        let b = bench();
        let junk = [stall(10_000, 5), stall(11_000, 5), stall(12_000, 5)];
        let plus = |more: &[Stall]| [&junk[..], more].concat();
        // Seule : au plus trois fois le prix moyen, et trois fois les autres annonces.
        assert_eq!(b.worth(25, &plus(&[stall(33_000, 25)]), Some(11_000)).price, Some(32_999));
        assert!(!b.worth(25, &plus(&[stall(33_000, 25)]), Some(11_000)).sure);
        assert_eq!(b.worth(25, &plus(&[stall(33_001, 25)]), Some(30_000)).price, None);
        assert_eq!(b.worth(25, &plus(&[stall(33_000, 25)]), Some(10_999)).price, None);
        // À deux du même ordre, cinq fois. Une deuxième bien plus chère ne confirme rien.
        assert_eq!(b.worth(25, &plus(&[stall(50_000, 25), stall(60_000, 25)]), None).solid(), Some(49_999));
        assert_eq!(b.worth(25, &plus(&[stall(50_000, 25), stall(900_000, 25)]), None).price, None);
        assert_eq!(b.worth(25, &plus(&[stall(900_000, 25), stall(900_000, 25)]), None).price, None);
        // Toute seule sur le marché, sans prix moyen : rien pour juger.
        assert_eq!(b.worth(25, &[stall(900_000, 25)], None).price, None);
        // Mauvais, son prix reste celui des mauvais, même loin sous le prix moyen.
        assert_eq!(b.worth(5, &plus(&[stall(50_000, 25), stall(60_000, 25)]), Some(40_000)).price, Some(9_999));
        // Une erreur ou un piège n'est pas un prix : la suivante compte.
        assert_eq!(b.worth(25, &[stall(100, 25), stall(30_000, 25), stall(31_000, 25)], Some(30_000)).price, Some(29_999));
    }
    #[test]
    fn une_annonce_bien_trop_basse_ne_fait_pas_tomber_le_calcul() {
        let b = bench();
        let high = Some(100_000);
        assert_eq!(b.worth(25, &[stall(20_000, 25), stall(90_000, 5)], high).price, None, "un piège, et rien d'aussi bon");
        assert_eq!(b.worth(25, &[stall(20_000, 25), stall(25_000, 25), stall(90_000, 25)], high).price, Some(89_999));
        // Tous les cas de petites listes : jamais d'arrêt, et jamais au-dessus de la plus chère des annonces aussi bonnes.
        let mut dice = 7_u64;
        let mut roll = |most: u64| {
            dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (dice >> 33) % most
        };
        for _ in 0..20_000 {
            let stalls: Vec<Stall> = (0..roll(7)).map(|_| stall([0, 1, 100, 9_000, 30_000, 31_000, 90_000, 900_000, u64::MAX][roll(9) as usize], [5, 25][roll(2) as usize])).collect();
            let average = [None, Some(0), Some(1), Some(30_000), Some(100_000), Some(u64::MAX)][roll(6) as usize];
            let fair = b.worth(25, &stalls, average);
            let most = stalls.iter().filter(|s| s.effects[0].1 == 25).map(|s| s.price).max();
            assert!(fair.price.is_none_or(|p| p <= most.unwrap().max(1)), "{stalls:?} {average:?} {fair:?}");
            assert!(!fair.sure || fair.price.is_some());
        }
    }
    #[test]
    fn un_ou_deux_pieges_ne_font_pas_un_prix() {
        let b = bench();
        let bad = [stall(30_000, 5), stall(31_000, 5), stall(32_000, 5)];
        let good = [stall(30_000, 25), stall(31_000, 25), stall(32_000, 25)];
        let plus = |more: &[Stall], rest: &[Stall]| [more, rest].concat();
        for average in [Some(30_000), None] {
            assert_eq!(b.worth(25, &plus(&[stall(100, 25)], &bad), average).price, None, "seule aussi bonne");
            assert_eq!(b.worth(25, &plus(&[stall(100, 25), stall(110, 25)], &good), average).price, Some(29_999));
            assert_eq!(b.worth(25, &plus(&[stall(100, 5), stall(110, 25)], &good), average).price, Some(29_999));
        }
        // Deux mauvais loin sous le prix moyen : le prix d'un mauvais reste le leur.
        let mixed = [stall(20_000, 5), stall(22_000, 5), stall(90_000, 25), stall(95_000, 25)];
        assert_eq!([5, 25].map(|force| b.worth(force, &mixed, Some(100_000)).price), [Some(19_999), Some(89_999)]);
    }
    #[test]
    fn malus_exotiques_et_effets_a_part() {
        let b = bench();
        let ok = |a: &Stall, b_: &Stall| b.rate(&a.effects).covers(&b.rate(&b_.effects));
        let plain = stall(0, 25);
        assert!(!ok(&with(0, (LESS_FORCE, 20)), &plain) && ok(&plain, &with(0, (LESS_FORCE, 20))), "un malus pèse contre lui");
        assert!(ok(&with(0, (LESS_FORCE, 10)), &with(0, (LESS_FORCE, 20))));
        assert!(ok(&with(0, (PM, 1)), &plain) && !ok(&plain, &with(0, (PM, 1))));
        // Aucun autre jet ne remplace un PM, aussi lourd soit-il.
        assert!(!ok(&stall(0, 500), &with(0, (PM, 1))));
        let legend = with(0, (1175, 31_880));
        assert!(ok(&legend, &legend) && !ok(&legend, &plain) && !ok(&plain, &legend), "ne se compare pas");
        assert!(ok(&with(0, (985, 3)), &plain) && ok(&plain, &with(0, (983, 7))), "un nom ou une date ne change rien");
        assert!(b.mill.rate(b.ring, &with(0, (982, 1)).effects).is_none(), "lié : il ne se vend pas");
        // Sur une annonce à part, ni mieux ni moins bien.
        let fair = b.worth(25, &[with(20_000, (1175, 1)), stall(30_000, 25), stall(31_000, 25)], None);
        assert_eq!((fair.price, fair.better, fair.worse), (Some(29_999), 2, 0));
    }
    #[test]
    fn trophees_et_objets_sans_jet_variable() {
        let b = bench();
        let trophy = Catalog::shared().named("Tacleur mineur").unwrap().id;
        assert!(b.mill.rate(trophy, &[(753, 5), (160, 5)]).is_none(), "tous pareils : le moins cher suffit");
        // Tous les exemplaires se valent : le prix juste est celui qui est déjà copié.
        let fair = b.worth(25, &[stall(30_000, 25), stall(31_000, 25)], Some(30_000));
        assert_eq!((fair.price, fair.above(29_999)), (Some(29_999), false));
    }
    #[test]
    fn ses_propres_ventes_ne_comptent_pas() {
        let b = bench();
        let stalls = [stall(30_000, 25), stall(40_000, 25), stall(41_000, 25)];
        let board = Board::new(&b.mill, b.ring, &stalls, [30_000], Some(35_000), NOW);
        assert_eq!(board.worth(&b.rate(&stalls[0].effects)).price, Some(39_999));
    }
    #[test]
    fn l_exemplaire_a_l_ecran_doit_etre_certain() {
        let mut b = bench();
        let stalls = [stall(30_000, 5), stall(32_000, 8), stall(45_000, 24), stall(47_000, 25)];
        let see = |b: &Bench, held, sales: &[u64]| {
            let board = Board::new(&b.mill, b.ring, &stalls, sales.iter().copied(), Some(35_000), NOW);
            shown(&b.mill, b.ring, "Prune", held, sales, &stalls, &board).and_then(|f| f.price)
        };
        assert_eq!(see(&b, 0, &[]), None, "aucun exemplaire connu");
        b.mill.set_gear("Prune", vec![b.own(1, 24, false)]).unwrap();
        b.mill.set_gear("Mangue", vec![b.own(7, 5, false)]).unwrap();
        assert_eq!(see(&b, 1, &[]), Some(44_999), "celui d'un autre personnage n'y est pas");
        assert_eq!(see(&b, 2, &[]), None, "un exemplaire dont les jets manquent");
        // Il en vend un autre, moins bon : l'écran montre peut-être celui-là.
        assert_eq!(see(&b, 1, &[30_000]), None);
        assert_eq!(see(&b, 1, &[12_345]), None, "une vente introuvable dans les annonces");
        b.mill.set_gear("Prune", vec![b.own(1, 24, false), b.own(2, 6, false)]).unwrap();
        assert_eq!(see(&b, 2, &[]), None, "deux jets différents");
        b.mill.set_gear("Prune", vec![b.own(1, 24, false), b.own(2, 25, false), b.own(3, 5, true)]).unwrap();
        assert_eq!(see(&b, 3, &[]), Some(44_999), "presque le même prix, et celui qu'elle porte ne se vend pas");
    }
    #[test]
    fn un_objet_achete_ou_repris_rend_le_sac_incertain() {
        let mut bags = Bags::default();
        assert!(!bags.knows("Prune", 1), "le sac gardé d'une autre fois ne suffit pas");
        bags.told("Prune");
        bags.joined("Prune", Some(1));
        assert!(!bags.knows("Prune", 1) && bags.knows("Prune", 2) && !bags.knows("Mangue", 2));
        bags.told("Prune");
        assert!(bags.knows("Prune", 1));
        bags.joined("Prune", None);
        assert!(!bags.knows("Prune", 2));
        bags.told("");
        assert!(!bags.knows("", 2), "personnage inconnu");
    }
    #[test]
    fn l_interrupteur_est_eteint() {
        let fair = |price| Fair { price: Some(price), ..Fair::default() };
        const { assert!(!COPIED) };
        assert_eq!(chosen(Advice::Low(29_999), Some(&fair(45_000))), Advice::Put(45_000));
        assert_eq!(chosen(Advice::Low(29_999), Some(&fair(30_500))), Advice::Low(29_999));
        assert_eq!(chosen(Advice::TooLow(9), Some(&fair(45_000))), Advice::TooLow(9), "rien de copié : rien de changé");
        assert_eq!(chosen(Advice::Put(5), None), Advice::Put(5));
    }
    #[test]
    fn mille_annonces_en_moins_d_une_milliseconde() {
        let mut b = bench();
        b.mill.set_gear("Prune", vec![b.own(1, 24, false)]).unwrap();
        let stalls: Vec<Stall> = (0..1000).map(|i| Stall { price: 30_000 + i, effects: (0..12).map(|e| (118 + e, i as u32 % 25)).collect() }).collect();
        let look = || {
            let start = std::time::Instant::now();
            let board = Board::new(&b.mill, b.ring, &stalls, [], Some(35_000), NOW);
            std::hint::black_box(shown(&b.mill, b.ring, "Prune", 1, &[], &stalls, &board));
            start.elapsed()
        };
        // La meilleure de plusieurs : une autre tâche peut occuper la machine.
        let best = (0..20).map(|_| look()).min().unwrap();
        assert!(best.as_micros() < 1000, "{best:?}");
        println!("mille annonces : {best:?}");
    }
}
