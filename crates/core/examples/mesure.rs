//! Temps et mémoire des calculs sur de gros volumes : un an de prix, 2 000 ventes, 1 500 objets en stock.
//! `cargo run --release -p modulofus-core --example mesure [mots du nom]`
//! La dernière colonne résume le résultat : elle ne doit pas bouger quand un calcul est seulement accéléré.

use modulofus_core::away::Away;
use modulofus_core::batch::batch;
use modulofus_core::catalog::{Catalog, ItemId};
use modulofus_core::crush::{Crusher, Own};
use modulofus_core::deals::Market;
use modulofus_core::demand::Demands;
use modulofus_core::desk::Desk;
use modulofus_core::fortune::{measure, Fortune, Known};
use modulofus_core::gather::gather;
use modulofus_core::moves::Moves;
use modulofus_core::purse::Purse;
use modulofus_core::round::{Buying, Checking, Round};
use modulofus_core::screen::{identify, Image};
use modulofus_core::shared::Shared;
use modulofus_core::stock::{Place, Stocks};
use modulofus_core::todo::{rank, Sources};
use modulofus_core::trades::{State, Trade, Trades};
use modulofus_core::vault::{self, Vault};
use modulofus_core::watch::Watch;
use modulofus_core::wire::Stall;
use modulofus_core::workshop::{Change, Filter, GoalChange, IdeaFilter, Workshop};
use modulofus_core::{relist, sell, stash};
use serde_json::json;
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::{BTreeMap, HashMap};
use std::fmt::{Debug, Write};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::hint::black_box;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

const NOW: i64 = 1_798_200_000;
const DAY: i64 = 86_400;
const WORLD: u16 = 352;
const READINGS: usize = 200_000;

/// Suite de nombres toujours la même.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, max: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % max
    }
}

/// Compte la mémoire demandée : celle du programme dépend trop de ce que le système garde sous la main.
struct Counted;
static USED: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        MOST.fetch_max(USED.fetch_add(layout.size(), Relaxed) + layout.size(), Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        USED.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(at, layout) }
    }
}
#[global_allocator]
static MEMORY: Counted = Counted;

/// Mémoire gardée par ce que rend `work`, et le plus qu'il en a fallu, en Mo.
fn weigh<T>(name: &str, work: impl FnOnce() -> T) -> T {
    let before = USED.load(Relaxed);
    MOST.store(before, Relaxed);
    let made = work();
    let size = |n: usize| (n - before.min(n)) as f64 / 1e6;
    println!("{name:<44}{:>12.1} Mo   {:.1} au plus fort", size(USED.load(Relaxed)), size(MOST.load(Relaxed)));
    made
}

struct Bench(Vec<String>);
impl Bench {
    /// Temps du milieu sur plusieurs essais.
    fn run<T: Debug>(&self, name: &str, mut work: impl FnMut() -> T) {
        if !self.0.iter().all(|w| name.contains(w.as_str())) {
            return;
        }
        let (start, mut times) = (Instant::now(), Vec::new());
        while times.len() < 5 || start.elapsed().as_millis() < 400 && times.len() < 2000 {
            let one = Instant::now();
            black_box(work());
            times.push(one.elapsed());
        }
        times.sort_unstable();
        let mut hash = DefaultHasher::new();
        format!("{:?}", work()).hash(&mut hash);
        println!("{name:<44}{:>12.3} ms   {:08x}", times[times.len() / 2].as_secs_f64() * 1000.0, hash.finish() as u32);
    }
}

/// Un an de jeu. Les objets courants reviennent souvent.
fn fill(dir: &Path, catalog: &Catalog) {
    let mut dice = Dice(7);
    let mut ids: Vec<ItemId> = catalog.items().map(|i| i.id).collect();
    ids.sort_unstable();
    let base = |id: ItemId| 20 + u64::from(id).wrapping_mul(2_654_435_761) % 40_000;
    let mut text = String::new();
    for i in 0..READINGS {
        let id = ids[(dice.roll(10_000) * dice.roll(10_000) / 10_000) as usize * 3 % ids.len()];
        let lot = [1u32, 10, 100, 1000][dice.roll(4) as usize];
        let price = base(id) * u64::from(lot) * (80 + dice.roll(40)) / 100;
        let at = NOW - 365 * DAY + (365 * DAY - 60) * i as i64 / READINGS as i64;
        writeln!(text, r#"{{"item":{id},"lot":{lot},"price":{price},"at":{at},"source":"network","world":{WORLD}}}"#).unwrap();
    }
    std::fs::write(dir.join("prix.jsonl"), text).unwrap();
    let averages: HashMap<ItemId, u64> = ids.iter().map(|id| (*id, base(*id))).collect();
    std::fs::write(dir.join("moyens.json"), json!({ "worlds": { WORLD.to_string(): (NOW - 3600, averages) } }).to_string()).unwrap();
    let mut pick = |n: usize| -> Vec<ItemId> { (0..n).map(|_| ids[dice.roll(ids.len() as u64) as usize]).collect() };
    let stock: BTreeMap<ItemId, u64> = pick(1600).into_iter().take(1500).enumerate().map(|(i, id)| (id, 1 + i as u64 * 7 % 900)).collect();
    let crafts: Vec<ItemId> = catalog.recipes().map(|r| r.item).collect();
    let basket: BTreeMap<ItemId, u64> = (0..10).map(|i| (crafts[i * 451], 5)).collect();
    let followed: Vec<ItemId> = (0..30).map(|i| crafts[i * 150 + 3]).collect();
    std::fs::write(dir.join("atelier.json"), json!({ "followed": followed, "basket": basket, "stock": stock, "world": WORLD }).to_string()).unwrap();
    let sold = pick(300);
    let trades: Vec<Trade> = (0..2000).map(|i| {
        let state = match i { 1930.. => State::Listed, i if i % 5 == 0 => State::Bought, i if i % 13 == 0 => State::Withdrawn, _ => State::Sold };
        let at = NOW - 300 * DAY + 300 * DAY * i / 2000;
        let item = sold[i as usize % sold.len()];
        Trade {
            id: i as u32 + 1, item, state, quantity: [1, 10, 100][i as usize % 3], price: base(item) + i as u64, fees: 20, changes: 0, at,
            closed_at: matches!(state, State::Sold | State::Withdrawn).then_some(at + (i % 9) * 20_000), line: String::new(), uid: Some(i as u64),
            place: "Kiwi-Bleu|1f".into(), ends: Some(at + 28 * DAY), guessed: false, heard: false,
        }
    }).collect();
    std::fs::write(dir.join("ventes.json"), serde_json::to_string(&trades).unwrap()).unwrap();
}

fn main() {
    let bench = Bench(std::env::args().skip(1).collect());
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let catalog = weigh("mémoire : catalogue", Catalog::embedded);
    fill(dir, &catalog);

    bench.run("catalogue : ouvrir", || Catalog::embedded().items().count());
    bench.run("atelier : ouvrir un an de prix", || Workshop::open_at(dir, NOW).0.prefs().stock.len());
    let mut shop = weigh("mémoire : atelier et un an de prix", || Workshop::open_at(dir, NOW).0);
    let mut mill = weigh("mémoire : brisage", || Crusher::open(dir));
    let mut book = weigh("mémoire : 2 000 ventes", || Trades::open(dir).0);
    let gear: Vec<ItemId> = { let mut l: Vec<ItemId> = catalog.items().filter(|i| i.equipment && mill.breakable(i.id)).map(|i| i.id).collect(); l.sort_unstable(); l };
    let own = |i: usize| Own { uid: i as u64, item: gear[i * 13 % gear.len()], effects: vec![(118, 20 + i as u32 % 10), (125, 40)], worn: i.is_multiple_of(10) };
    mill.set_gear("Kiwi-Bleu", (0..200).map(own).collect()).unwrap();
    mill.set_worn("Kiwi-Bleu", &(0..200).map(own).collect::<Vec<_>>(), NOW).unwrap();
    for i in 0..100 {
        mill.set_coef(gear[i * 17 % gear.len()], Some(90.0 + i as f64), NOW - 1000 * i as i64).unwrap();
    }
    let mut market = Market::default();
    for i in 0..40 {
        market.set(WORLD, gear[i * 13], (0..60).map(|j| Stall { price: 5000 + j * 91, effects: vec![(118, 10 + j as u32 % 20), (125, 30)] }).collect(), NOW);
    }
    bench.run("lancement : tous les autres fichiers", || {
        let (a, b, c) = (Desk::open(dir), Trades::open(dir), Crusher::open(dir));
        let (d, e, f) = (Away::open(dir), Watch::open(dir), Moves::open(dir));
        let (g, h, i) = (Stocks::open(dir), Purse::open(dir, NOW, 0), Fortune::open(dir));
        let j = (Vault::open(dir, NOW, NOW), Shared::open(dir));
        std::mem::size_of_val(&(a, b, c, d, e, f, g, h, i, j)) > 0
    });
    let near = |_: &str| true;
    let demands = Demands::read(book.all(), NOW);

    bench.run("demande : lire 2 000 ventes", || { let d = Demands::read(book.all(), NOW); book.all().iter().map(|t| d.item(t.item)).collect::<Vec<_>>() });
    bench.run("journal des ventes : copier", || book.all().to_vec());
    bench.run("journal des ventes : bilan", || book.summary(None));
    bench.run("journal des ventes : lots en vente", || book.open_by());
    bench.run("ventes à revoir", || relist::review(&shop, book.all(), 70, NOW));
    bench.run("idées de craft", || shop.ideas(&IdeaFilter::default(), |i| mill.worth(&shop, i, NOW), &demands, NOW));
    bench.run("tous les crafts", || shop.all_crafts(&Filter::default(), NOW));
    bench.run("quoi faire du stock", || stash::stash(&shop, &mill, &stash::Keep::default(), |_| Vec::new(), &near, &demands, NOW));
    bench.run("bonnes affaires", || market.deals(&shop, &mill, &[], NOW));
    bench.run("lots à redécouper", || shop.splits(NOW - DAY));
    bench.run("brisage : classement", || mill.ranking(&shop, NOW));
    bench.run("brisage : ses objets", || mill.owned(&shop, &near, NOW));
    let known = Known { kamas: Some(1), stock: Some([shop.prefs().stock.clone(), BTreeMap::new()]), worn: Vec::new(), jets: mill.valued(shop.market(), &near, NOW), sale: 5, ..Known::default() };
    bench.run("fortune", || measure(&shop, &known, NOW));
    let mut watch = Watch::open(dir);
    bench.run("objets suivis : signaux", || watch.look(&shop, book.all(), false, NOW));
    bench.run("objets suivis : classement", || shop.ranking(NOW));
    bench.run("prix à revoir", || shop.review(&[], NOW));
    bench.run("liste de courses", || shop.shopping(NOW));
    // Ce que « Que faire maintenant » et ses voisins demandent à chaque annonce, tant que leur fenêtre se voit.
    // Une soirée en HDV : le stock vient d'être vu, un objet sur trois bien plus cher que d'habitude.
    for (i, id) in shop.prefs().stock.keys().copied().collect::<Vec<_>>().into_iter().step_by(5).enumerate() {
        for o in shop.offers(id) {
            shop.set_price(id, o.lot, Some(if i % 3 == 0 { o.price * 14 / 10 } else { o.price }), NOW - 600).unwrap();
        }
    }
    for id in shop.prefs().followed.clone() {
        for o in shop.offers(id) {
            shop.set_price(id, o.lot, Some(o.price * 6 / 10), NOW - 500).unwrap();
        }
    }
    bench.run("objets suivis : signaux du soir", || watch.look(&shop, book.all(), false, NOW));
    let mut moves = Moves::open(dir);
    let spare = |id: ItemId| shop.prefs().stock.get(&id).copied().unwrap_or(0);
    bench.run("prix qui bougent", || moves.look(&shop, book.all(), spare, false, NOW));
    bench.run("prix qui bougent : prix moyens reçus", || moves.note(&shop, book.all(), NOW));
    let ready = IdeaFilter { ready: true, ..IdeaFilter::default() };
    let review = relist::whole(&shop, book.all(), 70, NOW).lines;
    let (swings, signals) = (moves.look(&shop, book.all(), spare, false, NOW), watch.look(&shop, book.all(), false, NOW));
    let ideas = shop.ideas(&ready, |i| mill.sure(&shop, i, NOW), &demands, NOW);
    bench.run("crafts faisables avec le stock", || shop.ideas(&ready, |i| mill.sure(&shop, i, NOW), &demands, NOW));
    bench.run("que faire maintenant", || rank(&shop, &Sources { review: &review, trades: book.all(), moves: &swings, ideas: &ideas, signals: &signals, offering: None, jets: &[] }, NOW));
    bench.run("fournée du jour", || batch(&shop, book.all(), &demands, Some(5_000_000), None, NOW));
    let places = |id: ItemId| ["Kiwi-Bleu", "Prune", "Mangue"].iter().enumerate().map(|(i, name)| Place { name: name.to_string(), bank: i == 1, count: u64::from(id) % 7 + i as u64 }).collect();
    bench.run("courses : à rassembler", || gather(&shop, places, &near, NOW));
    let best: Vec<ItemId> = ideas.iter().map(|i| i.item.id).chain(shop.prefs().followed.clone()).collect();
    let mut checking = Round::Check(Checking::start(&shop, &best, NOW - DAY));
    bench.run("tournée de prix : un pas", || { checking.settle(&shop, |_, _| 1); checking.first(&shop, NOW) });
    let mut away = Away::open(dir);
    away.heard("Kiwi-Bleu", true, book.all(), NOW - 60 * DAY);
    away.heard("Kiwi-Bleu", true, book.all(), NOW - 1);
    bench.run("pendant ton absence : bilan", || away.view(book.all()));
    bench.run("pendant ton absence : un message du jeu", || away.heard("Kiwi-Bleu", true, book.all(), NOW));
    let mut vault = Vault::open(dir, NOW - 40 * DAY, NOW - 40 * DAY).0;
    let taken: Vec<vault::Move> = (0..400).map(|i| vault::Move { name: "Kiwi-Bleu".into(), at: NOW - 40 * DAY + i * 8000, n: NOW - 40 * DAY + i * 8000, change: 1000 - i * 3, ..vault::Move::default() }).collect();
    bench.run("ventes en banque", || vault.follow(vault::Heard { trades: book.all(), moves: &taken, homes: &BTreeMap::new() }, NOW).unwrap());
    let mut round = Round::Buy(Buying::start(&shop, NOW));
    bench.run("tournée : un pas", || { round.settle(&shop, |_, _| 1); round.first(&shop, NOW) });
    bench.run("tournée : la liste", || round.legs(&shop, NOW));
    shop.apply(Change::Goal(GoalChange { from: Some(1), to: Some(200), ..GoalChange::default() }));
    bench.run("métier de 1 à 200", || shop.job("2026-12-26", NOW));
    let ring = catalog.named("Gelano").unwrap().id;
    bench.run("fiche d'un objet", || shop.sheet(ring, NOW));
    bench.run("petite fenêtre au survol", || shop.glance(ring, NOW));
    bench.run("tous les relevés", || shop.readings());
    bench.run("relevés à partager", || shop.readings_since(NOW - DAY));
    let busy = shop.readings().iter().map(|r| r.item).next().unwrap();
    bench.run("prix reçu, déjà connu", || { let o = shop.offers(busy); shop.exact(busy, &o.iter().map(|o| (o.lot, Some(o.price))).collect(), None, NOW).unwrap() });

    for text in ["g", "ge", "gelano", "anneau du", "rien de tel"] {
        bench.run(&format!("recherche : {text}"), || catalog.search(text, false, 12));
    }
    bench.run("nom exact", || identify(&catalog, "Anneau Ouroboulos", Some(80)));
    bench.run("nom mal lu, niveau connu", || identify(&catalog, "Anneau 0urobouios", Some(80)));
    bench.run("nom mal lu, sans niveau", || identify(&catalog, "Anneau 0urobouios", None));
    bench.run("nom inconnu", || identify(&catalog, "Bague de la Machine Perdue", None));

    // Une fenêtre du jeu en 1920 × 1080, et l'onglet Vente d'un écran courant.
    let mut dice = Dice(3);
    let image = Image { w: 1920, h: 1080, pixels: (0..1920 * 1080 * 4).map(|_| dice.roll(256) as u8).collect() };
    let copy = image.clone();
    let tab = (60.0, 180.0, 420.0, 355.0);
    bench.run("image : onglet inchangé", || image.same(&copy, tab));
    bench.run("image : tableau inchangé", || image.same(&copy, (60.0, 360.0, 395.0, 660.0)));
    bench.run("image : agrandir l'onglet deux fois", || image.enlarge(tab.0, tab.1, tab.2, tab.3, 2.0));
    bench.run("image : agrandir l'onglet 2,7 fois", || image.enlarge(tab.0, tab.1, tab.2, tab.3, 2.7));
    bench.run("image : toute la fenêtre à 1,5", || image.enlarge(0.0, 0.0, 1920.0, 1080.0, 1.5));
    bench.run("image : encre d'un champ", || sell::ink(&image, (100.0, 300.0, 120.0, 18.0)));

    let mut uid = 10_000;
    bench.run("vente notée et enregistrée", || {
        uid += 1;
        let new = modulofus_core::wire::Listing { uid, item: ring, quantity: 1, price: uid, left: 28 * DAY };
        book.listed(&new, "Kiwi-Bleu|1f", 200, NOW).unwrap();
        book.removed(uid, NOW).unwrap();
    });
}
