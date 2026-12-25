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
    let (_, catalog, lines) = screen("hdv-vente");
    let tab = sell::read(&lines, &catalog, &Default::default()).expect("onglet Vente");
    let rows: Vec<(&str, u32, u64)> = tab.rows.iter().map(|r| (catalog.item(r.key.item).unwrap().name.as_str(), r.key.lot, r.key.price)).collect();
    println!("{rows:?}\n{:?}", tab.panel);
    // Certaines lignes ne sont pas lues sur cette image : elles sont absentes, jamais fausses.
    assert!(rows.len() >= 4, "{rows:?}");
    for (name, lot, price) in rows {
        let expected = match name { "Bave de Mol Usk" => 7970, "Caleçon Brun" => 10_440, "Chouchou de Doublure" => 6660, _ => panic!("{name}") };
        assert_eq!((lot, price), (1, expected), "{name}");
    }
    // Avec ses ventes connues, les « 1 » qui manquent se retrouvent.
    let own = [("Caleçon Brun", 10_440), ("Chouchou de Doublure", 6660)].map(|(n, price)| sell::Key { item: catalog.named(n).unwrap().id, lot: 1, price });
    let more = sell::read(&lines, &catalog, &sell::lots(own)).unwrap();
    assert!(more.rows.len() >= tab.rows.len() && more.rows.len() >= 7, "{}", more.rows.len());
    let (x, y, w, h) = sell::area(&lines).unwrap();
    assert!(x < 24.0 && y < 60.0 && x + w > 770.0 && y + h > 640.0, "{x} {y} {w} {h}");
    let p = tab.panel.expect("lot choisi");
    assert_eq!((catalog.item(p.item).unwrap().name.as_str(), p.price, p.average), ("Bave de Mol Usk", Some(7970), Some(7655)));
    assert_eq!(p.offers.get(&1).or(Some(&7875)), Some(&7875));
    // Milieu du champ du prix et du bouton Modifier.
    assert!((24..168).contains(&p.field.0) && (197..226).contains(&p.field.1), "{:?}", p.field);
    assert!((140..248).contains(&p.modify.0) && (411..439).contains(&p.modify.1), "{:?}", p.modify);
    for name in ["hdv-ressource", "hdv-liste", "infobulle-hdv"] {
        assert!(sell::read(&screen(name).2, &catalog, &Default::default()).is_none(), "{name} n'est pas l'onglet Vente");
    }
}
