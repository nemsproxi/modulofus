//! Chiffres du jeu reconnus à leur dessin, sans la lecture de texte de Windows.
//!
//! Elle perd souvent un chiffre isolé : « 7 905 » devient « 905 ». Les nombres qu'elle a bien lus montrent comment le jeu dessine
//! chaque chiffre, avec sa vraie police ; les autres se comparent à eux. Rien n'est affirmé tant que les dix chiffres ne sont pas
//! connus : un 8 jamais vu passerait pour un 3.

use crate::screen::Image;
use std::collections::HashMap;

/// Un chiffre est ramené à cette grille, centré : 12 points de haut pour le chiffre, quelle que soit la taille de la fenêtre.
const WIDE: usize = 14;
const TALL: usize = 16;
const HEIGHT: f32 = 12.0;
/// Écart entre deux dessins : 0 pour le même, 1 quand ils n'ont rien en commun. Mesuré sur sept polices, aux tailles du jeu : moins
/// de 0,034 pour un même chiffre, plus de 0,046 entre un 6 et un 8.
const LIKE: f32 = 0.035;
/// Un autre chiffre à moins que ça, ou presque aussi près que le meilleur, et rien n'est affirmé.
const DOUBT: f32 = 0.045;
/// Encre traversée entre deux chiffres qui se touchent, en hauteurs de chiffre. Aux petites tailles, « 00 » n'a pas de vide au milieu.
const THIN: f32 = 0.45;
/// Dessins gardés pour un même chiffre : il n'est jamais lissé deux fois pareil.
const KEPT: usize = 12;

/// Colonnes d'un chiffre ou d'un groupe : la première, et celle d'après la dernière.
pub type Span = (usize, usize);

type Glyph = [f32; WIDE * TALL];

fn gap(a: &Glyph, b: &Glyph) -> f32 {
    let (mut apart, mut all) = (0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        apart += (x - y) * (x - y);
        all += x * x + y * y;
    }
    if all > 0.0 { apart / all } else { 1.0 }
}

/// Ce dessin est tout autant un autre chiffre : `mine` et `other`, écarts avec le chiffre lu et avec un autre. Dans une police aux
/// chiffres voisins, le bon reste bien plus près.
fn rivals(mine: f32, other: f32) -> bool {
    other < LIKE && other < 4.0 * mine.max(0.005)
}

/// Encre d'un nombre : 0 pour le fond de la ligne, 1 pour le plus clair du chiffre.
pub struct Strip {
    w: usize,
    h: usize,
    ink: Vec<f32>,
    /// Hauteur d'un chiffre, en points.
    tall: f32,
}

impl Strip {
    /// `area` : gauche, haut, droite, bas. `ground` : fond de chaque ligne de points, à partir du haut.
    pub fn new(image: &Image, (left, top, right, bottom): (usize, usize, usize, usize), ground: &[i32], tall: f32) -> Option<Self> {
        if left >= right || top >= bottom || right > image.w || bottom > image.h || ground.len() != bottom - top || tall < 4.0 {
            return None;
        }
        let row = |y: usize| (left..right).map(move |x| (light(image, x, y) - ground[y - top]).abs() as f32);
        let mut ink: Vec<f32> = (top..bottom).flat_map(row).collect();
        let peak = ink.iter().copied().fold(0.0, f32::max);
        if peak < 90.0 {
            return None;
        }
        ink.iter_mut().for_each(|v| *v /= peak);
        Some(Self { w: right - left, h: bottom - top, ink, tall })
    }

    fn column(&self, x: usize) -> f32 {
        (0..self.h).map(|y| self.ink[y * self.w + x]).sum()
    }

    /// Suites de colonnes marquées, séparées par plus de `blank` colonnes vides.
    pub fn runs(&self, blank: f32) -> Vec<Span> {
        let mut runs: Vec<Span> = Vec::new();
        for x in (0..self.w).filter(|x| self.column(*x) > 0.35) {
            match runs.last_mut() {
                Some((_, end)) if (x - *end) as f32 <= blank => *end = x + 1,
                _ => runs.push((x, x + 1)),
            }
        }
        runs
    }

    fn glyph(&self, from: usize, to: usize) -> Glyph {
        let (mut sum, mut cx, mut cy) = (0.0, 0.0, 0.0);
        for y in 0..self.h {
            for x in from..to {
                let v = self.ink[y * self.w + x];
                (sum, cx, cy) = (sum + v, cx + v * x as f32, cy + v * y as f32);
            }
        }
        let mut out = [0.0; WIDE * TALL];
        if sum <= 0.0 {
            return out;
        }
        let (cx, cy, step) = (cx / sum, cy / sum, self.tall / HEIGHT);
        let at = |x: i32, y: i32| if x >= from as i32 && x < to as i32 && y >= 0 && y < self.h as i32 { self.ink[y as usize * self.w + x as usize] } else { 0.0 };
        for (i, v) in out.iter_mut().enumerate() {
            let x = cx + ((i % WIDE) as f32 - (WIDE - 1) as f32 / 2.0) * step;
            let y = cy + ((i / WIDE) as f32 - (TALL - 1) as f32 / 2.0) * step;
            let (left, top) = (x.floor(), y.floor());
            let (fx, fy, left, top) = (x - left, y - top, left as i32, top as i32);
            *v = (at(left, top) * (1.0 - fx) + at(left + 1, top) * fx) * (1.0 - fy) + (at(left, top + 1) * (1.0 - fx) + at(left + 1, top + 1) * fx) * fy;
        }
        out
    }

    /// Encre qu'une coupe à cet endroit traverserait.
    fn crossed(&self, at: usize) -> f32 {
        self.column(at).min(self.column(at - 1))
    }

    /// Façons de couper cette suite en `count` chiffres, là où il n'y a pas trop d'encre.
    fn splits(&self, (from, to): Span, count: usize) -> Vec<Vec<Span>> {
        let fits = |a: usize, b: usize| b > a && (0.2..1.0).contains(&((b - a) as f32 / self.tall));
        match count {
            1 => if fits(from, to) { vec![vec![(from, to)]] } else { Vec::new() },
            _ => (from + 1..to).filter(|cut| fits(from, *cut) && self.crossed(*cut) <= THIN * self.tall).flat_map(|cut| {
                self.splits((cut, to), count - 1).into_iter().map(move |mut rest| {
                    rest.insert(0, (from, cut));
                    rest
                })
            }).collect(),
        }
    }

    /// Les groupes de trois chiffres sont au moins aussi écartés que les chiffres d'un même groupe : un « 1 » laisse du vide autour de lui.
    fn spaced(&self, digits: &[Span]) -> bool {
        let (mut between, mut within) = (usize::MAX, 0);
        for (i, two) in digits.windows(2).enumerate() {
            let gap = two[1].0 - two[0].1;
            if (digits.len() - 1 - i).is_multiple_of(3) {
                between = between.min(gap);
            } else {
                within = within.max(gap);
            }
        }
        between >= within && between as f32 > 0.25 * self.tall
    }
}

/// Un nombre dessiné. `runs` : ses chiffres, dont certains peuvent se toucher.
pub struct Number {
    pub strip: Strip,
    pub runs: Vec<Span>,
}

/// Clarté d'un point, sur 765.
pub(crate) fn light(image: &Image, x: usize, y: usize) -> i32 {
    image.pixels[(y * image.w + x) * 4..][..3].iter().map(|v| i32::from(*v)).sum()
}

fn digits(text: &str) -> impl Iterator<Item = usize> + '_ {
    text.bytes().map(|b| usize::from(b - b'0'))
}

/// Place de chaque chiffre de ce nombre, coupé là où il y a le moins d'encre. `None` si le dessin n'a pas cette forme.
fn parts(Number { strip, runs }: &Number, text: &str) -> Option<Vec<Span>> {
    // Pour chaque compte de chiffres déjà placés : l'encre traversée, et les places.
    let mut placed: HashMap<usize, (f32, Vec<Span>)> = HashMap::from([(0, (0.0, Vec::new()))]);
    for run in runs {
        let cuts: Vec<(f32, Vec<Span>)> = (1..=3).filter_map(|count| {
            let cost = |parts: &Vec<Span>| parts[1..].iter().map(|p| strip.crossed(p.0)).sum::<f32>();
            strip.splits(*run, count).into_iter().map(|parts| (cost(&parts), parts)).min_by(|a, b| a.0.total_cmp(&b.0))
        }).collect();
        let mut next: HashMap<usize, (f32, Vec<Span>)> = HashMap::new();
        for (count, (ink, before)) in &placed {
            for (cost, cut) in &cuts {
                let (total, ink) = (count + cut.len(), ink + cost);
                if total <= text.len() && next.get(&total).is_none_or(|n| ink < n.0) {
                    next.insert(total, (ink, [before.as_slice(), cut].concat()));
                }
            }
        }
        placed = next;
    }
    placed.remove(&text.len()).map(|p| p.1).filter(|digits| strip.spaced(digits))
}

/// Dessins connus de chaque chiffre.
#[derive(Clone, Debug, Default)]
pub struct Figures {
    known: [Vec<Glyph>; 10],
}

impl Figures {
    /// Les dix chiffres sont connus.
    pub fn ready(&self) -> bool {
        self.known.iter().all(|k| !k.is_empty())
    }

    /// Ce nombre est écrit là, c'est certain.
    pub fn learn(&mut self, drawn: &Number, number: u64) {
        let text = number.to_string();
        let Some(parts) = parts(drawn, &text) else { return };
        for ((from, to), digit) in parts.into_iter().zip(digits(&text)) {
            let glyph = drawn.strip.glyph(from, to);
            // Le même dessin sous deux noms : l'une des deux lectures est fausse, et rien ne dit laquelle.
            let mine = self.known[digit].iter().map(|k| gap(k, &glyph)).fold(1.0, f32::min);
            let mut clash = false;
            for (_, known) in self.known.iter_mut().enumerate().filter(|(d, _)| *d != digit) {
                let before = known.len();
                known.retain(|k| !rivals(mine, gap(k, &glyph)));
                clash |= known.len() < before;
            }
            let known = &mut self.known[digit];
            if !clash && known.iter().all(|k| gap(k, &glyph) > LIKE / 10.0) {
                // Les plus anciens viennent peut-être d'une autre taille de fenêtre.
                if known.len() == KEPT {
                    known.remove(0);
                }
                known.push(glyph);
            }
        }
    }

    /// Ce que le dessin dit d'un nombre lu : confirmé, démenti, ou rien de sûr. Seuls les chiffres de ce nombre ont à être connus.
    pub fn check(&self, drawn: &Number, number: u64) -> Option<bool> {
        let text = number.to_string();
        let mut sure = true;
        for (part, digit) in parts(drawn, &text)?.into_iter().zip(digits(&text)) {
            let glyph = drawn.strip.glyph(part.0, part.1);
            let near = |d: usize| self.known[d].iter().map(|k| gap(k, &glyph)).fold(1.0, f32::min);
            let (mine, other) = (near(digit), (0..10).filter(|d| *d != digit).map(near).fold(1.0, f32::min));
            // Rien à voir avec ce chiffre, déjà vu pourtant, et bien plus près d'un autre.
            let foreign = !self.known[digit].is_empty() && mine > 0.06 && other < mine / 3.0;
            if foreign || rivals(mine, other) {
                return Some(false);
            }
            sure &= mine < LIKE && other > mine.max(DOUBT);
        }
        sure.then_some(true)
    }

    /// Le dessin dit autre chose que ce nombre lu.
    pub fn denies(&self, drawn: &Number, number: u64) -> bool {
        // Plus de chiffres dessinés que lus : le début du nombre manque.
        let short = drawn.runs.len() > number.to_string().len();
        short || self.check(drawn, number) == Some(false) || self.read(drawn).is_some_and(|d| d != number)
    }

    /// Nombre dessiné. `None` au moindre doute.
    pub fn read(&self, Number { strip, runs }: &Number) -> Option<u64> {
        if !self.ready() || runs.is_empty() || runs.len() > 12 {
            return None;
        }
        let (mut text, mut places) = (String::new(), Vec::new());
        for run in runs {
            let (part, digits) = self.run(strip, *run)?;
            text += &part;
            places.extend(digits);
        }
        text.parse().ok().filter(|_| !text.starts_with('0') && strip.spaced(&places))
    }

    /// Un à trois chiffres qui se touchent peut-être, et leurs places. Une seule façon de les lire doit convenir.
    fn run(&self, strip: &Strip, run: Span) -> Option<(String, Vec<Span>)> {
        let mut seen: HashMap<Span, Vec<(usize, f32)>> = HashMap::new();
        let mut near = |part: Span| -> Vec<(usize, f32)> {
            if let Some(near) = seen.get(&part) {
                return near.clone();
            }
            let glyph = strip.glyph(part.0, part.1);
            let near: Vec<(usize, f32)> = self.known.iter().enumerate().map(|(d, known)| (d, known.iter().map(|k| gap(k, &glyph)).fold(1.0, f32::min))).filter(|n| n.1 < DOUBT).collect();
            seen.insert(part, near.clone());
            near
        };
        let mut found: Option<(String, f32, Vec<Span>)> = None;
        for parts in (1..=3).flat_map(|count| strip.splits(run, count)) {
            let mut texts = vec![(String::new(), 0.0f32)];
            for part in &parts {
                let near = near(*part);
                texts = texts.iter().flat_map(|(text, worst)| near.iter().map(move |(d, gap)| (format!("{text}{d}"), worst.max(*gap)))).collect();
                if texts.is_empty() {
                    break;
                }
            }
            for (text, worst) in texts {
                match &found {
                    Some((same, ..)) if *same != text => return None,
                    Some((_, best, _)) if *best <= worst => {}
                    _ => found = Some((text, worst, parts.clone())),
                }
            }
        }
        found.filter(|(_, worst, _)| *worst < LIKE).map(|(text, _, parts)| (text, parts))
    }
}
