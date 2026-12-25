//! Interroge vraiment le serveur : `cargo run -p modulofus-update --example verifier -- 0.1.20`
//! Échoue si la version en ligne n'est pas celle demandée, ou si son installeur ne correspond pas à son empreinte.

use std::{process::exit, thread::sleep, time::Duration};

fn main() {
    let wanted = std::env::args().nth(1);
    // Une nouvelle version met jusqu'à une minute à être vue partout.
    for left in (0..12).rev() {
        match modulofus_update::latest() {
            Ok(Some(r)) if wanted.as_ref().is_none_or(|v| *v == r.version) => {
                println!("En ligne : {} ({})\n{}", r.version, r.url, r.notes);
                let file = modulofus_update::download(&r).map(|c| c.len());
                println!("Installeur vérifié : {file:?}");
                exit(i32::from(file.is_err()));
            }
            other => println!("{:?}", other.map(|r| r.map(|r| r.version))),
        }
        if wanted.is_none() || left == 0 {
            break;
        }
        sleep(Duration::from_secs(10));
    }
    exit(1);
}
