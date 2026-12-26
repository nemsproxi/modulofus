use crate::hasard::Hasard;
use modulofus_core::cost::buy;
use modulofus_core::prices::{Journal, Offer, Reading, Source, AVERAGE, ELSEWHERE, LOTS};
use modulofus_core::sell::{advise, decide, Advice, Key, Sheet, Verdict};
use modulofus_core::shared::Shared;
use modulofus_core::trades::{State, TradeChange, Trades};
use modulofus_core::wire::{Listing, SALE_LASTS};
use modulofus_core::workshop::{Change, Decision, Prefs, Workshop};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Un marché crédible autour d'un prix moyen, avec des trous et des prix pièges.
fn market(h: &mut Hasard) -> Sheet {
    let average = prix(h);
    let offers = LOTS.map(|lot| {
        let fair = average * u64::from(lot);
        let price = match h.sous(8) {
            0 => None,
            1 => Some(1),
            2 => Some(average),
            3 => Some(fair * 40),
            _ => Some((fair * h.entre(50, 150) / 100).max(1)),
        };
        (lot, price)
    });
    Sheet { offers: offers.into(), average: (!h.une_fois_sur(10)).then_some(average) }
}
/// D'une céréale à un dofus.
fn prix(h: &mut Hasard) -> u64 {
    let high = *h.parmi(&[3, 500, 2_000_000]);
    h.entre(1, high)
}

/// Ses ventes : quelques-unes tout juste au prix le plus bas, d'autres non, d'autres objets et d'autres tailles.
fn listings(h: &mut Hasard, sheet: &Sheet) -> Vec<Key> {
    let mut own = Vec::new();
    for _ in 0..h.sous(5) {
        let lot = *h.parmi(&LOTS);
        let from = *h.parmi(&LOTS);
        let price = sheet.offers[&from].unwrap_or(7) + h.sous(2);
        own.push(Key { item: h.entre(1, 2) as u32, lot, price });
    }
    own
}

#[test]
fn prix_copie() {
    let mut put = 0;
    for seed in 0..60_000 {
        let mut h = Hasard::new(seed);
        let sheet = market(&mut h);
        let own = listings(&mut h, &sheet);
        let (lot, floor) = (*h.parmi(&LOTS), h.entre(30, 100));
        let advice = advise(1, lot, &sheet, &own, floor);
        // Les autres tailles de lot n'y changent rien, sauf quand le prix moyen manque.
        let mut other = sheet.clone();
        other.offers.iter_mut().filter(|(l, _)| **l != lot).for_each(|(_, p)| *p = Some(h.entre(1, 9_999_999)));
        assert!(sheet.average.is_none() || advise(1, lot, &other, &own, floor) == advice, "graine {seed}");
        // Ni ses ventes d'un autre objet ou d'une autre taille.
        let same: Vec<Key> = own.iter().filter(|k| (k.item, k.lot) == (1, lot)).copied().collect();
        assert_eq!(advise(1, lot, &sheet, &same, floor), advice, "graine {seed}");
        let Some(lowest) = sheet.offers[&lot] else {
            assert!(matches!(advice, Advice::NoOffer | Advice::Alone(_)), "{advice:?}");
            continue;
        };
        let Some(average) = sheet.average else {
            assert!(matches!(advice, Advice::Blind(_) | Advice::Unchecked(_) | Advice::TooLow(_) | Advice::TooHigh(_) | Advice::High(_)), "{advice:?}");
            continue;
        };
        let mine = same.iter().any(|k| k.price == lowest);
        let target = if mine { lowest } else { (lowest - 1).max(1) };
        let enough = u128::from(target) * 100 >= u128::from(average) * u128::from(lot) * u128::from(floor);
        let dream = u128::from(target) > u128::from(average) * u128::from(lot) * 5;
        let trap = u128::from(target) * 100 < u128::from(average) * u128::from(lot) * u128::from(floor.min(33));
        let expected = if trap { Advice::TooLow(target) } else if !enough { Advice::Low(target) } else if dream && target > 10_000 { Advice::TooHigh(target) } else if dream { Advice::High(target) } else { Advice::Put(target) };
        assert_eq!(advice, expected, "graine {seed}");
        put += usize::from(expected == Advice::Put(target));
    }
    assert!(put > 15_000, "{put}");
}

#[test]
fn prix_d_une_vente_deja_en_place() {
    let mut changed = 0;
    for seed in 0..60_000 {
        let mut h = Hasard::new(seed);
        let sheet = market(&mut h);
        let (lot, floor) = (*h.parmi(&LOTS), h.entre(30, 100));
        let price = sheet.offers[&lot].map_or(50, |p| p + h.sous(p / 2 + 2));
        let key = Key { item: 1, lot, price };
        let own = [listings(&mut h, &sheet), vec![key]].concat();
        if let Verdict::Change(target) = decide(key, &sheet, &own, floor) {
            let average = sheet.average.expect("jamais sans prix moyen");
            let lowest = sheet.offers[&lot].unwrap();
            assert!(target < price && (target == lowest || target + 1 == lowest), "graine {seed}");
            assert!(target * 100 >= average * u64::from(lot) * floor && target * 100 >= price * 70, "graine {seed}");
            assert!(own.iter().filter(|k| (k.item, k.lot, k.price) == (1, lot, lowest)).all(|k| target == k.price), "graine {seed} : sous soi-même");
            changed += 1;
        }
    }
    assert!(changed > 5000, "{changed}");
}

/// Aucune façon de composer la quantité avec ces lots n'est moins chère.
#[test]
fn achat_le_moins_cher() {
    for seed in 0..500 {
        let mut h = Hasard::new(seed);
        let offers: Vec<Offer> = LOTS.into_iter().map(|lot| Offer { lot, price: h.entre(1, 200 * u64::from(lot)), at: 0, shared: false }).collect();
        let offers: Vec<Offer> = offers.into_iter().filter(|_| !h.une_fois_sur(4)).collect();
        let need = h.entre(1, 2400) as usize;
        let mut best = vec![0u64; need + 1];
        for n in 1..=need {
            best[n] = offers.iter().map(|o| best[n.saturating_sub(o.lot as usize)] + o.price).min().unwrap_or(0);
        }
        let Some(p) = buy(&offers, need as u64) else {
            assert!(offers.is_empty());
            continue;
        };
        assert_eq!(p.total, best[need], "graine {seed}");
        let price = |lot| offers.iter().find(|o| o.lot == lot).unwrap().price;
        assert_eq!(p.total, p.lots.iter().map(|(lot, n)| price(*lot) * n).sum::<u64>(), "graine {seed}");
        assert_eq!(p.quantity, p.lots.iter().map(|(lot, n)| u64::from(*lot) * n).sum::<u64>());
        assert!(p.quantity >= need as u64);
    }
}

/// Ce que le jeu prend et ce qui reste font toujours le prix de vente, au kama près.
#[test]
fn taxe_arrondie_pareil_partout() {
    let dir = tempfile::tempdir().unwrap();
    for seed in 0..200 {
        let mut h = Hasard::new(seed);
        let (tax, price) = (h.sous(1500), prix(&mut h));
        let mut book = Trades::open(&dir.path().join(seed.to_string())).0;
        book.apply(TradeChange::List { item: 1, quantity: 1, price }, tax, 0).unwrap();
        let fees = book.all()[0].fees;
        assert_eq!(Prefs { tax, ..Prefs::default() }.after_tax(price) + fees, price, "{price} à {tax}");
        // Le même lot annoncé par le jeu paie la même taxe.
        book.listed(&Listing { uid: 5, item: 2, quantity: 1, price, left: SALE_LASTS }, "", tax, 0).unwrap();
        assert_eq!(book.all()[1].fees, fees);
        assert!(fees > 0 || tax == 0, "le jeu arrondit au-dessus");
    }
}

#[test]
fn cout_et_benefice_coherents() {
    let dir = tempfile::tempdir().unwrap();
    let mut shop = Workshop::open(dir.path()).0;
    let id = |s: &Workshop, name: &str| s.catalog.named(name).unwrap().id;
    let (ring, sub) = (id(&shop, "Anneau Ouroboulos"), id(&shop, "Substrat de Fascine"));
    let ingredients: Vec<u32> = [ring, sub].iter().flat_map(|i| shop.catalog.recipe(*i).unwrap().ingredients.clone()).map(|(i, _)| i).chain([ring]).collect();
    let (mut crafts, mut buys) = (0, 0);
    for seed in 0..250 {
        let mut h = Hasard::new(seed);
        let now = 1000 + seed as i64;
        for _ in 0..12 {
            let item = *h.parmi(&ingredients);
            let lot = *h.parmi(&[AVERAGE, 1, 1, 1, 10, 100]);
            let high = if item == ring { 300_000 } else { 9000 };
            shop.set_price(item, lot, Some(h.entre(1, high) * u64::from(lot.max(1))), now).unwrap();
        }
        shop.apply(Change::Tax(h.sous(1000)));
        let makes = h.entre(1, 3);
        shop.apply(Change::Makes { item: ring, count: makes });
        let sheet = shop.sheet(ring, now).unwrap();
        let sum: u64 = sheet.ingredients.iter().map(|l| l.cost.total).sum();
        assert_eq!(sheet.craft.total, sum.div_ceil(makes), "graine {seed}");
        for line in &sheet.ingredients {
            // Jamais plus cher que de simplement acheter.
            let bought = shop.costs(&[(line.item.id, line.quantity)], now)[0].clone().unwrap();
            assert_eq!(bought.total, line.cost.total);
            assert!(line.cost.missing > 0 || line.cost.total > 0);
        }
        if let (0, Some(price)) = (sheet.craft.missing, sheet.price) {
            let (cost, sale) = (sheet.craft.total as i64, shop.prefs().after_tax(price.price) as i64);
            assert_eq!((sheet.profit, sheet.saving), (Some(sale - cost), Some(price.price as i64 - cost)), "graine {seed}");
            assert_eq!(sheet.decision == Decision::Craft, cost < price.price as i64);
            crafts += usize::from(sheet.decision == Decision::Craft);
            buys += usize::from(sheet.decision == Decision::Buy);
        } else {
            assert_eq!(sheet.profit, None, "pas de bénéfice annoncé sans tous les prix");
        }
        // La liste de courses d'un seul craft coûte ce que dit la fiche, ou moins : les quantités y sont réunies.
        shop.apply(Change::ClearBasket);
        shop.set_basket(ring, makes);
        let list = shop.shopping(now);
        assert_eq!(list.total, list.buy.iter().map(|l| l.cost.total).sum::<u64>());
        assert!(list.missing > 0 || sheet.craft.missing > 0 || list.total <= sum, "graine {seed} : {} pour {sum}", list.total);
    }
    assert!(crafts > 20 && buys > 20, "{crafts} {buys}");
}

/// Des semaines d'achats et de ventes au hasard : les comptes tombent juste à chaque pas.
#[test]
fn journal_des_ventes_toujours_juste() {
    for seed in 0..18 {
        let mut h = Hasard::new(seed);
        let dir = tempfile::tempdir().unwrap();
        let mut book = Trades::open(dir.path()).0;
        let mut listed: BTreeMap<u32, u64> = BTreeMap::new();
        for step in 0..60 {
            let (item, now) = (h.entre(1, 3) as u32, 1000 + step);
            let quantity = *h.parmi(&[1u64, 10, 100]);
            let price = h.entre(1, 5000);
            let any = |h: &mut Hasard, b: &Trades| if b.all().is_empty() { 0 } else { h.parmi(b.all()).id };
            let id = any(&mut h, &book);
            let before = (book.summary(None), book.all().to_vec());
            let done = match h.sous(7) {
                0 => book.apply(TradeChange::Buy { item, quantity, price }, 200, now),
                1 | 2 => book.apply(TradeChange::List { item, quantity, price }, 200, now).map(|()| *listed.entry(item).or_default() += quantity),
                3 => book.apply(TradeChange::Sold(id), 200, now),
                4 => book.apply(TradeChange::Reprice { id, price, fee: h.sous(50) }, 200, now),
                5 => book.apply(TradeChange::Withdraw(id), 200, now),
                _ => {
                    let sale = modulofus_core::trades::Sale { item, quantity, price, line: String::new(), bought: false };
                    let open: u64 = before.1.iter().filter(|t| t.item == item && t.state == State::Listed && t.quantity >= quantity).count() as u64;
                    book.apply(TradeChange::Sales(vec![sale]), 200, now).map(|()| if open == 0 { *listed.entry(item).or_default() += quantity })
                }
            };
            if done.is_err() {
                assert_eq!(book.all(), before.1, "graine {seed} : un refus ne change rien");
            }
            let s = book.summary(None);
            assert_eq!(s.balance, s.sold as i64 - s.bought as i64 - s.fees as i64);
            assert_eq!(s.balance, s.items.iter().map(|i| i.balance).sum::<i64>(), "graine {seed}");
            assert!(s.fees >= before.0.fees && s.sold >= before.0.sold && s.bought >= before.0.bought, "graine {seed} : rien ne s'efface");
            let ids: HashSet<u32> = book.all().iter().map(|t| t.id).collect();
            assert_eq!(ids.len(), book.all().len(), "graine {seed} : numéros uniques");
            for (item, count) in &listed {
                let there: u64 = book.all().iter().filter(|t| t.item == *item && t.state != State::Bought).map(|t| t.quantity).sum();
                assert_eq!(there, *count, "graine {seed} : aucun exemplaire ne se perd ni ne se crée");
            }
        }
        assert_eq!(Trades::open(dir.path()).0.all(), book.all());
    }
}

/// Le prix montré pour un serveur vient de ce serveur, ou d'un relevé sans serveur. Jamais d'ailleurs.
#[test]
fn serveurs_jamais_melanges() {
    const WORLDS: [u16; 4] = [0, 295, 352, ELSEWHERE];
    for seed in 0..60 {
        let mut h = Hasard::new(seed);
        let dir = tempfile::tempdir().unwrap();
        let mut journal = Journal::open(&dir.path().join("prix.jsonl")).unwrap();
        // Le prix dit d'où il vient : milliers, le serveur ; reste, le numéro du relevé.
        let mark = |w: u16, n: u64| (WORLDS.iter().position(|o| *o == w).unwrap() as u64 + 1) * 1000 + n;
        let mut all = Vec::new();
        for n in 0..60 {
            let world = *h.parmi(&WORLDS);
            let r = Reading { item: h.sous(3) as u32, lot: *h.parmi(&LOTS), price: Some(mark(world, n)), at: n as i64, source: *h.parmi(&[Source::Network, Source::Screen, Source::Manual]), world };
            journal.record(r).unwrap();
            all.push(r);
            if h.une_fois_sur(5) {
                journal.set_world(*h.parmi(&WORLDS[..3]));
            }
            if h.une_fois_sur(6) {
                let world = *h.parmi(&WORLDS);
                journal.set_averages(HashMap::from([(1, mark(world, n))]), n as i64, world).unwrap();
            }
        }
        for shown in [295, 352] {
            journal.set_world(shown);
            let allowed = [mark(0, 0) / 1000, mark(shown, 0) / 1000];
            for item in 0..3 {
                for lot in LOTS {
                    let expected = all.iter().rev().find(|r| (r.item, r.lot) == (item, lot) && [0, shown].contains(&r.world)).and_then(|r| r.price);
                    let got = journal.offers(item).iter().find(|o| o.lot == lot).map(|o| o.price);
                    assert_eq!(got, expected, "graine {seed}");
                }
                assert!(journal.average(item).is_none_or(|a| allowed.contains(&(a.price / 1000))), "graine {seed}");
            }
            assert_eq!(journal.all().len(), all.len(), "graine {seed} : rien ne se perd en changeant de serveur");
        }
        // Rien de tapé à la main, d'un autre serveur ou d'un personnage sans serveur ne part chez les autres.
        let mut shared = Shared::open(dir.path());
        shared.set_home("Kiwi-Bleu", 295, -1).unwrap();
        shared.set_on(true, -1).unwrap();
        for (item, lot, price, at) in shared.to_send(295, &all, 60) {
            let r = all.iter().find(|r| (r.item, r.lot, r.price, r.at) == (item, lot, Some(price), at)).unwrap();
            assert!(r.world == 295 && r.source != Source::Manual, "graine {seed}");
        }
        assert!(shared.to_send(352, &all, 60).is_empty());
    }
}

/// Ce que le serveur de partage envoie, vrai ou non, ne remplace jamais un relevé récent et n'entre jamais dans le journal.
#[test]
fn prix_partages_quelconques() {
    const NOW: i64 = 1_800_000_000;
    let dir = tempfile::tempdir().unwrap();
    for seed in 0..150 {
        let mut h = Hasard::new(seed);
        let folder = dir.path().join(seed.to_string());
        let mut journal = Journal::open(&folder.join("prix.jsonl")).unwrap();
        journal.set_world(295);
        journal.record(Reading { item: 1, lot: 1, price: Some(100), at: NOW - 60, source: Source::Network, world: 295 }).unwrap();
        journal.set_averages(HashMap::from([(1, 100), (2, 100)]), NOW - 60, 295).unwrap();
        let mut shared = Shared::open(&folder);
        shared.set_home("Prune", 295, NOW).unwrap();
        shared.set_on(true, NOW).unwrap();
        let any = |h: &mut Hasard| {
            let at = *h.parmi(&[NOW, NOW - 100, NOW + 200, NOW + 9000, NOW - 90_000, 0, i64::MIN, i64::MAX]);
            let price = if h.une_fois_sur(2) { h.entre(1, 100_000) } else { h.nombre() };
            (h.sous(4) as u32, *h.parmi(&[0, 1, 5, 10, 100, 1000, u32::MAX]), price, at, h.parmi(&["a", "b", ""]).to_string())
        };
        for _ in 0..3 {
            let list = (0..20).map(|_| any(&mut h)).collect();
            shared.receive(295, h.nombre() as i64, list, NOW).unwrap();
        }
        journal.set_shared(shared.offers(NOW));
        assert_eq!(journal.offers(1).iter().find(|o| o.lot == 1).map(|o| (o.price, o.shared)), Some((100, false)), "graine {seed}");
        for o in [1, 2, 3].iter().flat_map(|i| journal.offers(*i)) {
            assert!(LOTS.contains(&o.lot) && o.price > 0 && o.at <= NOW, "{o:?}");
            assert!(o.price <= 100_000_000_000 && (!o.shared || o.at > NOW - 86_400), "graine {seed} : {o:?}");
        }
        for o in journal.offers(2) {
            let fair = 100 * u64::from(o.lot);
            assert!((fair / 5..=fair * 5).contains(&o.price), "graine {seed} : {o:?}");
        }
        assert_eq!(journal.all().len(), 1);
        shared.summary();
        assert!(Shared::open(&folder).warning.is_none(), "graine {seed} : relu sans souci");
    }
}
