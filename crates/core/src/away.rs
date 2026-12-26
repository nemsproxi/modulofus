//! « Pendant ton absence » : ce qui a quitté l'HDV depuis la dernière fois qu'un personnage a été vu. Le journal des ventes
//! dit quoi ; ici, seulement quand, et ce que le joueur n'a pas encore lu.

use crate::catalog::ItemId;
use crate::files;
use crate::trades::{State, Trade};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Sans nouvelles depuis ce temps, le personnage était absent.
const GAP: i64 = 1800;
/// Les ventes faites sans lui sont annoncées d'un coup à la connexion.
const ARRIVING: i64 = 120;
/// Entre deux écritures quand rien d'autre n'a changé que l'heure.
const SAVED: i64 = 300;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Note {
    /// Dernière fois que ce personnage a fait quelque chose. Une vente annoncée ne le dit pas : il est peut-être resté connecté.
    #[serde(deserialize_with = "files::moment")]
    seen: i64,
    /// Début de l'absence, et retour. Zéro : pas encore d'absence connue.
    #[serde(deserialize_with = "files::moment")]
    since: i64,
    #[serde(deserialize_with = "files::moment")]
    back: i64,
    /// HDV déjà rouverts depuis ce retour.
    opened: BTreeSet<String>,
    /// Bilan lu jusqu'ici.
    #[serde(deserialize_with = "files::moment")]
    read: i64,
    /// Lots pas encore lus : ligne du journal et date où elle s'est fermée.
    lots: BTreeSet<(u32, i64)>,
}

/// Lots identiques.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Lot {
    /// Lignes du journal.
    pub ids: Vec<u32>,
    pub item: ItemId,
    pub quantity: u64,
    /// Prix d'un lot.
    pub price: u64,
    /// Faux : revenu sans être vendu.
    pub sold: bool,
    /// Vente déduite de sa disparition : le joueur l'a peut-être repris.
    pub guessed: bool,
}

/// Bilan d'un personnage, pas encore lu.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Back {
    pub name: String,
    pub since: i64,
    /// À rendre à `read` : ce qui arrive ensuite n'a pas été montré.
    pub until: i64,
    pub earned: u64,
    pub sold: usize,
    pub unsold: usize,
    /// Une vente au moins est déduite.
    pub guessed: bool,
    /// Les ventes d'abord, les plus grosses en tête.
    pub lots: Vec<Lot>,
}

pub struct Away {
    notes: BTreeMap<String, Note>,
    path: PathBuf,
    writable: bool,
    saved: i64,
}

impl Away {
    /// Abîmé, ce fichier ne coûte qu'un bilan : rien à dire au joueur.
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("absences.json");
        let loaded = files::load(&path, |t| serde_json::from_str(t).map_err(|e| e.to_string()));
        Self { notes: loaded.value.unwrap_or_default(), path, writable: loaded.writable, saved: 0 }
    }

    /// Le jeu parle de ce personnage. À appeler avant de noter ce qu'il dit. `active` : pas seulement pour annoncer une vente.
    /// `trades` : tout le journal.
    pub fn heard(&mut self, who: &str, active: bool, trades: &[Trade], now: i64) {
        if who.is_empty() {
            return;
        }
        let new = !self.notes.contains_key(who);
        let note = self.notes.entry(who.into()).or_default();
        if new {
            // Avant cette version : le journal dit au moins quand il a touché à ses ventes.
            note.seen = trades.iter().filter(|t| t.seller() == who).map(|t| t.closed_at.unwrap_or(0).max(t.priced_at())).max().unwrap_or(now);
        }
        let gone = now - note.seen > GAP;
        if gone {
            if note.lots.is_empty() || note.since == 0 {
                note.since = note.seen;
            }
            note.back = now;
            note.opened.clear();
            // Vendu juste après sa dernière action : il était déjà parti.
            let from = note.seen.max(note.read);
            note.lots.extend(trades.iter().filter(|t| t.uid.is_some() && t.seller() == who && kind(t).is_some()).filter_map(|t| Some((t.id, t.closed_at.filter(|at| *at > from)?))));
        }
        if active {
            note.seen = now;
        }
        if gone || now - self.saved > SAVED || now < self.saved {
            self.save(now);
        }
    }

    /// Des lots viennent d'être soldés dans le journal. `place` : sa liste dans cet HDV vient d'arriver. Sans elle, c'est
    /// une vente annoncée.
    pub fn settled(&mut self, who: &str, place: Option<&str>, trades: &[Trade], now: i64) {
        if who.is_empty() && place.is_none() {
            // Annoncé avant que le personnage soit connu : le lot soldé dit qui vendait.
            let sellers: BTreeSet<&str> = trades.iter().filter(|t| t.closed_at == Some(now) && t.uid.is_some()).map(Trade::seller).filter(|s| !s.is_empty()).collect();
            for seller in sellers {
                self.heard(seller, false, trades, now);
                self.settled(seller, None, trades, now);
            }
            return;
        }
        let Some(note) = self.notes.get_mut(who).filter(|n| n.since > 0) else { return };
        // Ensuite, il est là : ses ventes ne sont plus une surprise.
        let away = match place {
            Some(place) => note.opened.insert(place.into()),
            None => now - note.back <= ARRIVING,
        };
        let before = note.lots.len();
        if away {
            let closed = trades.iter().filter(|t| t.closed_at == Some(now) && t.uid.is_some() && t.seller() == who);
            note.lots.extend(closed.filter(|t| place.is_none_or(|p| t.place == p) && kind(t).is_some()).map(|t| (t.id, now)));
        }
        if place.is_some() && away || note.lots.len() != before {
            self.save(now);
        }
    }

    /// Bilans à lire, le plus gros gain d'abord. Une vente corrigée depuis dans le journal n'y est plus.
    pub fn view(&self, trades: &[Trade]) -> Vec<Back> {
        let mut list: Vec<Back> = self.notes.iter().filter(|(_, n)| !n.lots.is_empty()).filter_map(|(name, n)| back(name, n, trades)).collect();
        list.sort_by_key(|b| std::cmp::Reverse(b.earned));
        list
    }

    /// Lu par le joueur.
    pub fn read(&mut self, who: &str, until: i64, now: i64) {
        if let Some(note) = self.notes.get_mut(who) {
            note.lots.retain(|(_, at)| *at > until);
            note.read = note.read.max(until);
            self.save(now);
        }
    }

    fn save(&mut self, now: i64) {
        self.saved = now;
        if self.writable {
            // Au pire, un bilan revient une fois de trop.
            let _ = files::save(&self.path, &self.notes);
        }
    }
}

/// Vendu, ou revenu au bout des 28 jours. `None` : le joueur l'a repris, ou il est encore en vente.
fn kind(t: &Trade) -> Option<bool> {
    let ended = || t.closed_at.zip(t.ends).is_some_and(|(closed, ends)| closed >= ends - 60);
    match t.state {
        State::Sold => Some(true),
        State::Withdrawn if ended() => Some(false),
        _ => None,
    }
}

fn back(name: &str, note: &Note, trades: &[Trade]) -> Option<Back> {
    let mut lots: Vec<Lot> = Vec::new();
    let mut until = 0;
    for t in trades.iter().filter(|t| t.closed_at.is_some_and(|at| note.lots.contains(&(t.id, at)))) {
        let Some(sold) = kind(t) else { continue };
        until = until.max(t.closed_at?);
        match lots.iter_mut().find(|l| (l.item, l.quantity, l.price, l.sold, l.guessed) == (t.item, t.quantity, t.price, sold, t.guessed)) {
            Some(same) => same.ids.push(t.id),
            None => lots.push(Lot { ids: vec![t.id], item: t.item, quantity: t.quantity, price: t.price, sold, guessed: t.guessed }),
        }
    }
    let worth = |l: &Lot| l.price.saturating_mul(l.ids.len() as u64);
    lots.sort_by_key(|l| (!l.sold, std::cmp::Reverse(worth(l)), l.item));
    if lots.is_empty() {
        return None;
    }
    let count = |sold: bool| lots.iter().filter(|l| l.sold == sold).map(|l| l.ids.len()).sum();
    let (sold, unsold) = (count(true), count(false));
    let earned = lots.iter().filter(|l| l.sold).map(worth).sum();
    Some(Back { name: name.into(), since: note.since, until, earned, sold, unsold, guessed: lots.iter().any(|l| l.guessed), lots })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trades::{TradeChange, Trades};
    use crate::wire::{Listing, SALE_LASTS};

    const IRON: ItemId = 312;
    const HOUR: i64 = 3600;
    const T: i64 = 90_000_000;
    const PLACE: &str = "Prune|1";

    struct Bench {
        away: Away,
        book: Trades,
        dir: tempfile::TempDir,
    }
    fn lot(uid: u64, price: u64, left: i64) -> Listing {
        Listing { uid, item: IRON, quantity: 100, price, left }
    }
    impl Bench {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            Self { away: Away::open(dir.path()), book: Trades::open(dir.path()).0, dir }
        }
        /// Prune ouvre un HDV qui contient ceci.
        fn list(&mut self, place: &str, lots: &[Listing], now: i64, sure: bool) {
            self.away.heard("Prune", true, self.book.all(), now);
            self.book.listings(lots, place, 200, now, sure).unwrap();
            self.away.settled("Prune", Some(place), self.book.all(), now);
        }
        fn sold(&mut self, price: u64, now: i64) {
            self.away.heard("Prune", false, self.book.all(), now);
            self.book.sold("Prune", IRON, 100, price, now).unwrap();
            self.away.settled("Prune", None, self.book.all(), now);
        }
        fn view(&self) -> Vec<Back> {
            self.away.view(self.book.all())
        }
        /// Gagné, vendus, revenus, déduit.
        fn brief(&self) -> Vec<(u64, usize, usize, bool)> {
            self.view().iter().map(|b| (b.earned, b.sold, b.unsold, b.guessed)).collect()
        }
    }

    #[test]
    fn ce_qui_manque_au_retour_est_vendu_ou_revenu() {
        let mut b = Bench::new();
        b.list(PLACE, &[lot(1, 500, SALE_LASTS), lot(2, 500, SALE_LASTS), lot(3, 900, 5 * HOUR), lot(4, 70, SALE_LASTS)], T, false);
        assert!(b.view().is_empty(), "première fois : rien à comparer");
        b.list(PLACE, &[lot(4, 70, SALE_LASTS)], T + 9 * HOUR, false);
        assert_eq!(b.brief(), [(1000, 2, 1, true)]);
        let back = &b.view()[0];
        assert_eq!((back.name.as_str(), back.since, back.lots.len(), back.lots[0].ids.len()), ("Prune", T, 2, 2), "lots identiques ensemble");
        assert!(back.lots[0].sold && !back.lots[1].sold && !back.lots[1].guessed);
        // Le joueur en avait repris un.
        let id = back.lots[0].ids[0];
        b.book.apply(TradeChange::NotSold(id), 200, T + 9 * HOUR + 9).unwrap();
        assert_eq!(b.brief(), [(500, 1, 1, true)]);
    }
    #[test]
    fn lu_une_seule_fois_meme_apres_un_redemarrage() {
        let mut b = Bench::new();
        b.list(PLACE, &[lot(1, 500, SALE_LASTS)], T, false);
        b.list("Prune|2", &[lot(2, 60, SALE_LASTS)], T, false);
        let home = T + 9 * HOUR;
        b.list(PLACE, &[], home, false);
        b.away = Away::open(b.dir.path());
        let until = b.view()[0].until;
        // Un second HDV est ouvert pendant qu'il lit.
        b.list("Prune|2", &[], home + 60, false);
        b.away.read("Prune", until, home + 70);
        assert_eq!(b.brief(), [(60, 1, 0, true)], "pas encore montré");
        b.away.read("Prune", home + 60, home + 80);
        b.away = Away::open(b.dir.path());
        assert!(b.view().is_empty());
    }
    #[test]
    fn ce_qui_se_vend_devant_lui_n_est_pas_une_absence() {
        let mut b = Bench::new();
        b.list(PLACE, &[lot(1, 500, SALE_LASTS), lot(2, 60, SALE_LASTS), lot(3, 70, SALE_LASTS), lot(4, 80, SALE_LASTS)], T, false);
        b.sold(500, T + 600);
        b.away.heard("Prune", true, b.book.all(), T + 700);
        assert!(b.view().is_empty(), "il jouait");
        // Annoncé à la connexion : certain. Vendu plus tard sous ses yeux : pas dans le bilan.
        let home = T + 9 * HOUR;
        b.away.heard("Prune", true, b.book.all(), home);
        b.sold(60, home);
        b.sold(70, home + 1700);
        assert_eq!(b.brief(), [(60, 1, 0, false)]);
        // Première liste depuis le retour, puis une autre.
        b.list(PLACE, &[], home + 1800, true);
        assert_eq!(b.brief(), [(140, 2, 0, false)]);
        b.book.listed(&lot(5, 999, SALE_LASTS), PLACE, 200, home + 1900).unwrap();
        b.list(PLACE, &[], home + 2000, true);
        assert_eq!(b.brief(), [(140, 2, 0, false)]);
    }
    #[test]
    fn une_nuit_sans_se_deconnecter() {
        let mut b = Bench::new();
        let lots: Vec<_> = (1..=7).map(|i| lot(i, 100 * i, SALE_LASTS)).collect();
        b.list(PLACE, &lots, T, false);
        for (i, minutes) in [(1, 10), (2, 60), (3, 70), (4, 80), (5, 140), (6, 150)] {
            b.sold(100 * i, T + minutes * 60);
        }
        assert_eq!((b.brief(), b.view()[0].since), (vec![(2100, 6, 0, false)], T));
        // Lu sans toucher au jeu : ce qui l'a été ne revient pas.
        b.away.read("Prune", b.view()[0].until, T + 3 * HOUR);
        b.sold(700, T + 4 * HOUR);
        assert_eq!(b.brief(), [(700, 1, 0, false)]);
        b.list(PLACE, &[], T + 9 * HOUR, true);
        assert_eq!(b.brief(), [(700, 1, 0, false)]);
    }
    #[test]
    fn annonce_avant_que_le_personnage_soit_connu() {
        let mut b = Bench::new();
        b.list(PLACE, &[lot(1, 500, SALE_LASTS), lot(2, 60, SALE_LASTS)], T, false);
        let home = T + 9 * HOUR;
        // Le titre de la fenêtre ne dit pas encore qui c'est.
        b.away.heard("", true, b.book.all(), home);
        b.book.sold("", IRON, 100, 500, home).unwrap();
        b.away.settled("", None, b.book.all(), home);
        assert_eq!((b.brief(), b.view()[0].since), (vec![(500, 1, 0, false)], T));
        b.list(PLACE, &[], home + 60, true);
        assert_eq!((b.brief(), b.view()[0].since), (vec![(560, 2, 0, false)], T));
    }
    #[test]
    fn deux_absences_sans_lire_se_suivent() {
        let mut b = Bench::new();
        b.list(PLACE, &[lot(1, 500, SALE_LASTS), lot(2, 60, SALE_LASTS)], T, false);
        b.list(PLACE, &[lot(2, 60, SALE_LASTS)], T + 9 * HOUR, false);
        b.list(PLACE, &[], T + 20 * HOUR, false);
        assert_eq!((b.brief(), b.view()[0].since), (vec![(560, 2, 0, true)], T));
        b.away.read("Prune", T + 20 * HOUR, T + 20 * HOUR + 5);
        b.list(PLACE, &[lot(3, 9, SALE_LASTS)], T + 20 * HOUR + 60, false);
        b.list(PLACE, &[], T + 30 * HOUR, false);
        assert_eq!((b.brief(), b.view()[0].since), (vec![(9, 1, 0, true)], T + 20 * HOUR + 60));
    }
    #[test]
    fn une_premiere_nuit_se_compare_au_journal() {
        let mut b = Bench::new();
        b.book.listings(&[lot(1, 500, SALE_LASTS)], PLACE, 200, T, false).unwrap();
        b.list(PLACE, &[], T + 9 * HOUR, false);
        assert_eq!((b.brief(), b.view()[0].since), (vec![(500, 1, 0, true)], T));
        // Un autre personnage n'est pas concerné.
        b.away.heard("Kiwi-Bleu", true, b.book.all(), T + 9 * HOUR);
        assert_eq!(b.view().len(), 1);
    }
    #[test]
    fn une_vente_confirmee_par_le_chat_n_est_plus_deduite() {
        let mut b = Bench::new();
        b.list(PLACE, &[lot(1, 500, SALE_LASTS)], T, false);
        b.list(PLACE, &[], T + 9 * HOUR, false);
        let seen = crate::screen::ChatTrade { item: IRON, quantity: 100, price: 500, bought: false, minute: 700 };
        assert_eq!(b.book.follow_chat(&[seen], "Prune", 200, T + 9 * HOUR, T + 9 * HOUR).unwrap(), 0);
        assert_eq!(b.brief(), [(500, 1, 0, false)]);
    }
}
