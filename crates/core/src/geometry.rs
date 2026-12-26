use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    fn touches(&self, o: &Rect) -> bool {
        let (x, y) = self.overlap(o);
        x > 0 && y > 0
    }
    /// Longueurs communes sur chaque axe, négatives quand il y a un écart.
    fn overlap(&self, o: &Rect) -> (i32, i32) {
        (
            self.right().min(o.right()) - self.x.max(o.x),
            self.bottom().min(o.bottom()) - self.y.max(o.y),
        )
    }
}

/// Déplacement le plus court (sous `distance`) qui amène un des deux bords sur une des lignes.
/// À écart égal, la première ligne gagne.
fn nearest(start: i32, size: i32, lines: impl Iterator<Item = i32>, distance: i32) -> i32 {
    lines
        .flat_map(|line| [line - start, line - start - size])
        .filter(|d| d.abs() < distance)
        .min_by_key(|d| d.abs())
        .unwrap_or(0)
}

pub fn snap(moving: Rect, others: &[Rect], screens: &[Rect], distance: i32) -> Rect {
    let near = |vertical: bool| {
        others.iter().chain(screens).filter(move |o| {
            let (x, y) = moving.overlap(o);
            (if vertical { x } else { y }) > -distance
        })
    };
    let dx = nearest(moving.x, moving.w, near(false).flat_map(|o| [o.x, o.right()]), distance);
    let dy = nearest(moving.y, moving.h, near(true).flat_map(|o| [o.y, o.bottom()]), distance);
    Rect { x: moving.x + dx, y: moving.y + dy, ..moving }
}

/// Fenêtres collées à `root`, directement ou par une autre fenêtre. Un simple coin ne compte pas.
pub fn attached_group(rects: &[Rect], root: usize) -> Vec<usize> {
    let touch = |a: &Rect, b: &Rect| {
        let (x, y) = a.overlap(b);
        x >= 0 && y >= 0 && (x > 0 || y > 0)
    };
    let mut found = vec![root];
    let mut next = 0;
    while next < found.len() {
        let current = rects[found[next]];
        for (i, rect) in rects.iter().enumerate() {
            if !found.contains(&i) && touch(&current, rect) {
                found.push(i);
            }
        }
        next += 1;
    }
    found.retain(|&i| i != root);
    found.sort_unstable();
    found
}

/// Ramène dans l'écran principal (`screens[0]`) une fenêtre dont la barre de titre est hors de vue.
/// Place d'une nouvelle fenêtre : `wanted` si elle est libre, sinon la première colonne libre à droite, sinon en cascade.
/// La hauteur définitive n'est pas encore connue : une colonne déjà commencée est donc prise.
pub fn free_place(wanted: Rect, others: &[Rect], screen: Rect) -> (i32, i32) {
    const GAP: i32 = 8;
    const STEP: i32 = 32;
    let taken = |x: i32| others.iter().filter(|o| Rect { x, y: screen.y, h: screen.h, ..wanted }.touches(o)).map(Rect::right).max();
    let mut x = wanted.x;
    while x + wanted.w <= screen.right() {
        match taken(x) {
            None => return (x, wanted.y),
            Some(right) => x = right + GAP,
        }
    }
    let used = |x: i32, y: i32| others.iter().any(|o| (o.x - x).abs() < STEP / 2 && (o.y - y).abs() < STEP / 2);
    let room = ((screen.right() - wanted.right()) / STEP).min((screen.bottom() - wanted.bottom()) / STEP).max(0);
    (0..=room).map(|i| (wanted.x + i * STEP, wanted.y + i * STEP)).find(|(x, y)| !used(*x, *y)).unwrap_or((wanted.x, wanted.y))
}

/// Écran où est le joueur : celui du jeu s'il est devant, sinon celui de la souris. Le bureau, lui, s'étend sur tous les écrans.
pub fn player_screen(game: Option<Rect>, cursor: Option<(i32, i32)>, screens: &[Rect]) -> Option<Rect> {
    let at = game.map(|r| (r.x + r.w / 2, r.y + r.h / 2)).or(cursor);
    let holds = |s: &&Rect| at.is_some_and(|(x, y)| (s.x..s.right()).contains(&x) && (s.y..s.bottom()).contains(&y));
    screens.iter().find(holds).or(screens.first()).copied()
}

pub fn bring_back(rect: Rect, screens: &[Rect]) -> Rect {
    const MARGIN: i32 = 16;
    let title = Rect { h: rect.h.min(40), ..rect };
    let visible = screens.iter().any(|s| {
        let (x, y) = title.overlap(s);
        // La barre et les fenêtres repliées font moins de 60 de large.
        x >= title.w.min(60) && y >= title.h.min(20)
    });
    let Some(main) = screens.first().filter(|_| !visible) else { return rect };
    let fit = |pos: i32, size: i32, start: i32, len: i32| {
        let (min, max) = (start + MARGIN, start + len - size - MARGIN);
        pos.clamp(min, max.max(min))
    };
    Rect { x: fit(rect.x, rect.w, main.x, main.w), y: fit(rect.y, rect.h, main.y, main.h), ..rect }
}

/// Façon de ranger les fenêtres de jeu sur un écran.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Layout {
    /// Côte à côte.
    Row,
    /// Mosaïque de fenêtres égales.
    Grid,
    /// Une grande, les autres en colonne à droite.
    Main,
}

pub fn arrange(layout: Layout, count: usize, area: Rect) -> Vec<Rect> {
    let n = count as i32;
    match layout {
        _ if count == 0 => Vec::new(),
        _ if count == 1 => vec![area],
        Layout::Main => {
            let (side, h) = (area.w / 4, area.h / (n - 1));
            let small = (0..n - 1).map(|i| Rect { x: area.right() - side, y: area.y + i * h, w: side, h });
            std::iter::once(Rect { w: area.w - side, ..area }).chain(small).collect()
        }
        Layout::Row | Layout::Grid => {
            let columns = if layout == Layout::Row { n } else { (1..=n).find(|c| c * c >= n).unwrap_or(n) };
            let rows = (n + columns - 1) / columns;
            let (w, h) = (area.w / columns, area.h / rows);
            (0..n).map(|i| Rect { x: area.x + i % columns * w, y: area.y + i / columns * h, w, h }).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Rect = Rect { x: 0, y: 0, w: 1920, h: 1080 };

    fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn chaque_nouvelle_fenetre_a_sa_place() {
        let screen = Rect { x: 0, y: 0, w: 1920, h: 1080 };
        let wanted = Rect { x: 272, y: 16, w: 340, h: 200 };
        let mut open = vec![Rect { x: 16, y: 16, w: 256, h: 700 }];
        let mut places = Vec::new();
        for _ in 0..22 {
            let (x, y) = free_place(wanted, &open, screen);
            places.push((x, y));
            // La fenêtre grandit une fois son contenu affiché.
            open.push(Rect { x, y, w: 340, h: 700 });
        }
        assert_eq!(places[..4], [(272, 16), (620, 16), (968, 16), (1316, 16)], "côte à côte");
        assert_eq!(places[4], (304, 48), "puis en cascade");
        let unique: std::collections::HashSet<_> = places.iter().collect();
        assert_eq!(unique.len(), 22);
        assert!(places.iter().all(|(x, y)| x + 340 <= 1920 && y + 200 <= 1080));
        // Une fenêtre rangée ailleurs par le joueur laisse sa colonne libre, un petit écran ne bloque rien.
        assert_eq!(free_place(wanted, &[Rect { x: 1500, y: 600, w: 340, h: 300 }], screen), (272, 16));
        let small = Rect { x: 0, y: 0, w: 600, h: 210 };
        assert_eq!(free_place(wanted, &[Rect { x: 272, y: 16, w: 340, h: 200 }], small), (272, 16));
    }
    #[test]
    fn colle_au_bord_droit_du_voisin() {
        assert_eq!(snap(r(309, 100, 200, 100), &[r(100, 100, 200, 300)], &[S], 12), r(300, 100, 200, 100));
    }
    #[test]
    fn ne_colle_pas_a_12_px() {
        assert_eq!(snap(r(312, 500, 200, 100), &[r(100, 480, 200, 300)], &[S], 12).x, 312);
    }
    #[test]
    fn ignore_un_voisin_loin_en_hauteur() {
        assert_eq!(snap(r(309, 700, 200, 100), &[r(100, 100, 200, 300)], &[S], 12).x, 309);
    }
    #[test]
    fn colle_au_bord_de_l_ecran() {
        assert_eq!(snap(r(1715, 5, 200, 100), &[], &[S], 12), r(1720, 0, 200, 100));
    }
    #[test]
    fn prend_le_bord_le_plus_proche() {
        assert_eq!(snap(r(306, 100, 200, 100), &[r(100, 100, 200, 100), r(311, 210, 50, 50)], &[S], 12).x, 300 + 11);
        assert_eq!(snap(r(305, 100, 200, 100), &[r(100, 100, 200, 100), r(311, 210, 50, 50)], &[S], 12).x, 300);
    }
    #[test]
    fn groupe_de_proche_en_proche() {
        let rects = [r(0, 0, 100, 100), r(100, 0, 100, 100), r(200, 50, 100, 100), r(500, 0, 100, 100)];
        assert_eq!(attached_group(&rects, 0), vec![1, 2]);
    }
    #[test]
    fn un_simple_coin_n_attache_pas() {
        assert!(attached_group(&[r(0, 0, 100, 100), r(100, 100, 100, 100)], 0).is_empty());
    }
    #[test]
    fn revient_si_ecran_debranche() {
        assert_eq!(bring_back(r(2500, 200, 300, 400), &[S]), r(1604, 200, 300, 400));
    }
    #[test]
    fn ne_bouge_pas_si_visible() {
        assert_eq!(bring_back(r(1700, 200, 300, 400), &[S]), r(1700, 200, 300, 400));
        // Barre et fenêtre repliée, au bord et sur un deuxième écran.
        let second = Rect { x: 1920, ..S };
        for (x, w) in [(0, 48), (1872, 48), (2500, 48), (3000, 38)] {
            assert_eq!(bring_back(r(x, 0, w, 600), &[S, second]), r(x, 0, w, 600));
        }
    }
    #[test]
    fn ecran_du_joueur() {
        let left = r(-1920, 0, 1920, 1080);
        let at = |game, cursor| player_screen(game, cursor, &[S, left]).unwrap();
        assert_eq!(at(Some(r(-1900, 10, 800, 600)), Some((5, 5))), left, "le jeu passe avant la souris");
        assert_eq!(at(None, Some((-5, 5))), left);
        assert_eq!(at(None, None), S);
        assert_eq!(player_screen(None, Some((1, 1)), &[]), None);
    }
    #[test]
    fn rangements() {
        assert_eq!(arrange(Layout::Row, 3, S), [r(0, 0, 640, 1080), r(640, 0, 640, 1080), r(1280, 0, 640, 1080)]);
        assert_eq!(arrange(Layout::Grid, 4, S), [r(0, 0, 960, 540), r(960, 0, 960, 540), r(0, 540, 960, 540), r(960, 540, 960, 540)]);
        // Cinq fenêtres : grille de 3 × 2, toutes de la même taille pour le clic partout.
        let five = arrange(Layout::Grid, 5, S);
        assert!(five.iter().all(|w| (w.w, w.h) == (640, 540)) && five[4] == r(640, 540, 640, 540));
        assert_eq!(arrange(Layout::Main, 3, S), [r(0, 0, 1440, 1080), r(1440, 0, 480, 540), r(1440, 540, 480, 540)]);
        for kind in [Layout::Row, Layout::Grid, Layout::Main] {
            assert_eq!(arrange(kind, 1, S), [S]);
            assert!(arrange(kind, 0, S).is_empty());
        }
    }
    #[test]
    fn plus_grande_que_l_ecran() {
        assert_eq!(bring_back(r(-3000, 0, 2500, 400), &[S]), r(16, 16, 2500, 400));
    }
}
