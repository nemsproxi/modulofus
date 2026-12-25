//! Liste les fenêtres de ModuloFus et leur place, pour le lancement de contrôle avant chaque publication.
//! Une fenêtre s'ouvre avec 200 points de haut, puis prend la hauteur de son contenu, toujours plus grande : c'est la
//! preuve que sa page s'est affichée.
//! `cargo run -p modulofus-win --example fenetres -- 17` échoue s'il y en a moins de 17.

#[cfg(windows)]
fn main() {
    use modulofus_win::{game, snap};
    let least: usize = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(1);
    let screens = game::screens();
    println!("écrans {screens:?}");
    let windows = game::list(|p| p.eq_ignore_ascii_case("modulofus.exe"));
    let mut seen = 0;
    for w in &windows {
        let Some(r) = snap::rect(w.id) else { continue };
        let below = screens.first().is_some_and(|s| r.y + r.h > s.y + s.h);
        println!("{} {}x{} en {},{}{}", w.title, r.w, r.h, r.x, r.y, if below { " dépasse en bas" } else { "" });
        // La barre principale est étroite ; la petite fenêtre de prix, entre les deux, ne compte pas.
        seen += usize::from((r.w > 250 || r.w < 100) && r.h >= 230);
    }
    println!("{seen} fenêtres");
    if seen < least {
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {}
