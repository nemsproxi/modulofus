//! Messages que Dofus reçoit et envoie, lus dans les paquets réseau de ce PC. Écoute seule.
//!
//! Le jeu change le nom de ses messages d'une version à l'autre. On les reconnaît donc à leur forme, avec des
//! recoupements : au moindre doute, le message est ignoré et la lecture d'écran prend le relais.

use crate::catalog::{Catalog, ItemId};
use crate::crush::Own;
use crate::grasp::Pulse;
use crate::prices::{LOTS, MAX_PRICE};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

pub const PORT: u16 = 5555;
/// Présent au début de chaque message.
const MARK: &[u8] = b"type.ankama.com/";
const LONGEST: usize = 8 << 20;
const RUNE_KIND: &str = "Rune de forgemagie";
/// Durée d'une mise en vente, en secondes.
pub const SALE_LASTS: i64 = 2_419_200;

// --- Paquets ---

/// Morceau d'une connexion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// Port de ce PC : il désigne la connexion, donc le compte.
    pub local: u16,
    /// Vrai si Dofus reçoit, faux s'il envoie.
    pub incoming: bool,
    pub start: bool,
    pub seq: u32,
    pub data: Vec<u8>,
}

fn be16(b: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?)))
}

/// Lit un paquet capturé. `link` : 1 pour Ethernet, 12, 14 ou 101 pour de l'IP sans enveloppe.
pub fn segment(link: i32, packet: &[u8]) -> Option<Segment> {
    let (mut kind, mut at) = (0, 0);
    if link == 1 {
        (kind, at) = (be16(packet, 12)?, 14);
        if kind == 0x8100 {
            (kind, at) = (be16(packet, 16)?, 18);
        }
    } else if matches!(link, 12 | 14 | 101) {
        kind = if packet.first()? >> 4 == 4 { 0x0800 } else { 0x86DD };
    }
    let (tcp, end) = match kind {
        0x0800 if *packet.get(at + 9)? == 6 => {
            let total = be16(packet, at + 2)?;
            (at + usize::from(packet[at] & 15) * 4, if total == 0 { packet.len() } else { at + total })
        }
        0x86DD if *packet.get(at + 6)? == 6 => (at + 40, at + 40 + be16(packet, at + 4)?),
        _ => return None,
    };
    let (from, to) = (be16(packet, tcp)? as u16, be16(packet, tcp + 2)? as u16);
    let incoming = from == PORT;
    if !incoming && to != PORT {
        return None;
    }
    let seq = u32::from_be_bytes(packet.get(tcp + 4..tcp + 8)?.try_into().ok()?);
    let header = usize::from(packet.get(tcp + 12)? >> 4) * 4;
    let start = packet.get(tcp + 13)? & 2 != 0;
    let data = packet.get(tcp + header..end.min(packet.len())).unwrap_or_default().to_vec();
    Some(Segment { local: if incoming { to } else { from }, incoming, start, seq, data })
}

/// Un sens d'une connexion : remet les morceaux dans l'ordre et découpe les messages.
#[derive(Default)]
pub struct Flow {
    next: Option<u32>,
    waiting: BTreeMap<u32, Vec<u8>>,
    buffer: Vec<u8>,
    /// Vrai quand le début du tampon est celui d'un message.
    aligned: bool,
    /// Depuis quand un morceau manque, en millisecondes.
    stuck: Option<u64>,
    /// Des messages ont été perdus.
    lost: bool,
}

impl Flow {
    /// Rend les messages complets : leur nom et leur contenu.
    pub fn push(&mut self, segment: &Segment) -> Vec<(String, Vec<u8>)> {
        if segment.start {
            *self = Self { next: Some(segment.seq.wrapping_add(1)), aligned: true, ..Self::default() };
            return Vec::new();
        }
        if segment.data.is_empty() {
            return Vec::new();
        }
        let next = *self.next.get_or_insert(segment.seq);
        // Distance signée : les numéros reviennent à zéro après 4 Go.
        let ahead = segment.seq.wrapping_sub(next) as i32;
        if ahead > 0 {
            // Renvoyé découpé autrement : le plus long des deux contient l'autre.
            let kept = self.waiting.entry(segment.seq).or_default();
            if kept.len() < segment.data.len() {
                *kept = segment.data.clone();
            }
            // Un morceau manqué n'arrivera plus : on repart du suivant.
            if self.waiting.len() > 400 {
                self.skip();
            }
        } else {
            self.take(segment.seq, &segment.data);
        }
        self.drain();
        self.messages()
    }

    /// Un morceau manque depuis deux secondes : il a été perdu, on continue sans lui.
    pub fn late(&mut self, ms: u64) -> Vec<(String, Vec<u8>)> {
        if self.waiting.is_empty() {
            self.stuck = None;
            return Vec::new();
        }
        if ms.saturating_sub(*self.stuck.get_or_insert(ms)) < 2000 {
            return Vec::new();
        }
        self.stuck = None;
        self.skip();
        self.drain();
        self.messages()
    }

    fn take(&mut self, seq: u32, data: &[u8]) {
        let next = self.next.unwrap_or(seq);
        let known = next.wrapping_sub(seq) as usize;
        if known >= data.len() {
            return;
        }
        // Écoute commencée au milieu d'un message : on attend un morceau qui en commence un.
        if !self.aligned {
            self.aligned = known == 0 && frame(data).is_some();
        }
        if self.aligned {
            self.buffer.extend_from_slice(&data[known..]);
        }
        self.next = Some(seq.wrapping_add(data.len() as u32));
    }

    fn drain(&mut self) {
        while let Some(next) = self.next {
            let ready = self.waiting.keys().copied().find(|seq| seq.wrapping_sub(next) as i32 <= 0);
            let Some(seq) = ready else { break };
            if let Some(data) = self.waiting.remove(&seq) {
                self.take(seq, &data);
            }
        }
    }

    fn skip(&mut self) {
        let next = self.next.unwrap_or(0);
        let first = self.waiting.keys().copied().min_by_key(|seq| seq.wrapping_sub(next));
        self.next = first;
        self.lost = true;
        self.buffer.clear();
        self.aligned = false;
    }

    fn messages(&mut self) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        let mut at = 0;
        while self.aligned && at < self.buffer.len() {
            let rest = &self.buffer[at..];
            let Some((size, body)) = varint(rest) else {
                self.aligned = rest.len() < 10;
                break;
            };
            let size = size as usize;
            if size > LONGEST {
                self.aligned = false;
                break;
            }
            let Some(content) = rest.get(body..body + size) else { break };
            out.extend(unwrap(content, 0));
            at += body + size;
        }
        self.buffer.drain(..at);
        // Un inventaire a pu demander beaucoup de place, une fois.
        if self.buffer.is_empty() {
            self.buffer.shrink_to(4096);
        }
        if !self.aligned {
            self.buffer.clear();
        }
        out
    }
}

/// Un message commence-t-il ici ? Sa taille est plausible et sa marque est proche.
fn frame(data: &[u8]) -> Option<()> {
    let (size, body) = varint(data)?;
    let head = &data[body..data.len().min(body + 48)];
    ((20..LONGEST as u64).contains(&size) && head.windows(MARK.len()).any(|w| w == MARK)).then_some(())
}

// --- Contenu ---

fn varint(bytes: &[u8]) -> Option<(u64, usize)> {
    let mut value = 0u64;
    for (i, byte) in bytes.iter().enumerate().take(10) {
        value |= u64::from(byte & 127) << (7 * i);
        if byte & 128 == 0 {
            return Some((value, i + 1));
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Value<'a> {
    Int(u64),
    Bytes(&'a [u8]),
    Float(f32),
    Wide,
}

/// Champs d'un message, dans l'ordre. `None` si ce n'en est pas un.
#[derive(Clone, Debug)]
struct Fields<'a>(Vec<(u64, Value<'a>)>);

impl<'a> Fields<'a> {
    fn read(bytes: &'a [u8]) -> Option<Self> {
        let mut out = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            let (key, n) = varint(&bytes[at..])?;
            at += n;
            let value = match key & 7 {
                0 => {
                    let (v, n) = varint(&bytes[at..])?;
                    at += n;
                    Value::Int(v)
                }
                1 => {
                    bytes.get(at..at + 8)?;
                    at += 8;
                    Value::Wide
                }
                2 => {
                    let (size, n) = varint(&bytes[at..])?;
                    at += n;
                    let content = bytes.get(at..at.checked_add(usize::try_from(size).ok()?)?)?;
                    at += content.len();
                    Value::Bytes(content)
                }
                5 => {
                    let raw = bytes.get(at..at + 4)?;
                    at += 4;
                    Value::Float(f32::from_le_bytes(raw.try_into().ok()?))
                }
                _ => return None,
            };
            if key >> 3 == 0 {
                return None;
            }
            out.push((key >> 3, value));
        }
        Some(Self(out))
    }

    fn all(&self, field: u64) -> impl Iterator<Item = Value<'a>> + '_ {
        self.0.iter().filter(move |(n, _)| *n == field).map(|(_, v)| *v)
    }
    fn int(&self, field: u64) -> Option<u64> {
        self.all(field).find_map(|v| if let Value::Int(n) = v { Some(n) } else { None })
    }
    fn float(&self, field: u64) -> Option<f32> {
        self.all(field).find_map(|v| if let Value::Float(n) = v { Some(n) } else { None })
    }
    fn bytes(&self, field: u64) -> impl Iterator<Item = &'a [u8]> + '_ {
        self.all(field).filter_map(|v| if let Value::Bytes(b) = v { Some(b) } else { None })
    }
    fn message(&self, field: u64) -> Option<Fields<'a>> {
        self.bytes(field).next().and_then(Fields::read)
    }
    /// Aucun autre champ que ceux-là.
    fn only(&self, fields: &[u64]) -> bool {
        self.0.iter().all(|(n, _)| fields.contains(n))
    }
}

fn list(bytes: &[u8]) -> Option<Vec<u64>> {
    let (mut out, mut at) = (Vec::new(), 0);
    while at < bytes.len() {
        let (v, n) = varint(&bytes[at..])?;
        out.push(v);
        at += n;
    }
    Some(out)
}

/// Sort les messages de leurs enveloppes.
fn unwrap(bytes: &[u8], depth: u8) -> Vec<(String, Vec<u8>)> {
    let Some(fields) = Fields::read(bytes) else { return Vec::new() };
    let parts: Vec<&[u8]> = fields.0.iter().filter_map(|(_, v)| if let Value::Bytes(b) = v { Some(*b) } else { None }).collect();
    if let Some(i) = parts.iter().position(|b| b.starts_with(MARK)) {
        let name = String::from_utf8_lossy(&parts[i][MARK.len()..]).into_owned();
        let body = parts.iter().enumerate().find(|(j, _)| *j != i).map(|(_, b)| b.to_vec()).unwrap_or_default();
        return vec![(name, body)];
    }
    if depth >= 5 {
        return Vec::new();
    }
    parts.into_iter().filter(|b| b.windows(MARK.len()).any(|w| w == MARK)).flat_map(|b| unwrap(b, depth + 1)).collect()
}

// --- Sens ---

/// Lot mis en vente par le joueur.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listing {
    pub uid: u64,
    pub item: ItemId,
    pub quantity: u64,
    pub price: u64,
    /// Secondes avant le retour de l'objet.
    pub left: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Vrais prix d'un objet ouvert à l'HDV, par lot. `None` : aucune offre.
    Offers { item: ItemId, offers: BTreeMap<u32, Option<u64>> },
    /// Annonces d'un équipement ouvert à l'HDV, avec leurs jets.
    Stalls { item: ItemId, stalls: Vec<Stall> },
    Average { item: ItemId, price: u64 },
    /// Prix moyens de tous les objets.
    Averages(Vec<(ItemId, u64)>),
    /// Inventaire du personnage d'un côté, banque et havre-sac de l'autre.
    Stock { bag: HashMap<ItemId, u64>, bank: HashMap<ItemId, u64> },
    /// Kamas annoncés au moment où ils changent.
    Kamas(u64),
    /// Kamas écrits dans l'inventaire vu depuis l'HDV : rien ne dit que leurs changements seront reconnus.
    Held(u64),
    Bought { item: ItemId, quantity: u64, price: u64 },
    /// Lots du joueur dans cet HDV. `place` distingue les HDV entre eux. `tax` en centièmes de pour cent.
    Listings { list: Vec<Listing>, place: u64, tax: u64 },
    /// `place` : l'HDV ouvert à ce moment, s'il est connu.
    Listed { new: Listing, place: Option<u64> },
    /// Numéro et nouveau prix de chaque lot changé.
    Repriced(Vec<(u64, u64)>),
    Removed(u64),
    /// Équipements possédés, avec leurs jets.
    Gear(Vec<Own>),
    /// Tenue du personnage, reçue sans le reste de son stock.
    Worn(Vec<Own>),
    /// Objets brisés : ce qu'ils étaient, leur coefficient en pour cent, et les runes reçues.
    Crushed(Vec<Broken>),
    /// « Banque : + … Kamas (vente : …) ».
    Sold { item: ItemId, quantity: u64, price: u64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stall {
    pub price: u64,
    pub effects: Vec<(u32, u32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Broken {
    pub uid: u64,
    pub item: Option<ItemId>,
    /// Exemplaires identiques brisés sous ce numéro.
    pub count: u64,
    pub coef: f64,
    pub runes: Vec<(ItemId, u64)>,
}

/// Emplacements de l'équipement, du collier au bouclier. Le sac vaut 63.
const LAST_WORN: u64 = 15;

/// Une caractéristique et sa valeur.
fn effect(b: &[u8]) -> Option<(u32, u32)> {
    let e = Fields::read(b)?;
    Some((u32::try_from(e.int(8)?).ok()?, u32::try_from(e.int(2)?).ok()?))
}

/// Noms de messages appris en jouant. Communs à toutes les connexions : elles sont à la même version du jeu.
#[derive(Default)]
pub struct Names {
    kamas: Option<String>,
    /// Liste des ventes du joueur, apprise sur une liste non vide.
    sales: Option<String>,
}

/// Ce qu'on sait d'une connexion : les demandes n'ont de sens qu'avec leur réponse.
#[derive(Default)]
pub struct Talk {
    incoming: Flow,
    outgoing: Flow,
    /// Offres vues : numéro, objet et prix par lot.
    offers: HashMap<u64, (ItemId, Vec<u64>)>,
    /// Jets de ces offres.
    jets: HashMap<u64, Vec<(u32, u32)>>,
    current: Option<ItemId>,
    /// Achat demandé : offre, quantité, prix.
    buying: Option<(u64, u64, u64)>,
    kamas: Option<u64>,
    own: Vec<u64>,
    /// HDV ouvert.
    place: Option<u64>,
    /// Lots que le joueur vient de reprendre, en attente de la réponse du jeu.
    moved: Vec<u64>,
    /// Objet de chaque exemplaire vu dans l'inventaire, et combien partagent ce numéro.
    uids: HashMap<u64, (ItemId, u64)>,
    /// Exemplaires posés dans le briseur, d'après les demandes du joueur.
    placed: HashMap<u64, i64>,
    /// De quoi savoir si ses messages sont encore compris.
    pub(crate) pulse: Pulse,
    names: Arc<Mutex<Names>>,
}

/// Nom du message des kamas dans la version 3.8.4 du jeu. Un autre nom s'apprend au premier achat.
const KAMAS_NAME: &str = "crcy";
/// Même chose pour la liste des ventes du joueur.
const SALES_NAME: &str = "csoj";
/// Avis « tu as acheté » : même forme que celui d'une vente.
const BOUGHT_NOTICE: u64 = 252;

impl Talk {
    pub fn new(names: Arc<Mutex<Names>>) -> Self {
        Self { names, ..Self::default() }
    }
    fn names(&self) -> MutexGuard<'_, Names> {
        self.names.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn push(&mut self, segment: &Segment, catalog: &Catalog) -> Vec<Event> {
        if segment.start && !segment.incoming {
            *self = Self { pulse: Pulse::new(), names: self.names.clone(), ..Self::default() };
        }
        let flow = if segment.incoming { &mut self.incoming } else { &mut self.outgoing };
        let messages = flow.push(segment);
        if !segment.data.is_empty() {
            self.pulse.beat(segment.incoming, messages.iter().map(|(name, _)| name.as_str()));
        }
        let events: Vec<Event> = messages.iter().flat_map(|(name, body)| self.read(segment.incoming, name, body, catalog)).collect();
        if !events.is_empty() {
            self.pulse.recognized();
        }
        events
    }

    /// À appeler régulièrement : reprend l'écoute quand un morceau s'est perdu.
    pub fn late(&mut self, ms: u64, catalog: &Catalog) -> Vec<Event> {
        let mut out = Vec::new();
        for incoming in [false, true] {
            let flow = if incoming { &mut self.incoming } else { &mut self.outgoing };
            for (name, body) in flow.late(ms) {
                out.extend(self.read(incoming, &name, &body, catalog));
            }
        }
        if !out.is_empty() {
            self.pulse.recognized();
        }
        out
    }

    /// Des messages ont-ils été perdus depuis la dernière question ?
    pub fn lost(&mut self) -> bool {
        let lost = std::mem::take(&mut self.incoming.lost) | std::mem::take(&mut self.outgoing.lost);
        if lost {
            self.pulse.torn();
        }
        lost
    }

    /// Reconnaît un message à sa forme.
    pub fn read(&mut self, incoming: bool, name: &str, body: &[u8], catalog: &Catalog) -> Vec<Event> {
        let Some(f) = Fields::read(body) else { return Vec::new() };
        let known = |id: u64| u32::try_from(id).ok().filter(|id| catalog.item(*id).is_some());
        if !incoming {
            self.request(&f);
            return Vec::new();
        }
        if let Some(events) = self.offers(&f).or_else(|| self.updated(&f)).or_else(|| self.bought(&f)) {
            return events;
        }
        if let Some(event) = average(&f).or_else(|| averages(&f, &known)) {
            return vec![event];
        }
        let gear = self.learn(&f);
        if let Some((bag, bank, kamas)) = stock(&f) {
            self.kamas = Some(kamas);
            return vec![Event::Stock { bag, bank }, Event::Gear(gear), Event::Held(kamas)];
        }
        // Plusieurs emplacements occupés à la fois : c'est l'inventaire d'un personnage, pas un objet qui change.
        if gear.iter().filter(|o| o.worn).count() >= 3 {
            return [Event::Worn(gear)].into_iter().chain(self.money(name, &f)).collect();
        }
        if let Some(event) = self.crushed(&f, catalog) {
            return vec![event];
        }
        if let Some(event) = self.listings(name, &f) {
            return vec![event];
        }
        if let Some(event) = notice(&f, &known) {
            return vec![event];
        }
        self.money(name, &f).into_iter().collect()
    }

    fn request(&mut self, f: &Fields) {
        // Reprendre un lot : son numéro et une quantité négative. Plusieurs peuvent partir avant la première réponse.
        let back = f.int(2).is_some_and(|n| (n as i64) < 0) && f.only(&[1, 2]);
        if let Some(uid) = f.int(1).filter(|uid| back && self.own.contains(uid) && !self.moved.contains(uid)) {
            self.moved.push(uid);
        }
        // Même forme pour poser un objet dans le briseur, ou l'en retirer.
        if let (Some(uid), Some(count), true) = (f.int(1).filter(|uid| self.uids.contains_key(uid)), f.int(2), f.only(&[1, 2])) {
            let placed = self.placed.entry(uid).or_default();
            *placed = placed.saturating_add(count as i64);
        }
        // Achat : numéro de l'offre, prix, taille du lot. Une mise en vente a la même forme, mais pas un numéro d'offre vue.
        let (Some(offer), Some(price), Some(size)) = (f.int(1), f.int(2), f.int(3)) else { return };
        let Some((_, prices)) = self.offers.get(&offer).filter(|_| f.only(&[1, 2, 3])) else { return };
        let lots = || LOTS.iter().zip(prices).filter(|(_, p)| **p == price).map(|(lot, _)| u64::from(*lot));
        if let Some(quantity) = lots().find(|lot| *lot == size).or_else(|| lots().next()) {
            self.buying = Some((offer, quantity, price));
        }
    }

    /// Fiche d'un objet : sa catégorie, son numéro, et chaque offre qui répète les deux.
    fn offers(&mut self, f: &Fields) -> Option<Vec<Event>> {
        let (category, item) = (f.int(1)?, u32::try_from(f.int(3)?).ok()?);
        let rows: Vec<&[u8]> = f.bytes(2).collect();
        if !f.only(&[1, 2, 3]) || rows.is_empty() {
            return None;
        }
        let mut seen = HashMap::new();
        let mut jets = HashMap::new();
        for row in rows {
            let row = Fields::read(row)?;
            let prices = list(row.bytes(2).next()?)?;
            if row.int(3)? != category || row.int(5)? != u64::from(item) || prices.is_empty() || !possible(&prices) {
                return None;
            }
            let effects: Vec<(u32, u32)> = row.bytes(4).filter_map(effect).collect();
            if !effects.is_empty() {
                jets.insert(row.int(1)?, effects);
            }
            seen.insert(row.int(1)?, (item, prices));
        }
        (self.offers, self.jets) = (seen, jets);
        self.current = Some(item);
        Some(self.shown(item))
    }

    /// Après un achat, le jeu renvoie l'offre changée.
    fn updated(&mut self, f: &Fields) -> Option<Vec<Event>> {
        let (item, offer) = (u32::try_from(f.int(3)?).ok()?, f.int(4)?);
        let prices = list(f.bytes(1).next()?)?;
        f.int(5)?;
        if !f.only(&[1, 2, 3, 4, 5]) || !possible(&prices) || self.current != Some(item) {
            return None;
        }
        self.offers.insert(offer, (item, prices));
        Some(self.shown(item))
    }

    fn shown(&self, item: ItemId) -> Vec<Event> {
        let mut events = vec![self.lowest(item)];
        let stall = |(offer, effects): (&u64, &Vec<(u32, u32)>)| {
            let price = *self.offers.get(offer)?.1.first().filter(|p| **p > 0)?;
            Some(Stall { price, effects: effects.clone() })
        };
        if !self.jets.is_empty() {
            let mut stalls: Vec<Stall> = self.jets.iter().filter_map(stall).collect();
            stalls.sort_by_key(|s| s.price);
            events.push(Event::Stalls { item, stalls });
        }
        events
    }

    fn lowest(&self, item: ItemId) -> Event {
        let price = |i: usize| self.offers.values().filter_map(|(_, p)| p.get(i).copied()).filter(|p| *p > 0).min();
        Event::Offers { item, offers: LOTS.iter().enumerate().map(|(i, lot)| (*lot, price(i))).collect() }
    }

    fn bought(&mut self, f: &Fields) -> Option<Vec<Event>> {
        let (offer, quantity, price) = self.buying?;
        if f.int(1)? != offer || f.int(2)? != 1 || !f.only(&[1, 2]) {
            return None;
        }
        self.buying = None;
        let (item, _) = self.offers.get(&offer)?;
        Some(vec![Event::Bought { item: *item, quantity, price }])
    }

    /// Retient quel objet porte chaque numéro d'exemplaire. Rend ceux qui ont des caractéristiques.
    fn learn(&mut self, f: &Fields) -> Vec<Own> {
        let mut gear = Vec::new();
        for slot in f.bytes(1) {
            let Some(slot) = Fields::read(slot) else { continue };
            let Some(item) = slot.message(2) else { continue };
            // Le premier emplacement vaut zéro, que le jeu n'envoie pas.
            let worn = slot.int(1).unwrap_or(0) <= LAST_WORN;
            let (Some(uid), Some(count), Some(id)) = (item.int(4), item.int(5), item.int(6)) else { continue };
            let Ok(id) = ItemId::try_from(id) else { continue };
            if self.uids.len() > 50_000 {
                self.uids.clear();
            }
            self.uids.insert(uid, (id, count));
            // Un objet du sac ne donne rien à montrer, mais prouve que le jeu est compris.
            self.pulse.recognized();
            let effects: Vec<(u32, u32)> = item.bytes(2).filter_map(effect).collect();
            if !effects.is_empty() {
                gear.push(Own { uid, item: id, effects, worn });
            }
        }
        gear
    }

    /// Résultat d'un brisage : par objet, ses runes, son coefficient et son numéro.
    fn crushed(&mut self, f: &Fields, catalog: &Catalog) -> Option<Event> {
        let rune = |id: u64| ItemId::try_from(id).ok().filter(|i| catalog.item(*i).is_some_and(|i| i.kind == RUNE_KIND));
        let one = |b: &[u8]| {
            let r = Fields::read(b)?;
            // Premier et dernier coefficients quand plusieurs exemplaires sont brisés d'un coup : le dernier est le plus bas.
            let coef = r.0.iter().filter_map(|(_, v)| if let Value::Float(c) = v { Some(*c) } else { None }).filter(|c| (f32::MIN_POSITIVE..=1000.0).contains(c)).reduce(f32::min)?;
            let runes: Option<Vec<(ItemId, u64)>> = r.bytes(1).map(|b| Fields::read(b).and_then(|p| Some((rune(p.int(2)?)?, p.int(1)?)))).collect();
            let uid = r.int(5)?;
            let known = self.uids.get(&uid);
            // Jamais plus que ce que le sac contenait : un autre échange a pu passer par la même demande.
            let count = self.placed.get(&uid).map_or(1, |n| u64::try_from(*n).unwrap_or(0).min(known.map_or(1, |k| k.1)).max(1));
            Some(Broken { uid, item: known.map(|k| k.0), count, coef: (f64::from(coef) * 10_000.0).round() / 100.0, runes: runes?.into_iter().collect() })
        };
        let list: Option<Vec<Broken>> = f.bytes(1).map(one).collect();
        let list = list.filter(|l| f.only(&[1]) && l.iter().any(|b| !b.runes.is_empty()))?;
        self.placed.clear();
        Some(Event::Crushed(list))
    }

    fn listings(&mut self, name: &str, f: &Fields) -> Option<Event> {
        // Réglages de l'HDV, puis un lot par ligne.
        if let Some(rules) = f.message(1).filter(|_| f.only(&[1, 2])) {
            let lots = rules.bytes(9).next().and_then(list);
            if lots.is_some_and(|l| l == LOTS.map(u64::from)) {
                let rows: Option<Vec<Listing>> = f.bytes(2).map(|row| listing(&Fields::read(row)?, 4)).collect();
                let list = rows?;
                let place = rules.bytes(3).next().unwrap_or_default();
                let place = place.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3));
                self.place = Some(place);
                // Sans aucun lot, le même message annonce aussi l'ouverture côté achat : seul son nom les distingue.
                if list.is_empty() && name != self.names().sales.as_deref().unwrap_or(SALES_NAME) {
                    return None;
                }
                if !list.is_empty() {
                    self.names().sales = Some(name.to_string());
                }
                self.own = list.iter().map(|l| l.uid).collect();
                let tax = rules.float(1).filter(|t| (0.0..=20.0).contains(t))?;
                return Some(Event::Listings { list, place, tax: (tax * 100.0).round() as u64 });
            }
        }
        if let Some(new) = listing(f, 5).filter(|_| f.only(&[1, 2, 3, 5])) {
            self.own.push(new.uid);
            return Some(Event::Listed { new, place: self.place });
        }
        if f.only(&[1]) {
            let change = |bytes| {
                let c = Fields::read(bytes).filter(|c| c.only(&[3, 4, 5, 6, 7]))?;
                let left = c.int(4).filter(|l| (1..=SALE_LASTS as u64).contains(l));
                left.and(c.int(5)).and(Some((c.int(7)?, c.int(3).filter(price)?)))
            };
            // Le jeu peut changer plusieurs lots d'un coup.
            if let Some(list) = f.bytes(1).map(change).collect::<Option<Vec<_>>>().filter(|l| !l.is_empty()) {
                return Some(Event::Repriced(list));
            }
        }
        // Seulement si le joueur vient de reprendre ce lot : une vente pourrait avoir la même forme.
        let removed = f.int(2).filter(|uid| f.0.len() == 1 && self.moved.contains(uid))?;
        self.moved.retain(|uid| *uid != removed);
        self.own.retain(|uid| *uid != removed);
        Some(Event::Removed(removed))
    }

    /// Kamas du joueur : un nombre seul. Reconnu à son nom, ou appris quand il baisse du prix d'un achat.
    fn money(&mut self, name: &str, f: &Fields) -> Option<Event> {
        let value = f.int(1).filter(|_| f.0.len() == 1)?;
        if let (Some(kamas), Some((_, _, price))) = (self.kamas, self.buying) {
            if kamas.checked_sub(price) == Some(value) {
                self.names().kamas = Some(name.to_string());
            }
        }
        if name != self.names().kamas.as_deref().unwrap_or(KAMAS_NAME) {
            return None;
        }
        self.kamas = Some(value);
        Some(Event::Kamas(value))
    }
}

/// Un prix de vente possible. Au-delà, c'est un autre message qui a la même forme.
fn price(kamas: &u64) -> bool {
    (1..=MAX_PRICE).contains(kamas)
}
/// Prix d'une offre par taille de lot. Zéro : pas de lot de cette taille.
fn possible(prices: &[u64]) -> bool {
    prices.len() <= LOTS.len() && prices.iter().all(|p| *p <= MAX_PRICE)
}

/// Lot en vente. `at` : champ qui contient l'objet.
fn listing(f: &Fields, at: u64) -> Option<Listing> {
    let left = f.int(1).filter(|l| *l <= SALE_LASTS as u64)? as i64;
    let item = f.message(at).filter(|i| i.only(&[1, 2, 3, 4]))?;
    Some(Listing {
        uid: item.int(4)?,
        item: u32::try_from(item.int(2)?).ok()?,
        quantity: item.int(3).filter(|q| LOTS.iter().any(|l| u64::from(*l) == *q))?,
        price: f.int(3).filter(price)?,
        left,
    })
}

/// Prix moyen, demandé par le jeu au moment de vendre.
fn average(f: &Fields) -> Option<Event> {
    let (item, price) = (u32::try_from(f.int(1)?).ok()?, f.int(2).filter(price)?);
    let inner = f.message(3).filter(|_| f.only(&[1, 2, 3]))?;
    let lots = list(inner.bytes(2).next()?)?;
    (lots.len() == LOTS.len() && inner.int(1).is_some()).then_some(Event::Average { item, price })
}

/// Une longue liste de couples objet et prix.
fn averages(f: &Fields, known: &impl Fn(u64) -> Option<ItemId>) -> Option<Event> {
    if f.0.len() < 500 {
        return None;
    }
    let mut out = Vec::new();
    for row in f.bytes(1) {
        let row = Fields::read(row)?;
        let int = |n| row.int(n);
        if row.0.is_empty() || row.0.len() > 3 || row.0.iter().any(|(_, v)| !matches!(v, Value::Int(_))) {
            return None;
        }
        // Deux nombres possibles pour le prix : le plus grand est rempli.
        let average = int(2).unwrap_or(0).max(int(3).unwrap_or(0));
        if let Some(item) = int(1).and_then(known).filter(|_| price(&average)) {
            out.push((item, average));
        }
    }
    (out.len() >= 500).then_some(Event::Averages(out))
}

/// Inventaire vu depuis l'HDV : la quantité de chaque objet y est répartie par endroit (sac, banque, havre-sac).
/// Sans cette répartition, rien ne dit s'il s'agit du sac ou de la banque : le message est ignoré.
type Holdings = HashMap<ItemId, u64>;
fn stock(f: &Fields) -> Option<(Holdings, Holdings, u64)> {
    let kamas = f.int(3).filter(|_| f.only(&[1, 3]))?;
    let (mut bag, mut bank) = (Holdings::new(), Holdings::new());
    for slot in f.bytes(1) {
        let item = Fields::read(slot)?.message(2)?;
        let (id, quantity) = (u32::try_from(item.int(6)?).ok()?, item.int(5)?);
        let mut away = 0;
        for place in item.bytes(1) {
            let place = Fields::read(place)?;
            // 1 : sur le personnage. 2 et 3 : banque et havre-sac.
            if place.int(2).is_some_and(|p| p > 1) {
                away = place.int(1).unwrap_or(0).saturating_add(away);
            }
        }
        let away = away.min(quantity);
        for (count, side) in [(quantity - away, &mut bag), (away, &mut bank)] {
            if count > 0 {
                let held: &mut u64 = side.entry(id).or_default();
                *held = held.saturating_add(count);
            }
        }
    }
    (!bank.is_empty()).then_some((bag, bank, kamas))
}

/// Avis de vente : kamas, ?, objet, quantité, écrits en toutes lettres.
fn notice(f: &Fields, known: &impl Fn(u64) -> Option<ItemId>) -> Option<Event> {
    let number = |b: &[u8]| std::str::from_utf8(b).ok()?.parse::<u64>().ok();
    let kind = f.int(4).filter(|k| *k != BOUGHT_NOTICE && f.only(&[3, 4]))?;
    let values: Vec<Option<u64>> = f.bytes(3).map(number).collect();
    let [paid, _, item, quantity] = values[..] else { return None };
    let quantity = quantity.filter(|q| kind > 0 && LOTS.iter().any(|l| u64::from(*l) == *q))?;
    Some(Event::Sold { item: known(item?)?, quantity, price: paid.filter(price)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(mut v: u64) -> Vec<u8> {
        let mut out = Vec::new();
        while v > 127 {
            out.push(v as u8 | 128);
            v >>= 7;
        }
        out.push(v as u8);
        out
    }
    fn n(field: u64, v: u64) -> Vec<u8> {
        [int(field << 3), int(v)].concat()
    }
    fn b(field: u64, v: &[u8]) -> Vec<u8> {
        [int(field << 3 | 2), int(v.len() as u64), v.to_vec()].concat()
    }
    fn l(field: u64, v: &[u64]) -> Vec<u8> {
        b(field, &v.iter().flat_map(|v| int(*v)).collect::<Vec<_>>())
    }
    fn envelope(name: &str, body: &[u8]) -> Vec<u8> {
        let any = [b(1, format!("type.ankama.com/{name}").as_bytes()), b(2, body)].concat();
        let frame = b(3, &[n(1, 7), b(2, &any)].concat());
        [int(frame.len() as u64), frame].concat()
    }
    fn catalog() -> Catalog {
        Catalog::embedded()
    }
    const IRON: u64 = 312;
    fn offer(id: u64, prices: &[u64]) -> Vec<u8> {
        b(2, &[n(1, id), l(2, prices), n(3, 39), n(5, IRON)].concat())
    }
    fn sheet(rows: &[Vec<u8>]) -> Vec<u8> {
        [n(1, 39), rows.concat(), n(3, IRON)].concat()
    }
    fn lots(prices: [u64; 4]) -> BTreeMap<u32, Option<u64>> {
        LOTS.into_iter().zip(prices.map(|p| (p > 0).then_some(p))).collect()
    }
    fn iron() -> ItemId {
        IRON as ItemId
    }

    #[test]
    fn fiche_achat_et_nouveaux_prix() {
        let c = catalog();
        let mut t = Talk::default();
        let rows = [offer(391, &[68, 386, 3454, 29_637]), offer(392, &[70, 380, 0, 0])];
        assert_eq!(t.read(true, "x", &sheet(&rows), &c), [Event::Offers { item: iron(), offers: lots([68, 380, 3454, 29_637]) }]);
        assert!(t.read(true, "x", &sheet(&[]), &c).is_empty(), "fiche refermée");
        // Une mise en vente a la même forme qu'un achat.
        t.read(false, "x", &[n(1, 9_999_999), n(2, 10), n(3, 500)].concat(), &c);
        assert!(t.read(true, "x", &[n(1, 9_999_999), n(2, 1)].concat(), &c).is_empty());
        t.read(false, "x", &[n(1, 391), n(2, 386), n(3, 10)].concat(), &c);
        let done = t.read(true, "x", &[n(1, 391), n(2, 1)].concat(), &c);
        assert_eq!(done, [Event::Bought { item: iron(), quantity: 10, price: 386 }]);
        assert!(t.read(true, "x", &[n(1, 391), n(2, 1)].concat(), &c).is_empty(), "une seule fois");
        let after = [l(1, &[68, 390, 3454, 29_637]), n(3, IRON), n(4, 391), n(5, 39)].concat();
        assert_eq!(t.read(true, "x", &after, &c), [Event::Offers { item: iron(), offers: lots([68, 380, 3454, 29_637]) }]);
        // L'offre changée d'un autre objet, dont la fiche n'est plus ouverte, ne donne pas ses prix à celui-ci.
        let other = [l(1, &[5, 5, 5, 5]), n(3, IRON + 1), n(4, 391), n(5, 39)].concat();
        assert!(t.read(true, "x", &other, &c).is_empty());
        // Deux tailles de lot au même prix : la quantité demandée départage.
        t.read(true, "x", &sheet(&[offer(400, &[500, 500, 9000, 0])]), &c);
        t.read(false, "x", &[n(1, 400), n(2, 500), n(3, 10)].concat(), &c);
        let done = t.read(true, "x", &[n(1, 400), n(2, 1)].concat(), &c);
        assert_eq!(done, [Event::Bought { item: iron(), quantity: 10, price: 500 }]);
    }
    #[test]
    fn tenue_recue_sans_l_hdv() {
        let c = catalog();
        let mut t = Talk::default();
        let slot = |place: u64, uid: u64| {
            let jet = b(2, &[n(2, 30), n(8, 118)].concat());
            let item = b(2, &[jet, n(4, uid), n(5, 1), n(6, 2469)].concat());
            // Le collier est à l'emplacement zéro, que le jeu n'écrit pas.
            b(1, &if place > 0 { [n(1, place), item].concat() } else { item })
        };
        let all = [slot(0, 1), slot(2, 2), slot(3, 3), slot(63, 4)].concat();
        let [Event::Worn(gear)] = &t.read(true, "x", &all, &c)[..] else { panic!() };
        assert_eq!(gear.iter().map(|o| o.worn).collect::<Vec<_>>(), [true, true, true, false]);
        assert!(t.read(true, "x", &slot(2, 9), &c).is_empty(), "un seul objet qui change");
    }
    #[test]
    fn annonces_d_equipement_avec_leurs_jets() {
        let c = catalog();
        let mut t = Talk::default();
        let jet = |id: u64, value: u64| b(4, &[n(2, value), n(8, id)].concat());
        let row = |offer: u64, price: u64, jets: &[Vec<u8>]| b(2, &[n(1, offer), l(2, &[price, 0, 0, 0]), n(3, 9), jets.concat(), n(5, 2469)].concat());
        let sheet = |rows: &[Vec<u8>]| [n(1, 9), rows.concat(), n(3, 2469)].concat();
        let rows = [row(5, 900, &[jet(118, 30)]), row(6, 400, &[jet(118, 25), jet(125, 40)]), row(7, 0, &[jet(118, 1)])];
        let stalls = vec![Stall { price: 400, effects: vec![(118, 25), (125, 40)] }, Stall { price: 900, effects: vec![(118, 30)] }];
        let seen = t.read(true, "x", &sheet(&rows), &c);
        assert_eq!(seen[1..], [Event::Stalls { item: 2469, stalls: stalls.clone() }]);
        // Achetée par le joueur ou par un autre, l'annonce disparaît.
        let after = [l(1, &[0, 0, 0, 0]), n(3, 2469), n(4, 6), n(5, 9)].concat();
        assert_eq!(t.read(true, "x", &after, &c)[1..], [Event::Stalls { item: 2469, stalls: stalls[1..].to_vec() }]);
    }
    #[test]
    fn brisage_d_un_nombre_impossible() {
        let c = catalog();
        let mut t = Talk::default();
        let rune = u64::from(c.items().find(|i| i.kind == RUNE_KIND).unwrap().id);
        // Une quantité négative se lit comme un nombre énorme.
        for (count, told) in [((-1i64) as u64, 3), (2, 2), (0, 1)] {
            let item = b(2, &[n(4, 7), n(5, count), n(6, 2469)].concat());
            t.read(true, "x", &b(1, &[n(1, 63), item].concat()), &c);
            t.read(false, "x", &[n(1, 7), n(2, 3)].concat(), &c);
            let coef = [int(2 << 3 | 5), 1.5f32.to_le_bytes().to_vec()].concat();
            let done = t.read(true, "x", &b(1, &[b(1, &[n(1, 4), n(2, rune)].concat()), coef, n(5, 7)].concat()), &c);
            let [Event::Crushed(list)] = &done[..] else { panic!("{done:?}") };
            assert_eq!((list[0].count, list[0].coef), (told, 150.0));
        }
    }
    #[test]
    fn kamas_reconnus_ou_appris() {
        let c = catalog();
        let mut t = Talk::default();
        assert_eq!(t.read(true, "crcy", &n(1, 5000), &c), [Event::Kamas(5000)]);
        assert!(t.read(true, "autre", &n(1, 5), &c).is_empty());
        t.read(true, "x", &sheet(&[offer(391, &[68, 0, 0, 0])]), &c);
        t.read(false, "x", &[n(1, 391), n(2, 68), n(3, 1)].concat(), &c);
        assert_eq!(t.read(true, "nouveau", &n(1, 4932), &c), [Event::Kamas(4932)], "nom changé par une mise à jour");
        assert!(t.read(true, "crcy", &n(1, 3), &c).is_empty());
    }
    #[test]
    fn nom_des_kamas_garde_d_une_connexion_a_l_autre() {
        let c = catalog();
        let names = Arc::default();
        let mut t = Talk::new(Arc::clone(&names));
        t.names().kamas = Some("nouveau".into());
        t.push(&Segment { local: 1, incoming: false, start: true, seq: 1, data: vec![] }, &c);
        assert_eq!(t.read(true, "nouveau", &n(1, 7), &c), [Event::Kamas(7)], "le même personnage revient");
        assert_eq!(Talk::new(names).read(true, "nouveau", &n(1, 8), &c), [Event::Kamas(8)], "un autre arrive");
    }
    #[test]
    fn stock_seulement_quand_les_endroits_sont_donnes() {
        let c = catalog();
        let slot = |id, quantity, places: &[(u64, u64)]| {
            let split: Vec<u8> = places.iter().flat_map(|(q, p)| b(1, &[n(1, *q), n(2, *p)].concat())).collect();
            b(1, &[n(1, 63), b(2, &[split, n(4, 77), n(5, quantity), n(6, id)].concat())].concat())
        };
        let mut t = Talk::default();
        let full = [slot(IRON, 1471, &[(1400, 2), (71, 1)]), slot(IRON, 2, &[(2, 1)]), n(3, 900)].concat();
        let stock = Event::Stock { bag: HashMap::from([(iron(), 73)]), bank: HashMap::from([(iron(), 1400)]) };
        assert_eq!(t.read(true, "x", &full, &c), [stock, Event::Gear(vec![]), Event::Held(900)]);
        assert!(t.read(true, "x", &[slot(IRON, 5, &[]), n(3, 900)].concat(), &c).is_empty(), "sac ou banque ?");
        assert!(t.read(true, "x", &[slot(IRON, 5, &[(5, 1)]), n(3, 900)].concat(), &c).is_empty(), "sac seul");
    }
    #[test]
    fn brisage_et_jets() {
        let c = catalog();
        let id = |n: &str| u64::from(c.named(n).unwrap().id);
        let mut t = Talk::default();
        // Un objet reçu dans le sac, avec 25 de force.
        let ring = [b(2, &[n(2, 25), n(8, 118)].concat()), n(4, 4242), n(5, 1), n(6, id("Anneau Ouroboulos"))].concat();
        assert!(t.read(true, "x", &b(1, &[n(1, 63), b(2, &ring)].concat()), &c).is_empty());
        let float = |field: u64, v: f32| [vec![(field << 3 | 5) as u8], v.to_le_bytes().to_vec()].concat();
        let rune = |name: &str, q| b(1, &[n(1, q), n(2, id(name))].concat());
        let result = b(1, &[rune("Rune Fo", 14), rune("Rune Vi", 3), float(2, 0.5291), n(5, 4242), float(7, 0.53)].concat());
        let broken = Broken { uid: 4242, item: Some(id("Anneau Ouroboulos") as ItemId), count: 1, coef: 52.91, runes: vec![(id("Rune Fo") as ItemId, 14), (id("Rune Vi") as ItemId, 3)] };
        assert_eq!(t.read(true, "x", &result, &c), [Event::Crushed(vec![broken])]);
        let other = b(1, &[rune("Sable Fin", 14), float(2, 0.5), n(5, 4242)].concat());
        assert!(t.read(true, "x", &other, &c).is_empty(), "pas des runes");
    }
    #[test]
    fn plusieurs_exemplaires_brises_d_un_coup() {
        let c = catalog();
        let id = |n: &str| u64::from(c.named(n).unwrap().id);
        let mut t = Talk::default();
        let ring = [b(2, &[n(2, 25), n(8, 118)].concat()), n(4, 4242), n(5, 5), n(6, id("Anneau Ouroboulos"))].concat();
        let bag = b(1, &[n(1, 63), b(2, &ring)].concat());
        let result = b(1, &[b(1, &[n(1, 14), n(2, id("Rune Fo"))].concat()), vec![2 << 3 | 5], 0.5f32.to_le_bytes().to_vec(), n(5, 4242)].concat());
        // Ce qui est posé (quatre, puis un repris), et combien partent.
        for (moves, count) in [(vec![4, -1], 3), (vec![], 1), (vec![5, 5], 5), (vec![-2], 1)] {
            t.read(true, "x", &bag, &c);
            for m in &moves {
                t.read(false, "x", &[n(1, 4242), n(2, *m as i64 as u64)].concat(), &c);
            }
            let [Event::Crushed(list)] = &t.read(true, "x", &result, &c)[..] else { panic!() };
            assert_eq!(list[0].count, count, "{moves:?}");
        }
    }
    #[test]
    fn mes_ventes() {
        let c = catalog();
        let sold = |id, price, uid| [n(1, 1_989_089), n(3, price), b(4, &[n(2, id), n(3, 10), n(4, uid)].concat())].concat();
        let rules = [vec![1 << 3 | 5], 2.0f32.to_le_bytes().to_vec(), l(3, &[262, 266]), l(9, &[1, 10, 100, 1000])].concat();
        let mut t = Talk::default();
        assert!(t.read(true, "x", &b(1, &rules), &c).is_empty(), "ouverture côté achat");
        assert!(matches!(&t.read(true, "csoj", &b(1, &rules), &c)[..], [Event::Listings { list, .. }] if list.is_empty()), "tout est vendu");
        let view = [b(1, &rules), b(2, &sold(IRON, 500, 8)), b(2, &sold(IRON, 510, 9))].concat();
        let got = t.read(true, "ventes", &view, &c);
        let Event::Listings { list, tax, place } = &got[0] else { panic!("{got:?}") };
        let first = Listing { uid: 8, item: iron(), quantity: 10, price: 500, left: 1_989_089 };
        assert_eq!((list[0], list.len(), *tax), (first, 2, 200));
        let new = [n(1, 2_419_200), n(3, 49_997), b(5, &[n(2, IRON), n(3, 1), n(4, 563)].concat())].concat();
        let listed = Listing { uid: 563, item: iron(), quantity: 1, price: 49_997, left: SALE_LASTS };
        assert_eq!(t.read(true, "x", &new, &c), [Event::Listed { new: listed, place: Some(*place) }]);
        assert_eq!(t.read(true, "ventes", &b(1, &rules), &c).len(), 1, "nom appris");
        t.read(true, "ventes", &view, &c);
        t.read(true, "x", &new, &c);
        let change = b(1, &[n(3, 39_997), n(4, 2_419_200), n(5, 1), n(6, 563), n(7, 563)].concat());
        assert_eq!(t.read(true, "x", &change, &c), [Event::Repriced(vec![(563, 39_997)])]);
        assert_eq!(t.read(true, "x", &[&change[..], &change[..]].concat(), &c), [Event::Repriced(vec![(563, 39_997); 2])], "plusieurs lots d'un coup");
        assert!(t.read(true, "x", &n(2, 10), &c).is_empty(), "un nombre quelconque");
        assert!(t.read(true, "x", &n(2, 563), &c).is_empty(), "le joueur n'a rien repris");
        t.read(false, "x", &[n(1, 563), n(2, u64::MAX)].concat(), &c);
        assert_eq!(t.read(true, "x", &n(2, 563), &c), [Event::Removed(563)]);
        assert!(t.read(true, "x", &n(2, 563), &c).is_empty());
        t.read(false, "x", &[n(1, 563), n(2, 1)].concat(), &c);
        assert!(t.read(true, "x", &n(2, 563), &c).is_empty(), "ce lot n'est plus à lui");
    }
    #[test]
    fn plusieurs_lots_repris_a_la_suite() {
        let c = catalog();
        let mut t = Talk { own: vec![8, 9], ..Talk::default() };
        let take = |uid| [n(1, uid), n(2, u64::MAX)].concat();
        // Le jeu répond après les deux demandes, et un autre message part entre-temps.
        for body in [take(8), take(9), n(1, 3)] {
            t.read(false, "x", &body, &c);
        }
        assert_eq!(t.read(true, "x", &n(2, 8), &c), [Event::Removed(8)], "sinon il passerait pour vendu");
        assert_eq!(t.read(true, "x", &n(2, 9), &c), [Event::Removed(9)]);
        // Un changement de prix n'est pas une reprise.
        let mut t = Talk { own: vec![8], ..Talk::default() };
        t.read(false, "x", &[n(1, 8), n(2, 500), n(3, 1)].concat(), &c);
        assert!(t.read(true, "x", &n(2, 8), &c).is_empty());
    }
    #[test]
    fn prix_moyens_et_avis_de_vente() {
        let c = catalog();
        let mut t = Talk::default();
        let one = [n(1, IRON), n(2, 24), b(3, &[n(1, 1), l(2, &[68, 386, 3454, 0])].concat())].concat();
        assert_eq!(t.read(true, "x", &one, &c), [Event::Average { item: iron(), price: 24 }]);
        let ids: Vec<u32> = c.items().map(|i| i.id).take(600).collect();
        let all: Vec<u8> = ids.iter().flat_map(|id| b(1, &[n(1, u64::from(*id)), n(3, 1000)].concat())).collect();
        let got = t.read(true, "x", &all, &c);
        assert!(matches!(&got[..], [Event::Averages(l)] if l.len() == 600 && l[0].1 == 1000), "{}", got.len());
        let notice = |kind, values: [&str; 4]| [values.map(|v| b(3, v.as_bytes())).concat(), n(4, kind)].concat();
        let sold = Event::Sold { item: iron(), quantity: 100, price: 12_000 };
        assert_eq!(t.read(true, "x", &notice(65, ["12000", "0", "312", "100"]), &c), [sold]);
        assert!(t.read(true, "x", &notice(252, ["312", "4", "312", "100"]), &c).is_empty(), "avis d'achat");
        assert!(t.read(true, "x", &notice(65, ["Kiwi", "0", "312", "100"]), &c).is_empty());
    }

    fn part(seq: u32, data: &[u8]) -> Segment {
        Segment { local: 50_000, incoming: true, start: false, seq, data: data.to_vec() }
    }
    #[test]
    fn morceaux_en_desordre_doubles_ou_perdus() {
        let one = envelope("aaaa", &n(1, 1));
        let two = envelope("bbbb", &vec![0; 300]);
        let all = [one.clone(), two.clone()].concat();
        let base = u32::MAX - 20; // le compteur repasse par zéro
        let mut f = Flow::default();
        assert!(f.push(&part(base, &all[..10])).is_empty() || !f.aligned);
        // Écoute commencée au milieu : le premier morceau complet recale.
        let mut f = Flow::default();
        assert!(f.push(&part(base.wrapping_sub(5), &[9, 9, 9, 9, 9])).is_empty());
        assert_eq!(f.push(&part(base, &all[..one.len() + 40])).len(), 1);
        let at = |i: usize| base.wrapping_add(i as u32);
        let cut = one.len() + 40;
        assert!(f.push(&part(at(cut + 50), &all[cut + 50..])).is_empty(), "trop tôt");
        assert!(f.push(&part(base, &all[..cut])).is_empty(), "déjà reçu");
        let got = f.push(&part(at(cut), &all[cut..cut + 50]));
        assert_eq!((got.len(), got[0].0.as_str(), got[0].1.len()), (1, "bbbb", 300));
        // Un morceau n'arrive jamais : après un moment, la lecture reprend plus loin.
        let far = all.len() + 1000;
        let mut found = 0;
        for i in 0..402 {
            found += f.push(&part(at(far + i * one.len()), &one)).len();
        }
        assert!(found > 390 && f.lost, "{found}");
        // Ou après deux secondes.
        let mut f = Flow::default();
        f.push(&part(0, &one));
        assert!(f.push(&part(9000, &two)).is_empty());
        assert!(f.late(100).is_empty() && f.late(1900).is_empty() && !f.lost);
        assert_eq!((f.late(2100).len(), f.lost), (1, true));
    }
    #[test]
    fn paquets_ethernet() {
        let mut p = vec![0u8; 12];
        p.extend([0x08, 0x00, 0x45, 0, 0, 43, 0, 0, 0, 0, 64, 6, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]);
        p.extend(5555u16.to_be_bytes());
        p.extend(55_838u16.to_be_bytes());
        p.extend(77u32.to_be_bytes());
        p.extend([0, 0, 0, 0, 0x50, 0x18, 0, 0, 0, 0, 0, 0]);
        p.extend(b"abc");
        p.extend([0, 0]); // bourrage d'Ethernet, à ne pas prendre pour des données
        let s = segment(1, &p).unwrap();
        assert_eq!((s.local, s.incoming, s.seq, s.data.as_slice(), s.start), (55_838, true, 77, &b"abc"[..], false));
        assert_eq!(segment(12, &p[14..]).unwrap(), s);
        for cut in 0..p.len() - 2 {
            let _ = segment(1, &p[..cut]); // un paquet coupé ne fait pas planter
        }
        p[34..36].copy_from_slice(&443u16.to_be_bytes());
        assert!(segment(1, &p).is_none(), "autre chose que Dofus");
    }
}
