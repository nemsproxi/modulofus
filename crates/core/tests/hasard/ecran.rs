//! Ce que la lecture d'écran et le joueur donnent : mots déplacés, coupés ou inventés, images et textes quelconques.

use crate::{times, Dice};
use modulofus_core::accounts::{character_name, game_version, title_told, without_names};
use modulofus_core::attempts::{Attempts, Cause, Stop};
use modulofus_core::catalog::{fold, Catalog};
use modulofus_core::figures::Figures;
use modulofus_core::paste::{Follow, Tables};
use modulofus_core::prices::LOTS;
use modulofus_core::screen::{self, chat_areas, identify, list_area, market_area, read_chat, sentence, Image, Line, Word};
use modulofus_core::sell::{self, Area};
use modulofus_core::trades::read_sales;
use modulofus_core::workshop::Workshop;
use std::time::{Duration, Instant};

const SCREENS: [&str; 6] = ["hdv-vente", "hdv-ressource", "hdv-equipement", "hdv-liste", "infobulle-hdv", "hdv-tableau"];
const BITS: [&str; 40] = [
    "prix", "du", "lot", "Quantité", "Niv.", "Niveau", "nom", "moyen", "Retirer", "Modifier", "Actuellement", "Vente", "Acheter", "Aucune", "kamas", "Banque : +", "(vente : ", "(", ")", "[", "]",
    ":", "12:59]", "x", "×", "k", "1 000", "18446744073709551616", "99 999 999 999", "0", "|", "1|", "\u{a0}", "\u{202f}", "é", "ﬁ", "İ", "😀", "Fer", "Sable Fin",
];

/// Texte, x, y, largeur, hauteur.
type Raw = (String, f32, f32, f32, f32);

fn screens() -> Vec<Vec<Line>> {
    let one = |name: &&str| {
        let path = format!("{}/tests/ecrans/{name}.json", env!("CARGO_MANIFEST_DIR"));
        let raw: Vec<Vec<Raw>> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        raw.into_iter().map(|l| l.into_iter().map(|(text, x, y, w, h)| Word { text, x, y, w, h }).collect()).collect()
    };
    SCREENS.iter().map(one).collect()
}

fn text(d: &mut Dice, most: usize) -> String {
    let glue = *d.pick(&["", " ", "  ", "\t"]);
    let one = |d: &mut Dice| match d.below(4) {
        0 => d.number().to_string(),
        1 => char::from_u32(d.roll() as u32 % 0x3000).unwrap_or('?').to_string(),
        _ => d.pick(&BITS).to_string(),
    };
    (0..d.below(most)).map(|_| one(d)).collect::<Vec<_>>().join(glue)
}

fn place(d: &mut Dice) -> f32 {
    match d.below(4) {
        0 => *d.pick(&[0.0, -1.0, 0.4, 1e9, -1e9, 1e30, f32::MAX, f32::MIN, f32::INFINITY, f32::NAN]),
        1 => -(d.below(300) as f32),
        _ => d.below(900) as f32 / 3.0,
    }
}

fn spoil(d: &mut Dice, lines: &mut Vec<Line>) {
    for _ in 0..1 + d.below(6) {
        let at = d.below(lines.len());
        let line = &mut lines[at];
        if line.is_empty() {
            continue;
        }
        let word = d.below(line.len());
        match d.below(8) {
            0 => drop(line.remove(word)),
            1 => line[word].text = text(d, 4),
            2 => line[word].x += d.below(200) as f32 - 100.0,
            3 => line[word].y += d.below(80) as f32 - 40.0,
            4 => line[word].h = *d.pick(&[0.0, 1.0, 400.0]),
            5 => line.clear(),
            6 => {
                let copy = line[word].clone();
                line.push(copy);
            }
            _ => drop(lines.swap_remove(at)),
        }
        if lines.is_empty() {
            return;
        }
    }
}

#[test]
fn ecrans_abimes() {
    let (mut d, catalog, all) = (Dice::new(10), Catalog::shared(), screens());
    let image = Image { w: 300, h: 200, pixels: (0..300 * 200 * 4).map(|_| if d.one_in(9) { 250 } else { 20 }).collect() };
    let (mut read, mut figures) = (0, Figures::default());
    for turn in 0..times(260) {
        let mut lines = all[turn % all.len()].clone();
        spoil(&mut d, &mut lines);
        for seen in screen::read(&lines, &catalog) {
            assert!(catalog.item(seen.item).is_some() && seen.offers.keys().all(|l| LOTS.contains(l)));
            read += 1;
        }
        let areas = [market_area(&lines), list_area(&lines), sell::area(&lines), sell::chosen_area(&lines), sell::price_field(&lines), sell::shown_area(&lines), sell::after_quantity(&lines)];
        for area in areas.into_iter().flatten().chain(chat_areas(&lines).into_iter().map(|a| a.1)) {
            sell::ink(&image, area);
            image.same_around(&image, area, sell::frame(area));
        }
        read_chat(&sentence(&lines), &catalog);
        let item = *d.pick(&[312, 2469, 0, u32::MAX]);
        assert!(sell::chosen_near(&lines, &catalog, Some(item)).and_then(|c| c.lot).is_none_or(|l| LOTS.contains(&l)));
        sell::exactly(&lines, &catalog, item);
        sell::drawn_lot(&image, &lines);
        if let Some(tab) = sell::read(&lines, &catalog) {
            sell::agree(tab.clone(), &tab);
        }
        let mut again = lines.clone();
        let shown = sell::table(&image, &mut figures, |_| {
            if d.one_in(3) {
                spoil(&mut d, &mut again);
            }
            again.clone()
        });
        assert!(shown.offers.iter().all(|o| LOTS.contains(&o.0) && o.1 > 0));
        let mut tables = Tables::default();
        tables.see(item, &shown);
        tables.sure(Duration::from_millis(d.roll() % 5000), Some(d.number()));
    }
    assert!(read > 50, "{read} : ces écrans doivent rester à moitié lisibles");
}

#[test]
fn images_et_places_quelconques() {
    let mut d = Dice::new(11);
    for _ in 0..times(3000) {
        let (w, h) = (d.below(40), d.below(40));
        let new = |d: &mut Dice| Image { w, h, pixels: (0..w * h * 4).map(|_| d.roll() as u8).collect() };
        let (image, other) = (new(&mut d), new(&mut d));
        let mut area = || -> Area { (place(&mut d), place(&mut d), place(&mut d), place(&mut d)) };
        let (a, b) = (area(), area());
        image.same(&other, a);
        image.same_around(&image, a, b);
        sell::ink(&image, a);
        let scale = [1.0, 0.3, 2.7][d.below(3)];
        let (part, x, y) = image.enlarge(a.0, a.1, a.2, a.3, scale);
        assert!(part.pixels.len() == part.w * part.h * 4 && x <= w as f32 && y <= h as f32);
        assert!(part.w as f32 <= w as f32 * scale && part.h as f32 <= h as f32 * scale);
    }
}

#[test]
fn textes_quelconques() {
    let (mut d, catalog, dir) = (Dice::new(12), Catalog::shared(), tempfile::tempdir().unwrap());
    let shop = Workshop::open_at(dir.path(), 1_766_000_000).0;
    for turn in 0..times(4000) {
        let t = text(&mut d, 9);
        assert!(!fold(&t).starts_with(' ') && !fold(&t).ends_with(' '));
        let list: String = (0..d.below(4)).map(|_| text(&mut d, 6) + "\n").collect();
        let pasted = shop.read_list(&list);
        assert!(pasted.found.iter().all(|l| (1..=100_000).contains(&l.quantity)), "{list}");
        let sales = read_sales(&list, &catalog, &[]);
        assert_eq!(sales.found.len(), sales.known.len());
        assert!(character_name(&t).is_none_or(|n| !n.is_empty()) && game_version(&t).is_none_or(|v| v.starts_with("3.")) && !title_told(&t).is_empty());
        let told = without_names(&t, &["Kiwi-Bleu".into(), "Prune".into(), text(&mut d, 3)]);
        assert!(!told.contains("Prune"));
        // Chercher parmi vingt mille objets prend du temps.
        if turn % 40 == 0 {
            catalog.search(&t, false, 12);
            identify(&catalog, &t, Some(d.roll() as u16 % 210));
            read_chat(&format!("[12:{:02}] Banque : + 12 kamas (vente : {t})", d.below(70)), &catalog);
            read_chat(&format!("[1{t}"), &catalog);
        }
    }
}

#[test]
fn suivi_des_clics_dans_le_desordre() {
    let (mut d, start) = (Dice::new(13), Instant::now() + Duration::from_secs(3600));
    let (mut follow, mut attempts) = (Follow::default(), Attempts::default());
    for _ in 0..20_000 {
        // L'heure recule parfois : deux fils la lisent chacun de leur côté.
        let now = start + Duration::from_millis(d.roll() % 20_000);
        match d.below(9) {
            0 => follow.click(now),
            1 => drop(follow.offers(d.below(3) as u32, now)),
            2 => follow.renew(now),
            3 => follow.given(now),
            4 => attempts.begin(*d.pick(&[Cause::Click, Cause::Offers, Cause::Screen]), now),
            5 => attempts.reach(*d.pick(&[Stop::NoTab, Stop::Name, Stop::Copied])),
            6 => attempts.lost(now),
            7 => attempts.end(Stop::Copied, None, now),
            _ => {
                let sight = d.one_in(3).then(|| sell::Chosen { item: d.below(3) as u32, lot: d.one_in(2).then_some(10) });
                follow.see(sight, now);
            }
        }
    }
    assert!(attempts.summary().starts_with("copie : ") && attempts.lines().lines().count() <= 100);
}
