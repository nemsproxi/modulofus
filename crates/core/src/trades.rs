//! Journal des achats et des ventes en HDV.

use crate::catalog::ItemId;
use crate::files;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MAX: u64 = 100_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Bought,
    /// En vente.
    Listed,
    Sold,
    /// Retiré de l'HDV.
    Withdrawn,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trade {
    pub id: u32,
    pub item: ItemId,
    pub state: State,
    pub quantity: u64,
    /// Prix total.
    pub price: u64,
    /// Taxe de mise en vente et frais de changement de prix.
    #[serde(default)]
    pub fees: u64,
    #[serde(default)]
    pub changes: u32,
    pub at: i64,
    /// Vendu ou retiré à cette date.
    #[serde(default)]
    pub closed_at: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TradeChange {
    Buy { item: ItemId, quantity: u64, price: u64 },
    List { item: ItemId, quantity: u64, price: u64 },
    Sold(u32),
    Reprice { id: u32, price: u64, fee: u64 },
    Withdraw(u32),
    /// Efface une ligne saisie par erreur.
    Remove(u32),
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemSummary {
    pub item: ItemId,
    pub sold_quantity: u64,
    /// Ventes, moins achats et frais.
    pub balance: i64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub bought: u64,
    pub sold: u64,
    pub fees: u64,
    pub balance: i64,
    /// Valeur de ce qui est encore en vente.
    pub pending: u64,
    /// Du meilleur au moins bon.
    pub items: Vec<ItemSummary>,
}

pub struct Trades {
    list: Vec<Trade>,
    path: PathBuf,
    writable: bool,
}

impl Trades {
    pub fn open(dir: &Path) -> (Self, Option<String>) {
        let path = dir.join("ventes.json");
        let parse = |t: &str| serde_json::from_str(t).map_err(|_| "Le journal des ventes est abîmé.".to_string());
        let loaded = files::load(&path, parse);
        (Self { list: loaded.value.unwrap_or_default(), path, writable: loaded.writable }, loaded.warning)
    }

    pub fn all(&self) -> &[Trade] {
        &self.list
    }

    pub fn restore(&mut self, list: Vec<Trade>) -> Result<(), String> {
        self.list = list;
        self.save()
    }

    fn save(&self) -> Result<(), String> {
        if !self.writable {
            return Err("Vente non enregistrée : le journal était inaccessible au lancement.".into());
        }
        files::save(&self.path, &self.list).map_err(|e| format!("Vente non enregistrée : {e}"))
    }

    fn listed(&mut self, id: u32) -> Result<&mut Trade, String> {
        let found = self.list.iter_mut().find(|t| t.id == id && t.state == State::Listed);
        found.ok_or_else(|| "Cette vente n'est plus en cours.".into())
    }

    /// `tax` : taxe de mise en vente, en centièmes de pour cent.
    pub fn apply(&mut self, change: TradeChange, tax: u64, now: i64) -> Result<(), String> {
        let check = |quantity: u64, price: u64| {
            let ok = (1..=1_000_000).contains(&quantity) && (1..=MAX).contains(&price);
            ok.then_some(()).ok_or_else(|| "Quantité ou prix impossible.".to_string())
        };
        let id = self.list.iter().map(|t| t.id).max().unwrap_or(0) + 1;
        let new = |item, state, quantity, price, fees| Trade {
            id,
            item,
            state,
            quantity,
            price,
            fees,
            changes: 0,
            at: now,
            closed_at: None,
        };
        match change {
            TradeChange::Buy { item, quantity, price } => {
                check(quantity, price)?;
                self.list.push(new(item, State::Bought, quantity, price, 0));
            }
            TradeChange::List { item, quantity, price } => {
                check(quantity, price)?;
                self.list.push(new(item, State::Listed, quantity, price, (price * tax.min(10_000)).div_ceil(10_000)));
            }
            TradeChange::Sold(id) => {
                let t = self.listed(id)?;
                (t.state, t.closed_at) = (State::Sold, Some(now));
            }
            TradeChange::Withdraw(id) => {
                let t = self.listed(id)?;
                (t.state, t.closed_at) = (State::Withdrawn, Some(now));
            }
            TradeChange::Reprice { id, price, fee } => {
                check(1, price)?;
                let t = self.listed(id)?;
                (t.price, t.fees, t.changes) = (price, t.fees.saturating_add(fee.min(MAX)), t.changes + 1);
            }
            TradeChange::Remove(id) => self.list.retain(|t| t.id != id),
        }
        self.save()
    }

    /// Bilan depuis une date. Une vente compte à la date où elle s'est faite.
    pub fn summary(&self, since: Option<i64>) -> Summary {
        let mut s = Summary::default();
        let mut items: HashMap<ItemId, ItemSummary> = HashMap::new();
        for t in &self.list {
            if t.state == State::Listed {
                s.pending = s.pending.saturating_add(t.price);
            }
            if since.is_some_and(|since| t.closed_at.unwrap_or(t.at) < since) {
                continue;
            }
            let item = items.entry(t.item).or_insert(ItemSummary { item: t.item, sold_quantity: 0, balance: 0 });
            s.fees = s.fees.saturating_add(t.fees);
            item.balance -= t.fees as i64;
            match t.state {
                State::Bought => {
                    s.bought = s.bought.saturating_add(t.price);
                    item.balance -= t.price as i64;
                }
                State::Sold => {
                    s.sold = s.sold.saturating_add(t.price);
                    item.balance += t.price as i64;
                    item.sold_quantity += t.quantity;
                }
                State::Listed | State::Withdrawn => {}
            }
        }
        s.balance = s.sold as i64 - s.bought as i64 - s.fees as i64;
        s.items = items.into_values().collect();
        s.items.sort_by_key(|i| (std::cmp::Reverse(i.balance), i.item));
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> (Trades, tempfile::TempDir) {
        let d = tempfile::tempdir().unwrap();
        (Trades::open(d.path()).0, d)
    }
    const RING: u32 = 7;
    fn list(price: u64) -> TradeChange {
        TradeChange::List { item: RING, quantity: 1, price }
    }

    #[test]
    fn une_vente_complete() {
        let (mut t, dir) = book();
        t.apply(TradeChange::Buy { item: RING, quantity: 10, price: 5000 }, 200, 100).unwrap();
        t.apply(list(40_001), 200, 200).unwrap();
        let id = t.all().last().unwrap().id;
        assert_eq!(t.all().last().unwrap().fees, 801, "2 %, arrondis au-dessus");
        assert_eq!((t.summary(None).pending, t.summary(None).balance), (40_001, -5801), "pas encore vendu");
        t.apply(TradeChange::Sold(id), 200, 86_600).unwrap();
        let s = Trades::open(dir.path()).0.summary(None);
        assert_eq!((s.bought, s.sold, s.fees, s.balance, s.pending), (5000, 40_001, 801, 34_200, 0));
        assert_eq!((s.items[0].item, s.items[0].balance, s.items[0].sold_quantity), (RING, 34_200, 1));
    }
    #[test]
    fn changer_un_prix_ajoute_des_frais() {
        let (mut t, _d) = book();
        t.apply(list(10_000), 200, 0).unwrap();
        let id = t.all()[0].id;
        t.apply(TradeChange::Reprice { id, price: 9000, fee: 90 }, 200, 10).unwrap();
        assert_eq!((t.all()[0].price, t.all()[0].fees, t.all()[0].changes), (9000, 290, 1));
        t.apply(TradeChange::Withdraw(id), 200, 20).unwrap();
        assert_eq!(t.summary(None).balance, -290, "retiré : les frais restent perdus");
        assert!(t.apply(TradeChange::Sold(id), 200, 30).is_err(), "déjà retiré");
    }
    #[test]
    fn periode() {
        let (mut t, _d) = book();
        for (price, at) in [(100, 10), (200, 1000)] {
            t.apply(TradeChange::Buy { item: RING, quantity: 1, price }, 200, at).unwrap();
        }
        assert_eq!(t.summary(Some(500)).bought, 200);
        assert_eq!(t.summary(None).bought, 300);
    }
    #[test]
    fn refuse_l_absurde_et_se_corrige() {
        let (mut t, _d) = book();
        for c in [TradeChange::Buy { item: RING, quantity: 0, price: 5 }, list(0), TradeChange::Sold(99)] {
            assert!(t.apply(c, 200, 0).is_err());
        }
        t.apply(list(10), 200, 0).unwrap();
        let id = t.all()[0].id;
        t.apply(TradeChange::Remove(id), 200, 0).unwrap();
        assert!(t.all().is_empty());
    }
}
