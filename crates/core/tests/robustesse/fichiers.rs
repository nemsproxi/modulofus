use crate::hasard::Hasard;
use modulofus_core::crush::Crusher;
use modulofus_core::desk::{Desk, DeskChange, Repeat};
use modulofus_core::prices::{Journal, Reading, Source, LOTS};
use modulofus_core::settings::{self, ModuleId};
use modulofus_core::shared::Shared;
use modulofus_core::stock::Stocks;
use modulofus_core::trades::{TradeChange, Trades};
use modulofus_core::workshop::{Change, Workshop};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

const NOW: i64 = 1_800_000_000;

/// Un dossier de réglages comme après quelques semaines de jeu.
fn played(dir: &Path) {
    settings::save(&dir.join("settings.json"), &settings::Settings { order: vec!["Kiwi-Bleu".into()], ..Default::default() }).unwrap();
    let mut shop = Workshop::open(dir).0;
    let sand = shop.catalog.named("Sable Fin").unwrap().id;
    shop.follow(sand, true);
    shop.apply(Change::Tax(300));
    shop.save().unwrap();
    shop.set_price(sand, 1, Some(60), NOW).unwrap();
    let mut desk = Desk::open(dir).0;
    desk.apply(DeskChange::Notes("Rendez-vous à 21 h".into()), NOW).unwrap();
    desk.apply(DeskChange::AddTask { text: "Almanax".into(), repeat: Repeat::Daily }, NOW).unwrap();
    desk.apply(DeskChange::AddTimer { text: "Enclos".into(), seconds: 60 }, NOW).unwrap();
    let mut book = Trades::open(dir).0;
    book.apply(TradeChange::List { item: sand, quantity: 100, price: 7000 }, 200, NOW).unwrap();
    let mut shared = Shared::open(dir);
    shared.set_home("Prune", 295, NOW).unwrap();
    shared.receive(295, NOW, vec![(sand, 1, 59, NOW, "a".into())], NOW).unwrap();
    Crusher::open(dir).set_coef(sand, Some(52.9), NOW).unwrap();
    Stocks::open(dir).set("Mangue", &HashMap::from([(sand, 5)]), &HashMap::from([(sand, 9)]), NOW).unwrap();
}

/// Ouvre tout puis enregistre un changement partout, comme un lancement suivi d'un peu de jeu.
fn play_again(dir: &Path) {
    let loaded = settings::open(&dir.join("settings.json"));
    if loaded.writable {
        settings::save(&dir.join("settings.json"), &loaded.value.unwrap_or_default()).unwrap();
    }
    let mut shop = Workshop::open(dir).0;
    shop.apply(Change::OldAfter(48));
    shop.save().unwrap();
    shop.shopping(NOW);
    shop.ranking(NOW);
    let mut desk = Desk::open(dir).0;
    desk.apply(DeskChange::AddTask { text: "Archipel".into(), repeat: Repeat::Never }, NOW).unwrap();
    desk.ring(NOW + 100);
    let mut book = Trades::open(dir).0;
    book.apply(TradeChange::Buy { item: 312, quantity: 1, price: 5 }, 200, NOW).unwrap();
    book.summary(None);
    let mut shared = Shared::open(dir);
    shared.set_home("Mangue", 352, NOW).unwrap();
    shared.offers(NOW);
    Crusher::open(dir).set_coef(312, Some(10.0), NOW).unwrap();
    Stocks::open(dir).add("Mangue", 312, 1).unwrap();
}

/// Coupure de courant, disque fatigué, éditeur de texte malheureux.
fn damage(h: &mut Hasard, bytes: &mut Vec<u8>) {
    let at = h.place(bytes.len());
    match h.sous(6) {
        0 => bytes.truncate(at),
        1 => bytes.iter_mut().skip(at).for_each(|b| *b = 0),
        2 if !bytes.is_empty() => bytes[at] ^= 1 << h.sous(8),
        3 if !bytes.is_empty() => {
            bytes.remove(at);
        }
        4 => bytes.clear(),
        _ => {
            bytes.splice(at..at, *b"\xff{]");
        }
    }
}

/// Ce que le joueur a saisi ou mis des mois à réunir. Le reste revient tout seul en jouant.
const PRECIOUS: [&str; 6] = ["settings.json", "atelier.json", "pense-bete.json", "ventes.json", "partage.json", "brisage.json"];

/// Un fichier illisible n'est jamais effacé : il est mis de côté tel quel, même la seconde fois.
#[test]
fn un_fichier_abime_est_garde() {
    let model = tempfile::tempdir().unwrap();
    played(model.path());
    let files: Vec<(String, Vec<u8>)> = fs::read_dir(model.path()).unwrap().map(|e| e.unwrap()).map(|e| (e.file_name().into_string().unwrap(), fs::read(e.path()).unwrap())).collect();
    assert!(PRECIOUS.iter().all(|p| files.iter().any(|(f, _)| f == p)), "{files:?}");
    let mut kept = 0;
    for seed in 0..7 {
        let mut h = Hasard::new(seed);
        let dir = tempfile::tempdir().unwrap();
        files.iter().for_each(|(name, bytes)| fs::write(dir.path().join(name), bytes).unwrap());
        // Ce qui a été mis de côté la première fois doit encore y être après la seconde.
        let mut broken = Vec::new();
        for _ in 0..2 {
            for (name, _) in &files {
                let mut bytes = fs::read(dir.path().join(name)).unwrap();
                damage(&mut h, &mut bytes);
                fs::write(dir.path().join(name), &bytes).unwrap();
                if PRECIOUS.contains(&name.as_str()) && serde_json::from_slice::<serde_json::Value>(&bytes).is_err() {
                    broken.push((name, bytes));
                }
            }
            play_again(dir.path());
            let left: Vec<Vec<u8>> = fs::read_dir(dir.path()).unwrap().map(|e| fs::read(e.unwrap().path()).unwrap()).collect();
            for (name, bytes) in &broken {
                assert!(left.contains(bytes), "graine {seed} : {name} perdu");
                kept += 1;
            }
        }
        // Les réglages d'après sont de nouveau sains.
        assert!(settings::open(&dir.path().join("settings.json")).warning.is_none());
        assert!(Shared::open(dir.path()).home("Mangue") == 352 && Shared::open(dir.path()).warning.is_none());
    }
    assert!(kept > 60, "{kept}");
}

/// Un fichier bloqué par un antivirus existe toujours : il ne doit pas être remplacé par du vide.
#[test]
fn un_fichier_bloque_n_est_pas_remplace() {
    let dir = tempfile::tempdir().unwrap();
    for name in PRECIOUS {
        // Un dossier du même nom : la lecture échoue sans que le fichier manque.
        fs::create_dir(dir.path().join(name)).unwrap();
    }
    let mut shop = Workshop::open(dir.path()).0;
    shop.apply(Change::Tax(1));
    let mut shared = Shared::open(dir.path());
    let mut crusher = Crusher::open(dir.path());
    assert!(shared.warning.is_some() && crusher.warning.is_some());
    let refused = [
        shop.save(),
        Desk::open(dir.path()).0.apply(DeskChange::Notes("a".into()), NOW),
        Trades::open(dir.path()).0.apply(TradeChange::Buy { item: 1, quantity: 1, price: 1 }, 0, NOW),
        shared.set_home("Prune", 295, NOW),
        crusher.set_coef(312, Some(1.0), NOW),
    ];
    assert!(refused.iter().all(|r| r.as_ref().is_err_and(|e| e.contains("inaccessible"))), "{refused:?}");
}

/// Le journal des prix est en lignes : une ligne abîmée n'emporte pas les autres, et aucune ne donne un prix impossible.
#[test]
fn journal_des_prix_abime() {
    for seed in 0..80 {
        let mut h = Hasard::new(seed);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prix.jsonl");
        let mut journal = Journal::open(&path).unwrap();
        for at in 0..30 {
            journal.record(Reading { item: h.sous(4) as u32, lot: *h.parmi(&LOTS), price: Some(h.entre(1, 9000)), at, source: Source::Network, world: 0 }).unwrap();
        }
        let mut lines: Vec<Vec<u8>> = fs::read(&path).unwrap().split(|b| *b == b'\n').map(<[u8]>::to_vec).filter(|l| !l.is_empty()).collect();
        let hit = h.place(lines.len());
        damage(&mut h, &mut lines[hit]);
        // La dernière ligne n'a peut-être pas de fin.
        let end = if h.une_fois_sur(2) { &b"\n"[..] } else { b"" };
        fs::write(&path, [lines.join(&b'\n'), end.to_vec()].concat()).unwrap();
        let mut again = Journal::open(&path).unwrap();
        assert!((29..=30).contains(&again.all().len()), "graine {seed} : {}", again.all().len());
        for at in [100, 101] {
            again.record(Reading { item: 9, lot: 1, price: Some(5), at, source: Source::Manual, world: 0 }).unwrap();
        }
        let again = Journal::open(&path).unwrap();
        assert_eq!(again.history(9).len(), 2, "graine {seed}");
        assert!(again.all().iter().filter_map(|r| r.price).all(|p| (1..=100_000_000_000).contains(&p)));
    }
}

/// Réglages d'une version plus ancienne : chaque réglage absent prend sa valeur de départ, et aucun autre ne bouge.
#[test]
fn reglages_d_une_autre_version() {
    let whole = serde_json::to_value(settings::Settings { price_floor: 85, ..Default::default() }).unwrap();
    let names: Vec<String> = whole.as_object().unwrap().keys().cloned().collect();
    for seed in 0..200 {
        let mut h = Hasard::new(seed);
        let mut old = whole.clone();
        let object = old.as_object_mut().unwrap();
        let gone: Vec<&String> = names.iter().filter(|n| *n != "version" && h.une_fois_sur(3)).collect();
        gone.iter().for_each(|n| drop(object.remove(*n)));
        object.insert("un_reglage_a_venir".into(), 5.into());
        if let Some(panels) = object.get_mut("panels").and_then(|p| p.as_object_mut()) {
            panels.retain(|_, _| !h.une_fois_sur(3));
        }
        let read = settings::parse(&old.to_string()).unwrap();
        assert_eq!(read.panels.len(), ModuleId::ALL.len());
        assert_eq!(read.price_floor, if gone.iter().any(|n| *n == "price_floor") { 70 } else { 85 });
        assert_eq!(settings::parse(&serde_json::to_string(&read).unwrap()).unwrap(), read, "graine {seed} : relu pareil");
    }
}
