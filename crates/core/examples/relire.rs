//! Relit un enregistrement réseau (.pcapng) et montre ce que ModuloFus en comprend.
//! `cargo run -p modulofus-core --example relire -- dofus-reseau.pcapng`

use modulofus_core::catalog::Catalog;
use modulofus_core::wire::{segment, Event, Talk};
use std::collections::HashMap;

fn main() {
    let bytes = std::fs::read(std::env::args().nth(1).expect("chemin du fichier")).expect("fichier lisible");
    let catalog = Catalog::embedded();
    let name = |id: &u32| catalog.item(*id).map_or(format!("objet {id}"), |i| i.name.clone());
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    let mut talks: HashMap<u16, Talk> = HashMap::new();
    let (mut at, mut links) = (0, Vec::new());
    while at + 12 <= bytes.len() {
        let (kind, size) = (word(at), word(at + 4));
        match kind {
            0x0A0D_0D0A => links.clear(),
            1 => links.push(word(at + 8) as i32 & 0xffff),
            6 => {
                let packet = &bytes[at + 28..at + 28 + word(at + 20)];
                if let Some(s) = segment(links[word(at + 8)], packet) {
                    for event in talks.entry(s.local).or_default().push(&s, &catalog) {
                        match event {
                            Event::Offers { item, offers } => println!("offres      {} {offers:?}", name(&item)),
                            Event::Average { item, price } => println!("moyen       {} {price}", name(&item)),
                            Event::Averages(l) => println!("moyens      {} objets", l.len()),
                            Event::Stock { bag, bank } => println!("stock       {} objets sur soi, {} ailleurs", bag.len(), bank.len()),
                            Event::Gear(g) => println!("équipements {}", g.len()),
                            Event::Bought { item, quantity, price } => println!("acheté      {quantity} × {} {price}", name(&item)),
                            Event::Listings { list, tax, .. } => println!("mes ventes  {} lots, taxe {tax}", list.len()),
                            Event::Listed { new: l, .. } => println!("en vente    {} × {} {}", l.quantity, name(&l.item), l.price),
                            Event::Sold { item, quantity, price } => println!("vendu       {quantity} × {} {price}", name(&item)),
                            other => println!("{other:?}"),
                        }
                    }
                }
            }
            _ => {}
        }
        at += size.max(12);
    }
}
