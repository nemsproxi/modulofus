//! Prix copié pour l'onglet Vente : dit quand il doit être dans le presse-papiers, et quand il ne doit plus y être.
//!
//! Le prix d'un seul objet collé sur un lot de 100 coûte cher : dès que l'écran montre autre chose que ce qui a été copié,
//! ou ne se lit plus, le prix est retiré.

use crate::catalog::ItemId;
use crate::sell::{Chosen, Sheet};
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

/// Regards sans quantité lisible avant de le dire.
const VAGUE: usize = 6;
/// Regards ratés avant de retirer le prix, puis avant de chercher l'onglet ailleurs : une liste ouverte le cache un instant.
const MISSED: usize = 2;
const GONE: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Wait,
    /// L'écran montre autre chose que ce qui a été copié, ou ne se lit plus : retirer le prix.
    Drop,
    /// Donner le prix de cet objet dans cette quantité. `since` : depuis quand il est affiché.
    Give { item: ItemId, lot: u32, since: Instant },
    /// Dire que la quantité n'est pas certaine.
    Unsure(ItemId),
    /// L'onglet Vente n'est plus là.
    End,
}

/// Suit ce que l'onglet Vente affiche. Le jeu choisit lui-même la plus grande quantité possible, et la change à chaque lot
/// posé : 124 objets donnent 1 × 100, puis 2 × 10, puis 4 × 1. Chaque changement demande un nouveau prix.
#[derive(Debug, Default)]
pub struct Follow {
    shown: Option<Chosen>,
    since: Option<Instant>,
    given: bool,
    missed: usize,
    vague: usize,
}

impl Follow {
    /// Le joueur vient de cliquer hors du champ du prix, ou le jeu annonce des offres : ce qui est copié ne vaut plus.
    pub fn stir(&mut self, now: Instant) {
        (self.since, self.given, self.vague) = (Some(now), false, 0);
    }

    pub fn see(&mut self, sight: Option<Chosen>, now: Instant) -> Step {
        let Some(seen) = sight else {
            self.missed += 1;
            if self.missed > GONE {
                *self = Self::default();
                return Step::End;
            }
            return if self.missed > MISSED && std::mem::take(&mut self.given) { Step::Drop } else { Step::Wait };
        };
        self.missed = 0;
        let same = self.shown.is_some_and(|s| s.item == seen.item && (seen.lot.is_none() || s.lot == seen.lot));
        if !same {
            // Le clic qui l'a affiché a pu être vu juste avant.
            let fresh = self.since.filter(|at| !self.given && now.saturating_duration_since(*at) < TOGETHER);
            *self = Self { shown: Some(seen), since: Some(fresh.unwrap_or(now)), ..Self::default() };
        }
        let Some(lot) = seen.lot else {
            self.vague += 1;
            return match self.vague {
                // La quantité a pu changer.
                2 if std::mem::take(&mut self.given) => Step::Drop,
                VAGUE => Step::Unsure(seen.item),
                _ => Step::Wait,
            };
        };
        self.vague = 0;
        if self.given { Step::Wait } else { Step::Give { item: seen.item, lot, since: self.since.unwrap_or(now) } }
    }

    /// Le prix demandé a été donné, ou la raison dite.
    pub fn given(&mut self) {
        self.given = true;
    }
}

/// Écart entre les offres d'un objet et son prix moyen, envoyés dans deux messages dont l'ordre varie.
const TOGETHER: Duration = Duration::from_secs(2);
/// Passé ce délai, le prix moyen ne viendra plus.
const ALONE: Duration = Duration::from_millis(1500);

/// Ce que chaque compte a reçu pour chaque objet, et quand.
type Heard<T> = HashMap<(String, ItemId), (Instant, T)>;

/// Dernière fiche de chaque objet reçue par chaque compte, telle quelle.
#[derive(Default)]
pub struct Sheets {
    offers: Heard<BTreeMap<u32, Option<u64>>>,
    averages: Heard<u64>,
}

impl Sheets {
    pub fn offers(&mut self, account: &str, item: ItemId, offers: BTreeMap<u32, Option<u64>>, now: Instant) {
        self.offers.insert((account.into(), item), (now, offers));
    }
    pub fn average(&mut self, account: &str, item: ItemId, price: u64, now: Instant) {
        self.averages.insert((account.into(), item), (now, price));
    }
    /// Fiche reçue depuis `since`, jamais une valeur gardée d'avant. `None` aussi tant que le prix moyen peut encore arriver.
    pub fn since(&self, account: &str, item: ItemId, since: Instant, now: Instant) -> Option<Sheet> {
        let key = (account.to_string(), item);
        let (at, offers) = self.offers.get(&key).filter(|(at, _)| *at >= since)?;
        let average = self.averages.get(&key).filter(|(seen, _)| *seen + TOGETHER > *at).map(|(_, price)| *price);
        (average.is_some() || now.saturating_duration_since(*at) > ALONE).then(|| Sheet { offers: offers.clone(), average })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAR: Duration = Duration::from_secs(60);

    struct Hdv {
        follow: Follow,
        now: Instant,
    }
    impl Hdv {
        fn new() -> Self {
            Self { follow: Follow::default(), now: Instant::now() + FAR }
        }
        /// Un regard, un quart de seconde après le précédent. Un prix demandé est donné.
        fn look(&mut self, sight: Option<(ItemId, Option<u32>)>) -> &'static str {
            self.now += Duration::from_millis(250);
            match self.follow.see(sight.map(|(item, lot)| Chosen { item, lot }), self.now) {
                Step::Wait => "rien",
                Step::Drop => "retire",
                Step::End => "fin",
                Step::Unsure(_) => {
                    self.follow.given();
                    "pas sûr"
                }
                Step::Give { lot, since, .. } => {
                    assert!(self.now - since < TOGETHER, "les offres du clic comptent, pas celles d'avant");
                    self.follow.given();
                    match lot { 1 => "x1", 10 => "x10", 100 => "x100", _ => "x1000" }
                }
            }
        }
        fn looks(&mut self, sights: &[Option<(ItemId, Option<u32>)>]) -> Vec<&'static str> {
            sights.iter().map(|s| self.look(*s)).collect()
        }
    }

    #[test]
    fn mettre_124_objets_en_vente() {
        let mut h = Hdv::new();
        let lot = |n| Some((7, Some(n)));
        assert_eq!(h.looks(&[lot(100), lot(100), lot(10), lot(10)]), ["x100", "rien", "x10", "rien"]);
        // Deuxième lot de 10 : rien ne change à l'écran, mais le clic suffit.
        h.follow.stir(h.now);
        assert_eq!(h.looks(&[lot(10), lot(1), lot(1)]), ["x10", "x1", "rien"]);
    }
    #[test]
    fn d_un_objet_a_l_autre() {
        let mut h = Hdv::new();
        assert_eq!(h.looks(&[Some((7, Some(1))), Some((8, Some(1))), Some((8, Some(1))), Some((7, Some(1)))]), ["x1", "x1", "rien", "x1"]);
        // Longtemps sur le même : toujours un seul prix donné.
        h.now += FAR;
        assert_eq!(h.look(Some((7, Some(1)))), "rien");
        h.follow.stir(h.now);
        assert_eq!(h.look(Some((7, Some(1)))), "x1");
    }
    #[test]
    fn quantite_illisible() {
        let mut h = Hdv::new();
        let vague = Some((7, None));
        assert_eq!(h.looks(&[Some((7, Some(1))), vague, Some((7, Some(1)))]), ["x1", "rien", "rien"], "une lecture ratée ne change rien");
        assert_eq!(h.looks(&[vague, vague, vague, vague, vague, vague, vague]), ["rien", "retire", "rien", "rien", "rien", "pas sûr", "rien"]);
        assert_eq!(h.look(Some((7, Some(100)))), "x100");
    }
    #[test]
    fn onglet_ferme() {
        let mut h = Hdv::new();
        assert_eq!(h.looks(&[Some((7, Some(1))), None, None, Some((7, Some(1)))]), ["x1", "rien", "rien", "rien"], "une liste ouverte le cache un instant");
        let seen = h.looks(&[None; 9]);
        assert_eq!((seen[2], seen[8], seen.iter().filter(|s| **s == "rien").count()), ("retire", "fin", 7));
        assert_eq!(h.look(Some((7, Some(1)))), "x1");
    }
    #[test]
    fn le_prix_moyen_arrive_avant_ou_apres_les_offres() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let offers = || BTreeMap::from([(1, Some(60))]);
        let average = |s: &Sheets, account, now| s.since(account, 7, start, at(now)).map(|s| s.average);
        let mut s = Sheets::default();
        s.average("Kiwi", 7, 55, at(10));
        s.offers("Kiwi", 7, offers(), at(20));
        assert_eq!(average(&s, "Kiwi", 30), Some(Some(55)), "avant, au tout premier clic");
        s.offers("Prune", 7, offers(), at(20));
        assert_eq!(average(&s, "Prune", 30), None, "il peut encore arriver");
        assert_eq!(average(&s, "Prune", 1600), Some(None));
        s.average("Prune", 7, 56, at(40));
        assert_eq!(average(&s, "Prune", 50), Some(Some(56)), "après");
        // Rouverte bien plus tard : l'ancien prix moyen ne vaut plus.
        s.offers("Kiwi", 7, offers(), at(60_000));
        assert_eq!((average(&s, "Kiwi", 60_100), s.since("Kiwi", 7, at(60_001), at(90_000))), (None, None));
    }
}
