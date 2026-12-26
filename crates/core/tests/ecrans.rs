//! Reconnaissance sur de vrais écrans de Dofus 3. Les fichiers contiennent les mots lus et leur place, sans aucune image.

use modulofus_core::catalog::Catalog;
use modulofus_core::screen::{market_area, read, Kind, Line, Seen, Word};
use modulofus_core::sell;
use std::collections::BTreeMap;

/// Texte, x, y, largeur, hauteur.
type Raw = (String, f32, f32, f32, f32);

fn screen(name: &str) -> (Vec<Seen>, Catalog, Vec<Line>) {
    let path = format!("{}/tests/ecrans/{name}.json", env!("CARGO_MANIFEST_DIR"));
    let raw: Vec<Vec<Raw>> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let lines: Vec<Line> = raw.into_iter().map(|l| l.into_iter().map(|(text, x, y, w, h)| Word { text, x, y, w, h }).collect()).collect();
    let catalog = Catalog::embedded();
    (read(&lines, &catalog), catalog, lines)
}
fn found(name: &str) -> Vec<(String, Kind, Option<u64>)> {
    let (seen, catalog, _) = screen(name);
    seen.into_iter().map(|s| (catalog.item(s.item).unwrap().name.clone(), s.kind, s.average)).collect()
}

#[test]
fn infobulles() {
    let tip = |name: &str, price| vec![(name.to_string(), Kind::Tip, Some(price))];
    assert_eq!(found("infobulle-epinglee"), tip("Baguette Rikiki", 308_943));
    assert_eq!(found("infobulle-inventaire"), tip("Masque de Koutoulou", 2_929_596));
    assert_eq!(found("infobulle-hdv"), tip("Bottes de Brouce", 1_964_939));
    // Prix à l'unité, et non celui des 13 exemplaires écrit juste en dessous.
    assert_eq!(found("recette-ingredient"), tip("Lamelle de Mérulette", 341));
}
#[test]
fn fiche_d_une_ressource() {
    let (seen, catalog, lines) = screen("hdv-ressource");
    assert_eq!(seen.len(), 1);
    assert_eq!((seen[0].item, seen[0].kind, seen[0].average), (catalog.named("Fer").unwrap().id, Kind::Market, Some(24)));
    // Le « 1 » et le « 1 000 » sont mal lus : la place des lignes suffit.
    assert_eq!(seen[0].offers, BTreeMap::from([(1, Some(68)), (10, Some(386)), (100, Some(3454)), (1000, Some(29_637))]));
    assert_eq!(seen[0].owned, Some(1471));
    let (x, y, w, h) = market_area(&lines).unwrap();
    assert!(x < 115.0 && y < 200.0 && x + w > 520.0 && y + h > 560.0, "{x} {y} {w} {h}");
}
#[test]
fn fiche_d_un_equipement() {
    let (seen, _, _) = screen("hdv-equipement");
    assert_eq!((seen.len(), seen[0].average), (1, Some(1_964_939)));
    assert_eq!(seen[0].offers, BTreeMap::from([(1, Some(1_111_111))]));
}
#[test]
fn liste_de_l_hdv() {
    let list: Vec<(String, u64)> = found("hdv-liste").into_iter().map(|(name, kind, price)| {
        assert_eq!(kind, Kind::List);
        (name, price.unwrap())
    }).collect();
    let expected = [
        ("Corne de Rhinoféroce", 1139),
        ("Crâne de Chafer", 1057),
        ("Dentier du Chafer d'Élite", 406),
        ("Eau Ferrugineuse", 757),
        ("Fer", 24),
        ("Fermeture éclair", 50_191),
        ("Ferrite", 155),
    ];
    assert_eq!(list, expected.map(|(n, p)| (n.to_string(), p)));
}
#[test]
fn onglet_vente() {
    // Les deux lectures brutes de la même image, comme dans l'appli.
    let (_, catalog, lines) = screen("hdv-vente");
    let tab = sell::agree(sell::read(&lines, &catalog).expect("onglet Vente"), &sell::read(&screen("hdv-vente-grand").2, &catalog).unwrap());
    let rows: Vec<(&str, u64)> = tab.rows.iter().map(|r| (catalog.item(r.item).unwrap().name.as_str(), r.price)).collect();
    // Certaines lignes ne sont pas lues sur cette image : elles sont absentes, jamais fausses.
    assert!(rows.len() >= 7, "{rows:?}");
    for (name, price) in rows {
        let expected = match name { "Bave de Mol Usk" => 7970, "Caleçon Brun" => 10_440, "Chouchou de Doublure" => 6660, _ => panic!("{name}") };
        assert_eq!(price, expected, "{name}");
    }
    let (x, y, w, h) = sell::area(&lines).unwrap();
    assert!(x < 24.0 && y < 60.0 && x + w > 770.0 && y + h > 640.0, "{x} {y} {w} {h}");
    let p = tab.panel.expect("lot choisi");
    assert_eq!((catalog.item(p.item).unwrap().name.as_str(), p.lot, p.shown, p.whole), ("Bave de Mol Usk", Some(1), Some(7970), true));
    assert!(!p.sure && !p.blank, "le champ n'est lu qu'une fois sur deux : assez pour regarder, pas pour valider");
    // Milieu du champ du prix et du bouton Modifier, loin de Retirer.
    assert!((24..168).contains(&p.field.0) && (197..226).contains(&p.field.1), "{:?}", p.field);
    assert!((140..248).contains(&p.modify.0) && (411..439).contains(&p.modify.1), "{:?}", p.modify);
    for name in ["hdv-vente", "hdv-vente-grand"] {
        let lines = screen(name).2;
        assert_eq!(sell::chosen(&lines, &catalog), Some(sell::Chosen { item: p.item, lot: Some(1) }), "{name}");
        let (x, y, w, h) = sell::after_quantity(&lines).unwrap();
        assert!(x > 41.0 && x < 48.0 && y > 262.0 && y + h < 290.0 && x + w > 95.0 && x + w < 125.0, "{x} {y} {w} {h}");
        let (x, y, w, h) = sell::chosen_area(&lines).unwrap();
        assert!(x < 24.0 && y < 100.0 && x + w > 180.0 && y + h > 282.0, "{x} {y} {w} {h}");
    }
    for name in ["hdv-ressource", "hdv-liste", "infobulle-hdv", "hdv-equipement"] {
        assert!(sell::chosen(&screen(name).2, &catalog).is_none(), "{name}");
        assert!(sell::read(&screen(name).2, &catalog).is_none(), "{name} n'est pas l'onglet Vente");
    }
}
#[test]
fn tableau_des_moins_chers() {
    let reads = ["hdv-tableau", "hdv-tableau-grand", "hdv-tableau-petit"].map(|name| {
        let (_, catalog, lines) = screen(name);
        let chosen = sell::chosen(&lines, &catalog).expect(name);
        assert_eq!((catalog.item(chosen.item).unwrap().name.as_str(), chosen.lot), ("Cheveux de Tal Kasha", Some(1)), "{name}");
        let (x, y, w, h) = sell::price_field(&lines).unwrap();
        assert!(x < 31.0 && x + w > 172.0 && y < 156.0 && y + h > 182.0 && y + h < 200.0, "{x} {y} {w} {h}");
        let (x, y, w, h) = sell::shown_area(&lines).unwrap();
        assert!(x < 28.0 && y < 132.0 && x + w > 235.0 && y + h > 640.0, "{x} {y} {w} {h}");
        // La partie photographiée contient tout ce qui est lu ensuite, où que soit l'onglet dans la fenêtre.
        for shift in [(0.0, 0.0), (300.0, 200.0)] {
            let lines: Vec<Line> = lines.iter().map(|l| l.iter().map(|w| Word { x: w.x + shift.0, y: w.y + shift.1, ..w.clone() }).collect()).collect();
            let area = sell::chosen_area(&lines).unwrap();
            let (left, top, w, h) = sell::frame(area);
            for (x, y, pw, ph) in [area, sell::shown_area(&lines).unwrap(), sell::price_field(&lines).unwrap()] {
                assert!(x >= left && y >= top && x + pw <= left + w && y + ph <= top + h, "{name}");
            }
            // Relu seul, l'onglet est reconnu à sa place ; ailleurs, il est à chercher de nouveau.
            let field = sell::moved(sell::price_field(&lines).unwrap(), (-area.0, -area.1));
            let from = |dx: f32, dy: f32| -> Vec<Line> { lines.iter().map(|l| l.iter().map(|w| Word { x: w.x - area.0 + dx, y: w.y - area.1 + dy, ..w.clone() }).collect()).collect() };
            assert!(sell::still_there(&from(0.0, 0.0), field) && sell::still_there(&from(2.0, -2.0), field), "{name}");
            for (dx, dy) in [(12.0, 0.0), (-12.0, 0.0), (0.0, 12.0), (0.0, -12.0)] {
                assert!(!sell::still_there(&from(dx, dy), field), "{name} {dx} {dy}");
            }
            assert!(!sell::still_there(&[], field));
        }
        sell::shown(&lines).unwrap()
    });
    assert_eq!(reads[1].average, Some(927_534), "une lecture sur trois se trompe");
    let all = sell::agreed(&reads);
    assert_eq!(all.offers.iter().map(|o| (o.0, o.1)).collect::<Vec<_>>(), [(1, 509_998), (10, 4_999_996)]);
    assert_eq!(all.average, Some(527_534));
    let (x, _, w, _) = all.offers[0].2;
    assert!(x > 78.0 && x + w > 140.0 && x + w < 155.0, "espace vide entre le lot et le prix : {x} {w}");
    assert_eq!(all.price, None, "champ sélectionné, en bleu : illisible");
    let (_, _, mut lines) = screen("hdv-tableau");
    lines.iter_mut().for_each(|l| l.retain(|w| !(w.y > 145.0 && w.y < 185.0)));
    let word = |text: &str, x| modulofus_core::screen::Word { text: text.into(), x, y: 163.0, w: 24.0, h: 12.0 };
    lines.push(vec![word("543", 39.0), word("974", 67.0)]);
    assert_eq!(sell::shown(&lines).unwrap().price, Some(543_974), "« Retirer » : l'objet est déjà en vente");
    lines.iter_mut().for_each(|l| l.retain(|w| w.text != "RETIRER"));
    assert_eq!(sell::shown(&lines).unwrap().price, None, "pas encore en vente : proposition du jeu");
    // Deux lectures qui se contredisent n'affirment rien.
    assert_eq!(sell::agreed(&reads[..2]).average, None);
}

/// Onglet Vente tel que le jeu le dessine : nom coupé à la largeur du panneau, puis « Niv. » et « Prix du lot ». `tall` : hauteur
/// du titre, que la lecture rend à un ou deux points près.
fn sale(name: &str, level: u16, tall: f32) -> Vec<Line> {
    let word = |text: &str, x, y, h| Word { text: text.into(), x, y, w: 7.0 * text.chars().count() as f32, h };
    let mut rows: Vec<Vec<&str>> = Vec::new();
    for part in name.split(' ') {
        match rows.last_mut() {
            Some(row) if row.iter().map(|w| w.chars().count() + 1).sum::<usize>() + part.chars().count() <= 15 => row.push(part),
            _ => rows.push(vec![part]),
        }
    }
    let mut y = 62.0;
    let mut lines: Vec<Line> = vec![vec![word("ACHAT", 235.0, 14.0, 10.0)]];
    for row in &rows {
        lines.push(row.iter().enumerate().map(|(i, part)| word(part, 98.0 + 40.0 * i as f32, y, 12.0)).collect());
        y += 20.0;
    }
    y += 4.0;
    lines.push(vec![word("NIV.", 99.0, y, 10.0), word(&level.to_string(), 131.0, y, 10.0)]);
    lines.push(vec![word("Prix", 30.0, y + 28.0, tall), word("du", 64.0, y + 28.0, tall), word("lot", 89.0, y + 28.0, tall)]);
    lines
}
#[test]
fn tous_les_noms_meme_longs() {
    let catalog = Catalog::embedded();
    for tall in [10.5, 12.0, 13.5] {
        let missed: Vec<&str> = catalog.items().filter(|i| sell::chosen(&sale(&i.name, i.level, tall), &catalog).map(|c| c.item) != Some(i.id)).map(|i| i.name.as_str()).collect();
        // Restent ceux dont ni le nom ni le niveau ne diffèrent.
        assert!(missed.len() <= 15, "{tall} : {} ratés, dont {:?}", missed.len(), &missed[..10]);
    }
    // Les offres envoyées par le jeu départagent les derniers.
    for i in catalog.items() {
        assert_eq!(sell::chosen_near(&sale(&i.name, i.level, 11.0), &catalog, Some(i.id)).map(|c| c.item), Some(i.id), "{}", i.name);
    }
}
#[test]
fn un_nom_mal_lu_est_rattrape_par_le_jeu() {
    let catalog = Catalog::embedded();
    let id = |name| catalog.named(name).unwrap().id;
    let (hair, iron) = (id("Cheveux de Tal Kasha"), id("Fer"));
    let read = |name, asked| sell::chosen_near(&sale(name, 199, 12.0), &catalog, asked).map(|c| c.item);
    assert_eq!((read("Chcvcux dc Tol Kosha", None), read("Chcvcux dc Tol Kosha", Some(hair))), (None, Some(hair)));
    assert_eq!(read("Chcvcux dc Tol Kosha", Some(iron)), None, "les offres d'un autre objet ne changent pas ce qui est affiché");
    assert_eq!(read("Cheveux de Tal Kasha", Some(iron)), Some(hair));
    // Lu ainsi à toutes les échelles sur un vrai Windows, aux petites tailles.
    for name in ["Bave de MOI LJsk", "Bave de MOI I-Jsk", "Bave de MOI Cisk"] {
        assert_eq!(sell::chosen(&sale(name, 200, 12.0), &catalog).map(|c| c.item), Some(id("Bave de Mol Usk")), "{name}");
    }
    assert_eq!(sell::chosen_name(&sale("Chcvcux dc Tol Kosha", 199, 12.0)).as_deref(), Some("Chcvcux dc Tol Kosha"));
}
#[test]
fn quantite_dessinee() {
    use modulofus_core::screen::Image;
    let (_, _, lines) = screen("hdv-tableau");
    // Colonnes de chaque chiffre, relevées sur le vrai écran : un 1 fait 5 points, un 0 en fait 7 ou 8.
    let draw = |digits: &[(usize, usize)], gray: u8| {
        let (w, h) = (300, 300);
        let mut image = Image { w, h, pixels: [87u8, 87, 87, 255].repeat(w * h) };
        for (from, wide) in digits {
            for y in 227..238 {
                for x in *from..from + wide {
                    image.pixels[(y * w + x) * 4..][..3].fill(gray);
                }
            }
        }
        sell::drawn_lot(&image, &lines)
    };
    assert_eq!(draw(&[(41, 5)], 165), Some(1));
    assert_eq!(draw(&[(41, 5), (47, 8)], 165), Some(10));
    assert_eq!(draw(&[(41, 5), (47, 8), (56, 8)], 165), Some(100));
    assert_eq!(draw(&[(41, 5), (47, 17)], 165), Some(100), "deux zéros qui se touchent");
    assert_eq!((draw(&[(41, 14)], 165), draw(&[(41, 23)], 165)), (Some(10), Some(100)), "le pied du 1 touche le zéro");
    assert_eq!(draw(&[(41, 5), (51, 8), (60, 8), (69, 8)], 165), Some(1000));
    assert_eq!((draw(&[], 165), draw(&[(41, 5)], 90), draw(&[(41, 60)], 165), draw(&[(70, 5)], 165)), (None, None, None, None));
    assert_eq!([(None, Some(1)), (Some(10), None), (Some(10), Some(10)), (Some(1), Some(1000))].map(|(a, b)| sell::sure_lot(a, b)), [Some(1), Some(10), Some(10), None]);
}
#[test]
fn niveau_mal_lu_et_ligne_perdue() {
    let catalog = Catalog::embedded();
    let hair = catalog.named("Cheveux de Tal Kasha").unwrap();
    for mark in ["NlV.", "N1V.", "MV.", "NIU."] {
        let mut lines = sale(&hair.name, hair.level, 12.0);
        lines.iter_mut().flatten().filter(|w| w.text == "NIV.").for_each(|w| w.text = mark.into());
        assert_eq!(sell::chosen(&lines, &catalog).map(|c| c.item), Some(hair.id), "{mark}");
    }
    let twins: Vec<_> = catalog.items().filter(|i| i.name.eq_ignore_ascii_case("Dragodinde à plumes")).collect();
    for twin in twins {
        let mut lines = sale(&twin.name, twin.level, 12.0);
        lines.iter_mut().for_each(|l| {
            l.retain(|w| w.text != twin.level.to_string());
            l.iter_mut().filter(|w| w.text == "NIV.").for_each(|w| w.text = format!("NIV.{}", twin.level));
        });
        assert_eq!(sell::chosen(&lines, &catalog).map(|c| c.item), Some(twin.id), "niveau {} collé", twin.level);
    }
    // La première ligne du nom n'est pas lue : ce qui reste est le nom d'un autre objet, d'un autre niveau.
    let belt = catalog.named("Ceinture du Roks Or").unwrap();
    let lines = sale("Or", belt.level, 12.0);
    assert_eq!(sell::chosen(&lines, &catalog), None);
    let long = sale("Tal Kasha", hair.level, 12.0);
    assert_eq!(sell::chosen_near(&long, &catalog, Some(hair.id)).map(|c| c.item), Some(hair.id));
}
#[test]
fn tableau_vide_ou_sans_taille_de_lot() {
    let (_, _, mut lines) = screen("hdv-tableau");
    // Le « 1 » n'est pas lu : la ligne reste connue par son prix.
    lines.iter_mut().for_each(|l| l.retain(|w| !(w.text == "1" && w.y > 480.0)));
    let seen = sell::shown(&lines).unwrap();
    assert_eq!((seen.prices(), seen.loose.len(), seen.loose[0].price, seen.empty), (vec![(10, 4_999_996)], 1, 509_998, false));
    let (x, y, w, h) = seen.loose[0].cell;
    assert!(x < 75.0 && x + w > 82.0 && x + w < 150.0 && y < 491.0 && y + h > 501.0, "{x} {y} {w} {h}");
    assert_eq!(sell::agreed(&[seen.clone(), seen.clone()]).loose.len(), 1);
    // Personne n'en vend.
    lines.iter_mut().for_each(|l| l.retain(|w| w.y < 470.0));
    let seen = sell::shown(&lines).unwrap();
    assert_eq!((seen.empty, seen.average, seen.offers.len()), (true, Some(527_534), 0));
}
/// Tableau redessiné d'après les mots relevés. `out` : gris à droite du panneau. `row` : gris des lignes.
fn drawn_table(lines: &[Line], out: u8, row: u8) -> modulofus_core::screen::Image {
    let (w, h) = (400usize, 700usize);
    let mut pixels = vec![out; w * h * 4];
    let mut fill = |x: f32, y: f32, wide: f32, high: f32, gray: u8| {
        for line in y as usize..(y + high) as usize {
            pixels[(line * w + x as usize) * 4..(line * w + (x + wide) as usize) * 4].fill(gray);
        }
    };
    fill(12.0, 45.0, 238.0, 600.0, 0x2C);
    for y in [478.0, 517.0] {
        fill(24.0, y, 226.0, 36.0, row);
    }
    for word in lines.iter().flatten() {
        let count = ((word.w + 1.5) / 9.5).round().max(1.0);
        let step = (word.w + 1.5) / count;
        for i in 0..count as usize {
            let (x, wide, high) = (word.x + i as f32 * step, step - 1.5, word.h.min(12.0));
            for (x, y, w, h) in [(x, word.y, 2.0, high), (x + wide - 2.0, word.y, 2.0, high), (x, word.y, wide, 2.0), (x, word.y + high - 2.0, wide, 2.0)] {
                fill(x, y, w, h, 0xE8);
            }
        }
    }
    modulofus_core::screen::Image { w, h, pixels }
}
#[test]
fn prix_entiers_quel_que_soit_le_fond() {
    let (_, _, lines) = screen("hdv-tableau");
    let read = |reads: &[&[Line]], image: &modulofus_core::screen::Image| {
        let all = sell::agreed(&reads.iter().map(|l| sell::shown(l).unwrap()).collect::<Vec<_>>()).complete(image);
        (all.prices(), all.average)
    };
    let expected = (vec![(1, 509_998), (10, 4_999_996)], Some(527_534));
    for (out, row) in [(0x18, 0x36), (0x18, 0x60), (0x56, 0x36), (0x90, 0x36), (0xFF, 0x36), (0x00, 0x70)] {
        assert_eq!(read(&[&lines, &lines], &drawn_table(&lines, out, row)), expected, "{out:x} {row:x}");
    }
    // Le symbole du kama collé aux derniers chiffres, dans une lecture ou dans toutes.
    let image = drawn_table(&lines, 0x18, 0x36);
    let mut glued = lines.clone();
    for line in &mut glued {
        if line.len() > 1 && ["#", "&", "K"].contains(&line.last().unwrap().text.as_str()) {
            let (sign, last) = (line.pop().unwrap(), line.last_mut().unwrap());
            last.w = sign.x + sign.w - last.x;
            last.text += &sign.text;
        }
    }
    assert_ne!(glued, lines);
    assert_eq!(read(&[&glued, &lines, &lines, &lines], &image), expected);
    assert_eq!(read(&[&glued, &glued], &image), expected);
    // Les derniers chiffres jamais lus : l'image les montre encore.
    let mut cut = lines.clone();
    cut.iter_mut().for_each(|l| l.retain(|w| !["998", "996", "534"].contains(&w.text.as_str())));
    for (out, row) in [(0x18, 0x36), (0x56, 0x36), (0x18, 0x60)] {
        assert_eq!(read(&[&cut, &cut], &drawn_table(&lines, out, row)), (vec![], None), "{out:x} {row:x}");
    }
}
