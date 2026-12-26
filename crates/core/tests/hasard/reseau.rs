//! Ce que le jeu envoie : de vrais messages aux nombres impossibles, puis les mêmes coupés, abîmés et mélangés.

use crate::{times, Dice};
use modulofus_core::away::Away;
use modulofus_core::catalog::Catalog;
use modulofus_core::crush::Crusher;
use modulofus_core::deals::Market;
use modulofus_core::fair::{self, Bags, Board};
use modulofus_core::grasp;
use modulofus_core::paste::Sheets;
use modulofus_core::prices::{LOTS, MAX_PRICE};
use modulofus_core::sell::{advise, decide, standing, Key, Mine};
use modulofus_core::stock::{OnSale, Stocks};
use modulofus_core::trades::Trades;
use modulofus_core::wire::{segment, Event, Names, Segment, Talk, SALE_LASTS};
use modulofus_core::workshop::Workshop;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const NOW: i64 = 1_766_000_000;
const ME: &str = "Kiwi-Bleu";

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
fn f(field: u64, v: f32) -> Vec<u8> {
    [int(field << 3 | 5), v.to_le_bytes().to_vec()].concat()
}
fn envelope(name: &str, body: &[u8]) -> Vec<u8> {
    let any = [b(1, format!("type.ankama.com/{name}").as_bytes()), b(2, body)].concat();
    let frame = b(3, &[n(1, 7), b(2, &any)].concat());
    [int(frame.len() as u64), frame].concat()
}

/// Fer, un équipement, une rune, et n'importe quoi.
fn item(d: &mut Dice) -> u64 {
    match d.below(5) {
        0 => d.number(),
        i => [312, 2469, 2469, 1519][i - 1],
    }
}
/// Peu de numéros différents : les messages parlent des mêmes lots.
fn uid(d: &mut Dice) -> u64 {
    if d.one_in(20) { d.number() } else { d.below(6) as u64 }
}
fn price(d: &mut Dice) -> u64 {
    if d.one_in(6) { d.number() } else { 1 + d.roll() % 50_000 }
}
fn effects(d: &mut Dice, field: u64) -> Vec<u8> {
    (0..d.below(4)).flat_map(|_| {
        let (value, effect) = (if d.one_in(8) { d.number() } else { d.below(60) as u64 }, *d.pick(&[118, 125, 111, 981, 720, 4_000_000]));
        b(field, &[n(2, value), n(8, effect)].concat())
    }).collect()
}

/// Un message de la forme attendue. Faux : envoyé par le joueur.
fn message(d: &mut Dice) -> (bool, &'static str, Vec<u8>) {
    match d.below(14) {
        // Fiche de l'HDV.
        0 | 1 => {
            let (kind, id) = (d.below(3) as u64, item(d));
            let rows: Vec<u8> = (0..1 + d.below(4)).flat_map(|_| {
                let prices: Vec<u64> = (0..d.below(6)).map(|_| price(d)).collect();
                b(2, &[n(1, uid(d)), l(2, &prices), n(3, kind), effects(d, 4), n(5, id)].concat())
            }).collect();
            (true, "fiche", [n(1, kind), rows, n(3, id)].concat())
        }
        2 => {
            let prices: Vec<u64> = (0..d.below(5)).map(|_| price(d)).collect();
            (true, "offre", [l(1, &prices), n(3, item(d)), n(4, uid(d)), n(5, 9)].concat())
        }
        // Demandes du joueur : reprise, brisage, achat, mise en vente.
        3 => (false, "geste", [n(1, uid(d)), n(2, if d.one_in(2) { (-1i64) as u64 } else { d.number() })].concat()),
        4 => (false, "achat", [n(1, uid(d)), n(2, price(d)), n(3, u64::from(*d.pick(&LOTS)))].concat()),
        5 => (true, "vendu", [n(1, uid(d)), n(2, 1)].concat()),
        // Inventaire, avec ou sans la banque.
        6 | 7 => {
            let slots: Vec<u8> = (0..d.below(7)).flat_map(|_| {
                let place = b(1, &[n(1, d.number()), n(2, d.below(4) as u64)].concat());
                let count = if d.one_in(3) { d.number() } else { 1 };
                let held = b(2, &[place, effects(d, 2), n(4, uid(d)), n(5, count), n(6, item(d))].concat());
                b(1, &[n(1, d.below(64) as u64), held].concat())
            }).collect();
            (true, "sac", if d.one_in(3) { slots } else { [slots, n(3, d.number())].concat() })
        }
        // Brisage.
        8 => {
            let list: Vec<u8> = (0..1 + d.below(3)).flat_map(|_| {
                let runes: Vec<u8> = (0..d.below(3)).flat_map(|_| b(1, &[n(1, d.number()), n(2, 1519)].concat())).collect();
                let coef = *d.pick(&[1.0, 0.5, 1000.0, f32::NAN, f32::INFINITY, -1.0, f32::MIN_POSITIVE]);
                b(1, &[runes, f(2, coef), f(3, 0.7), n(5, uid(d))].concat())
            }).collect();
            (true, "brise", list)
        }
        // Ventes du joueur, mise en vente, changement de prix, retrait.
        9 => {
            let tax = *d.pick(&[2.0, 0.0, 20.0, f32::NAN, -3.0, 1e30]);
            let rules = b(1, &[f(1, tax), b(3, &[d.below(3) as u8]), l(9, &[1, 10, 100, 1000])].concat());
            let rows: Vec<u8> = (0..d.below(5)).flat_map(|_| b(2, &on_sale(d, 4))).collect();
            (true, "csoj", [rules, rows].concat())
        }
        10 => (true, "enVente", on_sale(d, 5)),
        11 => {
            let changes: Vec<u8> = (0..1 + d.below(3)).flat_map(|_| b(1, &[n(3, price(d)), n(4, 1 + d.roll() % 3_000_000), n(5, 1), n(7, uid(d))].concat())).collect();
            (true, "prix", changes)
        }
        12 if d.one_in(2) => (true, "retire", n(2, uid(d))),
        12 => (true, "crcy", n(1, d.number())),
        _ => {
            let words = [price(d), 0, item(d), u64::from(*d.pick(&LOTS))].map(|v| b(3, v.to_string().as_bytes())).concat();
            (true, "avis", [words, n(4, 1 + d.below(300) as u64)].concat())
        }
    }
}
fn on_sale(d: &mut Dice, at: u64) -> Vec<u8> {
    let what = [n(2, item(d)), n(3, u64::from(*d.pick(&LOTS))), n(4, uid(d))].concat();
    [n(1, d.roll() % 2_600_000), n(3, price(d)), b(at, &what)].concat()
}

/// Tout ce que l'appli tient à jour d'après le jeu.
struct Game {
    catalog: Arc<Catalog>,
    dir: tempfile::TempDir,
    shop: Workshop,
    trades: Trades,
    stocks: Stocks,
    away: Away,
    mill: Crusher,
    stands: Market,
    sheets: Sheets,
    sales: OnSale,
    bags: Bags,
}

impl Game {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        Self {
            catalog: Catalog::shared(), shop: Workshop::open_at(p, NOW).0, trades: Trades::open(p).0, stocks: Stocks::open(p), away: Away::open(p),
            mill: Crusher::open(p), stands: Market::default(), sheets: Sheets::default(), sales: OnSale::default(), bags: Bags::default(), dir,
        }
    }

    /// Même suite que `Desk::apply` dans l'appli.
    fn apply(&mut self, event: Event, now: i64) {
        let at = Instant::now();
        let near = |_: &str| true;
        match event {
            Event::Offers { item, offers } => {
                assert_eq!(offers.keys().copied().collect::<Vec<_>>(), LOTS);
                assert!(offers.values().flatten().all(|p| (1..=MAX_PRICE).contains(p)), "{offers:?}");
                self.sheets.offers(ME, item, offers.clone(), at);
                let _ = self.shop.exact(item, &offers, None, now);
                let own: Vec<Key> = self.sales.of(ME).unwrap_or_default().iter().map(|m| m.key).collect();
                for lot in LOTS {
                    if let Some(sheet) = self.sheets.current(ME, item, at, at) {
                        let (key, lowest) = (Key { item, lot, price: 500 }, offers[&lot]);
                        if let Some(price) = advise(item, lot, &sheet, &own, 70).price() {
                            assert!(price >= 1 && lowest.is_none_or(|l| price <= l), "jamais au-dessus du moins cher");
                        }
                        decide(key, &sheet, &own, 70);
                    }
                    let mine = Mine { uid: 1, key: Key { item, lot, price: 900 }, since: now };
                    standing(item, lot, offers[&lot].unwrap_or(1), &[mine], 200, now);
                }
            }
            Event::Stalls { item, stalls } => {
                assert!(stalls.iter().all(|s| s.price > 0) && stalls.is_sorted_by_key(|s| s.price));
                let own: Vec<u64> = self.trades.open_sales(near).into_iter().filter(|o| o.0 == item).map(|o| o.1).collect();
                let board = Board::new(&self.mill, item, &stalls, own.clone(), fair::usual(&self.shop, item, now), now);
                let held = self.stocks.count(ME, item);
                if let Some(fair) = fair::shown(&self.mill, item, ME, held, &own, &stalls, &board) {
                    assert!(fair.price.is_none_or(|p| p > 0));
                }
                self.stands.set(1, item, stalls, now);
                let _ = self.mill.note(1, item, &board, &near, now);
            }
            Event::Average { item, price } => {
                self.sheets.average(ME, item, price, at);
                let _ = self.shop.exact(item, &BTreeMap::new(), Some(price), now);
            }
            Event::Averages(list) => drop(self.shop.averages(&list, now)),
            Event::Stock { bag, bank } => {
                self.stocks.set(ME, &bag, &bank, now).unwrap();
                self.shop.replace_stock(&self.stocks.total(near));
            }
            Event::Gear(gear) => {
                self.mill.set_worn(ME, &gear, now).unwrap();
                self.mill.set_gear(ME, gear).unwrap();
                self.bags.told(ME);
            }
            Event::Worn(gear) => self.mill.set_worn(ME, &gear, now).unwrap(),
            Event::Crushed(list) => {
                for broken in list {
                    assert!(broken.count > 0 && broken.coef.is_finite());
                    self.mill.forget(broken.uid).unwrap();
                    for (rune, count) in &broken.runes {
                        self.stocks.add(ME, *rune, *count as i64).unwrap();
                    }
                    if let Some(item) = broken.item {
                        self.stocks.add(ME, item, -(broken.count as i64)).unwrap();
                        let _ = self.mill.set_coef(item, Some(broken.coef), now);
                    }
                }
            }
            Event::Kamas(_) | Event::Held(_) => {}
            Event::Bought { item, quantity, price } => {
                self.bags.joined(ME, Some(item));
                self.stocks.add(ME, item, quantity as i64).unwrap();
                let _ = self.trades.bought(item, quantity, price, now);
            }
            Event::Listings { list, place, tax } => {
                assert!(tax <= 2000);
                let sale = |l: &modulofus_core::wire::Listing| Mine { uid: l.uid, key: Key { item: l.item, lot: l.quantity as u32, price: l.price }, since: now - (SALE_LASTS - l.left).max(0) };
                self.sales.set(ME, list.iter().map(sale).collect());
                self.trades.listings(&list, &format!("{ME}|{place:x}"), tax, now, true).unwrap();
                self.away.settled(ME, Some("x"), self.trades.all(), now);
            }
            Event::Listed { new, place } => {
                self.sales.add(ME, Mine { uid: new.uid, key: Key { item: new.item, lot: new.quantity as u32, price: new.price }, since: now });
                self.stocks.add(ME, new.item, -(new.quantity as i64)).unwrap();
                self.trades.listed(&new, &place.map(|p| format!("{ME}|{p:x}")).unwrap_or_default(), 200, now).unwrap();
            }
            Event::Repriced(list) => {
                for (uid, price) in list {
                    self.sales.reprice(ME, uid, price, now);
                    self.trades.repriced(uid, price, 200, now).unwrap();
                }
            }
            Event::Removed(uid) => {
                self.sales.take(ME, uid);
                self.trades.removed(uid, now).unwrap();
            }
            Event::Sold { item, quantity, price } => {
                self.trades.sold(ME, item, quantity, price, now).unwrap();
                self.away.settled(ME, None, self.trades.all(), now);
            }
        }
        // Le journal ne garde que des lots possibles.
        assert!(self.trades.all().iter().all(|t| t.quantity > 0 && (1..=MAX_PRICE).contains(&t.price)));
    }

    fn look(&self, now: i64) {
        self.trades.summary(None);
        self.stands.deals(&self.shop, &self.mill, &self.trades.open_sales(|_| true), now);
        self.mill.owned(&self.shop, &|_| true, now);
        self.away.view(self.trades.all());
        self.stocks.places(312);
        self.shop.shopping(now);
    }
}

#[test]
fn messages_possibles_aux_nombres_impossibles() {
    let mut d = Dice::new(1);
    let mut game = Game::new();
    let mut talk = Talk::default();
    let mut kinds = std::collections::BTreeSet::new();
    for turn in 0..times(2500) as i64 {
        let mut list = vec![message(&mut d)];
        if d.one_in(20) {
            // Un achat entier : trois messages qui se répondent.
            let (id, cost) = (item(&mut d), 1 + d.roll() % 9000);
            let row = b(2, &[n(1, 5), l(2, &[cost, 0, 0, 0]), n(3, 9), n(5, id)].concat());
            list.extend([(true, "fiche", [n(1, 9), row, n(3, id)].concat()), (false, "achat", [n(1, 5), n(2, cost), n(3, 1)].concat()), (true, "vendu", [n(1, 5), n(2, 1)].concat())]);
        }
        for (incoming, name, body) in list {
            for event in talk.read(incoming, name, &body, &game.catalog.clone()) {
                kinds.insert(format!("{event:?}").chars().take_while(|c| c.is_alphabetic()).collect::<String>());
                game.apply(event, NOW + turn);
            }
        }
    }
    game.look(NOW + 3000);
    // Sans quoi ce test ne prouverait rien.
    for kind in ["Offers", "Stalls", "Stock", "Gear", "Worn", "Crushed", "Kamas", "Held", "Bought", "Listings", "Listed", "Repriced", "Removed", "Sold"] {
        assert!(kinds.contains(kind), "{kind} n'est jamais arrivé : {kinds:?}");
    }
    assert!(game.dir.path().join("ventes.json").exists());
}

#[test]
fn connexion_coupee_abimee_et_melangee() {
    let mut d = Dice::new(2);
    let catalog = Catalog::shared();
    let names: Arc<Mutex<Names>> = Arc::default();
    let mut talks: HashMap<u16, Talk> = HashMap::from([(1, Talk::new(names.clone()))]);
    let mut seq = [u32::MAX - 5000, 7];
    let mut late: Vec<Segment> = Vec::new();
    for turn in 0..times(6000) as u64 {
        let talk = talks.entry(1).or_insert_with(|| Talk::new(names.clone()));
        let (incoming, name, body) = message(&mut d);
        let mut data = envelope(name, &body);
        match d.below(8) {
            0 => data.truncate(d.below(data.len())),
            1 | 2 => (0..1 + d.below(4)).for_each(|_| {
                let at = d.below(data.len());
                data[at] = d.roll() as u8;
            }),
            3 => data = (0..d.below(60)).map(|_| d.roll() as u8).collect(),
            _ => {}
        }
        let next = &mut seq[usize::from(incoming)];
        let start = d.one_in(300);
        let cut = d.below(data.len());
        for part in [&data[..cut], &data[cut..]] {
            let s = Segment { local: 1, incoming, start, seq: *next, data: part.to_vec() };
            *next = next.wrapping_add(part.len() as u32);
            match d.below(12) {
                // Perdu, en retard, répété, ou venu d'ailleurs.
                0 => {}
                1 => late.push(s),
                2 => (0..2).for_each(|_| drop(talk.push(&s, &catalog))),
                3 => drop(talk.push(&Segment { seq: d.roll() as u32, ..s }, &catalog)),
                _ => drop(talk.push(&s, &catalog)),
            }
        }
        if late.len() > 5 {
            late.drain(..).rev().for_each(|s| drop(talk.push(&s, &catalog)));
        }
        if d.one_in(10) {
            talk.late(turn * 300, &catalog);
            talk.lost();
            grasp::review(&mut talks, turn * 300);
        }
    }
    // Une nouvelle connexion est comprise aussitôt.
    let mut talk = Talk::new(names);
    talk.push(&Segment { local: 1, incoming: true, start: true, seq: u32::MAX, data: Vec::new() }, &catalog);
    let row = b(2, &[n(1, 5), l(2, &[68, 0, 0, 0]), n(3, 39), n(5, 312)].concat());
    let data = envelope("fiche", &[n(1, 39), row, n(3, 312)].concat());
    assert!(matches!(talk.push(&Segment { local: 1, incoming: true, start: false, seq: 0, data }, &catalog)[..], [Event::Offers { item: 312, .. }]));
}

#[test]
fn paquets_au_hasard() {
    let mut d = Dice::new(3);
    let mut found = 0;
    for _ in 0..times(40_000) {
        let mut packet: Vec<u8> = (0..d.below(120)).map(|_| d.roll() as u8).collect();
        // Le début d'un vrai paquet, une fois sur deux.
        if d.one_in(2) && packet.len() > 60 {
            packet[12..14].copy_from_slice(d.pick(&[[8, 0], [0x86, 0xDD], [0x81, 0]]));
            (packet[14], packet[23], packet[20]) = (0x40 | d.below(16) as u8, 6, 6);
            let at = 14 + usize::from(packet[14] & 15) * 4;
            if at + 2 < packet.len() {
                packet[at..at + 2].copy_from_slice(&5555u16.to_be_bytes());
            }
        }
        for link in [1, 12, 101, 0, -1] {
            if let Some(s) = segment(link, &packet) {
                assert!(s.data.len() <= packet.len());
                found += 1;
            }
        }
    }
    assert!(found > 1000, "{found}");
}
