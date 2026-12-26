//! Prix copié pour l'onglet Vente : dit quand il doit être dans le presse-papiers, et quand il ne doit plus y être.
//!
//! Le prix d'un seul objet collé sur un lot de 100 coûte cher : dès que l'écran montre autre chose que ce qui a été copié,
//! ou ne se lit plus, le prix est retiré.

use crate::catalog::ItemId;
use crate::sell::{Chosen, Sheet, Shown};
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

/// Regards sans quantité lisible avant de le dire.
const VAGUE: usize = 6;
/// Regards ratés avant de retirer le prix, puis avant de chercher l'onglet ailleurs : une liste ouverte le cache un instant.
const MISSED: usize = 2;
const GONE: usize = 8;

/// Après un clic, le jeu montre encore un instant l'objet et la quantité d'avant.
const REDRAW: Duration = Duration::from_millis(400);
/// Ses propres offres sont arrivées : la quantité peut encore changer, après une vente.
const SETTLED: Duration = Duration::from_millis(200);
/// Juste après avoir donné un prix, l'écran est encore surveillé de près.
const WATCHED: Duration = Duration::from_secs(1);
/// Les offres d'un autre objet sont arrivées : l'écran va changer.
const COMING: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Wait,
    /// Autre chose est affiché : retirer le prix, et regarder encore une fois pour en être sûr.
    Look,
    /// L'écran ne se lit plus : retirer le prix.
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
    given_at: Option<Instant>,
    /// Jusque-là, ce qui est encore affiché peut être l'objet ou la quantité d'avant.
    hold: Option<Instant>,
    missed: usize,
    vague: usize,
}

impl Follow {
    /// Le joueur vient de cliquer hors du champ du prix : ce qui est copié ne vaut plus.
    pub fn click(&mut self, now: Instant) {
        (self.since, self.given, self.vague, self.hold) = (Some(now), false, 0, Some(now + REDRAW));
    }

    /// Le jeu annonce les offres de cet objet. Vrai s'il n'est pas encore affiché : ce qui est copié ne vaut plus.
    pub fn offers(&mut self, item: ItemId, now: Instant) -> bool {
        let here = self.shown.is_some_and(|s| s.item == item);
        (self.since, self.given, self.vague, self.hold) = (Some(now), false, 0, if here { self.hold.map(|until| until.min(now + SETTLED)) } else { Some(now + COMING) });
        !here
    }

    /// Le marché a pu changer depuis : redonner le prix de ce qui est affiché.
    pub fn renew(&mut self, now: Instant) {
        (self.since, self.given) = (Some(now), false);
    }

    pub fn see(&mut self, sight: Option<Chosen>, now: Instant) -> Step {
        let Some(seen) = sight else {
            self.missed += 1;
            if self.missed > GONE {
                *self = Self::default();
                return Step::End;
            }
            if self.missed <= MISSED {
                return Step::Wait;
            }
            // Caché aussi longtemps, il a pu changer : à son retour, tout est à refaire.
            self.shown = None;
            return if std::mem::take(&mut self.given) { Step::Drop } else { Step::Wait };
        };
        self.missed = 0;
        let same = self.shown.is_some_and(|s| s.item == seen.item && (seen.lot.is_none() || s.lot == seen.lot));
        if !same {
            // Le clic qui l'a affiché a pu être vu juste avant.
            let fresh = self.since.filter(|at| !self.given && now.saturating_duration_since(*at) < TOGETHER);
            *self = Self { shown: Some(seen), since: Some(fresh.unwrap_or(now)), vague: usize::from(seen.lot.is_none()), ..Self::default() };
            // L'objet et sa quantité ne changent pas toujours en même temps à l'écran.
            return Step::Look;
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
        if self.given || self.hold.is_some_and(|until| until > now) {
            return Step::Wait;
        }
        self.hold = None;
        Step::Give { item: seen.item, lot, since: self.since.unwrap_or(now) }
    }

    /// Le prix demandé a été donné, ou la raison dite.
    pub fn given(&mut self, now: Instant) {
        (self.given, self.given_at) = (true, Some(now));
    }
    pub fn done(&self) -> bool {
        self.given
    }
    /// Un prix est attendu d'un instant à l'autre, ou vient d'être donné.
    pub fn busy(&self, now: Instant) -> bool {
        if self.given {
            return self.given_at.is_some_and(|at| now.saturating_duration_since(at) < WATCHED);
        }
         self.since.is_some_and(|at| now.saturating_duration_since(at) < GIVE_UP + REDRAW)
    }
}

/// Sans aucun autre tableau lu pour comparer, le temps que le jeu ait sûrement rempli le sien.
const FILLED: Duration = Duration::from_millis(1500);
/// Passé ce délai, le tableau ne changera plus.
pub const GIVE_UP: Duration = Duration::from_millis(2500);

/// Tableaux « Actuellement en vente » lus à l'écran. Le jeu change d'abord le nom de l'objet, et remplit son tableau ensuite :
/// entre les deux, les prix affichés sont ceux de l'objet d'avant.
#[derive(Debug, Default)]
pub struct Tables {
    item: Option<ItemId>,
    now: Option<Shown>,
    /// Dernier tableau lu pour un autre objet.
    other: Option<Shown>,
    /// Le tableau a changé depuis que l'objet est affiché.
    moved: bool,
    /// Il a déjà été reconnu comme celui de cet objet.
    trusted: bool,
    /// Celui de l'objet d'avant n'a jamais été reconnu : il peut encore arriver, sous le nom de celui-ci.
    pending: bool,
}

/// Même ligne, ou même prix moyen.
fn common(a: &Shown, b: &Shown) -> bool {
    a.average.is_some() && a.average == b.average || a.prices().iter().any(|row| b.prices().contains(row))
}

/// Une même taille de lot à deux prix, ou deux prix moyens : c'est un autre tableau, pas le même mieux ou moins bien lu.
fn contradicts(a: &Shown, b: &Shown) -> bool {
    a.average.zip(b.average).is_some_and(|(a, b)| a != b) || a.prices().iter().any(|x| b.prices().iter().any(|y| x.0 == y.0 && x.1 != y.1))
}

impl Tables {
    /// Un objet s'affiche. Le tableau du précédent n'a peut-être pas été lu : il n'y a alors rien à quoi comparer.
    pub fn enter(&mut self, item: ItemId) {
        if self.item != Some(item) {
            *self = Self { item: Some(item), other: self.now.take(), pending: self.item.is_some() && !self.trusted, ..Self::default() };
        }
    }

    pub fn see(&mut self, item: ItemId, shown: &Shown) {
        self.enter(item);
        self.moved |= self.now.as_ref().is_some_and(|before| !before.offers.is_empty() && !shown.offers.is_empty() && !common(before, shown));
        self.now = Some(shown.clone());
    }

    /// Ce tableau répond pour ce lot : son prix y est, ou personne n'en vend. Une ligne de moins peut encore s'ajouter : pas tout de suite.
    pub fn answers(shown: &Shown, lot: u32, age: Duration) -> bool {
        shown.empty || shown.offers.iter().any(|o| o.0 == lot) || shown.lacks(lot) && age >= FILLED
    }

    /// Le dernier tableau lu est-il celui de l'objet affiché ? `age` : depuis quand il l'est. `usual` : son prix moyen, d'après le jeu.
    pub fn sure(&mut self, age: Duration, usual: Option<u64>) -> bool {
        let Some(now) = &self.now else { return false };
        // Un prix moyen bouge peu d'un jour à l'autre : du simple au double, c'est celui d'un autre objet.
        if now.average.zip(usual).is_some_and(|(a, b)| a > b.saturating_mul(2) || b > a.saturating_mul(2)) {
            return false;
        }
        // Sans aucune ligne, il se remplit peut-être encore : il ne prouve rien pour la suite.
        if now.offers.is_empty() {
            return age >= FILLED && self.other.as_ref().is_none_or(|o| !common(o, now));
        }
        self.trusted |= (!self.pending || age >= FILLED) && match self.other.as_ref().filter(|o| !o.offers.is_empty() || o.average.is_some()) {
            // Deux objets bon marché peuvent avoir une ligne en commun, jamais tout le tableau.
            Some(other) => !common(other, now) || age >= GIVE_UP && contradicts(other, now),
            None => self.moved || age >= FILLED,
        };
        self.trusted
    }
}

/// Écart entre les offres d'un objet et son prix moyen, envoyés dans deux messages dont l'ordre varie.
const TOGETHER: Duration = Duration::from_secs(2);
/// Passé ce délai, le prix moyen ne viendra plus.
const ALONE: Duration = Duration::from_millis(1500);

/// Un premier affichage peut suivre de peu l'arrivée des offres.
const EARLY: Duration = Duration::from_millis(1500);
/// Le prix moyen d'un objet ne change pas d'un lot à l'autre : le jeu ne le redonne pas toujours.
const LASTING: Duration = Duration::from_secs(30);
/// La dernière fiche demandée par un personnage reste celle de l'objet affiché, un moment.
const KEPT: Duration = Duration::from_secs(60);

/// Plus rien ne demande une fiche aussi ancienne.
const FORGOTTEN: Duration = Duration::from_secs(600);

/// Ce que chaque compte a reçu pour chaque objet, et quand.
type Heard<T> = HashMap<(String, ItemId), (Instant, T)>;

/// Dernière fiche de chaque objet reçue par chaque compte, telle quelle.
#[derive(Default)]
pub struct Sheets {
    offers: Heard<BTreeMap<u32, Option<u64>>>,
    averages: Heard<u64>,
    /// Dernier objet demandé par chaque compte.
    last: HashMap<String, ItemId>,
}

impl Sheets {
    pub fn offers(&mut self, account: &str, item: ItemId, offers: BTreeMap<u32, Option<u64>>, now: Instant) {
        self.last.insert(account.into(), item);
        // Une soirée passée en HDV en laisserait des milliers.
        self.offers.retain(|_, (at, _)| now.saturating_duration_since(*at) < FORGOTTEN);
        self.averages.retain(|_, (at, _)| now.saturating_duration_since(*at) < FORGOTTEN);
        self.offers.insert((account.into(), item), (now, offers));
    }
    pub fn average(&mut self, account: &str, item: ItemId, price: u64, now: Instant) {
        self.averages.insert((account.into(), item), (now, price));
    }
    /// Fiche de l'objet affiché depuis `since` : reçue avec lui, ou la dernière demandée quand seule la quantité a changé.
    pub fn current(&self, account: &str, item: ItemId, since: Instant, now: Instant) -> Option<Sheet> {
        let old = now.checked_sub(KEPT)?;
        let early = since.checked_sub(EARLY).unwrap_or(since);
        let from = if self.last.get(account) == Some(&item) { old } else { early.max(old) };
        self.since(account, item, from, now)
    }
    /// Fiche reçue depuis `since`, jamais une valeur gardée d'avant. `None` aussi tant que le prix moyen peut encore arriver.
    pub fn since(&self, account: &str, item: ItemId, since: Instant, now: Instant) -> Option<Sheet> {
        let key = (account.to_string(), item);
        let (at, offers) = self.offers.get(&key).filter(|(at, _)| *at >= since)?;
        let average = self.averages.get(&key).filter(|(seen, _)| *seen + LASTING > *at).map(|(_, price)| *price);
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
        /// Un regard après ce temps. Un prix demandé est donné.
        fn after(&mut self, ms: u64, sight: Option<(ItemId, Option<u32>)>) -> &'static str {
            self.now += Duration::from_millis(ms);
            match self.follow.see(sight.map(|(item, lot)| Chosen { item, lot }), self.now) {
                Step::Wait => "rien",
                Step::Look => "change",
                Step::Drop => "retire",
                Step::End => "fin",
                Step::Unsure(_) => "pas sûr",
                Step::Give { lot, since, .. } => {
                    assert!(self.now - since < TOGETHER, "les offres du clic comptent, pas celles d'avant");
                    self.follow.given(self.now);
                    match lot { 1 => "x1", 10 => "x10", 100 => "x100", _ => "x1000" }
                }
            }
        }
        fn looks(&mut self, sights: &[Option<(ItemId, Option<u32>)>]) -> Vec<&'static str> {
            sights.iter().map(|s| self.after(100, *s)).collect()
        }
    }
    const fn lot(item: ItemId, n: u32) -> Option<(ItemId, Option<u32>)> {
        Some((item, Some(n)))
    }

    #[test]
    fn mettre_124_objets_en_vente() {
        let mut h = Hdv::new();
        assert_eq!(h.looks(&[lot(7, 100), lot(7, 100), lot(7, 100)]), ["change", "x100", "rien"]);
        // Le clic est vu avant que le jeu ne change la quantité : le prix du lot de 100 ne revient pas.
        h.follow.click(h.now);
        assert_eq!(h.looks(&[lot(7, 100), lot(7, 100), lot(7, 10), lot(7, 10), lot(7, 10)]), ["rien", "rien", "change", "x10", "rien"]);
        // Deuxième lot de 10 : rien ne change à l'écran, mais le clic suffit.
        h.follow.click(h.now);
        assert_eq!(h.looks(&[lot(7, 10), lot(7, 10), lot(7, 10), lot(7, 10), lot(7, 10)]), ["rien", "rien", "rien", "x10", "rien"]);
        // De nouvelles offres du même objet : l'attente est plus courte, mais la quantité peut encore changer.
        h.follow.click(h.now);
        assert!(!h.follow.offers(7, h.now));
        assert_eq!(h.looks(&[lot(7, 10), lot(7, 1), lot(7, 1)]), ["rien", "change", "x1"]);
        h.follow.click(h.now);
        assert!(!h.follow.offers(7, h.now) && h.follow.busy(h.now));
        assert_eq!(h.looks(&[lot(7, 1), lot(7, 1)]), ["rien", "x1"]);
        // Sans clic, rien ne va changer.
        assert!(!h.follow.offers(7, h.now));
        assert_eq!(h.looks(&[lot(7, 1)]), ["x1"]);
    }
    #[test]
    fn d_un_objet_a_l_autre() {
        let mut h = Hdv::new();
        assert_eq!(h.looks(&[lot(7, 1), lot(7, 1), lot(8, 1), lot(8, 1), lot(7, 1), lot(7, 1)]), ["change", "x1", "change", "x1", "change", "x1"]);
        // Les offres du suivant arrivent alors que l'ancien est encore affiché.
        assert!(h.follow.offers(8, h.now));
        assert_eq!(h.looks(&[lot(7, 1), lot(7, 1), lot(7, 1), lot(8, 1), lot(8, 1)]), ["rien", "rien", "rien", "change", "x1"]);
        // Nom déjà changé, quantité pas encore : deux regards doivent dire pareil.
        assert_eq!(h.looks(&[lot(7, 1), lot(7, 100), lot(7, 100)]), ["change", "change", "x100"]);
        h.now += FAR;
        assert_eq!(h.looks(&[lot(7, 100)]), ["rien"]);
        h.follow.renew(h.now);
        assert_eq!(h.looks(&[lot(7, 100)]), ["x100"]);
    }
    #[test]
    fn quantite_illisible() {
        let mut h = Hdv::new();
        let vague = Some((7, None));
        assert_eq!(h.looks(&[lot(7, 1), lot(7, 1), vague, lot(7, 1)]), ["change", "x1", "rien", "rien"], "une lecture ratée ne change rien");
        assert_eq!(h.looks(&[vague; 7]), ["rien", "retire", "rien", "rien", "rien", "pas sûr", "rien"]);
        assert_eq!(h.looks(&[lot(7, 1), lot(7, 1)]), ["x1", "rien"], "redevenue lisible, même sans avoir changé");
    }
    #[test]
    fn onglet_ferme() {
        let mut h = Hdv::new();
        assert_eq!(h.looks(&[lot(7, 1), lot(7, 1), None, None, lot(7, 1)]), ["change", "x1", "rien", "rien", "rien"], "une liste ouverte le cache un instant");
        let seen = h.looks(&[None; 9]);
        assert_eq!((seen[2], seen[8], seen.iter().filter(|s| **s == "rien").count()), ("retire", "fin", 7));
        assert_eq!(h.looks(&[lot(7, 1), lot(7, 1)]), ["change", "x1"]);
        h.looks(&[None; 4]);
        h.now += FAR;
        assert_eq!(h.looks(&[lot(7, 1), lot(7, 1)]), ["change", "x1"], "les offres d'il y a une minute ne valent plus");
    }
    #[test]
    fn le_tableau_de_l_objet_d_avant_n_est_pas_cru() {
        let table = |average: Option<u64>, rows: &[(u32, u64)]| Shown { offers: rows.iter().map(|(l, p)| (*l, *p, Default::default())).collect(), average, ..Shown::default() };
        let ms = Duration::from_millis;
        let (iron, wood) = (table(Some(100), &[(1, 100), (10, 950)]), table(Some(5000), &[(1, 5000)]));
        let mut t = Tables::default();
        t.see(7, &iron);
        assert!(!t.sure(ms(300), None) && t.sure(FILLED, None), "premier objet : rien à comparer");
        t.see(8, &iron);
        assert!(!t.sure(ms(300), None) && !t.sure(FAR, None), "nom changé, tableau pas encore");
        // Une ligne sur deux échappe à la lecture : c'est toujours l'ancien.
        t.see(8, &table(None, &[(10, 950)]));
        assert!(!t.sure(FILLED, None) && !t.sure(GIVE_UP, None), "moins bien lu n'est pas un autre tableau");
        t.see(8, &wood);
        assert!(t.sure(ms(300), None));
        assert!(!t.sure(FAR, Some(100)) && t.sure(ms(300), Some(4000)), "prix moyen connu par le jeu");
        // Le premier n'avait pas été lu à temps, mais le tableau a changé sous nos yeux.
        let mut t = Tables::default();
        t.see(8, &iron);
        t.see(8, &wood);
        assert!(t.sure(ms(300), None));
        // Un objet affiché trop peu pour être lu, entre les deux : le tableau peut être le sien.
        let mut t = Tables::default();
        t.see(9, &wood);
        t.enter(7);
        t.enter(8);
        t.see(8, &iron);
        assert!(!t.sure(ms(300), None));
        t.see(8, &table(Some(300), &[(1, 300)]));
        assert!(!t.sure(ms(300), None) && t.sure(FILLED, None), "celui d'un objet sauté peut encore arriver");
        t.enter(8);
        assert!(t.sure(ms(0), None), "un autre lot du même objet : déjà reconnu");
        // Le tableau se vide entre deux objets, puis se remplit avec celui d'avant, puis avec le bon.
        let mut t = Tables::default();
        t.see(8, &iron);
        assert!(t.sure(FILLED, None));
        t.enter(9);
        t.see(9, &table(None, &[]));
        assert!(!t.sure(ms(300), None) && t.sure(FILLED, None), "personne n'en vend : seulement après un moment");
        t.see(9, &iron);
        assert!(!t.sure(ms(600), None));
        t.see(9, &wood);
        assert!(t.sure(ms(700), None));
        // Deux objets bon marché au même prix à l'unité.
        let mut t = Tables::default();
        t.see(8, &wood);
        t.see(9, &table(Some(5100), &[(1, 5000)]));
        assert!(!t.sure(FILLED, None) && t.sure(GIVE_UP, None));
    }
    #[test]
    fn la_derniere_fiche_sert_quand_la_quantite_change() {
        let start = Instant::now() + FAR * 10;
        let at = |s| start + Duration::from_secs(s);
        let mut s = Sheets::default();
        s.offers("Prune", 7, BTreeMap::from([(1, Some(70))]), start);
        s.average("Prune", 7, 65, start);
        let has = |s: &Sheets, account, item, since, now| s.current(account, item, at(since), at(now)).is_some();
        assert!(has(&s, "Prune", 7, 1, 1) && has(&s, "Prune", 7, 30, 30), "seule la quantité a changé");
        assert!(!has(&s, "Prune", 7, 61, 61) && !has(&s, "Prune", 7, 0, 600) && !has(&s, "Kiwi", 7, 1, 1));
        s.offers("Prune", 8, BTreeMap::new(), at(10));
        assert!(!has(&s, "Prune", 7, 30, 30), "un autre objet a été demandé depuis");
    }
    #[test]
    fn les_vieilles_fiches_ne_s_accumulent_pas() {
        let start = Instant::now();
        let mut s = Sheets::default();
        for item in 0..5000 {
            let now = start + Duration::from_secs(u64::from(item));
            s.average("Kiwi-Bleu", item, 5, now);
            s.offers("Kiwi-Bleu", item, BTreeMap::from([(1, Some(5))]), now);
        }
        assert!(s.offers.len() <= 600 && s.averages.len() <= 600, "{}", s.offers.len());
        let now = start + Duration::from_secs(5000);
        assert!(s.current("Kiwi-Bleu", 4999, now, now).is_some(), "la dernière reste");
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
