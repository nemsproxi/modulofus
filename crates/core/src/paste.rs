//! Prix copié pour l'onglet Vente : dit quand il doit être dans le presse-papiers, et quand il ne doit plus y être.
//!
//! Le prix d'un seul objet collé sur un lot de 100 coûte cher : dès que l'écran montre autre chose que ce qui a été copié,
//! ou ne se lit plus, le prix est retiré.

use crate::catalog::ItemId;
use crate::sell::Sheet;
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

/// Regards sans quantité lisible avant de le dire.
const TRIES: usize = 7;
/// Regards sans l'onglet Vente avant de retirer le prix, puis avant de ne plus le chercher : une liste ouverte le cache.
const MISSED: usize = 2;
const GONE: usize = 8;

/// Ce que l'écran montre, comparé à l'objet choisi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sight {
    /// L'onglet Vente n'est pas lu.
    Nothing,
    /// Un autre objet.
    Other,
    /// Cet objet, et sa quantité si elle est certaine.
    Lot(Option<u32>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Wait,
    /// Copier le prix de cette quantité. `None` : dire qu'elle n'est pas lue.
    Copy(Option<u32>),
    /// Retirer le prix copié.
    Drop,
    /// Le retirer et ne plus regarder.
    End,
}

/// Objet choisi par un personnage.
#[derive(Clone, Debug)]
pub struct Choice {
    pub item: ItemId,
    pub at: Instant,
    /// Quantité dont le prix a été donné.
    done: Option<Option<u32>>,
    seen: bool,
    missed: usize,
    vague: usize,
}

impl Choice {
    fn new(item: ItemId, at: Instant) -> Self {
        Self { item, at, done: None, seen: false, missed: 0, vague: 0 }
    }

    pub fn see(&mut self, sight: Sight) -> Step {
        let Sight::Lot(lot) = sight else {
            self.missed += 1;
            let patience = if self.seen { GONE } else if sight == Sight::Other { TRIES } else { MISSED };
            if self.missed > patience {
                return Step::End;
            }
            // Un autre objet est affiché, c'est certain. Une lecture ratée, elle, peut être passagère.
            let wrong = sight == Sight::Other || self.missed > MISSED;
            return if wrong && self.done.take().is_some() { Step::Drop } else { Step::Wait };
        };
        (self.seen, self.missed) = (true, 0);
        if self.done == Some(lot) {
            self.vague = 0;
            return Step::Wait;
        }
        if lot.is_none() {
            self.vague += 1;
            // Un prix déjà copié ne vaut peut-être plus : la quantité a pu changer.
            if self.vague < if self.done.is_some() { 2 } else { TRIES } {
                return Step::Wait;
            }
        }
        self.vague = 0;
        Step::Copy(lot)
    }

    /// Le prix de cette quantité a été donné.
    pub fn told(&mut self, lot: Option<u32>) {
        self.done = Some(lot);
    }

    /// Rien de neuf n'est attendu : l'écran peut être regardé moins souvent.
    pub fn steady(&self) -> bool {
        self.done.is_some() && self.vague == 0
    }
}

/// Dernier objet choisi par chaque personnage. Le même clic peut partir dans toutes les fenêtres à la fois : seul le
/// personnage devant compte, et les autres gardent leur choix.
#[derive(Default)]
pub struct Choices(HashMap<String, Choice>);

impl Choices {
    pub fn pick(&mut self, account: &str, item: ItemId, at: Instant) {
        self.0.insert(account.into(), Choice::new(item, at));
    }
    pub fn end(&mut self, account: &str) {
        self.0.remove(account);
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn has(&self, account: &str) -> bool {
        self.0.contains_key(account)
    }
    /// Oublie les choix trop vieux : le marché a pu changer.
    pub fn expire(&mut self, now: Instant, after: Duration) {
        self.0.retain(|_, c| now.saturating_duration_since(c.at) <= after);
    }
    /// Choix du personnage qui est devant. Les prix donnés aux autres seront à redonner.
    pub fn front(&mut self, account: &str) -> Option<&mut Choice> {
        self.0.iter_mut().filter(|(name, _)| *name != account).for_each(|(_, c)| c.done = None);
        self.0.get_mut(account)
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

    const ONE: Sight = Sight::Lot(Some(1));
    const VAGUE: Sight = Sight::Lot(None);

    /// Regarde tour à tour, comme l'appli, et rend ce qui a été fait.
    fn run(c: &mut Choice, sights: &[Sight]) -> Vec<Step> {
        let look = |s: &Sight| {
            let step = c.see(*s);
            if let Step::Copy(lot) = step {
                c.told(lot);
            }
            step
        };
        sights.iter().map(look).collect()
    }
    fn copied() -> Choice {
        let mut c = Choice::new(7, Instant::now());
        assert_eq!(run(&mut c, &[ONE, ONE]), [Step::Copy(Some(1)), Step::Wait]);
        c
    }

    #[test]
    fn le_prix_suit_la_quantite() {
        let mut c = copied();
        assert_eq!(run(&mut c, &[Sight::Lot(Some(100)), Sight::Lot(Some(100)), ONE]), [Step::Copy(Some(100)), Step::Wait, Step::Copy(Some(1))]);
    }
    #[test]
    fn une_quantite_devenue_illisible_retire_le_prix() {
        assert_eq!(run(&mut copied(), &[VAGUE, VAGUE, VAGUE, Sight::Lot(Some(100))]), [Step::Wait, Step::Copy(None), Step::Wait, Step::Copy(Some(100))]);
        assert_eq!(run(&mut copied(), &[VAGUE, ONE, VAGUE, ONE]), [Step::Wait; 4], "une lecture ratée de temps en temps");
        let mut c = Choice::new(7, Instant::now());
        assert_eq!(run(&mut c, &[VAGUE; 8])[5..], [Step::Wait, Step::Copy(None), Step::Wait]);
    }
    #[test]
    fn une_lecture_ratee_n_arrete_pas_la_surveillance() {
        let mut c = copied();
        assert_eq!(run(&mut c, &[ONE; 20]), [Step::Wait; 20]);
        // La liste des quantités cache le panneau, puis une autre taille est choisie.
        assert_eq!(run(&mut c, &[Sight::Nothing; 4]), [Step::Wait, Step::Wait, Step::Drop, Step::Wait]);
        assert_eq!(run(&mut c, &[Sight::Lot(Some(100))]), [Step::Copy(Some(100))]);
        assert_eq!(run(&mut c, &[Sight::Nothing; 9]).last(), Some(&Step::End), "onglet fermé");
    }
    #[test]
    fn un_autre_objet_affiche_retire_le_prix_aussitot() {
        assert_eq!(run(&mut copied(), &[Sight::Other, Sight::Other, ONE]), [Step::Drop, Step::Wait, Step::Copy(Some(1))]);
    }
    #[test]
    fn ailleurs_que_dans_l_onglet_vente_la_recherche_est_courte() {
        let mut c = Choice::new(7, Instant::now());
        assert_eq!(run(&mut c, &[Sight::Nothing; 3]), [Step::Wait, Step::Wait, Step::End]);
    }
    #[test]
    fn chaque_personnage_garde_son_choix() {
        let (start, long) = (Instant::now(), Duration::from_secs(120));
        let mut all = Choices::default();
        // Le même clic part dans les deux fenêtres.
        all.pick("Kiwi-Bleu", 7, start);
        all.pick("Prune", 7, start);
        assert_eq!(run(all.front("Kiwi-Bleu").unwrap(), &[ONE]), [Step::Copy(Some(1))]);
        assert_eq!(run(all.front("Prune").unwrap(), &[ONE]), [Step::Copy(Some(1))]);
        assert_eq!(run(all.front("Kiwi-Bleu").unwrap(), &[ONE, ONE]), [Step::Copy(Some(1)), Step::Wait], "redonné au retour");
        assert!(all.front("Mangue").is_none());
        all.pick("Prune", 8, start + long);
        all.expire(start + long + Duration::from_secs(1), long);
        assert!(!all.has("Kiwi-Bleu") && all.has("Prune") && !all.is_empty());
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
