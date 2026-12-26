//! Écrit les vues réelles de l'atelier dans `ui/src/test/demo.json`, pour les tests et l'aperçu de l'interface.
//! `cargo run -p modulofus-core --example demo`

use modulofus_core::round::{Buying, Round, Selling};
use modulofus_core::trades::{read_sales, TradeChange, Trades};
use modulofus_core::{catalog::ItemId, workshop::{Change, Filter, GoalChange, Workshop}};
use serde_json::json;
use std::path::Path;

fn main() {
    let dir = std::env::temp_dir().join("modulofus-demo");
    let _ = std::fs::remove_dir_all(&dir);
    let mut w = Workshop::open(&dir).0;
    let id = |w: &Workshop, name: &str| -> ItemId { w.search(name, false).into_iter().find(|i| i.name == name).unwrap().id };
    let day = 86_400;
    let now = 1_798_200_000;
    let mut set = |name: &str, lot: u32, price: u64, at: i64| {
        let item = id(&w, name);
        w.set_price(item, lot, Some(price), at).unwrap();
        item
    };
    for (i, price) in [39_000, 40_500, 38_000, 44_000, 43_000, 41_500].into_iter().enumerate() {
        set("Anneau Ouroboulos", 1, price, now - (5 - i as i64) * day);
    }
    let scale = set("Écailles d'Ouroboulos", 1, 820, now);
    set("Boule de Boulépique", 1, 1450, now);
    set("Sable Fin", 1, 60, now - 3 * day);
    set("Sable Fin", 10, 500, now - 3 * day);
    set("Carapace du Mantiscore", 1, 2300, now);
    let sub = set("Substrat de Fascine", 1, 3900, now);
    let ring = set("Anneau Ouroboulos", 1, 41_500, now);
    for (item, _) in w.catalog.recipe(sub).unwrap().ingredients.clone() {
        w.set_price(item, 1, Some(90), now).unwrap();
    }
    let gelano = id(&w, "Gelano");
    w.follow(ring, true);
    w.follow(gelano, true);
    w.set_basket(ring, 2);
    w.set_stock(scale, 5);
    w.apply(Change::Goal(GoalChange { from: Some(80), to: Some(84), ..Default::default() }));
    let mut book = Trades::open(&dir).0;
    let hour = 3600;
    for (change, at) in [
        (TradeChange::Buy { item: scale, quantity: 10, price: 8200 }, now - 5 * hour),
        (TradeChange::List { item: ring, quantity: 1, price: 41_500 }, now - 3 * hour),
        (TradeChange::Sold(2), now - 2 * hour),
        (TradeChange::List { item: gelano, quantity: 1, price: 900_000 }, now - hour),
    ] {
        book.apply(change, 200, at).unwrap();
    }
    let names = json!({ scale.to_string(): "Écailles d'Ouroboulos", ring.to_string(): "Anneau Ouroboulos", gelano.to_string(): "Gelano" });
    let mut mill = modulofus_core::crush::Crusher::open(&dir);
    for (name, price) in [("Rune Fo", 95), ("Rune Vi", 14), ("Rune Cha", 88), ("Rune Po", 9200)] {
        let rune = id(&w, name);
        w.set_price(rune, 1, Some(price), now).unwrap();
    }
    let pa = id(&w, "Rune Pa Fo");
    w.set_price(pa, 1, Some(420), now).unwrap();
    mill.set_coef(ring, Some(212.5), now - 2 * hour).unwrap();
    let own = |uid, item, effects: &[(u32, u32)]| modulofus_core::crush::Own { uid, item, effects: effects.to_vec(), worn: false };
    mill.set_gear("Kiwi-Bleu", vec![own(1, ring, &[(125, 29), (118, 25), (117, 1)]), own(2, gelano, &[(111, 1), (128, 1)])]).unwrap();
    let mut market = modulofus_core::deals::Market::default();
    let stall = |price, force, vita| modulofus_core::wire::Stall { price, effects: vec![(118, force), (125, vita), (117, 1)] };
    market.set(0, ring, vec![stall(29_500, 25, 28), stall(41_500, 25, 27), stall(43_000, 24, 30), stall(47_000, 25, 30)], now - 60);
    {
        // Ses jets valent mieux que ceux des moins chers.
        let stalls = [stall(41_500, 5, 21), stall(42_000, 6, 22), stall(52_000, 25, 28), stall(53_500, 25, 29)];
        let board = modulofus_core::fair::Board::new(&mill, ring, &stalls, [], Some(42_000), now - 7200);
        mill.note(0, ring, &board, &|_| true, now).unwrap();
    }
    let iron = id(&w, "Fer");
    w.set_price(iron, 100, Some(3454), now).unwrap();
    w.set_price(iron, 10, Some(480), now).unwrap();
    let worn = |uid, item| modulofus_core::crush::Own { uid, item, effects: vec![(125, 29), (118, 25), (117, 1)], worn: true };
    mill.set_worn("Kiwi-Bleu", &[worn(11, ring), worn(12, gelano)], now - hour).unwrap();
    let sale = |uid, item, quantity, price, age: i64| {
        let mut one = Trades::open(&dir.join(format!("vente-{uid}"))).0;
        one.listed(&modulofus_core::wire::Listing { uid, item, quantity, price, left: modulofus_core::wire::SALE_LASTS }, "Kiwi-Bleu|1", 200, now - age).unwrap();
        one.all()[0].clone()
    };
    let waiting = [sale(1, iron, 100, 3700, 5 * hour), sale(2, ring, 1, 45_000, 9 * day), sale(3, scale, 1, 900, 26 * day)];
    // Le fer part en quelques heures, les écailles restent en vente.
    let mut past = Trades::open(&dir.join("passe")).0;
    for (uid, item, quantity, after) in [(1, iron, 100, 4 * hour), (2, iron, 100, 7 * hour), (3, iron, 100, 30 * hour), (4, scale, 10, 0), (5, scale, 10, 0), (6, scale, 10, 0), (7, scale, 10, 5 * day)] {
        let listed = now - 12 * day;
        past.listed(&modulofus_core::wire::Listing { uid, item, quantity, price: 900 + uid, left: modulofus_core::wire::SALE_LASTS }, "Kiwi-Bleu|1", 200, listed).unwrap();
        if after > 0 {
            past.sold("Kiwi-Bleu", item, quantity, 900 + uid, listed + after).unwrap();
        }
    }
    let demands = modulofus_core::demand::Demands::read(past.all(), now);
    let mut purse = modulofus_core::purse::Purse::open(&dir, now, 3600);
    for (name, kamas, at) in [("Kiwi-Bleu", 610_000, now - 2 * day), ("Prune", 900_000, now - 2 * day), ("Kiwi-Bleu", 1_020_000, now - day), ("Prune", 812_000, now - 3 * hour), ("Kiwi-Bleu", 1_234_567, now - hour), ("Mangue", 45_000, now - 120 * day)] {
        purse.record(name, kamas, at).unwrap();
    }
    // Un objet suivi vu bien sous son prix habituel, un autre sous le prix choisi. Dans un atelier à part.
    let mut other = Workshop::open(&dir.join("guet")).0;
    for (item, lot, usual, seen) in [(iron, 100, 3400, 2100), (ring, 1, 41_000, 29_500)] {
        other.follow(item, true);
        for d in (1..5).rev() {
            other.set_price(item, lot, Some(usual), now - d * day).unwrap();
        }
        other.set_price(item, lot, Some(seen), now - 300).unwrap();
    }
    other.apply(Change::Alert { item: ring, price: Some(30_000) });
    let mut watched = modulofus_core::watch::Watch::open(&dir).look(&other, &[], false, now);
    watched[0].shared = true;
    let mut purse_get = json!(purse.view(now, 3600));
    purse_get["run"] = json!(null);
    purse_get["sold"] = json!({});
    let mut out = json!({
        "market_deals": { "deals": market.deals(&w, &mill, &[], now), "splits": w.splits(now - 3600), "watched": market.len(now) },
        "craft_ideas": w.ideas(&Default::default(), |i| mill.worth(&w, i, now), &demands, now),
        "crush_owned": { "list": mill.owned(&w, &|_| true, now), "elsewhere": false },
        "crush_ranking": mill.ranking(&w, now),
        "crush_sheet": mill.sheet(&w, ring, now),
        "crush_runes": { "fusions": mill.fusions(&w), "unpriced": mill.unpriced(&w) },
        "screen_status": { "error": null, "trades": 3, "recent": [
            { "id": ring, "name": "Anneau Ouroboulos", "average": 42_000, "offers": [[1, 41_500]], "market": true, "at": now - 40 },
            { "id": scale, "name": "Écailles d'Ouroboulos", "average": 815, "offers": [[1, 820], [10, 7900], [100, 76_000], [1000, null]], "market": true, "at": now - 95 },
            { "id": sub, "name": "Substrat de Fascine", "average": 3900, "offers": [], "market": false, "at": now - 130 },
        ] },
        "net_status": { "phase": "listening", "error": null, "traffic": true, "kamas": { "Kiwi-Bleu": 1_234_567, "Prune": 812_000 }, "stock": 1207, "averages": 9679, "recent": [
            { "at": now - 20, "what": "bought", "name": "Sable Fin", "quantity": 10, "price": 490 },
            { "at": now - 70, "what": "listed", "name": "Anneau Ouroboulos", "quantity": 1, "price": 41_499 },
            { "at": now - 120, "what": "offers", "name": "Fer", "quantity": 1, "price": 68 },
        ] },
        "craft_demand": demands.item(iron),
        "craft_all": w.all_crafts(&Filter::default(), now),
        "craft_review": w.review(&[], now),
        "craft_read_list": w.read_list("2x Gelano\nÉcailles d'Ouroboulos\nPotion inconnue"),
        "trades_get": { "trades": book.all(), "summary": book.summary(None), "names": names },
        "trades_read": { "sales": read_sales("Banque : + 900 000 Kamas (vente : 1 Gelano).", &w.catalog, book.all()), "names": names },
        "now": now,
        "craft_prefs": w.prefs(),
        "craft_search": w.search("ouroboulos", true),
        "craft_sheet": w.sheet(ring, now),
        "incomplete": w.sheet(gelano, now),
        "resource": w.sheet(scale, now),
        "craft_history": w.history(ring),
        "craft_ranking": w.ranking(now),
        "craft_shopping": w.shopping(now),
        "round": { "kind": "buy", "who": null, "legs": Buying::start(&w, now).legs(&w, now) },
        "job_plan": w.job("2027-05-19", now),
        "craft_jobs": w.jobs(),
        "craft_costs": w.costs(&[(scale, 4), (gelano, 1), (sub, 2), (ring, 1), (scale, 9), (scale, 1), (scale, 2)], now),
        "desk_get": {
            "notes": "Rendez-vous guilde 21 h",
            "tasks": [
                { "id": 1, "text": "Almanax", "repeat": "daily", "doneOn": null },
                { "id": 2, "text": "Avis de recherche", "repeat": "weekly", "doneOn": null },
            ],
            "timers": [
                { "id": 3, "text": "Enclos", "seconds": 5400, "endsAt": 4_102_444_800i64, "rang": false },
                { "id": 4, "text": "Four", "seconds": 600, "endsAt": null, "rang": true },
            ],
            "favorites": ["PNJ|Casper Kolateur|-76|-46|"],
            "places": [{ "id": 7, "name": "Mon enclos", "x": -16, "y": 4 }],
            "sessions": [{ "startedAt": now - 9000, "endedAt": now - 5400, "before": 1_000_000, "after": 1_460_000, "text": "Donjons" }],
            "captures": { "Kiwi-Bleu": [2354, 2312] },
        },
    });
    out["watch_list"] = json!({ "signals": watched, "followed": 2 });
    out["watch_count"] = json!(2);
    out["search_details"] = json!([ring, scale, sub, gelano].iter().filter_map(|i| {
        let mut found = json!(w.found(*i, now)?);
        found["crush"] = json!(mill.gain(&w, *i, now));
        Some(found)
    }).collect::<Vec<_>>());
    out["purse_get"] = purse_get;
    // Parti la veille, revenu ce matin : trois lots de fer et un anneau ont quitté l'HDV, un autre est revenu.
    let (mut away, mut absent) = (modulofus_core::away::Away::open(&dir.join("absence")), Trades::open(&dir.join("absence")).0);
    for (who, lots, at, left) in [("Prune", vec![(1, iron, 100, 3400), (2, iron, 100, 3400), (3, iron, 100, 3400), (4, ring, 1, 41_500)], now - 9 * hour, 20 * day), ("Prune", vec![(5, scale, 10, 7900)], now - 9 * hour, 3 * hour), ("Kiwi-Bleu", vec![(6, sub, 1, 3900)], now - 9 * hour, 20 * day)] {
        away.heard(who, true, absent.all(), at);
        for (uid, item, quantity, price) in lots {
            absent.listed(&modulofus_core::wire::Listing { uid, item, quantity, price, left }, &format!("{who}|1"), 200, at).unwrap();
        }
    }
    for who in ["Prune", "Kiwi-Bleu"] {
        away.heard(who, true, absent.all(), now - 60);
        if who == "Kiwi-Bleu" {
            absent.sold(who, sub, 1, 3900, now - 60).unwrap();
        }
        absent.listings(&[], &format!("{who}|1"), 200, now - 60, false).unwrap();
        away.settled(who, Some(&format!("{who}|1")), absent.all(), now - 60);
    }
    out["away_get"] = json!({ "list": away.view(absent.all()), "names": { iron.to_string(): "Fer", ring.to_string(): "Anneau Ouroboulos", scale.to_string(): "Écailles d'Ouroboulos", sub.to_string(): "Substrat de Fascine" } });
    // Des écailles en stock qui ont monté, un ingrédient de l'anneau qui a baissé. Dans un atelier à part.
    let mut other = Workshop::open(&dir.join("mouvements")).0;
    let blade = id(&w, "Carapace du Mantiscore");
    for (item, lot, usual, seen) in [(scale, 10, 7900, 10_900), (blade, 1, 2300, 1600)] {
        for d in (1..5).rev() {
            other.set_price(item, lot, Some(usual), now - d * day).unwrap();
        }
        other.set_price(item, lot, Some(seen), now - 300).unwrap();
    }
    other.set_stock(scale, 45);
    other.set_basket(ring, 2);
    let spare = |item| if item == scale { 45 } else { 0 };
    out["price_moves"] = json!(modulofus_core::moves::Moves::open(&dir).look(&other, &[], spare, false, now));
    out["sales_review"] = json!(modulofus_core::relist::review(&w, &waiting, 70, now));
    // À la fin : ces ajouts ne changent pas les autres vues.
    let place = |name: &str, bank, count| modulofus_core::stock::Place { name: name.into(), bank, count };
    let (sand, blade) = (id(&w, "Sable Fin"), id(&w, "Carapace du Mantiscore"));
    for (item, count) in [(iron, 240), (scale, 45), (sand, 30), (sub, 6), (blade, 15), (ring, 2)] {
        w.set_stock(item, count);
    }
    let places = |item| if item == iron { vec![place("Kiwi-Bleu", true, 200), place("Prune", false, 40)] } else { vec![place("Kiwi-Bleu", false, w.prefs().stock[&item])] };
    out["gear_worth"] = json!(modulofus_core::fair::sorted(mill.valued(0, &|_| true, now).into_iter().filter(|(item, _)| *item == ring).map(|(_, fair)| fair).collect()));
    out["stock_advice"] = json!(modulofus_core::stash::stash(&w, &mill, &Default::default(), places, &|_| true, &demands, now));
    out["craft_batch"] = {
        let mut other = Workshop::open(&dir.join("fournee")).0;
        for (item, count) in [ring, sub].iter().flat_map(|i| w.catalog.recipe(*i).unwrap().ingredients.clone()) {
            other.exact(item, &[(1, Some(1200_u64.div_ceil(count)))].into(), None, now - 60).unwrap();
        }
        other.exact(ring, &[(1, Some(41_500))].into(), None, now - 60).unwrap();
        other.exact(sub, &[(1, Some(3900)), (10, Some(37_000))].into(), None, now - 60).unwrap();
        json!(modulofus_core::batch::batch(&other, &[], &demands, None, None, now))
    };
    let held = |item| if item == scale { vec![place("Prune", true, 40), place("Kiwi-Bleu", false, 5)] } else { vec![place("Kiwi-Bleu", false, w.prefs().stock.get(&item).copied().unwrap_or(0))] };
    out["craft_gather"] = json!(modulofus_core::gather::gather(&w, held, &|_| true, now));
    // Une ligne par source : ventes à reprendre et dépassées, prix haut, craft tout prêt, offrande. Dans un atelier à part.
    let mut other = Workshop::open(&dir.join("a-faire")).0;
    let copper = id(&w, "Cuivre");
    for d in (0..5).rev() {
        other.set_price(copper, 100, Some(if d > 0 { 3000 } else { 4300 }), now - d * day).unwrap();
    }
    for (item, lot, price, average) in [(iron, 100, 3454, 36), (blade, 1, 2300, 2400), (ring, 1, 41_500, 42_000), (sand, 10, 500, 55)] {
        other.exact(item, &[(lot, Some(price))].into(), Some(average), now - 60).unwrap();
    }
    for (item, count) in w.catalog.recipe(ring).unwrap().ingredients.clone() {
        if item != blade {
            other.exact(item, &[(1, Some(900))].into(), None, now - 60).unwrap();
        }
        // Le sable sert aussi à l'offrande.
        other.set_stock(item, count * 2 + if item == sand { 80 } else { 0 });
    }
    other.set_stock(copper, 600);
    // Assez pour l'offrande et pour les anneaux.
    other.set_stock(sand, other.prefs().stock[&sand] + 80);
    let waiting = [sale(7, blade, 1, 2600, 5 * hour), sale(8, iron, 100, 3900, 5 * hour), sale(9, iron, 100, 3900, 5 * hour), sale(10, scale, 100, 81_000, 27 * day)];
    let spare = |item| if item == copper { 600 } else { 0 };
    let moves = modulofus_core::moves::Moves::open(&dir.join("a-faire")).look(&other, &[], spare, false, now);
    let ideas = other.ideas(&modulofus_core::workshop::IdeaFilter { ready: true, ..Default::default() }, |_| None, &demands, now);
    let review = modulofus_core::relist::whole(&other, &waiting, 70, now).lines;
    let offering = Some(modulofus_core::todo::Offering { item: sand, quantity: 40, reward: 9990, heads: 2 });
    out["todo_get"] = json!(modulofus_core::todo::rank(&other, &modulofus_core::todo::Sources { review: &review, trades: &waiting, moves: &moves, ideas: &ideas, signals: &[], offering, jets: &[] }, now));
    let mut fortune = modulofus_core::fortune::Fortune::open(&dir).0;
    let today = modulofus_core::fortune::day(now, 3600);
    let part = |kamas, bag, sale| modulofus_core::fortune::Point { kamas: Some(kamas), bag: Some(bag), bank: Some(4_200_000), sale: Some(sale), ..Default::default() };
    for (back, bag, sale) in [(16, 1_400_000, 300_000), (15, 1_650_000, 250_000), (14, 1_500_000, 700_000), (13, 2_100_000, 500_000), (9, 2_400_000, 900_000), (8, 2_200_000, 1_400_000), (7, 2_900_000, 1_100_000), (6, 2_700_000, 1_300_000), (4, 3_300_000, 1_000_000), (3, 3_100_000, 1_600_000), (2, 3_600_000, 1_500_000), (1, 3_900_000, 1_800_000)] {
        fortune.record(today - back, &[("Kiwi-Bleu".to_string(), part(1_900_000, bag, sale))].into()).unwrap();
    }
    out["fortune_get"] = json!(fortune.view(&[("Kiwi-Bleu".to_string(), modulofus_core::fortune::Point { unsure: 500_000, ..part(1_546_567, 4_100_000, 1_900_000) })].into(), &[], |_| true, now, 3600));
    let ask = |n: i64, name: &str, at, amount| modulofus_core::vault::Ask { n, name: name.into(), at, amount };
    out["fortune_get"]["asks"] = json!([ask(2, "Prune", now - 2 * hour, 400_000), ask(1, "Kiwi-Bleu", now - day, 100_000)]);
    let rows = modulofus_core::stash::sales(&w, &mill, &Default::default(), "Prune", &w.prefs().stock.iter().map(|(i, n)| (*i, *n)).collect(), &|_| true, &demands, now);
    out["round_sale"] = json!({ "kind": "sell", "who": "Prune", "legs": Round::Sell(Selling::start("Prune", rows, None, &w)).legs(&w, now) });
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/src/test/demo.json");
    std::fs::write(target, serde_json::to_string_pretty(&out).unwrap()).unwrap();
}
