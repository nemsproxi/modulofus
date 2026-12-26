//! Prix partagés entre joueurs de confiance d'un même serveur de jeu : le plus récent est retenu. Les prix absurdes, une
//! erreur de lecture par exemple, sont écartés par `prices`.

use crate::catalog::ItemId;
use crate::files;
use crate::prices::{Offer, Reading, Source, World, LOTS, MAX_PRICE};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Un prix vu il y a plus d'un jour ne dit plus rien du marché.
pub const FRESH: i64 = 86_400;
/// Ses propres empreintes à retenir : une par jour.
const MINE: usize = 3;

/// Objet, lot, prix, heure.
pub type Line = (ItemId, u32, u64, i64);
/// Prix et heure, par joueur.
type Seen = BTreeMap<String, (u64, i64)>;

/// Ce qu'on sait d'un serveur de jeu.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Room {
    /// Dernier de ses relevés déjà envoyé.
    #[serde(deserialize_with = "files::moment")]
    sent: i64,
    /// Où reprendre la lecture.
    #[serde(deserialize_with = "files::moment")]
    since: i64,
    /// Empreintes données par le serveur à ses propres envois.
    mine: Vec<String>,
    /// Objet, lot, joueur, prix, heure.
    rows: Vec<(ItemId, u32, String, u64, i64)>,
    #[serde(skip)]
    seen: HashMap<(ItemId, u32), Seen>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    on: bool,
    /// Serveur de jeu de chaque personnage, choisi par le joueur. Ces noms restent sur ce PC.
    homes: BTreeMap<String, World>,
    rooms: BTreeMap<World, Room>,
}

pub struct Shared {
    saved: Saved,
    path: PathBuf,
    writable: bool,
    /// À afficher au lancement.
    pub warning: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RoomView {
    pub world: World,
    /// Prix utilisables, et joueurs qui les ont vus.
    pub prices: usize,
    pub players: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Summary {
    pub on: bool,
    pub homes: BTreeMap<String, World>,
    pub rooms: Vec<RoomView>,
}

impl Shared {
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("partage.json");
        // Le serveur de chaque personnage a été choisi par le joueur : il ne se perd pas sans le dire.
        let parse = |t: &str| serde_json::from_str(t).map_err(|_| "Choisis de nouveau le serveur de tes personnages : le fichier des prix partagés est abîmé.".to_string());
        let loaded = files::load(&path, parse);
        let mut saved: Saved = loaded.value.unwrap_or_default();
        for room in saved.rooms.values_mut() {
            for (item, lot, who, price, at) in std::mem::take(&mut room.rows) {
                room.seen.entry((item, lot)).or_default().insert(who, (price, at));
            }
        }
        Self { saved, path, writable: loaded.writable, warning: loaded.warning }
    }

    fn save(&self) -> Result<(), String> {
        if !self.writable {
            return Err("Prix partagés non enregistrés : leur fichier était inaccessible au lancement.".into());
        }
        let mut saved = self.saved.clone();
        for room in saved.rooms.values_mut() {
            let seen = std::mem::take(&mut room.seen);
            room.rows = seen.into_iter().flat_map(|((item, lot), by)| by.into_iter().map(move |(who, (price, at))| (item, lot, who, price, at))).collect();
        }
        files::save(&self.path, &saved).map_err(|e| format!("Prix partagés non enregistrés : {e}"))
    }

    /// Ce qui a été vu avant d'activer le partage n'est jamais envoyé.
    pub fn set_on(&mut self, on: bool, now: i64) -> Result<(), String> {
        if on && !self.saved.on {
            self.saved.rooms.values_mut().for_each(|r| r.sent = now);
        }
        self.saved.on = on;
        self.save()
    }

    /// Serveur de jeu d'un personnage. Zéro l'oublie. Un serveur où ne joue plus personne est oublié aussi.
    pub fn set_home(&mut self, account: &str, world: World, now: i64) -> Result<(), String> {
        if world == 0 {
            self.saved.homes.remove(account);
        } else {
            self.saved.homes.insert(account.into(), world);
            self.saved.rooms.entry(world).or_insert_with(|| Room { sent: now, ..Room::default() });
        }
        let used: HashSet<World> = self.saved.homes.values().copied().collect();
        self.saved.rooms.retain(|world, _| used.contains(world));
        self.save()
    }

    pub fn home(&self, account: &str) -> World {
        self.saved.homes.get(account).copied().unwrap_or(0)
    }

    pub fn homes(&self) -> &BTreeMap<String, World> {
        &self.saved.homes
    }

    /// Personnages dont les objets et les ventes comptent avec les prix de ce marché. Serveur inconnu d'un côté ou de l'autre :
    /// rien ne dit qu'ils sont ailleurs.
    pub fn near(&self, market: World) -> impl Fn(&str) -> bool {
        let homes = self.saved.homes.clone();
        move |name| market == 0 || homes.get(name).is_none_or(|w| *w == 0 || *w == market)
    }

    /// Chaque serveur de jeu avec sa reprise de lecture. Vide si le partage est coupé.
    pub fn active(&self) -> Vec<(World, i64)> {
        self.saved.rooms.iter().filter(|_| self.saved.on).map(|(world, r)| (*world, r.since)).collect()
    }

    /// Relevés à envoyer : le dernier de chaque lot, lu par l'appli et non tapé, par un personnage de ce serveur.
    pub fn to_send(&self, world: World, readings: &[Reading], now: i64) -> Vec<Line> {
        let Some(room) = self.saved.rooms.get(&world) else { return Vec::new() };
        let from = room.sent.max(now - FRESH);
        let mut last: BTreeMap<(ItemId, u32), Line> = BTreeMap::new();
        for r in readings.iter().filter(|r| r.world == world && r.at > from && r.source != Source::Manual && LOTS.contains(&r.lot)) {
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

    /// `who` : l'empreinte que le serveur a donnée à cet envoi.
    pub fn sent(&mut self, world: World, until: i64, who: &str) -> Result<(), String> {
        // Le personnage a pu changer de serveur pendant l'envoi.
        if let Some(room) = self.saved.rooms.get_mut(&world) {
            room.sent = room.sent.max(until);
            if !who.is_empty() && !room.mine.iter().any(|m| m == who) {
                room.mine.push(who.into());
                let extra = room.mine.len().saturating_sub(MINE);
                room.mine.drain(..extra);
                room.seen.values_mut().for_each(|by| { by.remove(who); });
            }
        }
        self.save()
    }

    pub fn receive(&mut self, world: World, next: i64, list: Vec<(ItemId, u32, u64, i64, String)>, now: i64) -> Result<(), String> {
        let Some(room) = self.saved.rooms.get_mut(&world) else { return Ok(()) };
        for (item, lot, price, at, who) in list {
            if LOTS.contains(&lot) && (1..=MAX_PRICE).contains(&price) && (now - FRESH + 1..=now + 300).contains(&at) && !room.mine.contains(&who) {
                room.seen.entry((item, lot)).or_default().insert(who, (price, at));
            }
        }
        room.seen.retain(|_, by| {
            by.retain(|_, (_, at)| now - *at < FRESH);
            !by.is_empty()
        });
        room.since = next;
        self.save()
    }

    /// Prix retenu pour chaque lot de chaque serveur de jeu.
    pub fn offers(&self, now: i64) -> HashMap<World, HashMap<(ItemId, u32), Offer>> {
        let pick = |((item, lot), by): (&(ItemId, u32), &Seen)| {
            let (price, at) = *by.values().filter(|(_, at)| now - at < FRESH).max_by_key(|(_, at)| *at)?;
            Some(((*item, *lot), Offer { lot: *lot, price, at: at.min(now), shared: true }))
        };
        self.saved.rooms.iter().filter(|_| self.saved.on).map(|(world, r)| (*world, r.seen.iter().filter_map(pick).collect())).collect()
    }

    pub fn summary(&self) -> Summary {
        let view = |(world, r): (&World, &Room)| {
            let players: HashSet<&String> = r.seen.values().flat_map(|by| by.keys()).collect();
            RoomView { world: *world, prices: r.seen.len(), players: players.len() }
        };
        Summary { on: self.saved.on, homes: self.saved.homes.clone(), rooms: self.saved.rooms.iter().map(view).collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;
    const SALAR: World = 352;
    const DRACO: World = 295;
    fn reading(item: ItemId, lot: u32, price: Option<u64>, at: i64, source: Source, world: World) -> Reading {
        Reading { item, lot, price, at, source, world }
    }
    fn by(who: &str, price: u64, at: i64) -> (ItemId, u32, u64, i64, String) {
        (312, 100, price, at, who.into())
    }
    fn bench() -> (tempfile::TempDir, Shared) {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Shared::open(dir.path());
        for (name, world) in [("Kiwi", SALAR), ("Prune", SALAR), ("Mangue", DRACO)] {
            s.set_home(name, world, NOW - 1000).unwrap();
        }
        s.set_on(true, NOW - 1000).unwrap();
        (dir, s)
    }

    #[test]
    fn rien_ne_part_sans_accord_ni_serveur() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Shared::open(dir.path());
        assert!(!s.summary().on && s.active().is_empty());
        s.set_on(true, NOW).unwrap();
        assert!(s.active().is_empty(), "aucun personnage n'a de serveur");
        s.set_home("Kiwi", SALAR, NOW).unwrap();
        assert_eq!(s.active(), [(SALAR, 0)]);
        assert_eq!(Shared::open(dir.path()).active(), [(SALAR, 0)], "pareil après un redémarrage");
        s.set_on(false, NOW).unwrap();
        assert!(s.active().is_empty() && s.home("Kiwi") == SALAR);
    }
    #[test]
    fn chaque_personnage_envoie_a_son_serveur() {
        let (_dir, mut s) = bench();
        assert_eq!((s.home("Mangue"), s.home("Inconnu")), (DRACO, 0));
        assert!(!s.near(SALAR)("Mangue") && s.near(DRACO)("Mangue") && s.near(SALAR)("Inconnu") && s.near(0)("Mangue"));
        let all = [
            reading(1, 1, Some(5), NOW - 2000, Source::Network, SALAR), // avant le partage
            reading(1, 10, Some(48), NOW - 500, Source::Network, SALAR),
            reading(1, 10, Some(47), NOW - 400, Source::Screen, SALAR),
            reading(1, 10, Some(99), NOW - 300, Source::Network, DRACO),
            reading(2, 1, Some(9), NOW - 300, Source::Manual, SALAR),
            reading(3, 0, Some(9), NOW - 300, Source::Network, SALAR), // prix moyen
            reading(5, 1, Some(9), NOW - 300, Source::Network, 0), // personnage sans serveur
            reading(4, 1, Some(9), NOW - 300, Source::Network, SALAR),
            reading(4, 1, None, NOW - 200, Source::Network, SALAR), // plus d'offre
        ];
        assert_eq!(s.to_send(SALAR, &all, NOW), [(1, 10, 47, NOW - 400)]);
        s.sent(SALAR, NOW - 400, "moi").unwrap();
        assert!(s.to_send(SALAR, &all, NOW).is_empty());
        assert_eq!(s.to_send(DRACO, &all, NOW), [(1, 10, 99, NOW - 300)]);
        // Coupé puis rallumé : ce qui a été vu entre-temps ne part pas.
        s.set_on(false, NOW).unwrap();
        s.set_on(true, NOW).unwrap();
        assert!(s.to_send(DRACO, &all, NOW).is_empty());
    }
    #[test]
    fn le_prix_le_plus_recent_compte() {
        let (dir, mut s) = bench();
        s.receive(SALAR, NOW, vec![by("a", 3400, NOW - 50), by("b", 3500, NOW - 90)], NOW).unwrap();
        assert_eq!(s.offers(NOW)[&SALAR][&(312, 100)], Offer { lot: 100, price: 3400, at: NOW - 50, shared: true });
        assert!(s.offers(NOW)[&DRACO].is_empty(), "l'autre serveur a ses prix à lui");
        s.receive(SALAR, NOW, vec![by("c", 3300, NOW - 10), by("a", 3450, NOW - 5)], NOW).unwrap();
        assert_eq!(s.offers(NOW)[&SALAR][&(312, 100)].price, 3450);
        let again = Shared::open(dir.path());
        assert_eq!(again.summary().rooms, [RoomView { world: DRACO, prices: 0, players: 0 }, RoomView { world: SALAR, prices: 1, players: 3 }]);
        assert!(again.offers(NOW + FRESH)[&SALAR].is_empty(), "trop vieux");
    }
    #[test]
    fn un_vieux_prix_ne_passe_pas_pour_recent_et_les_siens_ne_comptent_pas() {
        let (_dir, mut s) = bench();
        let old = NOW - 20 * 3600;
        s.receive(SALAR, NOW, vec![by("a", 60, old), by("b", 65, old), by("c", 100, NOW)], NOW).unwrap();
        assert_eq!(s.offers(NOW)[&SALAR][&(312, 100)], Offer { lot: 100, price: 100, at: NOW, shared: true });
        // Un prix ou une heure impossible, quoi qu'en dise le serveur.
        s.receive(SALAR, NOW, vec![by("d", MAX_PRICE + 1, NOW), by("d", 5, i64::MIN), by("d", 5, NOW + 301)], NOW).unwrap();
        assert_eq!(s.offers(NOW)[&SALAR][&(312, 100)].price, 100);
        // Son propre envoi, reçu avant ou après avoir appris son empreinte.
        s.sent(SALAR, NOW, "c").unwrap();
        s.receive(SALAR, NOW, vec![by("c", 100, NOW)], NOW).unwrap();
        assert_eq!((s.offers(NOW)[&SALAR][&(312, 100)].price, s.summary().rooms[1].players), (65, 2));
    }
    #[test]
    fn un_serveur_sans_personnage_est_oublie() {
        let (_dir, mut s) = bench();
        s.receive(DRACO, NOW, vec![by("a", 3400, NOW - 50)], NOW).unwrap();
        s.set_home("Mangue", SALAR, NOW).unwrap();
        assert_eq!(s.active(), [(SALAR, 0)]);
        // Réponse arrivée trop tard.
        s.receive(DRACO, NOW, vec![by("a", 3400, NOW - 50)], NOW).unwrap();
        s.set_home("Kiwi", 0, NOW).unwrap();
        s.set_home("Prune", 0, NOW).unwrap();
        assert_eq!((s.active(), s.summary().homes.len()), (vec![(SALAR, 0)], 1));
    }
}
