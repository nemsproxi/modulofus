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
