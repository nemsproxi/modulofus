//! Journal des achats et des ventes en HDV.

use crate::catalog::{Catalog, ItemId};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sale {
    pub item: ItemId,
    pub quantity: u64,
    pub price: u64,
}

/// Ventes reconnues dans un texte collé.
#[derive(Clone, Debug, Serialize)]
pub struct Sales {
    pub found: Vec<Sale>,
    /// Lignes de vente dont l'objet n'est pas reconnu.
    pub unknown: Vec<String>,
}

/// Le jeu écrit : « Banque : + 12 000 Kamas (vente : 100 Sable Fin). »
pub fn read_sales(text: &str, catalog: &Catalog) -> Sales {
    let mut sales = Sales { found: Vec::new(), unknown: Vec::new() };
    let number = |t: &str| t.chars().filter(char::is_ascii_digit).collect::<String>().parse::<u64>().ok();
    for line in text.lines() {
        let Some(line) = line.find("Banque : +").map(|i| line[i..].trim()) else { continue };
        let Some((price, sold)) = line.split_once("(vente : ") else { continue };
        let sold = sold.trim_end_matches('.').trim_end_matches(')');
        let split = sold.find(|c: char| !c.is_ascii_digit() && !c.is_whitespace()).unwrap_or(sold.len());
        let item = catalog.named(sold[split..].trim_matches(['[', ']', ' ']));
        match (item, number(&sold[..split]), number(price)) {
            (Some(item), Some(quantity), Some(price)) => sales.found.push(Sale { item: item.id, quantity, price }),
            _ => sales.unknown.push(line.to_string()),
        }
    }
    sales
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TradeChange {
    Buy { item: ItemId, quantity: u64, price: u64 },
    List { item: ItemId, quantity: u64, price: u64 },
    Sold(u32),
    /// Ventes lues dans le chat.
    Sales(Vec<Sale>),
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
        let fee = |price: u64| (price * tax.min(10_000)).div_ceil(10_000);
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
                self.list.push(new(item, State::Listed, quantity, price, fee(price)));
            }
            TradeChange::Sold(id) => {
                let t = self.listed(id)?;
                (t.state, t.closed_at) = (State::Sold, Some(now));
            }
            TradeChange::Sales(sales) => {
                sales.iter().try_for_each(|s| check(s.quantity, s.price))?;
                for (id, Sale { item, quantity, price }) in (id..).zip(sales) {
                    let same = |t: &&mut Trade| {
                        t.state == State::Listed && (t.item, t.quantity, t.price) == (item, quantity, price)
                    };
                    if let Some(t) = self.list.iter_mut().find(same) {
                        (t.state, t.closed_at) = (State::Sold, Some(now));
                        continue;
                    }
                    let mut sold = new(item, State::Sold, quantity, price, fee(price));
                    (sold.id, sold.closed_at) = (id, Some(now));
                    self.list.push(sold);
                }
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
    fn ventes_collees_depuis_le_chat() {
        let catalog = Catalog::embedded();
        let text = "[21:04] Banque : + 12 000 Kamas (vente : 100 Sable Fin).\nKiwi : salut\nBanque : + 41\u{202f}500 Kamas (vente : 1 [Anneau Ouroboulos]).\nBanque : + 5 Kamas (vente : 1 Truc inconnu).";
        let read = read_sales(text, &catalog);
        let id = |n: &str| catalog.named(n).unwrap().id;
        let sale = |item, quantity, price| Sale { item, quantity, price };
        assert_eq!(read.found, [sale(id("Sable Fin"), 100, 12_000), sale(id("Anneau Ouroboulos"), 1, 41_500)]);
        assert_eq!(read.unknown, ["Banque : + 5 Kamas (vente : 1 Truc inconnu)."]);
    }
    #[test]
    fn une_vente_lue_cloture_sa_mise_en_vente() {
        let (mut t, _d) = book();
        t.apply(list(10_000), 200, 10).unwrap();
        let sold = |price| TradeChange::Sales(vec![Sale { item: RING, quantity: 1, price }]);
        t.apply(sold(10_000), 200, 20).unwrap();
        assert_eq!((t.all().len(), t.all()[0].state, t.all()[0].fees), (1, State::Sold, 200));
        // Jamais notée comme mise en vente : ajoutée, avec sa taxe.
        t.apply(sold(5000), 200, 30).unwrap();
        assert_eq!((t.all().len(), t.all()[1].state, t.all()[1].fees), (2, State::Sold, 100));
        let absurd = TradeChange::Sales(vec![Sale { item: RING, quantity: 1, price: 7 }, Sale { item: RING, quantity: 0, price: 7 }]);
        assert!(t.apply(absurd, 200, 40).is_err());
        assert_eq!(t.all().len(), 2, "tout ou rien");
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
