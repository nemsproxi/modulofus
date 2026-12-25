//! Interroge vraiment GitHub : `cargo run -p modulofus-update --example verifier`

fn main() {
    match modulofus_update::latest() {
        Ok(Some(r)) => {
            println!("Dernière version : {} ({})\n{}", r.version, r.url, r.notes);
            println!("Installeur vérifié : {:?}", modulofus_update::download(&r).map(|c| c.len()));
        }
        other => println!("{other:?}"),
    }
}
