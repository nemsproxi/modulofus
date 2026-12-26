use crate::hasard::Hasard;
use modulofus_core::catalog::Catalog;
use modulofus_core::prices::LOTS;
use modulofus_core::wire::{segment, Event, Flow, Segment, Stall, Talk, SALE_LASTS};

/// Aucun lot ne se vend plus cher dans Dofus.
const DEAREST: u64 = 100_000_000_000;
const IRON: u64 = 312;
/// Un équipement, pour les annonces avec jets.
const HAT: u64 = 2469;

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
fn float(field: u64, v: f32) -> Vec<u8> {
    [int(field << 3 | 5), v.to_le_bytes().to_vec()].concat()
}
fn envelope(name: &str, body: &[u8]) -> Vec<u8> {
    let any = [b(1, format!("type.ankama.com/{name}").as_bytes()), b(2, body)].concat();
    let frame = b(3, &[n(1, 7), b(2, &any)].concat());
    [int(frame.len() as u64), frame].concat()
}

/// Un exemplaire de chaque message compris, dans l'ordre d'une vraie visite à l'HDV. Faux : envoyé par Dofus.
fn visit() -> Vec<(bool, &'static str, Vec<u8>)> {
    let offer = |id, prices: &[u64]| b(2, &[n(1, id), l(2, prices), n(3, 39), n(5, IRON)].concat());
    let jet = |id: u64, value: u64| b(4, &[n(2, value), n(8, id)].concat());
    let stall = |id, price: u64, jets: Vec<u8>| b(2, &[n(1, id), l(2, &[price, 0, 0, 0]), n(3, 9), jets, n(5, HAT)].concat());
    let rules = [float(1, 2.0), l(3, &[262, 266]), l(9, &[1, 10, 100, 1000])].concat();
    let mine = |id, price, uid| b(2, &[n(1, 1_989_089), n(3, price), b(4, &[n(2, id), n(3, 10), n(4, uid)].concat())].concat());
    let held = |id, quantity, away: u64| {
        let split = [b(1, &[n(1, away), n(2, 2)].concat()), b(1, &[n(1, quantity - away), n(2, 1)].concat())].concat();
        b(1, &[n(1, 63), b(2, &[split, n(4, 70 + id), n(5, quantity), n(6, id)].concat())].concat())
    };
    let worn = |place: u64, uid: u64| b(1, &[n(1, place), b(2, &[b(2, &[n(2, 30), n(8, 118)].concat()), n(4, uid), n(5, 1), n(6, HAT)].concat())].concat());
    let rune = |id, q| b(1, &[n(1, q), n(2, id)].concat());
    let catalog = Catalog::embedded();
    let force = u64::from(catalog.named("Rune Fo").unwrap().id);
    let averages: Vec<u8> = catalog.items().take(520).flat_map(|i| b(1, &[n(1, u64::from(i.id)), n(3, 1000)].concat())).collect();
    vec![
        (true, "crcy", n(1, 90_000)),
        (true, "a", [worn(1, 1), worn(2, 2), worn(3, 3)].concat()),
        (true, "b", averages),
        (true, "c", [n(1, 39), offer(391, &[68, 386, 3454, 29_637]), offer(392, &[70, 380, 0, 0]), n(3, IRON)].concat()),
        (true, "d", [n(1, IRON), n(2, 24), b(3, &[n(1, 1), l(2, &[68, 386, 3454, 0])].concat())].concat()),
        (false, "e", [n(1, 391), n(2, 386), n(3, 10)].concat()),
        (true, "f", [n(1, 391), n(2, 1)].concat()),
        (true, "crcy", n(1, 89_614)),
        (true, "g", [l(1, &[68, 390, 3454, 29_637]), n(3, IRON), n(4, 391), n(5, 39)].concat()),
        (true, "h", [n(1, 9), stall(5, 900, jet(118, 30)), stall(6, 400, [jet(118, 25), jet(125, 40)].concat()), n(3, HAT)].concat()),
        (true, "i", [held(IRON, 1471, 1400), held(IRON, 2, 1), n(3, 900)].concat()),
        (true, "csoj", [b(1, &rules), mine(IRON, 500, 8), mine(IRON, 510, 9)].concat()),
        (true, "j", [n(1, SALE_LASTS as u64), n(3, 49_997), b(5, &[n(2, IRON), n(3, 1), n(4, 563)].concat())].concat()),
        (true, "k", b(1, &[n(3, 39_997), n(4, SALE_LASTS as u64), n(5, 1), n(6, 563), n(7, 563)].concat())),
        (false, "l", [n(1, 563), n(2, u64::MAX)].concat()),
        (true, "m", n(2, 563)),
        (true, "n", b(1, &[rune(force, 14), float(2, 0.5291), n(5, 1), float(7, 0.53)].concat())),
        (true, "o", [b(3, b"12000"), b(3, b"0"), b(3, b"312"), b(3, b"100"), n(4, 65)].concat()),
    ]
}

/// Ce qui serait cru par le reste de l'appli.
fn believable(event: &Event) -> Result<(), String> {
    let price = |p: u64| (1..=DEAREST).contains(&p);
    let lot = |q: u64| LOTS.iter().any(|l| u64::from(*l) == q);
    let ok = match event {
        Event::Offers { offers, .. } => offers.iter().all(|(l, p)| LOTS.contains(l) && p.is_none_or(price)),
        Event::Stalls { stalls, .. } => stalls.iter().all(|s: &Stall| price(s.price)),
        Event::Average { price: p, .. } => price(*p),
        Event::Averages(list) => list.iter().all(|(_, p)| price(*p)),
        Event::Bought { quantity, price: p, .. } | Event::Sold { quantity, price: p, .. } => lot(*quantity) && price(*p),
        Event::Listings { list, tax, .. } => *tax <= 2000 && list.iter().all(|l| lot(l.quantity) && price(l.price) && (0..=SALE_LASTS).contains(&l.left)),
        Event::Listed { new, .. } => lot(new.quantity) && price(new.price) && (0..=SALE_LASTS).contains(&new.left),
        Event::Repriced(list) => list.iter().all(|(_, p)| price(*p)),
        Event::Crushed(list) => list.iter().all(|b| (0.0..=100_000.0).contains(&b.coef)),
        Event::Stock { .. } | Event::Kamas(_) | Event::Held(_) | Event::Removed(_) | Event::Gear(_) | Event::Worn(_) => true,
    };
    ok.then_some(()).ok_or_else(|| format!("{event:?}"))
}

/// La conversation en morceaux de tailles quelconques, chaque sens avec ses propres numéros.
fn cut(h: &mut Hasard, messages: &[(bool, &str, Vec<u8>)]) -> Vec<Segment> {
    let mut next = [u32::MAX - h.sous(3000) as u32, h.tout() as u32];
    let one = |incoming: bool, start: bool, seq: u32, data: &[u8]| Segment { local: 50_000, incoming, start, seq, data: data.to_vec() };
    let mut out = vec![one(false, true, next[0], &[]), one(true, true, next[1], &[])];
    next = next.map(|s| s.wrapping_add(1));
    for (incoming, name, body) in messages {
        let bytes = envelope(name, body);
        let mut rest = &bytes[..];
        while !rest.is_empty() {
            let (part, after) = rest.split_at(h.entre(1, 1400).min(rest.len() as u64) as usize);
            let seq = &mut next[usize::from(*incoming)];
            out.push(one(*incoming, false, *seq, part));
            *seq = seq.wrapping_add(part.len() as u32);
            rest = after;
        }
    }
    out
}

fn hear(segments: &[Segment], catalog: &Catalog) -> Vec<Event> {
    let mut talk = Talk::default();
    segments.iter().flat_map(|s| talk.push(s, catalog)).collect()
}

#[test]
fn toute_la_visite_est_comprise() {
    let catalog = Catalog::embedded();
    let events = hear(&cut(&mut Hasard::new(1), &visit()), &catalog);
    let name = |e: &Event| format!("{e:?}").split(['(', ' ']).next().unwrap().to_string();
    let names: Vec<String> = events.iter().map(name).collect();
    let expected = [
        "Kamas", "Worn", "Averages", "Offers", "Average", "Bought", "Kamas", "Offers", "Offers", "Stalls", "Stock", "Gear", "Held", "Listings", "Listed", "Repriced", "Removed",
        "Crushed", "Sold",
    ];
    assert_eq!(names, expected);
    events.iter().for_each(|e| believable(e).unwrap());
}

/// Un sens après l'autre se mélange, se répète et se recoupe : le sens des messages reste le même.
#[test]
fn desordre_et_doublons_ne_changent_rien() {
    let catalog = Catalog::embedded();
    let messages: Vec<_> = visit().into_iter().filter(|m| m.0 && m.1 != "b").collect();
    for seed in 0..150 {
        let mut h = Hasard::new(seed);
        let clean = cut(&mut h, &messages);
        let expected = hear(&clean, &catalog);
        assert!(expected.len() > 8);
        let (start, data) = clean.split_at(2);
        let mut dirty: Vec<Segment> = Vec::new();
        for group in data.chunks(6) {
            let mut group = group.to_vec();
            for s in group.clone() {
                // Renvoyé tel quel, ou redécoupé autrement au même endroit.
                if h.une_fois_sur(3) {
                    let from = h.place(s.data.len());
                    let to = from + 1 + h.place(s.data.len() - from);
                    let from = if h.une_fois_sur(2) { 0 } else { from };
                    group.push(Segment { seq: s.seq.wrapping_add(from as u32), data: s.data[from..to].to_vec(), ..s });
                }
            }
            h.melange(&mut group);
            dirty.extend(group);
        }
        let got = hear(&[start, &dirty].concat(), &catalog);
        assert_eq!(got, expected, "graine {seed}");
    }
}

/// Un morceau perdu fait perdre des messages, jamais en inventer.
#[test]
fn un_morceau_perdu_n_invente_rien() {
    let catalog = Catalog::embedded();
    let messages: Vec<_> = visit().into_iter().filter(|m| m.1 != "b").collect();
    let mut recovered = 0;
    for seed in 0..200 {
        let mut h = Hasard::new(seed);
        let mut segments = cut(&mut h, &[&messages[..], &messages[..]].concat());
        let whole = hear(&segments, &catalog);
        let gone = 2 + h.place(segments.len() - 2);
        segments.remove(gone);
        let mut talk = Talk::default();
        let mut got = Vec::new();
        for (i, s) in segments.iter().enumerate() {
            got.extend(talk.push(s, &catalog));
            got.extend(talk.late(i as u64 * 300, &catalog));
        }
        got.iter().for_each(|e| believable(e).unwrap());
        // Ces messages s'appuient sur un autre, peut-être perdu : ils disent moins, ou ce qui était vrai juste avant.
        let alone = |e: &&Event| !matches!(e, Event::Offers { .. } | Event::Stalls { .. } | Event::Listed { .. } | Event::Crushed(_));
        for e in got.iter().filter(alone) {
            assert!(whole.contains(e), "graine {seed} : {e:?}");
        }
        recovered += usize::from(got.len() * 2 > whole.len());
    }
    assert!(recovered > 120, "l'écoute reprend : {recovered}");
}

/// Change un message sans se soucier de ce qu'il veut dire.
fn damage(h: &mut Hasard, bytes: &mut Vec<u8>) {
    for _ in 0..h.entre(1, 4) {
        if bytes.is_empty() {
            return;
        }
        let at = h.place(bytes.len());
        match h.sous(6) {
            0 => bytes[at] ^= 1 << h.sous(8),
            1 => bytes[at] = h.tout() as u8,
            2 => bytes.truncate(at),
            3 => {
                bytes.remove(at);
            }
            4 => {
                let extra = int(h.nombre());
                bytes.splice(at..at, extra);
            }
            _ => {
                let end = (at + h.place(40)).min(bytes.len());
                let again = bytes[at..end].to_vec();
                bytes.splice(at..at, again);
            }
        }
    }
}

#[test]
fn messages_abimes() {
    let catalog = Catalog::embedded();
    let messages: Vec<_> = visit().into_iter().filter(|m| m.1 != "b").collect();
    for seed in 0..12_000 {
        let mut h = Hasard::new(seed);
        let mut talk = Talk::default();
        let from = h.place(messages.len());
        for (incoming, name, body) in messages.iter().cycle().skip(from).take(5) {
            let mut body = body.clone();
            if !h.une_fois_sur(3) {
                damage(&mut h, &mut body);
            }
            for e in talk.read(*incoming, name, &body, &catalog) {
                believable(&e).unwrap_or_else(|e| panic!("graine {seed} : {e}"));
            }
        }
    }
}

/// Champs au hasard, aux numéros du jeu, avec des nombres énormes et de mauvais types.
fn any(h: &mut Hasard, depth: u32) -> Vec<u8> {
    let mut out = Vec::new();
    for _ in 0..h.sous(6) {
        let field = h.entre(1, 9);
        let number = |h: &mut Hasard| match h.sous(4) {
            0 => IRON,
            1 => u64::from(*h.parmi(&LOTS)),
            _ => h.nombre(),
        };
        out.extend(match h.sous(8) {
            0..=2 => n(field, number(h)),
            3 => l(field, &[number(h), number(h), number(h), number(h)]),
            4 => float(field, *h.parmi(&[0.0, 0.5, -1.0, f32::NAN, f32::INFINITY, f32::MAX])),
            5 => b(field, number(h).to_string().as_bytes()),
            _ if depth > 0 => b(field, &any(h, depth - 1)),
            _ => [int(field << 3 | 1), vec![255; 8]].concat(),
        });
    }
    out
}

#[test]
fn champs_inconnus_et_nombres_enormes() {
    let catalog = Catalog::embedded();
    let visit = visit();
    for seed in 0..15_000 {
        let mut h = Hasard::new(seed);
        let mut talk = Talk::default();
        // Des offres et des ventes sont déjà connues : il y a plus à casser.
        for (incoming, name, body) in [&visit[3], &visit[11]] {
            talk.read(*incoming, name, body, &catalog);
        }
        for _ in 0..4 {
            let body = any(&mut h, 3);
            let (incoming, name) = (!h.une_fois_sur(4), *h.parmi(&["crcy", "csoj", "x"]));
            for e in talk.read(incoming, name, &body, &catalog) {
                believable(&e).unwrap_or_else(|e| panic!("graine {seed} : {e}"));
            }
        }
    }
}

/// Mêmes messages, un seul nombre remplacé par un nombre énorme : la forme reste bonne, le prix non.
#[test]
fn nombre_enorme_dans_un_message_juste() {
    let catalog = Catalog::embedded();
    for huge in [DEAREST + 1, i64::MAX as u64, u64::MAX] {
        let offer = [n(1, 39), b(2, &[n(1, 5), l(2, &[huge, 386, 3454, 0]), n(3, 39), n(5, IRON)].concat()), n(3, IRON)].concat();
        let average = [n(1, IRON), n(2, huge), b(3, &[n(1, 1), l(2, &[68, 386, 3454, 0])].concat())].concat();
        let listed = [n(1, 9), n(3, huge), b(5, &[n(2, IRON), n(3, 1), n(4, 563)].concat())].concat();
        let change = b(1, &[n(3, huge), n(4, 9), n(5, 1), n(6, 563), n(7, 563)].concat());
        let sold = [b(3, huge.to_string().as_bytes()), b(3, b"0"), b(3, b"312"), b(3, b"100"), n(4, 65)].concat();
        for body in [offer, average, listed, change, sold] {
            assert_eq!(Talk::default().read(true, "x", &body, &catalog), [], "{huge}");
        }
        // Une quantité impossible ne fait pas déborder le compte du stock.
        let place = |q| b(1, &[n(1, q), n(2, 2)].concat());
        let slot = b(1, &[n(1, 63), b(2, &[place(huge), place(huge), place(huge), n(4, 7), n(5, huge), n(6, IRON)].concat())].concat());
        Talk::default().read(true, "x", &[slot.clone(), slot, n(3, 900)].concat(), &catalog);
    }
}

#[test]
fn paquets_quelconques() {
    let mut good = vec![0u8; 12];
    good.extend([0x08, 0x00, 0x45, 0, 0, 43, 0, 0, 0, 0, 64, 6, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]);
    good.extend([0x15, 0xB3, 0xDA, 0x1E, 0, 0, 0, 77, 0, 0, 0, 0, 0x50, 0x18, 0, 0, 0, 0, 0, 0, 9, 9, 9]);
    assert_eq!(segment(1, &good).unwrap().data, [9, 9, 9]);
    let mut understood = 0;
    for seed in 0..60_000 {
        let mut h = Hasard::new(seed);
        let mut packet = good.clone();
        damage(&mut h, &mut packet);
        let link = *h.parmi(&[1, 1, 12, 14, 101, 0, -1]);
        if let Some(s) = segment(link, &packet) {
            assert!(s.data.len() <= packet.len());
            understood += 1;
        }
    }
    assert!(understood > 5000, "{understood}");
}

/// Du bruit à la place de la conversation : rien ne plante et la mémoire reste bornée par ce qui est reçu.
#[test]
fn bruit_a_la_place_des_messages() {
    let catalog = Catalog::embedded();
    for seed in 0..300 {
        let mut h = Hasard::new(seed);
        let (mut flow, mut talk) = (Flow::default(), Talk::default());
        for i in 0..40 {
            let mut data: Vec<u8> = (0..h.sous(300)).map(|_| h.tout() as u8).collect();
            if h.une_fois_sur(3) {
                data = envelope("x", &any(&mut h, 2));
                damage(&mut h, &mut data);
            }
            let s = Segment { local: 1, incoming: true, start: h.une_fois_sur(30), seq: h.nombre() as u32, data };
            flow.push(&s);
            flow.late(i * 700);
            let events = [talk.push(&s, &catalog), talk.late(i * 700, &catalog)].concat();
            events.iter().for_each(|e| believable(e).unwrap());
        }
    }
}
