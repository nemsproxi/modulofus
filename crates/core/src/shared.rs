//! Prix partagés entre joueurs d'un même serveur de jeu. Tout le monde peut en envoyer : aucun n'est cru seul s'il est absurde.

use crate::catalog::ItemId;
use crate::files;
use crate::prices::{Offer, Reading, Source, LOTS};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::path::{Path, PathBuf};

/// Un prix vu il y a plus d'un jour ne dit plus rien du marché.
const FRESH: i64 = 86_400;
/// Les prix d'un joueur seul comptent, à partir de trois joueurs c'est le prix du milieu.
const CROWD: usize = 3;

/// Objet, lot, prix, heure.
pub type Line = (ItemId, u32, u64, i64);
/// Prix et heure, par joueur.
type Seen = BTreeMap<String, (u64, i64)>;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    on: bool,
    /// Serveur de jeu. Zéro : pas encore choisi.
    world: u16,
    /// Numéro anonyme de cette installation, connu du seul serveur de partage.
    sender: String,
    /// Dernier de ses relevés déjà envoyé.
    sent: i64,
    /// Où reprendre la lecture.
    since: i64,
    /// Objet, lot, joueur, prix, heure.
    rows: Vec<(ItemId, u32, String, u64, i64)>,
}

pub struct Shared {
    saved: Saved,
    rows: HashMap<(ItemId, u32), Seen>,
    path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Summary {
    pub on: bool,
    pub world: u16,
    /// Prix utilisables, et joueurs qui les ont vus.
    pub prices: usize,
    pub players: usize,
}

fn anonymous() -> String {
    // Chaque état est semé par le système.
    (0..2).map(|i| { let mut h = RandomState::new().build_hasher(); h.write_u8(i); format!("{:016x}", h.finish()) }).collect()
}

impl Shared {
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("partage.json");
        let mut saved: Saved = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut rows: HashMap<_, Seen> = HashMap::new();
        for (item, lot, who, price, at) in std::mem::take(&mut saved.rows) {
            rows.entry((item, lot)).or_default().insert(who, (price, at));
        }
        Self { saved, rows, path }
    }

    fn save(&mut self) -> Result<(), String> {
        let rows = self.rows.iter().flat_map(|((item, lot), by)| by.iter().map(move |(who, (price, at))| (*item, *lot, who.clone(), *price, *at)));
        let saved = Saved { rows: rows.collect(), ..self.saved.clone() };
        files::save(&self.path, &saved).map_err(|e| format!("Prix partagés non enregistrés : {e}"))
    }

    /// Changer de serveur de jeu oublie les prix de l'ancien.
    pub fn set(&mut self, on: bool, world: u16, now: i64) -> Result<(), String> {
        if world != self.saved.world {
            self.rows.clear();
            // Les relevés d'avant viennent d'un autre marché, ou d'un moment où rien n'était partagé.
            (self.saved.since, self.saved.sent) = (0, now);
        }
        if on && !self.saved.on {
            self.saved.sent = self.saved.sent.max(now - 3600);
        }
        if on && self.saved.sender.len() != 32 {
            self.saved.sender = anonymous();
        }
        (self.saved.on, self.saved.world) = (on, world);
        self.save()
    }

    /// Serveur de jeu, numéro d'envoi et reprise de lecture, si le partage est actif.
    pub fn active(&self) -> Option<(u16, String, i64)> {
        let s = &self.saved;
        (s.on && s.world > 0).then(|| (s.world, s.sender.clone(), s.since))
    }

    /// Relevés à envoyer : le dernier de chaque lot, lu par l'appli et non tapé.
    pub fn to_send(&self, readings: &[Reading], now: i64) -> Vec<Line> {
        let from = self.saved.sent.max(now - FRESH);
        let mut last: BTreeMap<(ItemId, u32), Line> = BTreeMap::new();
        for r in readings.iter().filter(|r| r.at > from && r.source != Source::Manual && LOTS.contains(&r.lot)) {
            if let Some(price) = r.price {
                last.insert((r.item, r.lot), (r.item, r.lot, price, r.at));
            } else {
                last.remove(&(r.item, r.lot));
            }
        }
        let mut list: Vec<Line> = last.into_values().collect();
        list.sort_by_key(|l| l.3);
        list
    }

    pub fn sent(&mut self, until: i64) -> Result<(), String> {
        self.saved.sent = self.saved.sent.max(until);
        self.save()
    }

    pub fn receive(&mut self, world: u16, next: i64, list: Vec<(ItemId, u32, u64, i64, String)>, now: i64) -> Result<(), String> {
        // Le joueur a changé de serveur pendant la lecture.
        if self.saved.world != world {
            return Ok(());
        }
        for (item, lot, price, at, who) in list {
            if LOTS.contains(&lot) && price > 0 && at <= now + 300 {
                self.rows.entry((item, lot)).or_default().insert(who, (price, at));
            }
        }
        self.rows.retain(|_, by| {
            by.retain(|_, (_, at)| now - *at < FRESH);
            !by.is_empty()
        });
        self.saved.since = next;
        self.save()
    }

    /// Prix retenu pour chaque lot.
    pub fn offers(&self, now: i64) -> HashMap<(ItemId, u32), Offer> {
        let pick = |((item, lot), by): (&(ItemId, u32), &Seen)| {
            let mut fresh: Vec<(u64, i64)> = by.values().filter(|(_, at)| now - at < FRESH).copied().collect();
            let latest = *fresh.iter().max_by_key(|(_, at)| *at)?;
            let price = if fresh.len() >= CROWD {
                fresh.sort_unstable();
                fresh[fresh.len() / 2].0
            } else {
                latest.0
            };
            Some(((*item, *lot), Offer { lot: *lot, price, at: latest.1.min(now) }))
        };
        if self.saved.on { self.rows.iter().filter_map(pick).collect() } else { HashMap::new() }
    }

    pub fn summary(&self) -> Summary {
        let players: std::collections::HashSet<&String> = self.rows.values().flat_map(|by| by.keys()).collect();
        Summary { on: self.saved.on, world: self.saved.world, prices: self.rows.len(), players: players.len() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;
    fn reading(item: ItemId, lot: u32, price: Option<u64>, at: i64, source: Source) -> Reading {
        Reading { item, lot, price, at, source }
    }
    fn by(who: &str, price: u64, at: i64) -> (ItemId, u32, u64, i64, String) {
        (312, 100, price, at, who.into())
    }

    #[test]
    fn rien_ne_part_sans_accord() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Shared::open(dir.path());
        assert_eq!((s.active(), s.summary().on), (None, false));
        s.set(true, 0, NOW).unwrap();
        assert_eq!(s.active(), None, "serveur de jeu à choisir");
        s.set(true, 291, NOW).unwrap();
        let (world, sender, since) = s.active().unwrap();
        assert!(world == 291 && since == 0 && sender.len() == 32 && sender.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(Shared::open(dir.path()).active().unwrap().1, sender, "le même après un redémarrage");
        s.set(false, 291, NOW).unwrap();
        assert_eq!(s.active(), None);
    }
    #[test]
    fn envoie_le_dernier_releve_de_chaque_lot() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Shared::open(dir.path());
        s.set(true, 291, NOW - 1000).unwrap();
        let all = [
            reading(1, 1, Some(5), NOW - 2000, Source::Network), // avant le partage
            reading(1, 10, Some(48), NOW - 500, Source::Network),
            reading(1, 10, Some(47), NOW - 400, Source::Screen),
            reading(2, 1, Some(9), NOW - 300, Source::Manual),
            reading(3, 0, Some(9), NOW - 300, Source::Network), // prix moyen
            reading(4, 1, Some(9), NOW - 300, Source::Network),
            reading(4, 1, None, NOW - 200, Source::Network), // plus d'offre
        ];
        assert_eq!(s.to_send(&all, NOW), [(1, 10, 47, NOW - 400)]);
        s.sent(NOW - 400).unwrap();
        assert!(s.to_send(&all, NOW).is_empty());
    }
    #[test]
    fn un_faux_prix_ne_pese_pas_contre_trois_joueurs() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Shared::open(dir.path());
        s.set(true, 291, NOW).unwrap();
        s.receive(291, NOW, vec![by("a", 3400, NOW - 50), by("b", 3500, NOW - 90)], NOW).unwrap();
        assert_eq!(s.offers(NOW)[&(312, 100)], Offer { lot: 100, price: 3400, at: NOW - 50 });
        s.receive(291, NOW, vec![by("c", 1, NOW - 10), by("a", 3450, NOW - 5)], NOW).unwrap();
        assert_eq!(s.offers(NOW)[&(312, 100)].price, 3450, "le prix du milieu");
        let again = Shared::open(dir.path());
        assert_eq!((again.offers(NOW).len(), again.summary().players), (1, 3));
        assert!(again.offers(NOW + FRESH).is_empty(), "trop vieux");
        // Un autre serveur de jeu a d'autres prix.
        s.receive(292, NOW, vec![by("d", 9, NOW)], NOW).unwrap();
        assert_eq!(s.summary().players, 3);
        s.set(true, 292, NOW).unwrap();
        assert!(s.offers(NOW).is_empty() && s.active().unwrap().2 == 0);
    }
}
