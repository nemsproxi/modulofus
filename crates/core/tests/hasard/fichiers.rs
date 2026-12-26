//! Tous les fichiers enregistrés, coupés, abîmés, ou remplis de nombres impossibles : l'appli s'ouvre, montre et enregistre quand
//! même.

use crate::{times, Dice};
use modulofus_core::away::Away;
use modulofus_core::batch::batch;
use modulofus_core::crush::{Crusher, Own};
use modulofus_core::deals::Market;
use modulofus_core::demand::Demands;
use modulofus_core::desk::{Desk, DeskChange, Repeat};
use modulofus_core::fair::{Board, Fair};
use modulofus_core::fortune::{day, measure, Fortune, Known, Point};
use modulofus_core::ganymede::Follower;
use modulofus_core::gather::gather;
use modulofus_core::geometry::{bring_back, free_place, Rect};
use modulofus_core::import::{restore, Parts};
use modulofus_core::moves::Moves;
use modulofus_core::purse::{sold_between, Purse};
use modulofus_core::relist;
use modulofus_core::round::{just_bought, Buying, Checking, Round, Selling};
use modulofus_core::settings::{self, ModuleId, Settings};
use modulofus_core::shared::Shared;
use modulofus_core::stash;
use modulofus_core::stock::Stocks;
use modulofus_core::todo::{rank, Offering, Sources};
use modulofus_core::trades::{State, TradeChange, Trades};
use modulofus_core::vault::{Heard, Vault};
use modulofus_core::watch::Watch;
use modulofus_core::wire::{Listing, Stall, SALE_LASTS};
use modulofus_core::workshop::{Change, Filter, IdeaFilter, Workshop};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

const NOW: i64 = 1_766_000_000;
const DAY: i64 = 86_400;
const ME: &str = "Kiwi-Bleu";
const HAT: u32 = 2469;
const IRON: u32 = 312;

/// Un dossier comme celui d'un joueur, écrit par l'appli elle-même : nom et contenu de chaque fichier.
fn folder() -> BTreeMap<String, String> {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let mut shop = Workshop::open_at(p, NOW).0;
    let dish = shop.catalog.recipes().find(|r| r.ingredients.len() > 2 && r.level > 40).unwrap().clone();
    for (i, back) in [(1, 5), (2, 4), (3, 3), (4, 1), (5, 0)] {
        for (item, price) in dish.ingredients.iter().map(|(i, _)| (*i, 50)).chain([(dish.item, 90_000), (IRON, 70), (HAT, 40_000), (1519, 90)]) {
            shop.set_price(item, 1, Some(price + i), NOW - back * DAY - 60).unwrap();
        }
    }
    shop.averages(&dish.ingredients.iter().map(|(i, _)| (*i, 52)).chain([(IRON, 70), (HAT, 41_000), (dish.item, 90_000)]).collect::<Vec<_>>(), NOW - 90).unwrap();
    for (item, _) in &dish.ingredients {
        shop.set_stock(*item, 400);
    }
    shop.set_stock(IRON, 1234);
    shop.set_stock(HAT, 2);
    shop.set_basket(dish.item, 3);
    shop.follow(IRON, true);
    shop.follow(dish.item, true);
    shop.apply(Change::Alert { item: IRON, price: Some(90) });
    shop.apply(Change::Makes { item: dish.item, count: 2 });
    shop.apply(Change::JobLevel { job: dish.job, level: 150 });
    shop.save().unwrap();
    let mut trades = Trades::open(p).0;
    for (uid, item, quantity, price, age) in [(1, IRON, 100, 9000, 9), (2, HAT, 1, 41_000, 1), (3, IRON, 10, 700, 26), (4, dish.item, 1, 95_000, 8)] {
        trades.listed(&Listing { uid, item, quantity, price, left: SALE_LASTS - age * DAY }, &format!("{ME}|1"), 200, NOW - DAY).unwrap();
    }
    trades.apply(TradeChange::Buy { item: IRON, quantity: 10, price: 500 }, 200, NOW - 3 * DAY).unwrap();
    trades.sold(ME, IRON, 100, 9000, NOW - 3000).unwrap();
    let mut away = Away::open(p);
    away.heard(ME, true, trades.all(), NOW - DAY);
    away.heard(ME, true, trades.all(), NOW);
    away.settled(ME, Some("x"), trades.all(), NOW);
    let own = |uid, worn| Own { uid, item: HAT, effects: vec![(118, 25), (125, 30)], worn };
    let mut mill = Crusher::open(p);
    mill.set_gear(ME, vec![own(1, false), own(2, true)]).unwrap();
    mill.set_worn(ME, &[own(2, true)], NOW).unwrap();
    mill.set_coef(HAT, Some(180.0), NOW - 60).unwrap();
    let stalls: Vec<Stall> = [40_000, 41_000, 42_000].map(|price| Stall { price, effects: vec![(118, 26), (125, 31)] }).into();
    mill.note(0, HAT, &Board::new(&mill, HAT, &stalls, [], Some(41_000), NOW), &|_| true, NOW).unwrap();
    let mut stocks = Stocks::open(p);
    stocks.set(ME, &HashMap::from([(IRON, 34), (HAT, 1)]), &HashMap::from([(IRON, 1200)]), NOW).unwrap();
    let mut desk = Desk::open(p).0;
    for change in [
        DeskChange::Notes("Penser au Dofus".into()),
        DeskChange::AddTask { text: "Mine".into(), repeat: Repeat::Daily },
        DeskChange::AddTimer { text: "Enclos".into(), seconds: 60 },
        DeskChange::AddPlace { name: "Astrub".into(), x: 4, y: -19 },
        DeskChange::StartSession { kamas: 500, text: "Donjon".into(), auto: true },
        DeskChange::AlmanaxFor { character: ME.into(), on: false },
    ] {
        desk.apply(change, NOW - 100).unwrap();
    }
    let mut shared = Shared::open(p);
    shared.set_home(ME, 291, NOW).unwrap();
    shared.set_on(true, NOW).unwrap();
    shared.receive(291, 5, vec![(IRON, 1, 65, NOW - 100, "a1".into())], NOW).unwrap();
    Watch::open(p).look(&shop, trades.all(), true, NOW);
    let mut moves = Moves::open(p);
    moves.note(&shop, trades.all(), NOW);
    moves.look(&shop, trades.all(), |_| 9, true, NOW);
    let mut set = Settings { remembered: vec![ME.into()], ..Settings::default() };
    set.launcher.rect = Some(Rect { x: 10, y: 10, w: 256, h: 300 });
    settings::save(&p.join("settings.json"), &set).unwrap();
    let mut out: BTreeMap<String, String> = std::fs::read_dir(p).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(e.path()).unwrap())).collect();
    // Celui-ci ne s'écrit que si un prix a bougé.
    out.entry("mouvements.json".into()).or_insert_with(|| json!({"0": {"told": {"312": {"up": true, "lot": 1, "price": 90, "at": NOW}}, "averages": {"312": {"20430": 70}}}}).to_string());
    let conf = json!({"profileInUse": "b", "profiles": [{"id": "b", "name": "Kiwi", "progresses": [{"id": 42, "currentStep": 0}]}]});
    out.insert("conf.json".into(), conf.to_string());
    out.insert("last_focused_guides.json".into(), r#"{"b":42}"#.into());
    out.insert("guides/42.json".into(), json!({"id": 42, "name": "Le Dofus", "steps": [{"map": "a", "pos_x": 4, "pos_y": -19, "web_text": "[5,-18][zaap:-2147483648,40]"}]}).to_string());
    out
}

/// Ouvre tout, calcule tout ce qui se montre, et enregistre.
fn tour(p: &Path, d: &mut Dice) {
    let here = |_: &str| true;
    let screens = [Rect { x: 0, y: 0, w: 1920, h: 1040 }];
    let loaded = settings::open(&p.join("settings.json"));
    if let Some(s) = &loaded.value {
        assert!(ModuleId::ALL.iter().all(|id| s.panels.contains_key(id)), "chaque module a ses réglages");
        for r in s.panels.values().chain([&s.launcher]).filter_map(|p| p.rect).chain(s.companion.rect) {
            let back = bring_back(r, &screens);
            free_place(back, &[r], screens[0]);
        }
    }
    let mut shop = Workshop::open_at(p, NOW).0;
    shop.clock(NOW);
    let mut trades = Trades::open(p).0;
    let shared = Shared::open(p);
    shop.set_shared(shared.offers(NOW));
    shared.summary();
    shared.to_send(291, &shop.readings_since(NOW - DAY), NOW);
    let (mut mill, mut stocks, mut desk) = (Crusher::open(p), Stocks::open(p), Desk::open(p).0);
    let list = trades.all().to_vec();
    let demands = Demands::read(&list, NOW);
    let offering = Some(Offering { item: IRON, quantity: d.number(), reward: d.number(), heads: d.below(5) as u64 });

    let ideas = shop.ideas(&IdeaFilter { ready: true, ..IdeaFilter::default() }, |i| mill.sure(&shop, i, NOW), &demands, NOW);
    assert!(ideas.iter().all(|i| i.profit > 0));
    shop.all_crafts(&Filter { max: 60, ..Filter::default() }, NOW);
    shop.ranking(NOW);
    shop.splits(NOW - DAY);
    shop.review(&[HAT], NOW);
    shop.found(IRON, NOW);
    let day_of = "2025-12-17";
    assert!(shop.job(day_of, NOW).reached <= 200);
    let plan = shop.shopping(NOW);
    assert!(plan.buy.iter().all(|l| l.quantity > 0));
    let review = relist::whole(&shop, &list, 70, NOW).lines;
    relist::review(&shop, &list, 70, NOW);
    let moves = Moves::open(p).look(&shop, &list, |_| 5, true, NOW);
    let mut moved = Moves::open(p);
    moved.note(&shop, &list, NOW);
    let signals = Watch::open(p).look(&shop, &list, true, NOW);
    let jets: Vec<(u32, Fair)> = mill.valued(shop.market(), &here, NOW);
    rank(&shop, &Sources { review: &review, trades: &list, moves: &moves, ideas: &ideas, signals: &signals, offering, jets: &jets }, NOW);
    if d.one_in(8) {
        batch(&shop, &list, &demands, Some(d.number()), offering, NOW);
    }
    mill.owned(&shop, &here, NOW);
    mill.fusions(&shop);
    mill.sheet(&shop, HAT, NOW);
    Market::default().deals(&shop, &mill, &[], NOW);
    let whole = stash::stash(&shop, &mill, &stash::Keep::default(), |i| stocks.places(i), &here, &demands, NOW);
    assert!(whole.rows.iter().all(|r| r.quantity > 0));
    gather(&shop, |i| stocks.places(i), &here, NOW);
    let mut away = Away::open(p);
    away.view(&list);
    away.heard(ME, true, &list, NOW);
    away.read(ME, NOW, NOW);

    let mut rounds = [
        Round::Buy(Buying::start(&shop, NOW)),
        Round::Check(Checking::start(&shop, &[IRON, HAT, 0], NOW)),
        Round::Sell(Selling::start(ME, stash::sales(&shop, &mill, &stash::Keep::default(), ME, &stocks.total(here), &here, &demands, NOW), None, &shop)),
    ];
    for round in &mut rounds {
        for _ in 0..6 {
            let item = round.first(&shop, NOW).map_or(IRON, |l| l.item.id);
            match (d.below(4), &mut *round) {
                (0, round) => round.skip(),
                (1, round) => round.take(IRON),
                (_, Round::Buy(tour)) => drop(tour.bought(&shop, item, d.number() >> 1)),
                (_, Round::Sell(tour)) => drop(tour.listed(ME, item, *d.pick(&[1, 10, 100, 1000]))),
                (_, round) => round.take(HAT),
            }
            round.settle(&shop, |who, item| stocks.count(who, item));
            assert!(round.legs(&shop, NOW).iter().all(|l| l.quantity > 0 || matches!(round, Round::Check(_))));
        }
    }
    just_bought(&list, &[], NOW);

    // Puis l'appli continue d'écrire par-dessus.
    if trades.apply(TradeChange::List { item: IRON, quantity: 100, price: 5000 }, 200, NOW).is_ok() {
        let (new, old) = trades.all().split_last().unwrap();
        assert!(old.iter().all(|t| t.id != new.id), "un numéro à elle");
    }
    let _ = trades.apply(TradeChange::Sold(d.below(8) as u32), 200, NOW);
    let _ = trades.listings(&[Listing { uid: 2, item: HAT, quantity: 1, price: 900, left: 5 }], &format!("{ME}|1"), 200, NOW, true);
    trades.summary(Some(NOW - DAY));
    let _ = stocks.add(ME, IRON, -5);
    let _ = mill.set_coef(IRON, Some(10.0), NOW);
    desk.ring(NOW);
    for change in [DeskChange::Start(2), DeskChange::StartSession { kamas: 1, text: String::new(), auto: false }, DeskChange::EndSession { kamas: 9, before: None }] {
        let _ = desk.apply(change, NOW);
    }
    shop.job_to_basket(day_of, NOW);
    let _ = shop.save();
    let parts = Parts { workshop: Some(shop.backup()), desk: Some(desk.content().clone()), trades: Some(list) };
    let _ = restore(parts, &mut shop, &mut desk, &mut trades);
    let mut guide = Follower::new(p.into());
    guide.refresh();
}

/// Remplace un morceau de ce fichier par ce qui n'a rien à y faire. `most` : le plus grand nombre essayé.
fn twist(value: &mut Value, d: &mut Dice, most: u64) {
    let inside = match value {
        Value::Array(list) if !list.is_empty() => {
            let at = d.below(list.len());
            list.get_mut(at)
        }
        Value::Object(map) if !map.is_empty() => {
            let key = map.keys().nth(d.below(map.len())).cloned().unwrap();
            if key.parse::<u64>().is_ok() && d.one_in(6) {
                let old = map.remove(&key).unwrap();
                map.insert(d.number().min(most).to_string(), old);
                return;
            }
            map.get_mut(&key)
        }
        _ => None,
    };
    if let Some(inside) = inside.filter(|_| !d.one_in(12)) {
        return twist(inside, d, most);
    }
    let number = d.number().min(most);
    *value = match (&*value, d.below(5)) {
        (Value::Number(_), 1) => json!(-((number >> 1) as i64)),
        (Value::Number(_), 2) => json!(number as f64 / 3.0),
        (Value::Number(_), _) | (_, 0) => json!(number),
        (_, 1) => Value::Null,
        (_, 2) => json!([]),
        (_, 3) => json!({}),
        _ => json!("Prune"),
    };
}

fn damage(text: &str, d: &mut Dice, most: u64) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    match d.below(8) {
        0 => bytes.truncate(d.below(bytes.len())),
        1 => {
            let at = d.below(bytes.len());
            bytes[at] = d.roll() as u8;
        }
        2 => bytes = (0..d.below(40)).map(|_| d.roll() as u8).collect(),
        _ => match serde_json::from_str::<Value>(text) {
            Ok(mut value) => {
                (0..1 + d.below(3)).for_each(|_| twist(&mut value, d, most));
                bytes = value.to_string().into_bytes();
            }
            // Une ligne par relevé.
            Err(_) => {
                let mut lines: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
                (0..1 + d.below(3)).for_each(|_| {
                    let at = d.below(lines.len());
                    twist(&mut lines[at], d, most);
                });
                bytes = lines.iter().flat_map(|l| format!("{l}\n").into_bytes()).collect();
            }
        },
    }
    bytes
}

fn write(p: &Path, files: &BTreeMap<String, String>) {
    std::fs::create_dir_all(p.join("guides")).unwrap();
    files.iter().for_each(|(name, text)| std::fs::write(p.join(name), text).unwrap());
}

#[test]
fn fichiers_abimes() {
    let (mut d, files) = (Dice::new(20), folder());
    let names: Vec<&String> = files.keys().collect();
    assert!(names.len() == 15, "{names:?}");
    let whole = tempfile::tempdir().unwrap();
    write(whole.path(), &files);
    tour(whole.path(), &mut d);
    for turn in 0..times(150) {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), &files);
        // Chacun son tour, et parfois un deuxième.
        let mut bad = vec![names[turn % names.len()]];
        if d.one_in(3) {
            bad.push(names[d.below(names.len())]);
        }
        for name in bad {
            std::fs::write(dir.path().join(name), damage(&files[name], &mut d, u64::MAX)).unwrap();
        }
        tour(dir.path(), &mut d);
    }
}

#[test]
fn kamas_banque_et_fortune_abimes() {
    let mut d = Dice::new(21);
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    let trades = Trades::open(p).0;
    let shop = Workshop::open_at(p, NOW).0;
    let show = |p: &Path| {
        let mut purse = Purse::open(p, NOW, 3600);
        purse.view(NOW, 3600);
        purse.since(NOW - DAY);
        purse.amounts();
        let had = purse.amounts().get(ME).map_or(0, |held| held.last);
        purse.record(ME, had.saturating_sub(300_000) + 700, NOW).unwrap();
        purse.paid(ME, 299_300, NOW).unwrap();
        purse.paid(ME, u64::MAX, NOW).unwrap();
        purse.record("Prune", u64::MAX, NOW).unwrap();
        purse.record("Prune", 299_300, NOW).unwrap();
        let mut vault = Vault::open(p, NOW, purse.top()).0;
        let mut fortune = Fortune::open(p).0;
        // Tout de suite, plus tard, et avec une horloge folle.
        for now in [NOW, NOW + 500, NOW + 1000, 0, NOW + 9 * DAY] {
            purse.reach(vault.rank());
            let moves = purse.moves(vault.since());
            let heard = Heard { trades: trades.all(), moves: &moves, homes: &BTreeMap::new() };
            let banks = vault.follow(heard, now).unwrap();
            let known = Known { kamas: Some(700), vault: banks.by.get(ME).copied().unwrap_or_default(), ..Known::default() };
            let points = BTreeMap::from([(ME.to_string(), Point { n: purse.top(), ..measure(&shop, &known, now) })]);
            fortune.view(&points, &banks.outs, |_| true, now, 3600);
            fortune.record(day(now, 3600), &points).unwrap();
            for ask in &banks.asks {
                vault.settle(ask.n, Some(true)).unwrap();
            }
            if now == NOW + 1000 {
                vault.empty(heard, |_| true, now).unwrap();
                vault.refill().unwrap();
            }
        }
        sold_between(trades.all(), 0, NOW);
    };
    for (kamas, back) in [(900_000, 9), (5_800_000, 3), (650, 1), (900_000, 0)] {
        Purse::open(p, NOW - back * DAY, 3600).record(ME, kamas, NOW - back * DAY).unwrap();
        show(p);
    }
    let names = ["kamas.jsonl", "banque.json", "fortune.json"];
    let files = names.map(|name| std::fs::read_to_string(p.join(name)).unwrap());
    for turn in 0..times(300) {
        names.iter().zip(&files).for_each(|(name, text)| std::fs::write(p.join(name), text).unwrap());
        let bad = turn % names.len();
        std::fs::write(p.join(names[bad]), damage(&files[bad], &mut d, u64::MAX)).unwrap();
        show(p);
    }
    assert!(trades.all().iter().all(|t| t.state != State::Sold));
}
