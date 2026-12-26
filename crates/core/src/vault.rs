//! Kamas en banque : le jeu y verse le prix de chaque lot vendu et le joueur en dépose, mais rien ne dit jamais combien il y en a.

use crate::files;
use crate::trades::{State, Trade};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Écart, en secondes, entre les deux côtés d'un échange.
pub const LINK: i64 = 60;
/// Kamas sortis d'un coup, sans raison connue : à partir d'ici, ils sont peut-être en banque. En dessous, c'est une dépense.
pub const BIG: u64 = 100_000;
/// Ce qui est plus récent peut encore se compléter : ce n'est pas encore noté.
const SETTLED: i64 = 120;
/// Au-delà, une vente notée ne revient plus en arrière.
const KEPT: i64 = 30 * 86_400;

/// Sans rien de nouveau, le fichier n'est pas réécrit plus souvent.
const REWRITTEN: i64 = 3600;

/// Kamas du sac qui montent ou qui baissent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Move {
    pub name: String,
    pub at: i64,
    pub change: i64,
    /// Rien n'était suivi juste avant : il a pu se passer autre chose entre les deux montants.
    pub cut: bool,
    /// Payés pour un achat en HDV.
    pub paid: bool,
}

/// Mouvements d'un personnage à l'autre du joueur : rien n'est gagné ni dépensé.
pub fn given(moves: &[Move]) -> Vec<bool> {
    let mut amounts: HashMap<i64, Vec<&Move>> = HashMap::new();
    for m in moves {
        amounts.entry(m.change).or_default().push(m);
    }
    let back = |m: &Move| amounts.get(&-m.change).is_some_and(|l| l.iter().any(|o| o.name != m.name && (o.at - m.at).abs() <= LINK));
    moves.iter().map(back).collect()
}

/// Ce qu'un personnage a sans doute en banque.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bank {
    /// Argent de ses ventes.
    pub sales: u64,
    /// Déposés, d'après le joueur.
    pub kept: u64,
    /// Sortis de son sac : déposés ou dépensés, seul le joueur le sait.
    pub unsure: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// Tout est compté jusque-là.
    at: i64,
    amounts: BTreeMap<String, u64>,
    /// Ventes comptées, et leur prix.
    sales: BTreeMap<u32, u64>,
    kept: BTreeMap<String, u64>,
    unsure: BTreeMap<String, u64>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum What {
    Sold(u32, u64),
    Came(u64),
    Left(u64),
    Cut,
}

pub struct Vault {
    path: PathBuf,
    saved: Saved,
    /// Ce que dit le fichier s'arrête là.
    written: i64,
}

impl Vault {
    /// Rien n'est supposé des ventes d'avant : leur argent a pu être retiré.
    pub fn open(dir: &Path, now: i64) -> Self {
        let path = dir.join("banque.json");
        let saved = files::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok());
        Self { path, saved: saved.unwrap_or(Saved { at: now, ..Saved::default() }), written: 0 }
    }

    /// Le joueur a tout retiré. `here` : personnages concernés.
    pub fn empty(&mut self, trades: &[Trade], moves: &[Move], here: impl Fn(&str) -> bool, now: i64) -> Result<(), String> {
        self.answer(trades, moves, now, |saved| {
            saved.amounts.retain(|name, _| !here(name));
            saved.kept.retain(|name, _| !here(name));
        })
    }

    /// Le joueur dit où sont passés les kamas sortis des sacs : en banque, ou dépensés.
    pub fn settle(&mut self, trades: &[Trade], moves: &[Move], here: impl Fn(&str) -> bool, now: i64, banked: bool) -> Result<(), String> {
        self.answer(trades, moves, now, |saved| {
            for (name, amount) in saved.unsure.iter_mut().filter(|(name, _)| here(name)) {
                let amount = std::mem::take(amount);
                *saved.kept.entry(name.clone()).or_default() += if banked { amount } else { 0 };
            }
        })
    }

    fn answer(&mut self, trades: &[Trade], moves: &[Move], now: i64, change: impl FnOnce(&mut Saved)) -> Result<(), String> {
        self.follow(trades, moves, now)?;
        // Ce qui vient de bouger est compté, pour ne pas revenir.
        self.saved.run(trades, moves, now);
        change(&mut self.saved);
        files::save(&self.path, &self.saved).map_err(|e| format!("Kamas en banque non enregistrés : {e}"))
    }

    /// Les mouvements de kamas utiles à `follow` commencent là.
    pub fn since(&self) -> i64 {
        self.saved.at - LINK
    }

    /// Ce que chaque personnage a sans doute en banque.
    pub fn follow(&mut self, trades: &[Trade], moves: &[Move], now: i64) -> Result<BTreeMap<String, Bank>, String> {
        let before = self.saved.clone();
        // L'horloge du PC a pu reculer.
        self.saved.at = self.saved.at.min(now);
        self.saved.run(trades, moves, now - SETTLED);
        if self.saved != (Saved { at: self.saved.at, ..before }) || (self.saved.at - self.written).abs() > REWRITTEN {
            files::save(&self.path, &self.saved).map_err(|e| format!("Kamas en banque non enregistrés : {e}"))?;
            self.written = self.saved.at;
        }
        let mut live = self.saved.clone();
        live.run(trades, moves, now);
        let mut all: BTreeMap<String, Bank> = BTreeMap::new();
        live.amounts.into_iter().for_each(|(name, n)| all.entry(name).or_default().sales = n);
        live.kept.into_iter().for_each(|(name, n)| all.entry(name).or_default().kept = n);
        live.unsure.into_iter().for_each(|(name, n)| all.entry(name).or_default().unsure = n);
        Ok(all)
    }
}

impl Saved {
    fn run(&mut self, trades: &[Trade], moves: &[Move], to: i64) {
        if to <= self.at {
            return;
        }
        // Une vente déduite à tort : le lot était encore là, ou repris.
        for t in trades.iter().filter(|t| t.state != State::Sold) {
            if let Some(price) = self.sales.remove(&t.id) {
                let amount = self.amounts.entry(t.seller().to_string()).or_default();
                *amount = amount.saturating_sub(price);
            }
        }
        let span = |at: i64| at > self.at && at <= to;
        let sold = trades.iter().filter(|t| t.state == State::Sold && !t.seller().is_empty() && !self.sales.contains_key(&t.id));
        let sold = sold.filter_map(|t| t.closed_at.filter(|at| span(*at)).map(|at| (at, t.seller(), What::Sold(t.id, t.price))));
        // Donnés par un autre de ses personnages, ils ne viennent pas de la banque. Donnés à un autre, ils n'y vont pas.
        let alone = moves.iter().zip(given(moves)).filter(|(m, given)| !given && span(m.at)).map(|(m, _)| m);
        let moved = alone.filter_map(|m| match m.change {
            1.. => Some(What::Came(m.change as u64)),
            // Sans suivi, ce sont peut-être des achats.
            _ if m.cut || m.change.unsigned_abs() < BIG || spent(m, trades) => None,
            _ => Some(What::Left(m.change.unsigned_abs())),
        }.map(|what| (m.at, m.name.as_str(), what)));
        let mut events: Vec<(i64, &str, What)> = sold.chain(moved).collect();
        // Il a pu tout retirer sans que rien ne le dise : seules les ventes annoncées à ce retour sont sûres.
        events.extend(moves.iter().filter(|m| m.cut && span(m.at)).map(|m| (m.at, m.name.as_str(), What::Cut)));
        events.sort_by_key(|(at, _, what)| (*at, *what));
        for (at, name, what) in events {
            match what {
                What::Cut => {
                    let new = |t: &&Trade| t.seller() == name && self.sales.contains_key(&t.id) && t.closed_at.is_some_and(|sold| (at - LINK..=at).contains(&sold));
                    let sure: u64 = trades.iter().filter(new).map(|t| t.price).sum();
                    if let Some(own) = self.amounts.get_mut(name) {
                        *own = sure.min(*own);
                    }
                }
                What::Sold(id, amount) => {
                    *self.amounts.entry(name.to_string()).or_default() += amount;
                    self.sales.insert(id, amount);
                }
                What::Came(amount) => self.take(name, amount),
                What::Left(amount) => *self.unsure.entry(name.to_string()).or_default() += amount,
            }
        }
        for list in [&mut self.amounts, &mut self.kept, &mut self.unsure] {
            list.retain(|_, amount| *amount > 0);
        }
        let recent = |id: &u32| trades.iter().any(|t| t.id == *id && t.closed_at.is_some_and(|at| at > to - KEPT));
        self.sales.retain(|id, _| recent(id));
        self.at = to;
    }

    /// Le reste d'un gros retrait vide la banque d'un autre personnage : ceux d'un même compte la partagent.
    fn take(&mut self, name: &str, amount: u64) {
        // Tout juste ce qui était sorti : il revient, ou un autre de ses personnages l'avait reçu sans être suivi.
        if let Some(same) = self.unsure.values_mut().find(|n| **n == amount) {
            *same = 0;
            return;
        }
        let mut left = amount;
        if let Some(own) = self.amounts.get_mut(name) {
            let part = left.min(*own);
            (*own, left) = (*own - part, left - part);
        }
        for other in self.amounts.values_mut().filter(|n| **n > 0) {
            if left >= *other {
                left -= std::mem::take(other);
            }
        }
        // Un petit gain ne vient pas de ce qui a été déposé.
        for list in [&mut self.kept, &mut self.unsure] {
            for own in [true, false] {
                for (_, n) in list.iter_mut().filter(|(who, _)| (who.as_str() == name) == own) {
                    if left >= (*n).min(BIG) {
                        let part = left.min(*n);
                        (*n, left) = (*n - part, left - part);
                    }
                }
            }
        }
    }
}

/// Un achat, ou la taxe de lots mis en vente au même moment.
fn spent(m: &Move, trades: &[Trade]) -> bool {
    let near = |at: i64| (at - m.at).abs() <= LINK;
    let amount = m.change.unsigned_abs();
    let bought = || trades.iter().any(|t| t.state == State::Bought && t.price == amount && near(t.at));
    let taxes = || trades.iter().filter(|t| t.seller() == m.name && near(t.priced_at())).map(|t| t.fees).sum::<u64>();
    m.paid || bought() || amount <= taxes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trades::{TradeChange, Trades};
    use crate::wire::{Listing, SALE_LASTS};

    const NOW: i64 = 1_800_000_000;

    struct Bench {
        book: Trades,
        moves: Vec<Move>,
        vault: Vault,
        dir: tempfile::TempDir,
    }
    fn bench() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        Bench { book: Trades::open(dir.path()).0, moves: Vec::new(), vault: Vault::open(dir.path(), NOW), dir }
    }
    impl Bench {
        fn sell(&mut self, name: &str, price: u64, at: i64) {
            let uid = self.book.all().len() as u64 + 1;
            self.book.listed(&Listing { uid, item: 312, quantity: 100, price, left: SALE_LASTS }, &format!("{name}|1"), 0, at - 50).unwrap();
            assert!(self.book.sold(name, 312, 100, price, at).unwrap());
        }
        fn kamas(&mut self, name: &str, change: i64, at: i64) {
            self.moves.push(Move { name: name.into(), at, change, ..Move::default() });
        }
        fn bank(&mut self, now: i64) -> Vec<(String, u64)> {
            self.banks(now).into_iter().filter(|(_, b)| b.sales > 0).map(|(name, b)| (name, b.sales)).collect()
        }
        fn banks(&mut self, now: i64) -> BTreeMap<String, Bank> {
            self.vault.follow(self.book.all(), &self.moves, now).unwrap()
        }
        /// Déposés d'après le joueur, puis sortis sans raison connue.
        fn put(&mut self, now: i64) -> [u64; 2] {
            self.banks(now).values().fold([0, 0], |[kept, unsure], b| [kept + b.kept, unsure + b.unsure])
        }
        fn settle(&mut self, now: i64, banked: bool) {
            self.vault.settle(self.book.all(), &self.moves, |n| n != "Mangue", now, banked).unwrap();
        }
    }
    fn is(name: &str, amount: u64) -> Vec<(String, u64)> {
        vec![(name.into(), amount)]
    }

    #[test]
    fn une_vente_va_en_banque_jusqu_a_ce_qu_on_la_retire() {
        let mut b = bench();
        b.sell("Kiwi-Bleu", 7000, NOW - 500);
        assert!(b.bank(NOW).is_empty(), "avant l'installation : peut-être déjà retirés");
        b.sell("Kiwi-Bleu", 5000, NOW + 10);
        assert_eq!(b.bank(NOW + 11), is("Kiwi-Bleu", 5000), "tout de suite");
        assert_eq!(b.bank(NOW + 1000), is("Kiwi-Bleu", 5000), "une seule fois");
        b.kamas("Kiwi-Bleu", -300, NOW + 1010);
        b.kamas("Kiwi-Bleu", 2000, NOW + 1020);
        assert_eq!(b.bank(NOW + 1021), is("Kiwi-Bleu", 3000));
        b.vault = Vault::open(b.dir.path(), NOW + 1022);
        assert_eq!(b.bank(NOW + 5000), is("Kiwi-Bleu", 3000), "retrouvé au redémarrage");
        b.kamas("Kiwi-Bleu", 9000, NOW + 5010);
        // Retirés avant : ils ne prennent rien sur la vente suivante.
        b.sell("Kiwi-Bleu", 400, NOW + 5020);
        assert_eq!(b.bank(NOW + 9000), is("Kiwi-Bleu", 400), "jamais moins que rien");
    }
    #[test]
    fn un_echange_entre_ses_personnages_ne_vient_pas_de_la_banque() {
        let mut b = bench();
        b.sell("Kiwi-Bleu", 5000, NOW + 10);
        b.kamas("Kiwi-Bleu", 1000, NOW + 300);
        b.kamas("Prune", -1000, NOW + 302);
        assert_eq!(b.bank(NOW + 1000), is("Kiwi-Bleu", 5000));
        // Prune, du même compte, retire tout. Un petit gain, lui, ne dit rien.
        b.kamas("Prune", 40, NOW + 1010);
        assert_eq!(b.bank(NOW + 2000), is("Kiwi-Bleu", 5000));
        b.kamas("Prune", 5000, NOW + 2010);
        assert!(b.bank(NOW + 3000).is_empty());
    }
    #[test]
    fn une_vente_deduite_a_tort_est_reprise() {
        let mut b = bench();
        let lot = Listing { uid: 9, item: 312, quantity: 100, price: 5000, left: SALE_LASTS };
        b.book.listed(&lot, "Kiwi-Bleu|1", 0, NOW).unwrap();
        b.book.listings(&[], "Kiwi-Bleu|1", 0, NOW + 10, false).unwrap();
        assert_eq!(b.bank(NOW + 1000), is("Kiwi-Bleu", 5000));
        let id = b.book.all()[0].id;
        b.book.apply(TradeChange::NotSold(id), 0, NOW + 1010).unwrap();
        assert!(b.bank(NOW + 1011).is_empty());
    }
    #[test]
    fn ce_qui_n_a_pas_ete_suivi_ne_se_devine_pas() {
        let mut b = bench();
        b.sell("Kiwi-Bleu", 1_000_000, NOW + 10);
        b.sell("Prune", 700, NOW + 20);
        assert_eq!(b.bank(NOW + 1000).len(), 2);
        // ModuloFus fermé, il retire tout et en dépense une partie. Au retour, une vente est annoncée.
        let back = NOW + 90_000;
        b.sell("Kiwi-Bleu", 5000, back - 1);
        b.moves.push(Move { name: "Kiwi-Bleu".into(), at: back, change: 100_000, cut: true, paid: false });
        let left = [is("Kiwi-Bleu", 5000), is("Prune", 700)].concat();
        assert_eq!(b.bank(back + 1), left);
        assert_eq!(b.bank(back + 9000), left);
        // Suivi, un simple achat ne dit rien.
        b.kamas("Kiwi-Bleu", -900, back + 9010);
        assert_eq!(b.bank(back + 9900), left);
    }
    #[test]
    fn remis_a_zero_par_le_joueur() {
        let mut b = bench();
        b.sell("Kiwi-Bleu", 5000, NOW + 10);
        b.sell("Mangue", 700, NOW + 10);
        b.sell("Kiwi-Bleu", 60, NOW + 990);
        b.bank(NOW + 1000);
        b.vault.empty(b.book.all(), &b.moves, |n| n != "Mangue", NOW + 1000).unwrap();
        assert_eq!(b.bank(NOW + 1001), is("Mangue", 700), "il joue ailleurs");
        b.vault = Vault::open(b.dir.path(), NOW + 1002);
        b.sell("Kiwi-Bleu", 80, NOW + 1010);
        assert_eq!(b.bank(NOW + 5000), [is("Kiwi-Bleu", 80), is("Mangue", 700)].concat());
    }
    #[test]
    fn des_kamas_sortis_sans_raison_sont_peut_etre_en_banque() {
        let mut b = bench();
        b.kamas("Kiwi-Bleu", -5_000_000, NOW + 10);
        assert_eq!(b.put(NOW + 11), [0, 5_000_000], "tout de suite");
        b.kamas("Kiwi-Bleu", -900, NOW + 500);
        b.kamas("Kiwi-Bleu", 40_000, NOW + 510);
        assert_eq!(b.put(NOW + 1000), [0, 5_000_000], "un zaap ou un petit gain n'y change rien");
        b.kamas("Kiwi-Bleu", 2_000_000, NOW + 1010);
        assert_eq!(b.put(NOW + 2000), [0, 3_000_000], "une partie est retirée");
        b.vault = Vault::open(b.dir.path(), NOW + 2001);
        b.settle(NOW + 2002, true);
        assert_eq!(b.put(NOW + 2003), [3_000_000, 0], "retrouvés au redémarrage, puis en banque d'après le joueur");
        // Prune, du même compte, retire le reste.
        b.kamas("Prune", 3_000_000, NOW + 3000);
        assert_eq!(b.put(NOW + 4000), [0, 0]);
        b.kamas("Prune", -200_000, NOW + 4010);
        b.kamas("Mangue", -300_000, NOW + 4200);
        b.settle(NOW + 4210, false);
        assert_eq!(b.banks(NOW + 9000), BTreeMap::from([("Mangue".into(), Bank { unsure: 300_000, ..Bank::default() })]), "dépensés ; Mangue joue ailleurs");
    }
    #[test]
    fn un_achat_une_taxe_ou_un_don_ne_vont_pas_en_banque() {
        let mut b = bench();
        b.kamas("Kiwi-Bleu", -700_000, NOW + 10);
        b.book.bought(312, 100, 700_000, NOW + 11).unwrap();
        b.moves.push(Move { name: "Kiwi-Bleu".into(), at: NOW + 100, change: -800_000, cut: false, paid: true });
        // Deux lots d'un coup : une seule taxe.
        for uid in [1, 2] {
            b.book.listed(&Listing { uid, item: 312, quantity: 100, price: 10_000_000, left: SALE_LASTS }, "Kiwi-Bleu|1", 200, NOW + 200).unwrap();
        }
        b.kamas("Kiwi-Bleu", -400_000, NOW + 201);
        b.kamas("Kiwi-Bleu", -600_000, NOW + 300);
        b.kamas("Prune", 600_000, NOW + 299);
        // Pas suivi à ce moment-là.
        b.moves.push(Move { name: "Prune".into(), at: NOW + 400, change: -900_000, cut: true, paid: false });
        assert_eq!(b.put(NOW + 1000), [0, 0]);
        // Donnés à un personnage qui n'est pas suivi, puis vus chez lui bien plus tard.
        b.kamas("Kiwi-Bleu", -500_000, NOW + 2000);
        assert_eq!(b.put(NOW + 3000), [0, 500_000]);
        b.moves.push(Move { name: "Mangue".into(), at: NOW + 90_000, change: 500_000, cut: true, paid: false });
        assert_eq!(b.put(NOW + 91_000), [0, 0]);
    }
    #[test]
    fn un_depot_confirme_survit_a_une_absence() {
        let mut b = bench();
        b.sell("Kiwi-Bleu", 7000, NOW + 5);
        b.kamas("Kiwi-Bleu", -5_000_000, NOW + 10);
        b.settle(NOW + 20, true);
        b.moves.push(Move { name: "Kiwi-Bleu".into(), at: NOW + 90_000, change: -300, cut: true, paid: false });
        assert_eq!((b.bank(NOW + 91_000), b.put(NOW + 91_000)), (vec![], [5_000_000, 0]));
        b.vault.empty(b.book.all(), &b.moves, |_| true, NOW + 91_001).unwrap();
        assert_eq!(b.put(NOW + 91_002), [0, 0]);
    }
    #[test]
    fn un_fichier_d_avant_les_depots_reste_lu() {
        let mut b = bench();
        std::fs::write(b.dir.path().join("banque.json"), format!(r#"{{"at":{NOW},"amounts":{{"Kiwi-Bleu":5000}},"sales":{{}}}}"#)).unwrap();
        b.vault = Vault::open(b.dir.path(), NOW + 1);
        assert_eq!(b.banks(NOW + 1000), BTreeMap::from([("Kiwi-Bleu".into(), Bank { sales: 5000, ..Bank::default() })]));
    }
    #[test]
    fn une_horloge_en_avance_ne_bloque_rien() {
        let mut b = bench();
        b.bank(NOW + 700 * 86_400);
        b.bank(NOW + 5);
        b.sell("Kiwi-Bleu", 5000, NOW + 10);
        assert_eq!(b.bank(NOW + 1000), is("Kiwi-Bleu", 5000));
    }
}
