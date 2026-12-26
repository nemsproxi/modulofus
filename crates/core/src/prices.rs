//! Journal des prix relevés, une ligne par lecture.

use crate::catalog::{ByItem, ItemId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Tailles de lot de l'HDV.
pub const LOTS: [u32; 4] = [1, 10, 100, 1000];
/// Numéro d'un serveur de jeu.
pub type World = u16;
/// Personnage dont le serveur n'est pas choisi, alors que d'autres le sont : son marché est à part.
pub const ELSEWHERE: World = u16::MAX;
/// Lot fictif : prix moyen à l'unité affiché par le jeu.
pub const AVERAGE: u32 = 0;
pub const MAX_PRICE: u64 = 100_000_000_000;
/// En dessous de cet écart, son propre relevé vaut mieux que celui d'un autre.
const NEWER: i64 = 1800;
/// Au-delà, une date à venir vient d'une horloge qui avançait.
const AHEAD: i64 = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Manual,
    Screen,
    Network,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    pub item: ItemId,
    pub lot: u32,
    /// Prix du lot entier. `None` : aucune offre.
    pub price: Option<u64>,
    /// Secondes depuis 1970.
    #[serde(deserialize_with = "crate::files::moment")]
    pub at: i64,
    pub source: Source,
    /// Serveur de jeu du personnage qui l'a vu. Zéro : inconnu, valable partout.
    #[serde(default, skip_serializing_if = "unknown")]
    pub world: World,
}

pub(crate) fn possible(r: &Reading) -> Result<(), String> {
    if r.lot != AVERAGE && !LOTS.contains(&r.lot) {
        return Err(format!("Lot inconnu : {}", r.lot));
    }
    if r.price.is_some_and(|p| p == 0 || p > MAX_PRICE) {
        return Err("Ce prix n'est pas possible.".into());
    }
    Ok(())
}

fn unknown(world: &World) -> bool {
    *world == 0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Offer {
    pub lot: u32,
    pub price: u64,
    pub at: i64,
    /// Vue par un autre joueur, qui a pu se tromper ou mentir.
    pub shared: bool,
}

/// Une offre au plus par taille de lot.
#[derive(Default)]
pub(crate) struct Offers {
    list: [Offer; LOTS.len()],
    len: usize,
}

impl std::ops::Deref for Offers {
    type Target = [Offer];
    fn deref(&self) -> &[Offer] {
        &self.list[..self.len]
    }
}

pub struct Journal {
    path: PathBuf,
    /// Une écriture interrompue a laissé une ligne sans fin.
    needs_newline: bool,
    history: ByItem<Vec<Reading>>,
    latest: ByItem<BTreeMap<u32, Reading>>,
    /// Prix moyens de tous les objets, envoyés d'un coup par le jeu. Gardés à part : ils rempliraient l'historique.
    averages: Averages,
    /// Prix d'autres joueurs. Jamais écrits dans le journal.
    shared: HashMap<World, HashMap<(ItemId, u32), Offer>>,
    /// Marché montré, et relevés des autres marchés.
    world: World,
    hidden: Vec<Reading>,
    /// Date la plus tardive de tout ce qui est gardé.
    newest: i64,
}

/// Prix moyens de tous les objets, par serveur de jeu.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Averages {
    /// Ancienne forme du fichier : une seule liste, valable partout.
    #[serde(deserialize_with = "crate::files::moment")]
    at: i64,
    prices: ByItem<u64>,
    worlds: HashMap<World, (i64, ByItem<u64>)>,
}

/// Redate les relevés notés pendant que l'horloge du PC avançait : ils passeraient pour les derniers jusqu'à cette date.
/// `list` est dans l'ordre d'écriture, donc chacun reçoit la date sûre qui le précède. Rend la première date donnée.
/// Le fichier n'est pas touché : c'est peut-être l'heure d'aujourd'hui qui est fausse.
fn redate(list: &mut [Reading], now: i64) -> Option<i64> {
    let sure = |at: i64| at <= now.saturating_add(AHEAD);
    let mut last = list.iter().map(|r| r.at).find(|at| sure(*at)).unwrap_or(now);
    let mut first = None;
    for r in list {
        if sure(r.at) {
            last = last.max(r.at);
        } else {
            r.at = last;
            first = first.or(Some(last));
        }
    }
    first
}

impl Averages {
    fn newest(&self) -> i64 {
        self.worlds.values().map(|(at, _)| *at).fold(self.at, i64::max)
    }
    fn redate(&mut self, now: i64, to: i64) {
        for at in self.worlds.values_mut().map(|(at, _)| at).chain([&mut self.at]) {
            if *at > now.saturating_add(AHEAD) {
                *at = to;
            }
        }
    }
    fn get(&self, world: World, item: ItemId) -> Option<Offer> {
        let own = self.worlds.iter().filter(|(w, _)| **w == world || **w == 0 || world == 0).map(|(_, (at, prices))| (*at, prices));
        let offer = |(at, prices): (i64, &ByItem<u64>)| Some(Offer { lot: AVERAGE, price: *prices.get(&item)?, at, shared: false });
        own.chain([(self.at, &self.prices)]).filter_map(offer).max_by_key(|o| o.at)
    }
}

impl Journal {
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::open_at(path, i64::MAX)
    }

    /// Sans se fier aux dates encore à venir.
    pub fn open_at(path: &Path, now: i64) -> io::Result<Self> {
        Self::open_in(path, now, 0)
    }

    /// Sur ce marché tout de suite, comme avec `set_world` : un long historique n'est rangé qu'une fois.
    pub fn open_in(path: &Path, now: i64, world: World) -> io::Result<Self> {
        let text = match crate::files::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        // Abîmé ou absent : le jeu renverra cette liste.
        let mut averages: Averages = fs::read(path.with_file_name("moyens.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut list: Vec<Reading> = text.split(|b| *b == b'\n').filter_map(|line| serde_json::from_slice(line).ok()).filter(|r| possible(r).is_ok()).collect();
        let needs_newline = text.last().is_some_and(|b| *b != b'\n');
        drop(text);
        let first = redate(&mut list, now);
        averages.redate(now, first.unwrap_or(0));
        averages.worlds.values_mut().map(|(_, prices)| prices).chain([&mut averages.prices]).for_each(|prices| prices.retain(|_, p| (1..=MAX_PRICE).contains(p)));
        let mut journal = Self { needs_newline, newest: averages.newest(), averages, world, ..Self::empty(path) };
        // Des milliers d'objets : la place exacte évite d'en réserver un tiers pour rien.
        let mut counts: ByItem<usize> = ByItem::default();
        list.iter().filter(|r| journal.shows(r.world)).for_each(|r| *counts.entry(r.item).or_default() += 1);
        journal.history = counts.into_iter().map(|(item, count)| (item, Vec::with_capacity(count))).collect();
        list.into_iter().for_each(|r| journal.keep(r));
        Ok(journal)
    }

    pub fn empty(path: &Path) -> Self {
        Self { path: path.to_path_buf(), needs_newline: false, history: ByItem::default(), latest: ByItem::default(), averages: Averages::default(), shared: HashMap::new(), world: 0, hidden: Vec::new(), newest: 0 }
    }

    /// Montre un marché : ses relevés, et ceux dont le serveur est inconnu. Zéro montre tout.
    pub fn set_world(&mut self, world: World) {
        if world == self.world {
            return;
        }
        let all = self.all();
        self.world = world;
        self.sort(all);
    }

    fn sort(&mut self, all: Vec<Reading>) {
        self.history.clear();
        self.latest.clear();
        self.hidden.clear();
        all.into_iter().for_each(|r| self.keep(r));
    }

    /// L'horloge du PC a pu être remise à l'heure depuis les derniers relevés.
    pub fn clock(&mut self, now: i64) {
        if self.newest <= now.saturating_add(AHEAD) {
            return;
        }
        let mut all = self.all();
        let first = redate(&mut all, now);
        self.averages.redate(now, first.unwrap_or(0));
        self.newest = self.averages.newest();
        self.sort(all);
    }

    fn shows(&self, world: World) -> bool {
        world == 0 || self.world == 0 || world == self.world
    }

    fn keep(&mut self, r: Reading) {
        self.newest = self.newest.max(r.at);
        if !self.shows(r.world) {
            return self.hidden.push(r);
        }
        // Un import peut apporter d'anciens relevés : l'historique reste dans l'ordre et le plus récent gagne.
        let history = self.history.entry(r.item).or_default();
        history.insert(history.partition_point(|other| other.at <= r.at), r);
        let latest = self.latest.entry(r.item).or_default().entry(r.lot).or_insert(r);
        if r.at >= latest.at {
            *latest = r;
        }
    }

    pub fn record(&mut self, r: Reading) -> Result<(), String> {
        possible(&r)?;
        self.record_all(&[r])
    }

    /// Ajoute des relevés possibles, tous ou aucun.
    pub fn record_all(&mut self, list: &[Reading]) -> Result<(), String> {
        if list.is_empty() {
            return Ok(());
        }
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut text = String::from(if self.needs_newline { "\n" } else { "" });
        for r in list {
            text += &serde_json::to_string(r).map_err(|e| e.to_string())?;
            text.push('\n');
        }
        let size = fs::metadata(&self.path).map_or(0, |m| m.len());
        let written = OpenOptions::new().create(true).append(true).open(&self.path).and_then(|mut f| f.write_all(text.as_bytes()));
        if let Err(e) = written {
            // Disque plein au milieu : ce qui a été écrit est retiré.
            let cut = OpenOptions::new().write(true).open(&self.path).and_then(|f| f.set_len(size));
            self.needs_newline |= cut.is_err();
            return Err(format!("Prix non enregistré : {e}"));
        }
        self.needs_newline = false;
        list.iter().for_each(|r| self.keep(*r));
        Ok(())
    }

    fn last(&self, item: ItemId, lot: u32) -> Option<Offer> {
        let r = self.latest.get(&item)?.get(&lot)?;
        Some(Offer { lot, price: r.price?, at: r.at, shared: false })
    }

    /// Dernières offres connues, du plus petit lot au plus grand. Celle d'un autre joueur sert quand elle est nettement
    /// plus récente que la sienne, et pas absurde.
    pub fn offers(&self, item: ItemId) -> Vec<Offer> {
        self.known(item).to_vec()
    }

    /// Comme `offers`, sans rien allouer.
    pub(crate) fn known(&self, item: ItemId) -> Offers {
        self.read(item, true)
    }
    /// Les offres que le joueur a vues lui-même.
    pub(crate) fn own(&self, item: ItemId) -> Offers {
        self.read(item, false)
    }
    fn read(&self, item: ItemId, borrow: bool) -> Offers {
        let mut all = Offers::default();
        let own = self.latest.get(&item);
        let theirs = self.shared.get(&self.world).filter(|t| borrow && !t.is_empty());
        if own.is_none() && theirs.is_none() {
            return all;
        }
        for lot in LOTS {
            let own = own.and_then(|l| l.get(&lot));
            let borrowed = theirs.and_then(|t| self.borrowed(t.get(&(item, lot))?, item, own));
            let last = || own.and_then(|r| Some(Offer { lot, price: r.price?, at: r.at, shared: false }));
            if let Some(offer) = borrowed.or_else(last) {
                all.list[all.len] = offer;
                all.len += 1;
            }
        }
        all
    }

    /// `own` : dernier relevé du joueur pour cette taille de lot.
    fn borrowed(&self, theirs: &Offer, item: ItemId, own: Option<&Reading>) -> Option<Offer> {
        let lot = theirs.lot;
        if own.is_some_and(|r| theirs.at < r.at + NEWER) {
            return None;
        }
        let known = own.and_then(|r| r.price).or_else(|| Some(self.average(item)?.price.saturating_mul(u64::from(lot))));
        let absurd = known.is_some_and(|k| theirs.price > k.saturating_mul(5) || theirs.price.saturating_mul(5) < k);
        (!absurd).then_some(*theirs)
    }

    pub fn set_shared(&mut self, offers: HashMap<World, HashMap<(ItemId, u32), Offer>>) {
        self.shared = offers;
    }

    /// Objets dont un prix a été vu.
    pub fn priced(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.latest.keys().copied()
    }

    /// Prix moyen à l'unité le plus récent.
    pub fn average(&self, item: ItemId) -> Option<Offer> {
        let all = self.averages.get(self.world, item);
        self.last(item, AVERAGE).into_iter().chain(all).max_by_key(|o| o.at)
    }

    pub fn set_averages(&mut self, prices: impl IntoIterator<Item = (ItemId, u64)>, at: i64, world: World) -> Result<(), String> {
        self.averages.worlds.insert(world, (at, prices.into_iter().collect()));
        self.newest = self.newest.max(at);
        crate::files::save(&self.path.with_file_name("moyens.json"), &self.averages).map_err(|e| format!("Prix moyens non enregistrés : {e}"))
    }

    /// Toutes les lectures, tous marchés confondus, de la plus ancienne à la plus récente.
    pub fn all(&self) -> Vec<Reading> {
        self.since(i64::MIN)
    }

    /// Pareil, à partir d'une date : un an d'historique n'est pas copié pour quelques heures.
    pub fn since(&self, from: i64) -> Vec<Reading> {
        let shown = self.history.values().flat_map(|list| &list[list.partition_point(|r| r.at < from)..]);
        let mut all: Vec<Reading> = shown.chain(self.hidden.iter().filter(|r| r.at >= from)).copied().collect();
        all.sort_by_key(|r| (r.at, r.item, r.lot));
        all
    }

    pub fn history(&self, item: ItemId) -> &[Reading] {
        self.history.get(&item).map_or(&[], Vec::as_slice)
    }

    /// Dernier prix plus de 5 fois au-dessus ou au-dessous des deux précédents : une seconde lecture le confirme,
    /// et une faute de frappe corrigée ne reste pas signalée.
    pub fn suspicious(&self, item: ItemId, lot: u32) -> bool {
        let mut prices = self.history(item).iter().rev().filter(|r| r.lot == lot).filter_map(|r| r.price);
        let Some(last) = prices.next() else { return false };
        let mut before = prices.take(2).peekable();
        before.peek().is_some() && before.all(|p| last > p.saturating_mul(5) || last.saturating_mul(5) < p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn read(item: u32, lot: u32, price: Option<u64>, at: i64) -> Reading {
        Reading { item, lot, price, at, source: Source::Manual, world: 0 }
    }

    #[test]
    fn les_marches_ne_se_melangent_pas() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prix.jsonl");
        let mut j = Journal::open(&path).unwrap();
        for (world, price, at) in [(352, 100, 10), (295, 900, 20), (0, 50, 5)] {
            j.record(Reading { item: 7, lot: 1, price: Some(price), at, source: Source::Network, world }).unwrap();
        }
        assert_eq!(j.offers(7)[0].price, 900, "sans serveur choisi, tout compte");
        j.set_world(352);
        assert_eq!((j.offers(7)[0].price, j.history(7).len(), j.all().len()), (100, 2, 3));
        for from in [5, 6, 20, 21] {
            assert_eq!(j.since(from), j.all().into_iter().filter(|r| r.at >= from).collect::<Vec<_>>(), "depuis {from}");
        }
        for world in [0, 295, 352] {
            j.set_world(world);
            let direct = Journal::open_in(&path, i64::MAX, world).unwrap();
            assert_eq!((direct.offers(7), direct.history(7), direct.all()), (j.offers(7), j.history(7), j.all()), "marché {world}");
        }
        j.record(Reading { item: 7, lot: 1, price: Some(950), at: 30, source: Source::Network, world: 295 }).unwrap();
        assert_eq!(j.offers(7)[0].price, 100, "un autre personnage, ailleurs");
        j.set_averages([(8, 5)], 40, 295).unwrap();
        assert!(j.average(8).is_none());
        j.set_averages([(8, 7)], 41, 352).unwrap();
        assert_eq!(j.average(8).unwrap().price, 7, "chaque serveur garde ses prix moyens");
        // Un personnage sans serveur n'influence aucun marché connu.
        j.record(Reading { item: 7, lot: 1, price: Some(3), at: 50, source: Source::Network, world: ELSEWHERE }).unwrap();
        assert_eq!(j.offers(7)[0].price, 100);
        let mut j = Journal::open(&path).unwrap();
        j.set_world(295);
        assert_eq!((j.offers(7)[0].price, j.average(8).map(|o| o.price)), (950, Some(5)));
    }
    #[test]
    fn prix_d_un_autre_joueur() {
        let dir = tempfile::tempdir().unwrap();
        let mut j = Journal::open(&dir.path().join("prix.jsonl")).unwrap();
        let theirs = |lot, price, at| ((7, lot), Offer { lot, price, at, shared: true });
        j.record(Reading { item: 7, lot: 1, price: Some(100), at: 10_000, source: Source::Network, world: 0 }).unwrap();
        j.set_shared([(0, [theirs(1, 90, 10_600), theirs(10, 950, 9000)].into())].into());
        assert_eq!(j.offers(7).iter().map(|o| o.price).collect::<Vec<_>>(), [100, 950], "le sien est aussi récent, le lot de 10 manquait");
        j.set_shared([(0, [theirs(1, 90, 20_000), theirs(10, 950, 9000)].into())].into());
        assert_eq!(j.offers(7)[0].price, 90);
        // Cinq fois trop cher ou trop bon marché.
        j.set_shared([(0, [theirs(1, 501, 20_000)].into())].into());
        assert_eq!(j.offers(7)[0].price, 100);
        j.set_averages([(8, 50)], 5, 0).unwrap();
        j.set_shared([(0, [((8, 100), Offer { lot: 100, price: 3, at: 20_000, shared: false })].into())].into());
        assert!(j.offers(8).is_empty(), "comparé au prix moyen");
        assert_eq!(j.all().len(), 1, "rien n'entre dans le journal");
    }
    #[test]
    fn garde_le_dernier_prix_et_tout_l_historique() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("prix.jsonl");
        let mut j = Journal::open(&path).unwrap();
        for r in [read(7, 1, Some(120), 10), read(7, 10, Some(1000), 11), read(7, 1, Some(100), 20), read(7, AVERAGE, Some(105), 21)] {
            j.record(r).unwrap();
        }
        let again = Journal::open(&path).unwrap();
        assert_eq!(again.offers(7), [Offer { lot: 1, price: 100, at: 20, shared: false }, Offer { lot: 10, price: 1000, at: 11, shared: false }]);
        assert_eq!(again.average(7), Some(Offer { lot: AVERAGE, price: 105, at: 21, shared: false }));
        assert_eq!(again.history(7).len(), 4);
        assert!(again.offers(8).is_empty());
    }
    #[test]
    fn prix_moyens_de_tous_les_objets() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("prix.jsonl");
        let mut j = Journal::open(&path).unwrap();
        j.record(read(7, AVERAGE, Some(90), 10)).unwrap();
        j.set_averages([(7, 100), (8, 5)], 20, 0).unwrap();
        j.record(read(8, AVERAGE, Some(6), 30)).unwrap();
        for j in [&j, &Journal::open(&path).unwrap()] {
            assert_eq!([7, 8, 9].map(|i| j.average(i).map(|o| o.price)), [Some(100), Some(6), None], "le plus récent");
            assert_eq!(j.history(7).len(), 1);
        }
    }
    #[test]
    fn aucune_offre_efface_le_lot() {
        let d = tempfile::tempdir().unwrap();
        let mut j = Journal::open(&d.path().join("p")).unwrap();
        j.record(read(7, 10, Some(1000), 1)).unwrap();
        j.record(read(7, 10, None, 2)).unwrap();
        assert!(j.offers(7).is_empty());
        assert_eq!(j.history(7).len(), 2);
    }
    #[test]
    fn une_ligne_abimee_ne_perd_pas_les_autres() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("p");
        Journal::open(&path).unwrap().record(read(7, 1, Some(5), 1)).unwrap();
        // Coupure de courant au milieu d'une écriture.
        fs::write(&path, fs::read_to_string(&path).unwrap() + r#"{"item":7,"lo"#).unwrap();
        let mut j = Journal::open(&path).unwrap();
        assert_eq!(j.offers(7).len(), 1);
        j.record(read(8, 1, Some(9), 2)).unwrap();
        assert_eq!(Journal::open(&path).unwrap().offers(8).len(), 1);
        // Un prix nul rendrait un craft gratuit.
        fs::write(&path, fs::read_to_string(&path).unwrap() + "{\"item\":7,\"lot\":1,\"price\":0,\"at\":9,\"source\":\"manual\"}\n").unwrap();
        assert_eq!(Journal::open(&path).unwrap().offers(7)[0].price, 5);
    }
    #[test]
    fn un_vieux_prix_importe_ne_remplace_pas_le_recent() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("p");
        let mut j = Journal::open(&path).unwrap();
        j.record(read(7, 1, Some(500), 9000)).unwrap();
        j.record(read(7, 1, Some(100), 1000)).unwrap();
        for j in [j, Journal::open(&path).unwrap()] {
            assert_eq!(j.offers(7)[0].price, 500);
            assert_eq!(j.history(7).iter().map(|r| r.at).collect::<Vec<_>>(), [1000, 9000]);
        }
    }
    #[test]
    fn un_prix_note_quand_l_horloge_avancait_ne_reste_pas_le_dernier() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("p");
        let (day, ahead) = (86_400, 40 * 86_400);
        let mut j = Journal::open(&path).unwrap();
        j.record(read(7, 1, Some(100), day)).unwrap();
        j.record(read(7, 1, Some(200), ahead)).unwrap();
        j.set_averages([(7, 9)], ahead, 0).unwrap();
        // L'horloge est remise à l'heure pendant que ModuloFus tourne.
        j.clock(2 * day);
        assert_eq!(j.offers(7)[0].price, 200, "le dernier noté, tant qu'il n'y en a pas d'autre");
        j.record(read(7, 1, Some(300), 2 * day)).unwrap();
        j.record(read(7, AVERAGE, Some(8), 2 * day)).unwrap();
        j.record(read(8, 1, Some(5), 3 * day)).unwrap();
        for j in [&j, &Journal::open_at(&path, 3 * day).unwrap()] {
            assert_eq!((j.offers(7)[0].price, j.offers(7)[0].at), (300, 2 * day));
            assert_eq!(j.average(7).unwrap().price, 8);
            assert_eq!(j.history(7).iter().filter_map(|r| r.price).collect::<Vec<_>>(), [100, 200, 300, 8]);
        }
        // Une heure en retard aujourd'hui ne perd rien : le fichier garde ses dates.
        assert_eq!(Journal::open_at(&path, 10).unwrap().offers(7)[0].price, 300);
        assert_eq!(Journal::open(&path).unwrap().history(7).last().unwrap().at, ahead);
    }
    #[test]
    fn refuse_un_prix_ou_un_lot_impossible() {
        let d = tempfile::tempdir().unwrap();
        let mut j = Journal::open(&d.path().join("p")).unwrap();
        assert!(j.record(read(7, 5, Some(5), 1)).is_err());
        assert!(j.record(read(7, 1, Some(0), 1)).is_err());
        assert!(j.record(read(7, 1, Some(2_000_000_000_000), 1)).is_err());
    }
    #[test]
    fn prix_tres_different_a_verifier() {
        let d = tempfile::tempdir().unwrap();
        let mut j = Journal::open(&d.path().join("p")).unwrap();
        j.record(read(7, 1, Some(100), 1)).unwrap();
        assert!(!j.suspicious(7, 1));
        j.record(read(7, 1, Some(500), 2)).unwrap();
        assert!(!j.suspicious(7, 1));
        j.record(read(7, 1, Some(5), 3)).unwrap();
        assert!(j.suspicious(7, 1));
        j.record(read(7, 1, Some(490), 4)).unwrap();
        assert!(!j.suspicious(7, 1), "faute de frappe corrigée");
        j.record(read(7, 1, Some(9000), 5)).unwrap();
        assert!(j.suspicious(7, 1));
        j.record(read(7, 1, Some(9100), 6)).unwrap();
        assert!(!j.suspicious(7, 1), "confirmé par une seconde lecture");
    }
}
