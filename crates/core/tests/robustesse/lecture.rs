use crate::hasard::Hasard;
use modulofus_core::catalog::Catalog;
use modulofus_core::prices::LOTS;
use modulofus_core::screen::{self, Line, Pinned, Word};
use modulofus_core::sell;

/// Texte, x, y, largeur, hauteur.
type Raw = (String, f32, f32, f32, f32);

fn screen(name: &str) -> Vec<Line> {
    let path = format!("{}/tests/ecrans/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let raw: Vec<Vec<Raw>> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    raw.into_iter().map(|l| l.into_iter().map(|(text, x, y, w, h)| Word { text, x, y, w, h }).collect()).collect()
}
const SCREENS: [&str; 10] = [
    "hdv-equipement", "hdv-liste-equipements", "hdv-liste", "hdv-ressource", "hdv-vente-grand", "hdv-vente", "infobulle-epinglee", "infobulle-hdv", "infobulle-inventaire", "recette-ingredient",
];

/// Signes que la lecture confond.
const ALIKE: [(char, char); 16] = [
    ('0', 'O'), ('0', 'o'), ('1', 'l'), ('1', 'I'), ('1', '|'), ('5', 'S'), ('6', 'e'), ('8', 'B'), ('2', 'Z'), ('9', 'g'), ('4', 'A'), ('7', '?'), ('m', 'n'), ('e', 'c'), ('u', 'v'), ('i', 'l'),
];

/// Un mot sur `rate` change : lettres confondues, coupé en deux, collé au suivant, perdu, ou bougé d'un rien.
fn blur(h: &mut Hasard, lines: &[Line], rate: u64) -> Vec<Line> {
    let mut out = Vec::new();
    for line in lines {
        let mut new: Line = Vec::new();
        for word in line {
            let mut w = word.clone();
            if !h.une_fois_sur(rate) {
                new.push(w);
                continue;
            }
            let count = w.text.chars().count();
            match h.sous(5) {
                0 => {
                    let at = h.place(count);
                    let swap = |c: char| ALIKE.iter().find_map(|(a, b)| if c == *a { Some(*b) } else if c == *b { Some(*a) } else { None }).unwrap_or(c);
                    w.text = w.text.chars().enumerate().map(|(i, c)| if i == at { swap(c) } else { c }).collect();
                    new.push(w);
                }
                1 if count > 1 => {
                    let at = 1 + h.place(count - 1);
                    let (a, b): (String, String) = (w.text.chars().take(at).collect(), w.text.chars().skip(at).collect());
                    let left = w.w * at as f32 / count as f32;
                    new.push(Word { text: a, w: left, ..w.clone() });
                    new.push(Word { text: b, x: w.x + left, w: w.w - left, ..w });
                }
                2 if !new.is_empty() => {
                    let last = new.last_mut().unwrap();
                    last.text.push_str(&w.text);
                    last.w = w.x + w.w - last.x;
                }
                3 => {}
                _ => {
                    (w.x, w.y) = (w.x + h.sous(5) as f32 - 2.0, w.y + h.sous(5) as f32 - 2.0);
                    new.push(w);
                }
            }
        }
        if !new.is_empty() {
            out.push(new);
        }
    }
    out
}

/// Du texte sans aucun sens, avec des lettres dont la taille change en minuscules.
fn babble(h: &mut Hasard) -> Vec<Line> {
    const PARTS: [&str; 34] = [
        "Niv.", "NIV.", "niveau", "80", "1", "l", "000", "100", "1 000", "Lot", "Prix", "du", "lot", "moyen", "Quantité", "Nom", "Niveau", "ACHETER", "Aucune", "offre", "Vente", "Modifier", "RETIRER",
        "Fer", "Sable", "Fin", "[21:04]", "kamas)", "(vente", "+", "İ", "ẞK", "99999999999999999999999", "é|",
    ];
    let edge = [0.0, -1.0, f32::MAX, f32::MIN_POSITIVE, 1e9];
    let size = |h: &mut Hasard, n: u64| if h.une_fois_sur(40) { *h.parmi(&edge) } else { h.sous(n) as f32 };
    let line = |h: &mut Hasard| (0..h.sous(6)).map(|_| Word { text: h.parmi(&PARTS).to_string(), x: size(h, 300), y: size(h, 300), w: size(h, 80), h: size(h, 20) }).collect();
    (0..h.sous(14)).map(|_| line(h)).collect()
}

fn everything(lines: &[Line], catalog: &Catalog) {
    let seen = screen::read(lines, catalog);
    for s in &seen {
        assert!(s.average != Some(0) && s.offers.iter().all(|(l, p)| LOTS.contains(l) && *p != Some(0)), "{s:?}");
    }
    let _ = (screen::market_area(lines), screen::list_area(lines), sell::area(lines), sell::chosen_area(lines));
    for (text, _) in screen::chat_areas(lines) {
        screen::read_chat(&text, catalog);
    }
    screen::pointed(&seen, 5.0, 5.0);
    Pinned::default().moving(seen.clone(), (5.0, 5.0));
    screen::agree(&seen, &seen);
    if let Some(c) = sell::chosen(lines, catalog) {
        assert!(c.lot.is_none_or(|l| LOTS.contains(&l)));
    }
    if let Some(tab) = sell::read(lines, catalog) {
        assert!(tab.rows.iter().all(|r| r.price > 0 && r.lot.is_none_or(|l| LOTS.contains(&l))));
        sell::agree(tab.clone(), &tab);
    }
}

#[test]
fn aucun_ecran_ne_plante() {
    let catalog = Catalog::embedded();
    let screens = SCREENS.map(screen);
    for seed in 0..200 {
        let mut h = Hasard::new(seed);
        everything(&babble(&mut h), &catalog);
        if h.une_fois_sur(4) {
            let base = h.parmi(&screens).clone();
            let rate = h.entre(1, 8);
            everything(&blur(&mut h, &base, rate), &catalog);
        }
    }
}

/// Les deux lectures d'une même fiche, abîmées chacune à sa façon. Ce qui reste d'accord est juste.
#[test]
fn fiche_abimee_absente_plutot_que_fausse() {
    let catalog = Catalog::embedded();
    let base = screen("hdv-ressource");
    let truth = screen::read(&base, &catalog)[0].clone();
    let mut useful = 0;
    for seed in 0..900 {
        let mut h = Hasard::new(seed);
        let [a, b] = [0, 1].map(|_| screen::read(&blur(&mut h, &base, 8), &catalog));
        for s in screen::agree(&a, &b) {
            assert_eq!(s.item, truth.item, "graine {seed}");
            assert!(s.offers.iter().all(|(lot, price)| truth.offers.get(lot) == Some(price)), "graine {seed} : {:?}", s.offers);
            assert!(s.average.is_none_or(|p| truth.average == Some(p)), "graine {seed} : {s:?}");
            // Un « 1 » isolé en tête peut manquer aux deux lectures : sans gravité pour un stock.
            assert!(s.owned.is_none_or(|n| [1471, 471].contains(&n)), "graine {seed} : {s:?}");
            useful += usize::from(!s.offers.is_empty());
        }
    }
    assert!(useful > 400, "{useful}");
}

/// Copier le prix d'un seul objet pour un lot de mille coûterait toute la vente.
#[test]
fn taille_de_lot_absente_plutot_que_fausse() {
    let catalog = Catalog::embedded();
    let base = screen("hdv-vente");
    let at = base.iter().position(|l| l[0].text == "1" && l[0].x == 36.0).unwrap();
    let item = sell::chosen(&base, &catalog).unwrap().item;
    let sizes = [(1, vec![("1", 36.0, 5.0)]), (10, vec![("10", 36.0, 12.0)]), (100, vec![("100", 36.0, 20.0)]), (1000, vec![("1", 36.0, 5.0), ("000", 45.0, 20.0)])];
    let mut useful = 0;
    for (lot, texts) in sizes {
        let mut panel = base.clone();
        panel[at] = texts.iter().map(|(t, x, w)| Word { text: t.to_string(), x: *x, y: 270.0, w: *w, h: 10.5 }).collect();
        // Le panneau de gauche suffit, et la liste à droite ralentit tout.
        panel.retain(|l| l[0].x < 200.0);
        assert_eq!(sell::chosen(&panel, &catalog), Some(sell::Chosen { item, lot: Some(lot) }));
        for seed in 0..150 {
            let mut h = Hasard::new(seed);
            // Un nom abîmé demande de comparer tout le catalogue : une fois sur dix suffit.
            let (name, rest): (Vec<Line>, Vec<Line>) = panel.iter().cloned().partition(|l| l[0].text == "Bave" && seed % 10 > 0);
            let [a, b] = [0, 1].map(|_| sell::chosen(&[name.clone(), blur(&mut h, &rest, 6)].concat(), &catalog));
            for one in [a, b].into_iter().flatten() {
                assert_eq!(one.item, item, "graine {seed}");
                // Seule erreur qu'une lecture ne peut pas voir : « 1 000 » dont la fin a entièrement disparu.
                assert!(one.lot.is_none_or(|l| l == lot || (lot, l) == (1000, 1)), "lot de {lot}, graine {seed} : {one:?}");
            }
            // Comme dans l'appli : deux lectures doivent dire la même taille.
            let sure = a.zip(b).filter(|(a, b)| a.lot == b.lot).and_then(|(a, _)| a.lot);
            assert!(sure.is_none_or(|l| l == lot), "lot de {lot}, graine {seed}");
            useful += usize::from(sure.is_some());
        }
    }
    assert!(useful > 200, "{useful}");
}

#[test]
fn chat_abime() {
    let catalog = Catalog::embedded();
    let sand = catalog.named("Sable Fin").unwrap().id;
    let lines = ["[23:18] 100 x [Sable Fin] (321 223 kamas)", "[09:07] Banque : + 11 Kamas (vente : 1 [Sable Fin])."];
    let truth = lines.map(|l| screen::read_chat(l, &catalog).unwrap());
    assert!(truth.iter().all(|t| t.item == sand));
    for seed in 0..350 {
        let mut h = Hasard::new(seed);
        let which = h.place(2);
        let mut text: Vec<char> = lines[which].chars().collect();
        for _ in 0..h.entre(1, 3) {
            let at = h.place(text.len());
            match h.sous(4) {
                0 => {
                    text.remove(at);
                }
                // « İ » et « ẞ » changent de taille en minuscules.
                1 => text.insert(at, *h.parmi(&['İ', 'ẞ', 'K', 'é', ' ', '[', '|', '(', ':'])),
                2 => text[at] = *h.parmi(&['O', 'l', '|', 'S', 'B', ' ']),
                _ => text.truncate(at.max(8)),
            }
        }
        let text: String = text.into_iter().collect();
        if let Some(t) = screen::read_chat(&text, &catalog) {
            assert!(t.item == sand && t.price > 0 && t.minute < 1440 && LOTS.iter().any(|l| u64::from(*l) == t.quantity), "{text}");
        }
    }
    // Ces positions tombent au milieu d'une lettre une fois le texte mis en minuscules.
    for text in ["[21:04] + 5 kama İventeé1 ẞ", "[21:04] 1 x [Sable Fin] (5 İékamas ẞ"] {
        assert_eq!(screen::read_chat(text, &catalog), None);
    }
}
