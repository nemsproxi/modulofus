use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    fn right(&self) -> i32 {
        self.x + self.w
    }
    fn bottom(&self) -> i32 {
        self.y + self.h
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
pub fn bring_back(rect: Rect, screens: &[Rect]) -> Rect {
    const MARGIN: i32 = 16;
    let title = Rect { h: rect.h.min(40), ..rect };
    let visible = screens.iter().any(|s| {
        let (x, y) = title.overlap(s);
        x >= 60 && y >= 20
    });
    let Some(main) = screens.first().filter(|_| !visible) else { return rect };
    let fit = |pos: i32, size: i32, start: i32, len: i32| {
        let (min, max) = (start + MARGIN, start + len - size - MARGIN);
        pos.clamp(min, max.max(min))
    };
    Rect { x: fit(rect.x, rect.w, main.x, main.w), y: fit(rect.y, rect.h, main.y, main.h), ..rect }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Rect = Rect { x: 0, y: 0, w: 1920, h: 1080 };

    fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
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
    }
    #[test]
    fn plus_grande_que_l_ecran() {
        assert_eq!(bring_back(r(-3000, 0, 2500, 400), &[S]), r(16, 16, 2500, 400));
    }
}
