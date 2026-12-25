//! Prix copié pour l'onglet Vente : dit quand il doit être dans le presse-papiers, et quand il ne doit plus y être.
//!
//! Le prix d'un seul objet collé sur un lot de 100 coûte cher : dès que l'écran montre autre chose que ce qui a été copié,
//! ou ne se lit plus, le prix est retiré.

use crate::catalog::ItemId;
use std::collections::HashMap;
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
}
