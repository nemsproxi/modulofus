//! Réglages avec tous les modules ouverts, pour le lancement de contrôle avant chaque publication.
//! `cargo run -p modulofus-core --example tout_ouvert > settings.json`

use modulofus_core::settings::{parse, Settings};

fn main() {
    let mut settings = Settings::default();
    settings.panels.values_mut().for_each(|p| (p.enabled, p.visible) = (true, true));
    let text = serde_json::to_string(&settings).unwrap();
    assert_eq!(parse(&text).as_ref(), Ok(&settings));
    println!("{text}");
}
