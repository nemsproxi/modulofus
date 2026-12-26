//! Kamas des ventes laissés en banque : le jeu y verse le prix de chaque lot vendu, mais ne dit jamais combien il y en a.

use crate::files;
use crate::trades::{State, Trade};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Écart, en secondes, entre les deux côtés d'un échange.
const LINK: i64 = 60;
/// Ce qui est plus récent peut encore se compléter : ce n'est pas encore noté.
const SETTLED: i64 = 120;
/// Au-delà, une vente notée ne revient plus en arrière.
const KEPT: i64 = 30 * 86_400;

/// Sans rien de nouveau, le fichier n'est pas réécrit plus souvent.
const REWRITTEN: i64 = 3600;

/// Kamas du sac qui montent ou qui baissent.
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub name: String,
    pub at: i64,
    pub change: i64,
    /// Rien n'était suivi juste avant : il a pu se passer autre chose entre les deux montants.
    pub cut: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// Tout est compté jusque-là.
    at: i64,
    amounts: BTreeMap<String, u64>,
    /// Ventes comptées, et leur prix.
    sales: BTreeMap<u32, u64>,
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
        self.follow(trades, moves, now)?;
        // Ce qui vient d'être vendu est compté, pour ne pas revenir.
        self.saved.run(trades, moves, now);
        self.saved.amounts.retain(|name, _| !here(name));
        files::save(&self.path, &self.saved).map_err(|e| format!("Kamas en banque non enregistrés : {e}"))
    }

    /// Les mouvements de kamas utiles à `follow` commencent là.
    pub fn since(&self) -> i64 {
        self.saved.at - LINK
    }

    /// Ce que chaque personnage a sans doute en banque.
    pub fn follow(&mut self, trades: &[Trade], moves: &[Move], now: i64) -> Result<BTreeMap<String, u64>, String> {
        let before = self.saved.clone();
        // L'horloge du PC a pu reculer.
        self.saved.at = self.saved.at.min(now);
        self.saved.run(trades, moves, now - SETTLED);
        let same = (&self.saved.amounts, &self.saved.sales) == (&before.amounts, &before.sales);
        if !same || (self.saved.at - self.written).abs() > REWRITTEN {
            files::save(&self.path, &self.saved).map_err(|e| format!("Kamas en banque non enregistrés : {e}"))?;
            self.written = self.saved.at;
        }
        let mut live = self.saved.clone();
        live.run(trades, moves, now);
        Ok(live.amounts)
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
        let sold = sold.filter_map(|t| t.closed_at.filter(|at| span(*at)).map(|at| (at, t.seller(), t.price, Some(t.id))));
        // Donnés par un autre de ses personnages, ils ne viennent pas de la banque.
        let given = |m: &Move| moves.iter().any(|o| o.name != m.name && o.change == -m.change && (o.at - m.at).abs() <= LINK);
        let taken = moves.iter().filter(|m| m.change > 0 && span(m.at) && !given(m)).map(|m| (m.at, m.name.as_str(), m.change as u64, None));
        let mut events: Vec<(i64, &str, u64, Option<u32>)> = sold.chain(taken).collect();
        // Il a pu tout retirer sans que rien ne le dise : seules les ventes annoncées à ce retour sont sûres.
        events.extend(moves.iter().filter(|m| m.cut && span(m.at)).map(|m| (m.at, m.name.as_str(), 0, None)));
        events.sort_by_key(|(at, _, amount, id)| (*at, id.is_none(), *amount == 0));
        for (at, name, amount, id) in events {
            match id {
                None if amount == 0 => {
                    let new = |t: &&Trade| t.seller() == name && self.sales.contains_key(&t.id) && t.closed_at.is_some_and(|sold| (at - LINK..=at).contains(&sold));
                    let sure: u64 = trades.iter().filter(new).map(|t| t.price).sum();
                    if let Some(own) = self.amounts.get_mut(name) {
                        *own = sure.min(*own);
                    }
                }
                Some(id) => {
                    *self.amounts.entry(name.to_string()).or_default() += amount;
                    self.sales.insert(id, amount);
                }
                None => self.take(name, amount),
            }
        }
        self.amounts.retain(|_, amount| *amount > 0);
        let recent = |id: &u32| trades.iter().any(|t| t.id == *id && t.closed_at.is_some_and(|at| at > to - KEPT));
        self.sales.retain(|id, _| recent(id));
        self.at = to;
    }

    /// Le reste d'un gros retrait vide la banque d'un autre personnage : ceux d'un même compte la partagent.
    fn take(&mut self, name: &str, amount: u64) {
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
    }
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
            self.moves.push(Move { name: name.into(), at, change, cut: false });
        }
        fn bank(&mut self, now: i64) -> Vec<(String, u64)> {
            self.vault.follow(self.book.all(), &self.moves, now).unwrap().into_iter().collect()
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
        b.moves.push(Move { name: "Kiwi-Bleu".into(), at: back, change: 100_000, cut: true });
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
    fn une_horloge_en_avance_ne_bloque_rien() {
        let mut b = bench();
        b.bank(NOW + 700 * 86_400);
        b.bank(NOW + 5);
        b.sell("Kiwi-Bleu", 5000, NOW + 10);
        assert_eq!(b.bank(NOW + 1000), is("Kiwi-Bleu", 5000));
    }
}
