//! Journal des achats et des ventes en HDV.

use crate::catalog::{Catalog, ItemId};
use crate::files;
use crate::screen::{read_chat, ChatTrade};
use crate::sell::{Key, Mine};
use crate::wire::{Listing, SALE_LASTS};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MAX: u64 = 100_000_000_000;
const MOST: u64 = 1_000_000;
/// Écart, en secondes, entre un achat annoncé par le jeu et la minute écrite dans son chat.
const SAME: i64 = 180;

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
    #[serde(deserialize_with = "files::moment")]
    pub at: i64,
    /// Vendu ou retiré à cette date.
    #[serde(default, deserialize_with = "files::moment_or_none")]
    pub closed_at: Option<i64>,
    /// Ligne du chat d'où vient cette vente.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub line: String,
    /// Numéro donné par le jeu à un lot en vente, et HDV du compte où il se trouve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<u64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub place: String,
    /// Retour du lot s'il ne se vend pas. Un changement de prix relance les 28 jours.
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "files::moment_or_none")]
    pub ends: Option<i64>,
    /// Vente déduite de la disparition du lot, alors que ModuloFus n'a pas tout suivi.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub guessed: bool,
    /// Achat annoncé par le jeu : son heure est exacte.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub heard: bool,
}

/// Taxe prise à la mise en vente, et à chaque changement de prix. `tax` en centièmes de pour cent.
pub fn fee(price: u64, tax: u64) -> u64 {
    (price * tax.min(10_000)).div_ceil(10_000)
}

impl Trade {
    /// Un fichier abîmé peut contenir n'importe quel nombre : un tel lot n'existe pas, et fausserait tous les bilans.
    fn possible(&self) -> bool {
        (1..=MOST).contains(&self.quantity) && self.price <= MAX && self.fees <= MAX && self.id < u32::MAX / 2 && self.changes < u32::MAX / 2
    }

    /// Depuis quand ce lot est à ce prix : un changement relance la durée de la vente.
    pub fn priced_at(&self) -> i64 {
        self.ends.map_or(self.at, |ends| self.at.max(ends - SALE_LASTS))
    }

    /// Personnage qui vend ce lot, s'il est connu.
    fn owner(&self) -> Option<&str> {
        self.place.split_once('|').map(|(name, _)| name)
    }

    /// Personnage de cette ligne, par son HDV ou par son chat. Vide : inconnu.
    pub fn seller(&self) -> &str {
        let chat = || self.line.strip_prefix("chat|").and_then(|l| l.split('|').next());
        self.owner().or_else(chat).unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sale {
    pub item: ItemId,
    pub quantity: u64,
    pub price: u64,
    /// Ligne entière, heure comprise.
    #[serde(default)]
    pub line: String,
    #[serde(default)]
    pub bought: bool,
}

/// Ventes reconnues dans un texte collé.
#[derive(Clone, Debug, Serialize)]
pub struct Sales {
    pub found: Vec<Sale>,
    /// Pour chaque vente : déjà dans le journal ?
    pub known: Vec<bool>,
    /// Lignes de vente dont l'objet n'est pas reconnu.
    pub unknown: Vec<String>,
}

/// Le jeu écrit : « Banque : + 12 000 Kamas (vente : 100 Sable Fin). »
pub fn read_sales(text: &str, catalog: &Catalog, journal: &[Trade]) -> Sales {
    let mut sales = Sales { found: Vec::new(), known: Vec::new(), unknown: Vec::new() };
    let number = |t: &str| t.chars().filter(char::is_ascii_digit).collect::<String>().parse::<u64>().ok();
    for whole in text.lines().map(str::trim) {
        let line = whole;
        let Some(line) = line.find("Banque : +").map(|i| line[i..].trim()) else { continue };
        let Some((price, sold)) = line.split_once("(vente : ") else { continue };
        let sold = sold.trim_end_matches('.').trim_end_matches(')');
        let split = sold.find(|c: char| !c.is_ascii_digit() && !c.is_whitespace()).unwrap_or(sold.len());
        let item = catalog.named(sold[split..].trim_matches(['[', ']', ' ']));
        match (item, number(&sold[..split]), number(price)) {
            (Some(item), Some(quantity), Some(price)) => {
                // La même ligne peut revenir plusieurs fois : seules les premières sont déjà notées.
                let minute = read_chat(whole, catalog).map(|c| c.minute);
                let auto = |t: &Trade| {
                    minute.is_some_and(|m| t.line.ends_with(&format!("|{m}|vente")))
                        && (t.item, t.quantity, t.price) == (item.id, quantity, price)
                };
                let noted = journal.iter().filter(|t| t.line == whole || auto(t)).count();
                let before = sales.found.iter().filter(|s| s.line == whole).count();
                sales.known.push(before < noted);
                sales.found.push(Sale { item: item.id, quantity, price, line: whole.to_string(), bought: false });
            }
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
    /// Cette vente déduite n'en était pas une : le joueur avait repris son lot.
    NotSold(u32),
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
    /// Nombre de fois où chaque ligne du chat a déjà été notée, même si le joueur l'a effacée depuis.
    noted: HashMap<ChatKey, usize>,
}

/// Ligne du chat (compte, jour, minute, sens), objet, quantité et prix.
type ChatKey = (String, ItemId, u64, u64);

fn parse(text: &str) -> Result<Vec<Trade>, String> {
    let list: Vec<Trade> = serde_json::from_str(text).map_err(|_| "Le journal des ventes est abîmé.".to_string())?;
    Ok(list.into_iter().filter(Trade::possible).collect())
}

impl Trades {
    /// Note les achats et ventes visibles dans le chat d'un compte. Rend le nombre de lignes nouvelles.
    /// `local` : secondes à l'heure du joueur, celle qu'affiche le chat.
    pub fn follow_chat(&mut self, seen: &[ChatTrade], account: &str, tax: u64, now: i64, local: i64) -> Result<usize, String> {
        let mut visible: HashMap<ChatKey, usize> = HashMap::new();
        let mut lines: HashMap<(String, ItemId), usize> = HashMap::new();
        let mut new: Vec<(ChatKey, Sale)> = Vec::new();
        let before = self.list.clone();
        let mut matched = 0;
        // Une ligne déjà connue passe avant une lecture différente de la même ligne.
        let known = |c: &&ChatTrade| {
            let same = |t: &&Trade| (t.item, t.quantity, t.price) == (c.item, c.quantity, c.price) && t.line.starts_with("chat|");
            !before.iter().any(|t| same(&t))
        };
        let mut seen: Vec<&ChatTrade> = seen.iter().collect();
        seen.sort_by_key(known);
        for c in seen {
            // Une heure encore à venir est celle d'hier.
            let minute = local.rem_euclid(86_400) / 60;
            let day = local.div_euclid(86_400) - i64::from(i64::from(c.minute) > minute + 5);
            let line = format!("chat|{account}|{day}|{}|{}", c.minute, if c.bought { "achat" } else { "vente" });
            let key = (line.clone(), c.item, c.quantity, c.price);
            let count = visible.entry(key.clone()).or_default();
            *count += 1;
            let shown = lines.entry((line.clone(), c.item)).or_default();
            *shown += 1;
            let is = |t: &&Trade| (&t.line, t.item, t.quantity, t.price) == (&key.0, key.1, key.2, key.3);
            if *count <= self.list.iter().filter(is).count().max(self.noted.get(&key).copied().unwrap_or(0)) {
                continue;
            }
            // Même minute, même objet, et pas plus de lignes à l'écran que de lignes notées : c'est une ligne relue de travers.
            let same_line = |k: &ChatKey| (&k.0, k.1) == (&line, c.item);
            let stored = self.list.iter().filter(|t| t.line == line && t.item == c.item).count();
            let erased: usize = self.noted.iter().filter(|(k, _)| same_line(k)).map(|(_, n)| n).sum();
            if *shown <= stored.max(erased) + new.iter().filter(|(k, _)| same_line(k)).count() {
                continue;
            }
            // Déjà notée à la main ou collée : la ligne du chat la complète au lieu de la doubler. Un achat annoncé par le jeu a la
            // même heure qu'elle, sinon c'en est un autre.
            let written = day * 86_400 + i64::from(c.minute) * 60 + now - local;
            let state = if c.bought { State::Bought } else { State::Sold };
            let manual = |t: &&mut Trade| {
                !t.line.starts_with("chat|")
                    && (t.state, t.item, t.quantity, t.price) == (state, c.item, c.quantity, c.price)
                    && if t.heard { (written - t.at).abs() <= SAME } else { (now - t.closed_at.unwrap_or(t.at)).abs() < 86_400 }
            };
            if let Some(t) = self.list.iter_mut().find(manual) {
                // Le jeu le dit : la vente n'est plus déduite.
                (t.line, t.guessed) = (line, false);
                matched += 1;
                continue;
            }
            new.push((key, Sale { item: c.item, quantity: c.quantity, price: c.price, line, bought: c.bought }));
        }
        if new.is_empty() && matched > 0 {
            self.save_or(before)?;
        }
        if new.is_empty() {
            return Ok(0);
        }
        self.apply(TradeChange::Sales(new.iter().map(|(_, s)| s.clone()).collect()), tax, now)?;
        for (key, _) in &new {
            let count = visible[key];
            self.noted.insert(key.clone(), count);
        }
        Ok(new.len())
    }

    pub fn open(dir: &Path) -> (Self, Option<String>) {
        let path = dir.join("ventes.json");
        let loaded = files::load(&path, parse);
        (Self { list: loaded.value.unwrap_or_default(), path, writable: loaded.writable, noted: HashMap::new() }, loaded.warning)
    }

    /// Revient à ce que dit le fichier, écrit à chaque changement.
    pub fn reread(&mut self) {
        if let Some(list) = files::read(&self.path).ok().and_then(|b| parse(&String::from_utf8(b).ok()?).ok()) {
            self.list = list;
        }
    }

    pub fn all(&self) -> &[Trade] {
        &self.list
    }

    /// Ajoute les ventes d'un export qui manquent ici. Celles du journal, plus à jour, restent telles quelles.
    pub fn restore(&mut self, list: Vec<Trade>) -> Result<(), String> {
        let before = self.list.clone();
        let mut id = before.iter().map(|t| t.id).max().unwrap_or(0);
        // Une vente soldée en plusieurs fois garde l'objet et la date de sa mise en vente.
        for mut trade in list.into_iter().filter(Trade::possible) {
            if !before.iter().any(|t| (t.item, t.at) == (trade.item, trade.at)) {
                id += 1;
                trade.id = id;
                self.list.push(trade);
            }
        }
        self.save_or(before)
    }

    /// Revient à un journal d'avant.
    pub fn replace(&mut self, list: Vec<Trade>) -> Result<(), String> {
        self.list = list;
        self.save()
    }

    // --- Écoute réseau : ce que le jeu annonce, sans erreur de lecture possible ---

    fn number(&self) -> u32 {
        self.list.iter().map(|t| t.id).max().unwrap_or(0) + 1
    }

    /// Achat fait à l'instant.
    pub fn bought(&mut self, item: ItemId, quantity: u64, price: u64, now: i64) -> Result<(), String> {
        self.add(TradeChange::Buy { item, quantity, price }, 0, now, true)
    }

    /// Lot mis en vente, ou découvert déjà en vente.
    pub fn listed(&mut self, new: &Listing, place: &str, tax: u64, now: i64) -> Result<(), String> {
        let before = self.list.clone();
        self.note(new, place, tax, now);
        self.save_or(before)
    }

    fn note(&mut self, new: &Listing, place: &str, tax: u64, now: i64) {
        let fee = |price: u64| fee(price, tax);
        let ends = Some(now + new.left);
        if let Some(t) = self.list.iter_mut().find(|t| t.uid == Some(new.uid) && t.item == new.item) {
            // Prix changé pendant que ModuloFus n'écoutait pas : le jeu a repris la taxe.
            if !place.is_empty() {
                t.place = place.to_string();
            }
            t.ends = ends;
            if t.state == State::Listed && t.price != new.price {
                (t.price, t.fees, t.changes) = (new.price, t.fees + fee(new.price), t.changes + 1);
            }
            return;
        }
        // Déjà notée à la main : on lui donne seulement son numéro.
        let same = |t: &&mut Trade| t.state == State::Listed && t.uid.is_none() && (t.item, t.quantity, t.price) == (new.item, new.quantity, new.price);
        if let Some(t) = self.list.iter_mut().find(same) {
            (t.uid, t.place, t.ends) = (Some(new.uid), place.to_string(), ends);
            return;
        }
        let at = now - (SALE_LASTS - new.left).max(0);
        let id = self.number();
        self.list.push(Trade {
            id,
            item: new.item,
            state: State::Listed,
            quantity: new.quantity,
            price: new.price,
            fees: fee(new.price),
            changes: 0,
            at,
            closed_at: None,
            line: String::new(),
            uid: Some(new.uid),
            place: place.to_string(),
            ends,
            guessed: false,
            heard: false,
        });
    }

    /// Tous les lots du joueur dans un HDV. Ceux qui n'y sont plus ont été vendus, ou lui sont revenus après 28 jours.
    /// `place` vide : compte inconnu, rien ne se déduit. `sure` : l'écoute n'a rien manqué depuis la liste précédente.
    pub fn listings(&mut self, all: &[Listing], place: &str, tax: u64, now: i64, sure: bool) -> Result<(), String> {
        let before = self.list.clone();
        for listing in all {
            self.note(listing, place, tax, now);
        }
        let shown = |t: &Trade| t.uid.is_some_and(|uid| all.iter().any(|l| l.uid == uid));
        let gone = |t: &Trade| t.state == State::Listed && !place.is_empty() && t.place == place && t.uid.is_some() && !shown(t);
        // Parmi des lots identiques, le chat ne dit pas lequel est parti : celui qui est noté vendu est peut-être encore là.
        for i in 0..self.list.len() {
            if self.list[i].state != State::Sold || !shown(&self.list[i]) {
                continue;
            }
            self.unsold(i, gone);
        }
        for i in 0..self.list.len() {
            if gone(&self.list[i]) {
                let t = &mut self.list[i];
                let back = t.ends.is_some_and(|ends| now >= ends - 60);
                (t.state, t.closed_at, t.guessed) = (if back { State::Withdrawn } else { State::Sold }, Some(now), !back && !sure);
            }
        }
        if self.list == before {
            return Ok(());
        }
        self.save_or(before)
    }

    /// Le lot de cette ligne notée vendue est encore là : un autre, identique, est parti à sa place. `gone` : ceux qui ont pu partir.
    fn unsold(&mut self, i: usize, gone: impl Fn(&Trade) -> bool) {
        let like = |t: &Trade| (t.item, t.quantity, t.price);
        match self.list.iter().position(|t| gone(t) && like(t) == like(&self.list[i])) {
            Some(j) => {
                let (a, b) = (self.list[i].clone(), self.list[j].clone());
                for (k, other) in [(i, b), (j, a)] {
                    let t = &mut self.list[k];
                    (t.uid, t.at, t.fees, t.changes, t.ends) = (other.uid, other.at, other.fees, other.changes, other.ends);
                }
            }
            None => {
                let t = &mut self.list[i];
                (t.state, t.closed_at, t.guessed) = (State::Listed, None, false);
                t.line.clear();
            }
        }
    }

    /// Lot que le joueur vient de reprendre ou de changer : il était donc encore en vente.
    fn touched(&mut self, uid: u64) -> Option<u32> {
        if let Some(i) = self.list.iter().position(|t| t.uid == Some(uid) && t.state == State::Sold) {
            let place = self.list[i].place.clone();
            self.unsold(i, |t| t.state == State::Listed && t.uid.is_some() && t.place == place);
        }
        self.find_open(|t| t.uid == Some(uid))
    }

    pub fn repriced(&mut self, uid: u64, price: u64, tax: u64, now: i64) -> Result<(), String> {
        let Some(id) = self.touched(uid) else { return Ok(()) };
        let fee = fee(price, tax);
        if let Some(t) = self.list.iter_mut().find(|t| t.id == id) {
            t.ends = Some(now + SALE_LASTS);
        }
        self.apply(TradeChange::Reprice { id, price, fee }, tax, now)
    }

    /// Ventes en cours : objet et prix. `here` : personnages concernés, ou le nom vide quand le vendeur n'est pas connu.
    pub fn open_sales(&self, here: impl Fn(&str) -> bool) -> Vec<(ItemId, u64)> {
        self.list.iter().filter(|t| t.state == State::Listed && here(t.seller())).map(|t| (t.item, t.price)).collect()
    }

    /// Lots en vente de ce personnage, quand le jeu n'a pas encore redonné la liste.
    pub fn open_lots(&self, account: &str) -> Vec<Mine> {
        let own = |t: &&Trade| t.state == State::Listed && t.owner() == Some(account);
        self.list.iter().filter(own).filter_map(|t| {
            let key = Key { item: t.item, lot: u32::try_from(t.quantity).ok()?, price: t.price };
            Some(Mine { uid: t.uid.unwrap_or(0), key, since: t.priced_at() })
        }).collect()
    }

    /// Lots en vente de tous les personnages. Le nom est vide quand il n'est pas connu.
    pub fn open_by(&self) -> Vec<(String, Mine)> {
        let mut names: Vec<&str> = self.list.iter().filter(|t| t.state == State::Listed).filter_map(Trade::owner).collect();
        names.sort_unstable();
        names.dedup();
        names.into_iter().flat_map(|name| self.open_lots(name).into_iter().map(|m| (name.to_string(), m))).collect()
    }

    pub fn removed(&mut self, uid: u64, now: i64) -> Result<(), String> {
        let Some(id) = self.touched(uid) else { return Ok(()) };
        self.apply(TradeChange::Withdraw(id), 0, now)
    }

    /// Vente annoncée à ce personnage. Seulement si le lot est connu : sinon, le chat s'en charge.
    pub fn sold(&mut self, account: &str, item: ItemId, quantity: u64, price: u64, now: i64) -> Result<bool, String> {
        let same = |t: &Trade| (t.item, t.quantity, t.price) == (item, quantity, price);
        // Deux personnages peuvent vendre le même lot au même prix.
        if account.is_empty() {
            let mut owners = self.list.iter().filter(|t| t.state == State::Listed && same(t)).map(Trade::owner);
            let first = owners.next();
            if owners.any(|o| Some(o) != first) {
                return Ok(false);
            }
        }
        let own = |t: &Trade| account.is_empty() || t.owner() == Some(account);
        let Some(id) = self.find_open(|t| same(t) && own(t)).or_else(|| self.find_open(|t| same(t) && t.owner().is_none())) else { return Ok(false) };
        self.apply(TradeChange::Sold(id), 0, now).map(|()| true)
    }

    fn find_open(&self, find: impl Fn(&Trade) -> bool) -> Option<u32> {
        self.list.iter().find(|t| t.state == State::Listed && find(t)).map(|t| t.id)
    }

    /// Enregistre, ou revient à l'état d'avant : un nouvel essai ne doit rien doubler.
    fn save_or(&mut self, before: Vec<Trade>) -> Result<(), String> {
        let saved = self.save();
        if saved.is_err() {
            self.list = before;
        }
        saved
    }

    /// Solde la mise en vente qui ressemble le plus à cette vente, en partie s'il en reste. Rend faux s'il n'y en a pas.
    fn settle(&mut self, sale: &Sale, id: u32, now: i64) -> bool {
        let Sale { item, quantity, price, .. } = *sale;
        let seller = sale.line.strip_prefix("chat|").and_then(|l| l.split('|').next());
        // Même prix par unité d'abord, puis même quantité, puis le prix le plus proche.
        let distance = |t: &Trade| {
            let unit = |price: u64, quantity: u64| u128::from(price) * u128::from(quantity);
            let share = price.abs_diff(t.price * quantity / t.quantity);
            // Le chat est celui d'un personnage : ses lots passent avant ceux des autres.
            let other = seller.zip(t.owner()).is_some_and(|(a, b)| a != b);
            (unit(t.price, quantity) != unit(price, t.quantity), t.quantity != quantity, other, share)
        };
        let open = |t: &&mut Trade| {
            // Un lot numéroté par le jeu se vend entier.
            t.state == State::Listed && t.item == item && (t.quantity == quantity || t.quantity > quantity && t.uid.is_none())
        };
        let Some(t) = self.list.iter_mut().filter(open).min_by_key(|t| distance(t)) else { return false };
        if t.quantity == quantity {
            (t.state, t.closed_at, t.price, t.line) = (State::Sold, Some(now), price, sale.line.clone());
            return true;
        }
        let share = |total: u64| (u128::from(total) * u128::from(quantity) / u128::from(t.quantity)) as u64;
        let (part, fees) = (share(t.price), share(t.fees));
        let sold = Trade {
            id,
            state: State::Sold,
            quantity,
            price,
            fees,
            closed_at: Some(now),
            line: sale.line.clone(),
            uid: None,
            ..t.clone()
        };
        (t.quantity, t.price, t.fees) = (t.quantity - quantity, t.price - part, t.fees - fees);
        self.list.push(sold);
        true
    }

    fn save(&self) -> Result<(), String> {
        if !self.writable {
            return Err("Vente non enregistrée : le journal était inaccessible au lancement.".into());
        }
        files::save(&self.path, &self.list).map_err(|e| format!("Vente non enregistrée : {e}"))
    }

    fn in_sale(&mut self, id: u32) -> Result<&mut Trade, String> {
        let found = self.list.iter_mut().find(|t| t.id == id && t.state == State::Listed);
        found.ok_or_else(|| "Cette vente n'est plus en cours.".into())
    }

    /// `tax` : taxe de mise en vente, en centièmes de pour cent.
    pub fn apply(&mut self, change: TradeChange, tax: u64, now: i64) -> Result<(), String> {
        self.add(change, tax, now, false)
    }

    /// `heard` : achat annoncé par le jeu.
    fn add(&mut self, change: TradeChange, tax: u64, now: i64, heard: bool) -> Result<(), String> {
        let check = |quantity: u64, price: u64| {
            let ok = (1..=MOST).contains(&quantity) && (1..=MAX).contains(&price);
            ok.then_some(()).ok_or_else(|| "Quantité ou prix impossible.".to_string())
        };
        let fee = |price: u64| fee(price, tax);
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
            line: String::new(),
            uid: None,
            place: String::new(),
            ends: None,
            guessed: false,
            heard: false,
        };
        let before = self.list.clone();
        match change {
            TradeChange::Buy { item, quantity, price } => {
                check(quantity, price)?;
                self.list.push(Trade { heard, ..new(item, State::Bought, quantity, price, 0) });
            }
            TradeChange::List { item, quantity, price } => {
                check(quantity, price)?;
                self.list.push(new(item, State::Listed, quantity, price, fee(price)));
            }
            TradeChange::Sold(id) => {
                let t = self.in_sale(id)?;
                (t.state, t.closed_at) = (State::Sold, Some(now));
            }
            TradeChange::Sales(sales) => {
                sales.iter().try_for_each(|s| check(s.quantity, s.price))?;
                for (id, sale) in (id..).zip(sales) {
                    if sale.bought {
                        let mut bought = new(sale.item, State::Bought, sale.quantity, sale.price, 0);
                        (bought.id, bought.line) = (id, sale.line);
                        self.list.push(bought);
                        continue;
                    }
                    if !self.settle(&sale, id, now) {
                        let mut sold = new(sale.item, State::Sold, sale.quantity, sale.price, fee(sale.price));
                        (sold.id, sold.closed_at, sold.line) = (id, Some(now), sale.line);
                        self.list.push(sold);
                    }
                }
            }
            TradeChange::Withdraw(id) => {
                let t = self.in_sale(id)?;
                (t.state, t.closed_at) = (State::Withdrawn, Some(now));
            }
            TradeChange::NotSold(id) => {
                let t = self.list.iter_mut().find(|t| t.id == id && t.guessed).ok_or("Cette vente est certaine.")?;
                (t.state, t.guessed) = (State::Withdrawn, false);
            }
            TradeChange::Reprice { id, price, fee } => {
                check(1, price)?;
                let t = self.in_sale(id)?;
                (t.price, t.fees, t.changes) = (price, t.fees.saturating_add(fee).min(MAX), t.changes + 1);
            }
            TradeChange::Remove(id) => self.list.retain(|t| t.id != id),
        }
        self.save_or(before)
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

    fn sale(quantity: u64, price: u64) -> Sale {
        Sale { item: RING, quantity, price, line: String::new(), bought: false }
    }

    #[test]
    fn changement_arrete_en_route_puis_relu() {
        let (mut t, _d) = book();
        t.apply(list(500), 200, 10).unwrap();
        let good = t.all().to_vec();
        t.list.clear();
        t.reread();
        assert_eq!(t.all(), good);
        // Un fichier illisible n'efface rien.
        std::fs::write(&t.path, "[{").unwrap();
        t.reread();
        assert_eq!(t.all(), good);
    }
    #[test]
    fn ventes_du_meme_serveur_seulement() {
        let (mut t, d) = book();
        let l = |uid, price| Listing { uid, item: RING, quantity: 1, price, left: SALE_LASTS };
        t.listed(&l(1, 900), "Kiwi|1", 200, 10).unwrap();
        t.listed(&l(2, 700), "Prune|1", 200, 10).unwrap();
        t.apply(list(500), 200, 10).unwrap();
        let mut homes = crate::shared::Shared::open(d.path());
        homes.set_home("Kiwi", 291, 10).unwrap();
        homes.set_home("Prune", 292, 10).unwrap();
        // Notée à la main, la dernière peut être de n'importe quel serveur.
        assert_eq!(t.open_sales(homes.near(291)), [(RING, 900), (RING, 500)], "l'annonce d'un inconnu à 700 n'est pas la sienne");
        assert_eq!(t.open_sales(homes.near(0)).len(), 3);
    }
    #[test]
    fn lots_impossibles_oublies() {
        let (mut t, d) = book();
        t.apply(list(500), 200, 10).unwrap();
        let good = t.all()[0].clone();
        let bad = [
            Trade { quantity: 0, ..good.clone() }, Trade { quantity: u64::MAX, ..good.clone() }, Trade { price: u64::MAX, ..good.clone() },
            Trade { fees: u64::MAX, ..good.clone() }, Trade { id: u32::MAX, ..good.clone() },
        ];
        t.replace([vec![Trade { at: i64::MIN, ends: Some(i64::MIN), ..good }], bad.to_vec()].concat()).unwrap();
        let mut t = Trades::open(d.path()).0;
        assert_eq!(t.all().len(), 1);
        assert!(t.all()[0].priced_at() < 0, "l'heure impossible ne déborde pas");
        t.restore(bad.to_vec()).unwrap();
        assert_eq!(t.all().len(), 1, "ni par un import");
    }
    #[test]
    fn ventes_suivies_par_le_reseau() {
        let (mut t, _d) = book();
        let l = |uid, price, left| Listing { uid, item: RING, quantity: 1, price, left };
        let now = 90_000_000;
        // Notée à la main, puis vue dans la liste du jeu.
        t.apply(list(10_000), 200, now - 500).unwrap();
        t.listings(&[l(1, 10_000, SALE_LASTS - 500), l(2, 500, SALE_LASTS - 86_400)], "Kiwi|1", 200, now, true).unwrap();
        assert_eq!((t.all().len(), t.all()[0].uid, t.all()[1].at), (2, Some(1), now - 86_400));
        t.listed(&l(3, 49_997, SALE_LASTS), "Kiwi|1", 200, now).unwrap();
        t.repriced(3, 39_997, 200, now + 9).unwrap();
        assert_eq!((t.all()[2].price, t.all()[2].fees, t.all()[2].changes), (39_997, 1800, 1), "1 000 puis 800 de taxe, comme en jeu");
        // Le lot 1 a disparu : vendu. Celui d'un autre HDV n'est pas concerné.
        t.listed(&l(4, 70, SALE_LASTS), "Prune|1", 200, now).unwrap();
        t.listings(&[l(2, 450, 500), l(3, 39_997, SALE_LASTS)], "Kiwi|1", 200, now + 100, true).unwrap();
        let states: Vec<State> = t.all().iter().map(|t| t.state).collect();
        assert_eq!(states, [State::Sold, State::Listed, State::Listed, State::Listed]);
        assert_eq!((t.all()[1].price, t.all()[1].fees), (450, 19), "prix changé sans ModuloFus");
        // Revenu tout seul après 28 jours.
        t.listings(&[l(3, 39_997, 9)], "Kiwi|1", 200, now + 900, true).unwrap();
        assert_eq!(t.all()[1].state, State::Withdrawn);
        t.removed(3, now).unwrap();
        assert_eq!(t.all()[2].state, State::Withdrawn);
        assert_eq!(t.open_lots("Prune").iter().map(|m| m.key).collect::<Vec<_>>(), [Key { item: RING, lot: 1, price: 70 }]);
        assert!(t.open_lots("Kiwi").is_empty() && t.open_lots("").is_empty(), "tout est vendu ou repris");
        assert!(!t.sold("Prune", RING, 10, 70, now).unwrap(), "même prix, autre taille de lot");
        assert!(t.sold("Prune", RING, 1, 70, now).unwrap() && !t.sold("Prune", RING, 1, 70, now).unwrap());
    }
    #[test]
    fn la_vente_d_un_personnage_ne_solde_pas_le_lot_d_un_autre() {
        let (mut t, _d) = book();
        let l = |uid| Listing { uid, item: RING, quantity: 1, price: 500, left: SALE_LASTS };
        for (i, name) in ["Kiwi", "Prune", "Mangue"].into_iter().enumerate() {
            t.listed(&l(i as u64), &format!("{name}|1"), 200, 10).unwrap();
        }
        assert!(t.sold("Prune", RING, 1, 500, 20).unwrap());
        let seen = ChatTrade { item: RING, quantity: 1, price: 500, bought: false, minute: 700 };
        t.follow_chat(&[seen], "Mangue", 200, 90_000_000, 90_000_000).unwrap();
        assert_eq!(t.open_lots("Kiwi").len(), 1);
        assert!(!t.sold("Prune", RING, 1, 500, 40).unwrap(), "elle n'en a plus : le chat s'en charge");
    }
    #[test]
    fn vente_annoncee_avant_de_connaitre_le_personnage() {
        let (mut t, _d) = book();
        let l = |uid, price| Listing { uid, item: RING, quantity: 1, price, left: SALE_LASTS };
        for (uid, price, place) in [(1, 500, "Kiwi-Bleu|1"), (2, 500, "Kiwi-Bleu|2"), (3, 70, "Kiwi-Bleu|1"), (4, 70, "Prune|1")] {
            t.listed(&l(uid, price), place, 200, 10).unwrap();
        }
        assert!(t.sold("", RING, 1, 500, 20).unwrap(), "un seul vendeur possible");
        assert!(!t.sold("", RING, 1, 70, 30).unwrap(), "à qui ? le chat le dira");
        assert_eq!(t.all().iter().map(|t| t.state).collect::<Vec<_>>(), [State::Sold, State::Listed, State::Listed, State::Listed]);
    }
    #[test]
    fn lots_identiques_vendus_un_par_un() {
        let (mut t, _d) = book();
        let l = |uid| Listing { uid, item: RING, quantity: 1, price: 500, left: SALE_LASTS };
        let (now, place) = (90_000_000, "Kiwi|1");
        let count = |t: &Trades, s: State| t.all().iter().filter(|t| t.state == s).count();
        t.listings(&[l(1), l(2), l(3)], place, 200, now, true).unwrap();
        // Le jeu vend le 3 ; le chat solde le premier venu.
        t.apply(TradeChange::Sales(vec![sale(1, 500)]), 200, now + 5).unwrap();
        t.listings(&[l(1), l(2)], place, 200, now + 10, true).unwrap();
        assert_eq!((count(&t, State::Sold), count(&t, State::Listed)), (1, 2));
        assert!(t.sold("Kiwi", RING, 1, 500, now + 20).unwrap());
        t.listings(&[], place, 200, now + 30, true).unwrap();
        assert_eq!((t.all().len(), count(&t, State::Sold), t.summary(None).fees), (3, 3, 30), "trois ventes, trois taxes");
        // Noté vendu, mais toujours là : il rouvre.
        t.listings(&[l(2)], place, 200, now + 40, true).unwrap();
        assert_eq!(count(&t, State::Listed), 1);
    }
    #[test]
    fn un_lot_note_vendu_a_la_place_d_un_autre_se_reprend_et_change_de_prix() {
        let (mut t, _d) = book();
        let l = |uid| Listing { uid, item: RING, quantity: 1, price: 500, left: SALE_LASTS };
        let now = 90_000_000;
        t.listings(&[l(1), l(2), l(3), l(4)], "Kiwi|1", 200, now, true).unwrap();
        // Le jeu a vendu le 3 et le 4, sans dire lesquels : les deux premiers sont notés vendus. Le joueur a encore les siens à l'écran.
        for _ in 0..2 {
            assert!(t.sold("Kiwi", RING, 1, 500, now + 5).unwrap());
        }
        t.repriced(1, 450, 200, now + 6).unwrap();
        t.removed(2, now + 7).unwrap();
        t.listings(&[Listing { price: 450, ..l(1) }], "Kiwi|1", 200, now + 8, true).unwrap();
        let count = |s: State, price| t.all().iter().filter(|t| (t.state, t.price) == (s, price)).count();
        assert_eq!((count(State::Sold, 500), count(State::Listed, 450), count(State::Withdrawn, 500), t.all().len()), (2, 1, 1, 4));
        assert_eq!(t.summary(None).fees, 49);
    }
    #[test]
    fn disparu_sans_ecoute_continue() {
        let (mut t, _d) = book();
        let l = |uid| Listing { uid, item: RING, quantity: 10, price: 500, left: SALE_LASTS };
        let now = 90_000_000;
        t.listings(&[l(1), l(2)], "", 200, now, true).unwrap();
        t.listings(&[], "", 200, now, true).unwrap();
        assert!(t.all().iter().all(|t| t.state == State::Listed), "compte inconnu : rien n'est déduit");
        t.listings(&[l(1), l(2)], "Kiwi|1", 200, now, false).unwrap();
        t.apply(TradeChange::Sales(vec![sale(1, 50)]), 200, now).unwrap();
        assert_eq!(t.all()[0].quantity, 10, "un lot du jeu ne se vend pas à moitié");
        t.listings(&[l(2)], "Kiwi|1", 200, now + 9, false).unwrap();
        let first = t.all()[0].clone();
        assert_eq!((first.state, first.guessed), (State::Sold, true));
        t.apply(TradeChange::NotSold(first.id), 200, now + 10).unwrap();
        assert_eq!(t.all()[0].state, State::Withdrawn);
        assert!(t.apply(TradeChange::NotSold(first.id), 200, now + 11).is_err());
    }
    #[test]
    fn chat_suivi_tout_seul_sans_doublon() {
        let (mut t, _d) = book();
        let c = |bought, price, minute| ChatTrade { item: RING, quantity: 1, price, bought, minute };
        let noon = 20_000 * 86_400 + 12 * 3600;
        let follow = |t: &mut Trades, seen: &[ChatTrade], account: &str, local: i64| t.follow_chat(seen, account, 200, local, local).unwrap();
        let first = [c(true, 500, 700), c(false, 1000, 710)];
        assert_eq!(follow(&mut t, &first, "Kiwi", noon), 2);
        assert_eq!((t.summary(None).bought, t.summary(None).sold, t.summary(None).fees), (500, 1000, 20));
        assert_eq!(follow(&mut t, &first, "Kiwi", noon + 5), 0, "même chat, une seconde plus tard");
        // Deux lots identiques achetés dans la même minute, puis le même achat sur un autre compte.
        assert_eq!(follow(&mut t, &[c(true, 500, 700), c(true, 500, 700)], "Kiwi", noon + 9), 1);
        assert_eq!(follow(&mut t, &[c(true, 500, 700)], "Prune", noon + 9), 1);
        // Après minuit, la ligne de 23 h 50 reste celle d'hier.
        let late = 20_001 * 86_400 - 300;
        assert_eq!(follow(&mut t, &[c(true, 9, 1430)], "Kiwi", late), 1);
        assert_eq!(follow(&mut t, &[c(true, 9, 1430)], "Kiwi", late + 900), 0);
        // Effacée par le joueur, encore visible dans le chat : elle ne revient pas.
        let id = t.all().last().unwrap().id;
        t.apply(TradeChange::Remove(id), 200, late).unwrap();
        assert_eq!(follow(&mut t, &[c(true, 9, 1430)], "Kiwi", late + 901), 0);
    }
    #[test]
    fn chat_ligne_relue_de_travers() {
        let (mut t, _d) = book();
        let c = |price| ChatTrade { item: RING, quantity: 1, price, bought: true, minute: 700 };
        let follow = |t: &mut Trades, seen: &[ChatTrade]| t.follow_chat(seen, "Kiwi", 200, 90_000_000, 90_000_000).unwrap();
        assert_eq!(follow(&mut t, &[c(321_223)]), 1);
        assert_eq!(follow(&mut t, &[c(321_228)]), 0, "une seule ligne à l'écran, déjà notée");
        assert_eq!(follow(&mut t, &[c(999), c(321_223)]), 1, "deux lignes : la seconde est nouvelle");
        assert_eq!(t.all().iter().map(|t| t.price).collect::<Vec<_>>(), [321_223, 999]);
    }
    #[test]
    fn chat_reconnait_ce_qui_est_note_a_la_main() {
        let (mut t, _d) = book();
        let now = 90_000_000;
        t.apply(TradeChange::Buy { item: RING, quantity: 1, price: 500 }, 200, now - 60).unwrap();
        t.apply(list(1000), 200, now - 50).unwrap();
        t.apply(TradeChange::Sold(2), 200, now - 40).unwrap();
        let c = |bought, price| ChatTrade { item: RING, quantity: 1, price, bought, minute: 700 };
        assert_eq!(t.follow_chat(&[c(true, 500), c(false, 1000)], "Kiwi", 200, now, now).unwrap(), 0);
        assert_eq!((t.all().len(), t.summary(None).fees), (2, 20));
        assert!(t.all().iter().all(|t| t.line.starts_with("chat|")));
    }
    #[test]
    fn chat_colle_apres_le_suivi_automatique() {
        let (mut t, _d) = book();
        let catalog = Catalog::embedded();
        let line = "[21:04] Banque : + 500 Kamas (vente : 10 Sable Fin).";
        let seen = read_chat(line, &catalog).unwrap();
        t.follow_chat(&[seen], "Kiwi", 200, 90_000_000, 90_000_000).unwrap();
        assert_eq!(read_sales(line, &catalog, t.all()).known, [true]);
    }
    #[test]
    fn chat_recolle_une_vente_deja_notee_est_signalee() {
        let (mut t, _d) = book();
        let catalog = Catalog::embedded();
        let first = "[21:04] Banque : + 500 Kamas (vente : 10 Sable Fin).";
        let read = read_sales(first, &catalog, t.all());
        assert_eq!(read.known, [false]);
        t.apply(TradeChange::Sales(read.found), 200, 10).unwrap();
        // La même ligne deux fois : une seule est déjà notée.
        let again = format!("{first}\n{first}\n[22:00] Banque : + 500 Kamas (vente : 10 Sable Fin).");
        assert_eq!(read_sales(&again, &catalog, t.all()).known, [true, false, false]);
    }
    #[test]
    fn une_mise_en_vente_de_plusieurs_lots_se_solde_petit_a_petit() {
        let (mut t, _d) = book();
        t.apply(TradeChange::List { item: RING, quantity: 500, price: 50_000 }, 200, 10).unwrap();
        t.apply(TradeChange::Sales(vec![sale(100, 10_000), sale(100, 10_000)]), 200, 20).unwrap();
        let s = t.summary(None);
        assert_eq!((s.sold, s.pending, s.fees), (20_000, 30_000, 1000), "la taxe n'est comptée qu'une fois");
        t.apply(TradeChange::Sales(vec![sale(100, 10_000); 3]), 200, 30).unwrap();
        let s = t.summary(None);
        assert_eq!((s.sold, s.pending, s.fees, s.items[0].sold_quantity), (50_000, 0, 1000, 500));
    }
    #[test]
    fn un_prix_change_en_jeu_sans_le_noter() {
        let (mut t, _d) = book();
        t.apply(list(10_000), 200, 10).unwrap();
        t.apply(TradeChange::Sales(vec![sale(1, 9000)]), 200, 20).unwrap();
        assert_eq!((t.all().len(), t.summary(None).sold, t.summary(None).pending, t.summary(None).fees), (1, 9000, 0, 200));
    }
    #[test]
    fn un_import_complete_le_journal_sans_rien_effacer() {
        let (mut t, _d) = book();
        t.apply(list(10_000), 200, 10).unwrap();
        let old = t.all().to_vec();
        t.apply(TradeChange::Sold(1), 200, 20).unwrap();
        t.apply(list(500), 200, 30).unwrap();
        t.restore(old).unwrap();
        assert_eq!((t.all().len(), t.all()[0].state), (2, State::Sold), "la vente la plus à jour reste");
        t.restore(Vec::new()).unwrap();
        assert_eq!(t.all().len(), 2);
        let (mut other, _d) = book();
        other.apply(list(77), 200, 5).unwrap();
        let theirs = other.all().to_vec();
        for _ in 0..2 {
            t.restore(theirs.clone()).unwrap();
            assert_eq!(t.all().len(), 3, "ajoutée une seule fois");
        }
        let mut ids: Vec<u32> = t.all().iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 3);
    }
    #[test]
    fn une_ecriture_ratee_ne_laisse_rien() {
        let (mut t, _d) = book();
        t.writable = false;
        assert!(t.apply(list(10), 200, 0).is_err());
        assert!(t.all().is_empty(), "un nouvel essai ne doublerait pas la ligne");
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
        let read = read_sales(text, &catalog, &[]);
        let id = |n: &str| catalog.named(n).unwrap().id;
        let found: Vec<_> = read.found.iter().map(|s| (s.item, s.quantity, s.price)).collect();
        assert_eq!(found, [(id("Sable Fin"), 100, 12_000), (id("Anneau Ouroboulos"), 1, 41_500)]);
        assert_eq!(read.found[0].line, "[21:04] Banque : + 12 000 Kamas (vente : 100 Sable Fin).");
        assert_eq!(read.unknown, ["Banque : + 5 Kamas (vente : 1 Truc inconnu)."]);
    }
    #[test]
    fn une_vente_lue_cloture_sa_mise_en_vente() {
        let (mut t, _d) = book();
        t.apply(list(10_000), 200, 10).unwrap();
        let sold = |price| TradeChange::Sales(vec![sale(1, price)]);
        t.apply(sold(10_000), 200, 20).unwrap();
        assert_eq!((t.all().len(), t.all()[0].state, t.all()[0].fees), (1, State::Sold, 200));
        // Jamais notée comme mise en vente : ajoutée, avec sa taxe.
        t.apply(sold(5000), 200, 30).unwrap();
        assert_eq!((t.all().len(), t.all()[1].state, t.all()[1].fees), (2, State::Sold, 100));
        let absurd = TradeChange::Sales(vec![sale(1, 7), sale(0, 7)]);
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
    #[test]
    fn un_achat_identique_plus_tard_est_un_autre_achat() {
        let (mut t, _d) = book();
        // Le joueur a deux heures d'avance sur l'heure universelle. Achat annoncé par le jeu à 12 h, chez lui.
        let (noon, shift) = (100 * 86_400 + 10 * 3600, 7200);
        t.bought(312, 100, 4000, noon + 20).unwrap();
        let line = |minute| ChatTrade { item: 312, quantity: 100, price: 4000, bought: true, minute };
        // L'écoute s'arrête. Le chat montre encore cet achat, puis un nouveau.
        let mut read = |lines: &[ChatTrade], now: i64| t.follow_chat(lines, "Kiwi-Bleu", 0, now, now + shift).unwrap();
        assert_eq!(read(&[line(720)], noon + 3600), 0, "le même, relu une heure après");
        assert_eq!(read(&[line(720), line(781)], noon + 3660), 1);
        assert_eq!(t.all().len(), 2);
        // Seul le nouveau est à l'écran.
        let (mut t, _d) = book();
        t.bought(312, 100, 4000, noon + 20).unwrap();
        assert_eq!(t.follow_chat(&[line(780)], "Kiwi-Bleu", 0, noon + 3600, noon + 3600 + shift).unwrap(), 1);
        // Tapé à la main plus tard : c'est bien celui du chat.
        let (mut t, _d) = book();
        t.apply(TradeChange::Buy { item: 312, quantity: 100, price: 4000 }, 0, noon + 7200).unwrap();
        assert_eq!(t.follow_chat(&[line(720)], "Kiwi-Bleu", 0, noon + 7300, noon + 7300 + shift).unwrap(), 0);
    }
}
