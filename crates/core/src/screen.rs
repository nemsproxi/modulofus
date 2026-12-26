//! Reconnaît les objets et les prix dans le texte lu à l'écran. Rien ici ne touche au jeu.
//!
//! Repères de Dofus 3 : le nom d'un objet est juste au-dessus de « Niv. 80 », aligné à gauche ; son prix moyen suit
//! plus bas ; à l'HDV, un tableau « Lot / Prix » donne une ligne par offre. Au moindre doute, rien n'est retenu.

use crate::catalog::{fold, Catalog, ItemId};
use crate::prices::LOTS;
use std::collections::BTreeMap;

/// Mot lu, avec sa place dans l'image.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Word {
    fn right(&self) -> f32 {
        self.x + self.w
    }
    fn middle(&self) -> f32 {
        self.y + self.h / 2.0
    }
}

pub type Line = Vec<Word>;

/// Image en couleurs, 4 octets par pixel (bleu, vert, rouge, inutilisé).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub pixels: Vec<u8>,
}

impl Image {
    /// Même contenu dans cette partie : inutile de la relire.
    pub fn same(&self, other: &Image, (x, y, w, h): (f32, f32, f32, f32)) -> bool {
        let (left, right) = (x.clamp(0.0, self.w as f32) as usize, (x + w).clamp(0.0, self.w as f32) as usize);
        let rows = y.clamp(0.0, self.h as f32) as usize..(y + h).clamp(0.0, self.h as f32) as usize;
        let row = |y: usize| (y * self.w + left) * 4..(y * self.w + right.max(left)) * 4;
        (self.w, self.h) == (other.w, other.h) && rows.into_iter().all(|y| self.pixels.get(row(y)) == other.pixels.get(row(y)))
    }

    /// Même contenu, sauf peut-être dans `hole` : un curseur qui clignote n'est pas un changement.
    pub fn same_around(&self, other: &Image, (x, y, w, h): (f32, f32, f32, f32), hole: (f32, f32, f32, f32)) -> bool {
        // Bords du trou ramenés dans la partie : sans trou, il est vide.
        // `clamp` arrête l'appli si la place est vide ou à l'envers.
        let within = |v: f32, from: f32, size: f32| v.min(from + size).max(from);
        let (left, right) = (within(hole.0, x, w), within(hole.0 + hole.2, x, w));
        let (top, bottom) = (within(hole.1, y, h), within(hole.1 + hole.3, y, h));
        let parts = [(x, y, w, top - y), (x, bottom, w, y + h - bottom), (x, top, left - x, bottom - top), (right, top, x + w - right, bottom - top)];
        (self.w, self.h) == (other.w, other.h) && parts.into_iter().all(|part| self.same(other, part))
    }

    /// Morceau agrandi : la lecture se trompe moins sur des chiffres plus gros. Le morceau est ramené dans l'image.
    pub fn enlarge(&self, x: f32, y: f32, w: f32, h: f32, scale: f32) -> (Image, f32, f32) {
        let (left, top) = (x.clamp(0.0, self.w as f32) as usize, y.clamp(0.0, self.h as f32) as usize);
        let right = ((x + w).clamp(0.0, self.w as f32) as usize).max(left);
        let bottom = ((y + h).clamp(0.0, self.h as f32) as usize).max(top);
        let (cw, ch) = (right - left, bottom - top);
        let (nw, nh) = ((cw as f32 * scale) as usize, (ch as f32 * scale) as usize);
        let mut pixels = vec![0; nw * nh * 4];
        // Pour chaque point : ses deux voisins, et le poids du second sur 256.
        let steps = |n: usize, max: usize| -> Vec<(usize, usize, u32)> {
            let at = |i: usize| ((i as f32 + 0.5) / scale - 0.5).max(0.0);
            (0..n).map(|i| (at(i) as usize, at(i))).map(|(a, p)| (a.min(max - 1), (a + 1).min(max - 1), (p.fract() * 256.0) as u32)).collect()
        };
        if nw > 0 && nh > 0 {
            let columns = steps(nw, cw);
            // Chaque ligne de l'image est étirée une seule fois, puis mélangée à sa voisine.
            let stretch = |y: usize, out: &mut [u16]| {
                let row = &self.pixels[((top + y) * self.w + left) * 4..][..cw * 4];
                for (pixel, &(x0, x1, fx)) in out.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
                    let (a, b) = (&row[x0 * 4..][..4], &row[x1 * 4..][..4]);
                    for c in 0..4 {
                        pixel[c] = (u32::from(a[c]) * (256 - fx) + u32::from(b[c]) * fx) as u16;
                    }
                }
            };
            let (mut up, mut down) = ((usize::MAX, vec![0u16; nw * 4]), (usize::MAX, vec![0u16; nw * 4]));
            for ((y0, y1, fy), out) in steps(nh, ch).into_iter().zip(pixels.chunks_exact_mut(nw * 4)) {
                if up.0 != y0 {
                    std::mem::swap(&mut up, &mut down);
                }
                for (line, y) in [(&mut up, y0), (&mut down, y1)] {
                    if line.0 != y {
                        stretch(y, &mut line.1);
                        line.0 = y;
                    }
                }
                for ((pixel, a), b) in out.iter_mut().zip(&up.1).zip(&down.1) {
                    *pixel = ((u32::from(*a) * (256 - fy) + u32::from(*b) * fy) >> 16) as u8;
                }
            }
        }
        (Image { w: nw, h: nh, pixels }, left as f32, top as f32)
    }
}

/// Ramène des mots lus dans un morceau agrandi à leur place dans l'image d'origine.
pub fn replace(lines: Vec<Line>, x: f32, y: f32, scale: f32) -> Vec<Line> {
    let back = |w: Word| Word { x: x + w.x / scale, y: y + w.y / scale, w: w.w / scale, h: w.h / scale, ..w };
    lines.into_iter().map(|l| l.into_iter().map(back).collect()).collect()
}

/// Endroit de l'écran où un objet est vu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Infobulle au survol, ou épinglée.
    Tip,
    /// Fiche ouverte à l'HDV, avec ses offres.
    Market,
    /// Ligne de la liste de l'HDV.
    List,
}

/// Objet reconnu à l'écran.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub item: ItemId,
    /// Prix moyen à l'unité.
    pub average: Option<u64>,
    /// Lot et prix le plus bas. `None` : « Aucune offre ».
    pub offers: BTreeMap<u32, Option<u64>>,
    /// Exemplaires en inventaire, en banque et en havre-sac.
    pub owned: Option<u64>,
    pub kind: Kind,
    /// Coin haut gauche du nom, et hauteur du texte.
    pub x: f32,
    pub y: f32,
    pub h: f32,
}

/// Achat ou vente annoncé dans le chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatTrade {
    pub item: ItemId,
    pub quantity: u64,
    pub price: u64,
    pub bought: bool,
    /// Heure affichée, en minutes depuis minuit.
    pub minute: u32,
}

/// Sans les espaces ni les lettres que la lecture confond. `folded` : déjà simplifié.
pub(crate) fn skeleton(folded: &str, out: &mut Vec<char>) {
    let swap = |c| match c {
        '1' | 'l' | 'j' => 'i',
        '0' => 'o',
        '5' => 's',
        c => c,
    };
    out.clear();
    out.extend(folded.chars().filter(|c| *c != ' ').map(swap));
}

/// Lettres de différence. `None` au-delà de `most` : la plupart des noms sont écartés en quelques lettres.
fn differs(a: &[char], b: &[char], most: usize, row: &mut Vec<usize>) -> Option<usize> {
    row.clear();
    row.extend(0..=b.len());
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        let mut least = row[0];
        for (j, y) in b.iter().enumerate() {
            let next = (corner + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], next);
            least = least.min(next);
        }
        if least > most {
            return None;
        }
    }
    Some(row[b.len()]).filter(|n| *n <= most)
}

pub(crate) fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    differs(&a, &b, usize::MAX, &mut Vec::new()).unwrap_or(usize::MAX)
}

/// Retrouve un objet malgré quelques lettres mal lues. `None` si deux objets se ressemblent trop.
pub fn identify(catalog: &Catalog, name: &str, level: Option<u16>) -> Option<ItemId> {
    let name = name.trim_matches(|c: char| !c.is_alphanumeric());
    let folded = fold(name);
    if folded.is_empty() {
        return None;
    }
    let mut same = catalog.items().filter(|i| i.folded == folded);
    if let Some(level) = level {
        if let Some(item) = same.clone().find(|i| i.level == level) {
            return Some(item.id);
        }
    }
    if let Some(first) = same.next() {
        // Un seul objet porte ce nom : c'est le niveau qui est mal lu. Sinon, on ne devine pas.
        return same.next().is_none().then_some(first.id);
    }
    let (mut wanted, mut other, mut row) = (Vec::new(), Vec::new(), Vec::new());
    skeleton(&folded, &mut wanted);
    if wanted.len() < 5 {
        return None;
    }
    let most = (wanted.len() / 8).clamp(1, 3);
    let size = |letters: &[char]| letters.iter().map(|c| c.len_utf8()).sum::<usize>();
    let mine = size(&wanted);
    // Le meilleur, et le suivant : un nom presque aussi proche fait douter.
    let mut best: Option<(usize, ItemId)> = None;
    let mut second = usize::MAX;
    for item in catalog.items().filter(|i| level.is_none_or(|l| i.level == l)) {
        // Les espaces ne comptent pas, mais un nom plus court que ça l'est forcément trop.
        if item.folded.len() + 3 < mine {
            continue;
        }
        skeleton(&item.folded, &mut other);
        if size(&other).abs_diff(mine) > 3 {
            continue;
        }
        let Some(errors) = differs(&other, &wanted, most + 1, &mut row) else { continue };
        if best.is_none_or(|b| (errors, item.id) < b) {
            second = best.map_or(second, |b| b.0);
            best = Some((errors, item.id));
        } else {
            second = second.min(errors);
        }
    }
    best.filter(|(errors, _)| *errors <= most && second >= errors + 2).map(|(_, id)| id).or_else(|| blurred(catalog, &wanted, level?))
}

/// Lettres que Windows coupe ou colle aux petites tailles, déjà ramenées par `skeleton` : ce qui est lu, puis ce qui est écrit.
/// « Usk » est lu « LJsk », « I-Jsk » ou « Cisk ».
const BLURS: [(&[char], &[char]); 4] = [(&['i', 'i'], &['u']), (&['c', 'i'], &['u']), (&['r', 'n'], &['m']), (&['m'], &['r', 'n'])];

/// `read` est ce nom, à `left` confusions près, et rien d'autre.
fn blur(read: &[char], name: &[char], left: usize) -> bool {
    if read.is_empty() && name.is_empty() {
        return true;
    }
    let same = read.first().is_some_and(|c| name.first() == Some(c)) && blur(&read[1..], &name[1..], left);
    same || left > 0 && BLURS.iter().any(|(seen, real)| read.starts_with(seen) && name.starts_with(real) && blur(&read[seen.len()..], &name[real.len()..], left - 1))
}

/// Le seul objet de ce niveau dont le nom explique toute la lecture, et loin de tous les autres.
fn blurred(catalog: &Catalog, wanted: &[char], level: u16) -> Option<ItemId> {
    let near: Vec<(ItemId, Vec<char>)> = catalog.items().filter(|i| i.level == level).map(|i| {
        let mut name = Vec::new();
        skeleton(&i.folded, &mut name);
        (i.id, name)
    }).filter(|(_, name)| name.len().abs_diff(wanted.len()) <= 3).collect();
    let mut fits = near.iter().filter(|(_, name)| blur(wanted, name, 2));
    let (id, name) = fits.next().filter(|_| fits.next().is_none())?;
    let mut row = Vec::new();
    let errors = differs(name, wanted, usize::MAX, &mut row)?;
    near.iter().all(|(other, name)| other == id || differs(name, wanted, errors + 1, &mut row).is_none()).then_some(*id)
}

/// Montant écrit en groupes de trois chiffres. Le symbole du kama est souvent lu « K » ou « * ».
fn amount<'a>(words: impl Iterator<Item = &'a Word>) -> Option<(u64, f32)> {
    // Chaque groupe de chiffres, et l'endroit où il finit.
    let mut groups: Vec<(String, f32)> = Vec::new();
    let mut words = words.peekable();
    while let Some(word) = words.next() {
        // Le cadre d'un mot déborde parfois sur le symbole du kama qui le suit.
        let limit = words.peek().map_or(f32::MAX, |next| next.x.max(word.x));
        let text = word.text.as_str();
        // Étoile, icône ou deux-points avant le nombre.
        if groups.is_empty() && !text.chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        let text = if groups.is_empty() { text.trim_start_matches(':') } else { text };
        let digits: String = text.chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '\u{202f}' | '\u{a0}')).collect();
        let rest = &text[digits.len()..];
        if !digits.starts_with(|c: char| c.is_ascii_digit()) {
            break;
        }
        if rest.chars().count() > 1 || rest.chars().any(|c| c.is_ascii_digit()) {
            return None;
        }
        let end = word.right().min(limit) - if rest.is_empty() { 0.0 } else { word.w / text.chars().count() as f32 };
        groups.extend(digits.split(|c: char| !c.is_ascii_digit()).filter(|g| !g.is_empty()).map(|g| (g.to_string(), end)));
        if !rest.is_empty() {
            break;
        }
    }
    // Le symbole du kama est parfois lu comme un chiffre isolé après le prix.
    if groups.len() > 1 && groups.last().is_some_and(|(g, _)| g.len() == 1) {
        groups.pop();
    }
    // « 1774 000 » : une espace n'a pas été vue, le nombre reste le bon.
    let ok = !groups.is_empty() && groups.iter().skip(1).all(|(g, _)| g.len() == 3);
    let end = groups.last()?.1;
    let value = groups.iter().map(|(g, _)| g.as_str()).collect::<String>().parse().ok().filter(|v| *v > 0)?;
    ok.then_some((value, end))
}

struct Header {
    /// `None` : un titre est là, mais son objet n'est pas reconnu. Ce qui suit ne doit pas aller à un autre.
    item: Option<ItemId>,
    x: f32,
    y: f32,
    h: f32,
    /// Haut de la ligne « Niv. ».
    level_y: f32,
}

fn digits_or_one(text: &str) -> Option<u16> {
    match text {
        "l" | "I" | "|" => Some(1),
        t => t.parse().ok().filter(|n| *n <= 200),
    }
}

/// Coupe une ligne là où un grand vide sépare deux colonnes.
fn columns(lines: &[Line]) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    for line in lines {
        let mut words = line.clone();
        words.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut part: Line = Vec::new();
        for word in words {
            if part.last().is_some_and(|p: &Word| word.x - p.right() > 2.4 * word.h.max(p.h)) {
                out.push(std::mem::take(&mut part));
            }
            part.push(word);
        }
        if !part.is_empty() {
            out.push(part);
        }
    }
    out
}

fn headers(lines: &[Line], catalog: &Catalog) -> Vec<Header> {
    let mut found = Vec::new();
    for line in lines {
        for (i, anchor) in line.iter().enumerate() {
            let text = anchor.text.to_lowercase();
            let Some(rest) = text.strip_prefix("niveau").or_else(|| text.strip_prefix("niv")) else { continue };
            let text_is_word = text.starts_with("niveau");
            let rest = rest.trim_start_matches('.');
            let level = if rest.is_empty() {
                line.get(i + 1).and_then(|w| digits_or_one(w.text.trim_end_matches(['•', '.', ','])))
            } else {
                digits_or_one(rest)
            };
            let Some(level) = level else { continue };
            let h = anchor.h;
            let above = |l: &&Line| {
                let gap = anchor.middle() - l[0].middle();
                (l[0].x - anchor.x).abs() <= 0.9 * h && (0.55 * h..=4.0 * h).contains(&gap)
            };
            let mut names: Vec<&Line> = lines.iter().filter(above).collect();
            names.sort_by(|a, b| b[0].y.total_cmp(&a[0].y));
            let text = |l: &Line| l.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
            let Some(near) = names.first() else {
                if !text_is_word {
                    found.push(Header { item: None, x: anchor.x, y: anchor.y, h, level_y: anchor.y });
                }
                continue;
            };
            // Un nom long peut tenir sur deux lignes.
            let both = names.get(1).map(|top| (format!("{} {}", text(top), text(near)), top[0].y));
            let single = identify(catalog, &text(near), Some(level)).map(|id| (id, near[0].y));
            let double = || both.and_then(|(name, y)| Some((identify(catalog, &name, Some(level))?, y)));
            match single.or_else(double) {
                Some((item, y)) => found.push(Header { item: Some(item), x: near[0].x, y, h, level_y: anchor.y }),
                // « Niveau 50 » écrit en entier fait partie des conditions d'un objet, pas d'un titre.
                None if !text_is_word => found.push(Header { item: None, x: near[0].x, y: near[0].y, h, level_y: anchor.y }),
                None => {}
            }
        }
    }
    found
}

fn is(word: &Word, text: &str) -> bool {
    fold(&word.text) == text
}

/// Mots sur la même ligne visuelle, de gauche à droite.
fn band<'a>(words: &'a [Word], anchor: &Word, left: f32, right: f32) -> Vec<&'a Word> {
    let close = |w: &&Word| (left..right).contains(&w.x) && (w.middle() - anchor.middle()).abs() <= (0.6 * anchor.h).max(3.0);
    let mut found: Vec<&Word> = words.iter().filter(close).collect();
    found.sort_by(|a, b| a.x.total_cmp(&b.x));
    found
}

/// Offres d'une fiche de l'HDV. `gear` : un équipement se vend à l'unité, une ligne par exemplaire.
fn offers(words: &[Word], lot: &Word, price: &Word, gear: bool) -> BTreeMap<u32, Option<u64>> {
    let h = lot.h;
    let split = lot.x + (price.x - lot.x) * 0.45;
    let left = lot.x - 2.0 * h;
    let below = |w: &&Word| w.middle() > lot.middle() + h && w.middle() < lot.middle() + 60.0 * h;
    let button = |w: &&Word| w.x > price.x && fold(&w.text).starts_with("achet");
    let none = |w: &&Word| w.x > split && w.x < price.x + 20.0 * h && is(w, "aucune");
    let number = |w: &&Word| (left..split).contains(&w.x) && w.text.starts_with(|c: char| c.is_ascii_digit());
    // Une ligne se repère à son bouton, à « Aucune offre » ou à la taille de son lot.
    let mut rows: Vec<&Word> = Vec::new();
    for find in [&button as &dyn Fn(&&Word) -> bool, &none, &number] {
        for w in words.iter().filter(below).filter(|w| find(w)) {
            if rows.iter().all(|r| (r.middle() - w.middle()).abs() > 1.2 * h) {
                rows.push(w);
            }
        }
    }
    rows.sort_by(|a, b| a.middle().total_cmp(&b.middle()));
    let size = |row: &Word| {
        let cells = band(words, row, left, split);
        let one = cells.len() == 1 && matches!(cells[0].text.as_str(), "l" | "I" | "|");
        let read = if one { Some(1) } else { amount(cells.into_iter()).map(|(n, _)| n) };
        read.and_then(|n| u32::try_from(n).ok()).filter(|n| LOTS.contains(n))
    };
    let mut sizes: Vec<Option<u32>> = rows.iter().map(|r| size(r)).collect();
    if gear {
        sizes.iter_mut().for_each(|s| *s = Some(1));
    } else if rows.len() == LOTS.len() && sizes.iter().any(Option::is_some) && sizes.iter().zip(LOTS).all(|(s, lot)| s.is_none_or(|s| s == lot)) {
        // Quatre lignes dans l'ordre : une taille mal lue se déduit de sa place.
        sizes = LOTS.map(Some).to_vec();
    }
    let mut empty = Vec::new();
    let mut read: Vec<(u32, u64, f32)> = Vec::new();
    for (row, size) in rows.iter().zip(sizes).filter_map(|(r, s)| Some((r, s?))) {
        let end = if button(row) { row.x } else { price.x + 20.0 * h };
        let cells = band(words, row, split, end);
        if cells.iter().any(|w| is(w, "aucune")) {
            empty.push(size);
        } else if let Some((value, end)) = amount(cells.into_iter()) {
            read.push((size, value, end));
        }
    }
    // Les prix sont alignés à droite : une ligne qui finit plus tôt que les autres a perdu ses derniers chiffres.
    let mut ends: Vec<f32> = read.iter().map(|r| r.2).collect();
    ends.sort_by(f32::total_cmp);
    let edge = ends.get(ends.len() / 2).copied().unwrap_or(0.0);
    let mut out: BTreeMap<u32, Option<u64>> = empty.into_iter().map(|size| (size, None)).collect();
    for (size, value, _) in read.into_iter().filter(|r| edge - r.2 <= 1.6 * h) {
        let lowest = out.entry(size).or_insert(Some(value));
        *lowest = Some(lowest.map_or(value, |v| v.min(value)));
    }
    out
}

/// Liste de l'HDV : « Nom / Niveau / Prix moyen », une ligne par objet.
fn list(lines: &[Line], words: &[Word], catalog: &Catalog) -> Vec<Seen> {
    let title = words.iter().filter(|w| is(w, "nom")).find_map(|name| {
        let level = band(words, name, name.x + 8.0 * name.h, name.x + 40.0 * name.h).into_iter().find(|w| is(w, "niveau"))?;
        let price = band(words, name, level.right(), level.right() + 30.0 * name.h).into_iter().find(|w| is(w, "prix"))?;
        Some((name, level, price))
    });
    let Some((name, level, price)) = title else { return Vec::new() };
    let h = name.h;
    let center = level.x + level.w / 2.0;
    let under = |w: &&Word| w.y > name.y + h && w.text.starts_with(|c: char| c.is_ascii_digit());
    let priced = |w: &&Word| (price.x - 4.0 * h..price.x + 9.0 * h).contains(&w.x);
    // Un niveau à un seul chiffre échappe souvent à la lecture : la ligne se repère à son prix.
    let mut rows: Vec<&Word> = Vec::new();
    for w in words.iter().filter(under).filter(priced) {
        if rows.iter().all(|r| (r.middle() - w.middle()).abs() > 1.5 * h) {
            rows.push(w);
        }
    }
    rows.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut out = Vec::new();
    for row in rows {
        let number = band(words, row, center - 3.0 * h, center + 3.0 * h).first().and_then(|w| w.text.parse().ok()).filter(|n| (1..=200).contains(n));
        let near = |l: &&Line| (l[0].x - name.x).abs() < 1.2 * h && (l[0].middle() - row.middle()).abs() < 3.0 * h;
        let mut column: Vec<&Line> = lines.iter().filter(near).collect();
        column.sort_by(|a, b| a[0].y.total_cmp(&b[0].y));
        let text = |l: &Line| l.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
        // La dernière ligne est la catégorie. Un nom long en prend deux.
        let both = (column.len() > 2).then(|| format!("{} {}", text(column[0]), text(column[1])));
        let item = both.and_then(|n| identify(catalog, &n, number)).or_else(|| identify(catalog, &text(column.first()?), number));
        let average = amount(band(words, row, price.x - 4.0 * h, price.x + 14.0 * h).into_iter()).map(|(v, _)| v);
        if let (Some(item), Some(average)) = (item, average) {
            let (x, y) = (column[0][0].x, column[0][0].y);
            out.push(Seen { item, average: Some(average), offers: BTreeMap::new(), owned: None, kind: Kind::List, x, y, h });
        }
    }
    out
}

/// Nombre de mots qui forment « moyen ». Windows perd parfois une lettre : « mo en ».
fn means(words: &[&Word]) -> Option<usize> {
    (1..=2.min(words.len())).find(|n| {
        let text: String = words[..*n].iter().map(|w| fold(&w.text)).collect();
        text.starts_with("mo") && distance(&text, "moyen") <= 1
    })
}

/// Aucun objet du jeu ne porte ce numéro.
const UNKNOWN: ItemId = 0;

/// Objets et prix visibles dans une image.
pub fn read(lines: &[Line], catalog: &Catalog) -> Vec<Seen> {
    let lines = columns(lines);
    let words: Vec<Word> = lines.iter().flatten().cloned().collect();
    let headers = headers(&lines, catalog);
    let mut seen: Vec<Seen> = headers
        .iter()
        .map(|p| Seen { item: p.item.unwrap_or(UNKNOWN), average: None, offers: BTreeMap::new(), owned: None, kind: Kind::Tip, x: p.x, y: p.y, h: p.h })
        .collect();
    // Titre d'objet le plus proche au-dessus d'un repère.
    let owner = |at: &Word, reach: f32| {
        let below = |p: &&(usize, &Header)| at.y > p.1.level_y + 0.5 * at.h && at.y - p.1.level_y < reach * at.h && (p.1.x - at.x).abs() < 13.0 * at.h;
        let list: Vec<(usize, &Header)> = headers.iter().enumerate().collect();
        list.iter().filter(below).min_by(|a, b| (at.y - a.1.level_y).total_cmp(&(at.y - b.1.level_y))).map(|p| p.0)
    };
    for word in &words {
        if is(word, "prix") {
            let next = band(&words, word, word.right() - 1.0, word.right() + 14.0 * word.h);
            if let Some(length) = means(&next) {
                // « Prix moyen du lot » n'est pas un prix à l'unité.
                let rest = &next[length..];
                let whole_lot = rest.iter().take(2).any(|w| matches!(fold(&w.text).as_str(), "du" | "lot"));
                let value = amount(rest.iter().copied()).map(|(v, _)| v).filter(|_| !whole_lot);
                if let (Some(value), Some(i)) = (value, owner(word, 75.0)) {
                    seen[i].average = seen[i].average.or(Some(value));
                }
            }
        }
        if is(word, "lot") {
            let title = band(&words, word, word.x + 6.0 * word.h, word.x + 36.0 * word.h).into_iter().find(|w| is(w, "prix"));
            if let (Some(price), Some(i)) = (title, owner(word, 30.0)) {
                let gear = catalog.item(seen[i].item).is_some_and(|item| item.equipment);
                seen[i].offers = offers(&words, word, price, gear);
                seen[i].kind = Kind::Market;
            }
        }
    }
    for (i, seen) in seen.iter_mut().enumerate().filter(|(_, s)| s.kind == Kind::Market) {
        // « Quantité en inventaire : 0 », « en banque : 1 471 », « en havre-Sac : 0 ». Les trois, ou rien.
        let count = |place: &str| {
            let word = words.iter().find(|w| fold(&w.text).starts_with(place) && w.y > headers[i].level_y && w.y < headers[i].level_y + 12.0 * w.h && (w.x - headers[i].x).abs() < 20.0 * w.h)?;
            let after = band(&words, word, word.right() - 1.0, word.right() + 16.0 * word.h);
            let zero = after.last().is_some_and(|w| matches!(w.text.as_str(), "O" | "o" | "O0" | "0"));
            amount(after.into_iter()).map(|(n, _)| n).or(zero.then_some(0))
        };
        seen.owned = (|| Some(count("inventaire")? + count("banque")? + count("havre")?))();
    }
    seen.extend(list(&lines, &words, catalog));
    seen.retain(|s| s.item != UNKNOWN);
    seen
}

/// Zone de la fiche HDV, à relire de plus près. `None` si aucune n'est visible.
pub fn market_area(lines: &[Line]) -> Option<(f32, f32, f32, f32)> {
    let words: Vec<Word> = lines.iter().flatten().cloned().collect();
    let pair = words.iter().filter(|w| is(w, "lot")).find_map(|lot| {
        let price = band(&words, lot, lot.x + 6.0 * lot.h, lot.x + 36.0 * lot.h).into_iter().find(|w| is(w, "prix"))?;
        Some((lot, price))
    });
    // Titres de colonnes trop petits pour être lus : les boutons « Acheter » suffisent à situer la fiche.
    let button = || words.iter().filter(|w| is(w, "acheter")).min_by(|a, b| a.y.total_cmp(&b.y));
    match pair {
        Some((lot, price)) => Some((lot.x - 10.0 * lot.h, lot.y - 24.0 * lot.h, price.x - lot.x + 32.0 * lot.h, 66.0 * lot.h)),
        None => button().map(|b| (b.x - 42.0 * b.h, b.y - 32.0 * b.h, 56.0 * b.h, 74.0 * b.h)),
    }
}

/// Une ligne du chat commence par son heure : « [21:04] ».
fn starts_with_time(line: &Line) -> bool {
    let text: String = line.iter().take(3).map(|w| w.text.as_str()).collect();
    let Some(colon) = text.find(':').filter(|i| *i <= 4) else { return false };
    text[..colon].ends_with(|c: char| c.is_ascii_digit()) && text[colon + 1..].starts_with(|c: char| c.is_ascii_digit())
}

/// Liste de l'HDV, à relire de plus près.
pub fn list_area(lines: &[Line]) -> Option<(f32, f32, f32, f32)> {
    let words: Vec<Word> = lines.iter().flatten().cloned().collect();
    words.iter().filter(|w| is(w, "nom")).find_map(|name| {
        let h = name.h;
        band(&words, name, name.x + 8.0 * h, name.x + 40.0 * h).into_iter().find(|w| is(w, "niveau"))?;
        Some((name.x - 3.0 * h, name.y - 2.0 * h, 46.0 * h, 75.0 * h))
    })
}

/// Lignes du chat qui parlent d'un achat ou d'une vente : leur texte, et leur zone à relire de plus près.
/// Un message trop long continue sur la ligne d'en dessous.
pub fn chat_areas(lines: &[Line]) -> Vec<(String, (f32, f32, f32, f32))> {
    let mut lines: Vec<&Line> = lines.iter().filter(|l| !l.is_empty()).collect();
    lines.sort_by(|a, b| a[0].y.total_cmp(&b[0].y));
    let mut out = Vec::new();
    for (i, first) in lines.iter().enumerate().filter(|(_, l)| starts_with_time(l)) {
        let h = first.iter().map(|w| w.h).fold(8.0, f32::max);
        let mut message = vec![*first];
        for next in &lines[i + 1..] {
            let last = message[message.len() - 1];
            if next[0].y - last[0].y > 2.2 * h || message.len() == 3 {
                break;
            }
            if (next[0].x - first[0].x).abs() < 6.0 * h {
                if starts_with_time(next) {
                    break;
                }
                message.push(next);
            }
        }
        let text = message.iter().flat_map(|l| l.iter()).map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
        if !fold(&text).contains("kama") {
            continue;
        }
        let words = || message.iter().flat_map(|l| l.iter());
        let (left, top) = (words().map(|w| w.x).fold(f32::MAX, f32::min), words().map(|w| w.y).fold(f32::MAX, f32::min));
        let (right, bottom) = (words().map(Word::right).fold(0.0, f32::max), words().map(|w| w.y + w.h).fold(0.0, f32::max));
        out.push((text, (left - 2.0 * h, top - 0.4 * h, right - left + 6.0 * h, bottom - top + 0.8 * h)));
    }
    out
}

/// Ne garde que les achats et ventes déjà vus sur l'image précédente, autant de fois que sur les deux.
pub fn confirmed(before: &[ChatTrade], now: &[ChatTrade]) -> Vec<ChatTrade> {
    let mut before = before.to_vec();
    let seen = |t: &&ChatTrade| before.iter().position(|b| b == *t).map(|i| before.swap_remove(i)).is_some();
    now.iter().filter(seen).cloned().collect()
}

/// Texte d'une image d'une seule ligne.
pub fn sentence(lines: &[Line]) -> String {
    lines.iter().flatten().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
}

/// Infobulles épinglées : elles restent en place quand la souris va ailleurs, ce n'est pas elles que le joueur regarde.
#[derive(Default)]
pub struct Pinned {
    /// Objet, place, et souris la première fois.
    seen: Vec<(ItemId, f32, f32, (f32, f32))>,
}

impl Pinned {
    /// Écarte les infobulles déjà là quand la souris était loin d'ici. Places et souris en pixels de l'écran.
    pub fn moving(&mut self, tips: Vec<Seen>, mouse: (f32, f32)) -> Vec<Seen> {
        let same = |a: &(ItemId, f32, f32, (f32, f32)), s: &Seen| a.0 == s.item && (a.1 - s.x).abs() < 5.0 && (a.2 - s.y).abs() < 5.0;
        // Une infobulle au survol suit l'objet : elle ne reste pas au même endroit d'un objet à l'autre.
        self.seen.retain(|a| tips.iter().any(|s| same(a, s)));
        let mut out = Vec::new();
        for tip in tips {
            let first = match self.seen.iter().find(|a| same(a, &tip)) {
                Some(known) => known.3,
                None => {
                    self.seen.push((tip.item, tip.x, tip.y, mouse));
                    mouse
                }
            };
            if (first.0 - mouse.0).abs().max((first.1 - mouse.1).abs()) < 90.0 {
                out.push(tip);
            }
        }
        out
    }
}

/// L'infobulle la plus proche de la souris.
pub fn pointed(seen: &[Seen], x: f32, y: f32) -> Option<&Seen> {
    let far = |s: &Seen| (s.x - x).powi(2) + (s.y - y).powi(2);
    seen.iter().filter(|s| s.kind == Kind::Tip).min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// Ne garde que ce que deux lectures différentes de la même image donnent pareil.
pub fn agree(first: &[Seen], second: &[Seen]) -> Vec<Seen> {
    let same = |a: &Seen| {
        let b = second.iter().find(|b| b.item == a.item && b.kind == a.kind)?;
        let average = a.average.filter(|v| b.average == Some(*v));
        let offers = a.offers.iter().filter(|(lot, price)| b.offers.get(lot) == Some(price)).map(|(l, p)| (*l, *p)).collect();
        let owned = a.owned.filter(|n| b.owned == Some(*n));
        Some(Seen { average, offers, owned, ..a.clone() })
    };
    first.iter().filter_map(same).collect()
}

/// « [23:18] 100 x [Pièce de Koffrefor] (321 223 kamas) » ou « [23:37] Banque : + 11 Kamas (vente : 1 [Moustache]). »
pub fn read_chat(text: &str, catalog: &Catalog) -> Option<ChatTrade> {
    let number = |t: &str| {
        let t: String = t.chars().filter(|c| !c.is_whitespace()).collect();
        t.parse::<u64>().ok().filter(|n| *n > 0)
    };
    let colon = text.find(':').filter(|i| *i <= 5)?;
    let hour: String = text[..colon].chars().filter(char::is_ascii_digit).collect();
    let after = text[colon + 1..].trim_start();
    let minutes = after.get(..2)?;
    // Le crochet ouvrant est parfois lu « 1 » : seuls les deux derniers chiffres comptent.
    let hour: u32 = hour.get(hour.len().saturating_sub(2)..)?.parse().ok().filter(|h| *h < 24)?;
    let minute: u32 = minutes.parse().ok().filter(|m| *m < 60)?;
    let body = after[2..].trim_start_matches([']', ')', '|', '1', 'l', 'I']).trim();
    // Le crochet ouvrant du nom est parfois lu « 1 » : « 10 1Moustache] ». Seules les tailles de lot existent.
    let lot = |t: &str| {
        let n = number(t)?;
        let known = |n: u64| LOTS.iter().any(|l| u64::from(*l) == n).then_some(n);
        known(n).or_else(|| (n % 10 == 1).then(|| known(n / 10)).flatten())
    };
    let item = |name: &str| identify(catalog, name.trim_matches(['[', ']', '(', ')', '.', ' ']), None);
    let lower = body.to_lowercase();
    // Mettre en minuscules change la taille de quelques lettres d'autres langues : les positions ne vaudraient plus rien.
    if !lower.chars().map(char::len_utf8).eq(body.chars().map(char::len_utf8)) {
        return None;
    }
    let minute = hour * 60 + minute;
    if let Some(start) = lower.find("vente") {
        let price = number(lower[..start].split_once('+')?.1.split("kama").next()?)?;
        let sold = body[start + 5..].trim_start_matches([' ', ':']);
        let split = sold.find(|c: char| !c.is_ascii_digit() && !c.is_whitespace())?;
        return Some(ChatTrade { item: item(&sold[split..])?, quantity: lot(&sold[..split])?, price, bought: false, minute });
    }
    let end = lower.rfind("kama")?;
    let open = body[..end].rfind('(')?;
    let (quantity, name) = body[..open].split_once(['x', 'X', '×'])?;
    Some(ChatTrade { item: item(name)?, quantity: lot(quantity)?, price: number(&body[open + 1..end])?, bought: true, minute })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(y: f32, words: &[(&str, f32)]) -> Line {
        words.iter().map(|(t, x)| Word { text: t.to_string(), x: *x, y, w: t.chars().count() as f32 * 7.0, h: 12.0 }).collect()
    }
    fn catalog() -> Catalog {
        Catalog::embedded()
    }
    fn id(c: &Catalog, name: &str) -> ItemId {
        c.named(name).unwrap().id
    }
    fn tooltip() -> Vec<Line> {
        vec![
            line(60.0, &[("Anneau", 100.0), ("Ouroboulos", 151.0)]),
            line(84.0, &[("Niv.", 100.0), ("80", 135.0), ("•", 153.0), ("Anneau", 172.0)]),
            line(300.0, &[("Prix", 100.0), ("moyen", 136.0), (":", 181.0), ("41", 195.0), ("500*", 213.0)]),
        ]
    }
    fn market() -> Vec<Line> {
        let mut lines = tooltip();
        lines[0] = line(60.0, &[("Sable", 100.0), ("Fin", 144.0)]);
        lines[1] = line(84.0, &[("Niv.", 100.0), (&catalog().named("Sable Fin").unwrap().level.to_string(), 135.0)]);
        lines[2] = line(110.0, &[("Prix", 100.0), ("moyen", 136.0), (":", 181.0), ("125", 195.0), ("000K", 220.0)]);
        lines.extend([
            line(216.0, &[("Lot", 75.0), ("Prix", 307.0)]),
            // La lecture sépare souvent la taille du lot et le prix.
            line(254.0, &[("1", 99.0)]),
            line(254.0, &[("6", 280.0), ("000", 292.0), ("ACHETER", 361.0)]),
            line(300.0, &[("1", 99.0), ("5", 280.0), ("900", 292.0), ("ACHETER", 361.0)]),
            line(346.0, &[("10", 99.0), ("50", 273.0), ("000", 292.0), ("ACHETER", 361.0)]),
            line(392.0, &[("100", 96.0), ("Aucune", 354.0), ("offre", 417.0)]),
        ]);
        lines
    }

    #[test]
    fn partie_inchangee_de_l_image() {
        let image = Image { w: 10, h: 10, pixels: vec![5; 400] };
        let mut other = image.clone();
        other.pixels[(9 * 10 + 9) * 4] = 6;
        assert!(image.same(&other, (2.0, 2.0, 7.0, 7.0)) && !image.same(&other, (2.0, 2.0, 90.0, 90.0)));
        assert!(!image.same(&Image { w: 5, h: 20, ..image.clone() }, (0.0, 0.0, 1.0, 1.0)), "fenêtre redimensionnée");
    }
    #[test]
    fn un_curseur_qui_clignote_ne_change_pas_l_image() {
        let image = Image { w: 40, h: 30, pixels: vec![5; 40 * 30 * 4] };
        let (area, field) = ((5.0, 5.0, 30.0, 20.0), (8.0, 10.0, 12.0, 6.0));
        let touched = |x: usize, y: usize| {
            let mut other = image.clone();
            other.pixels[(y * 40 + x) * 4] = 9;
            !image.same_around(&other, area, field)
        };
        assert!(!touched(12, 13), "dans le champ");
        assert!(!touched(2, 13) && !touched(12, 28), "hors de la partie");
        for (x, y) in [(6, 13), (24, 13), (12, 7), (12, 20)] {
            assert!(touched(x, y), "autour du champ : {x} {y}");
        }
        let none = (0.0, 0.0, 0.0, 0.0);
        let mut other = image.clone();
        other.pixels[(13 * 40 + 12) * 4] = 9;
        assert!(!image.same_around(&other, area, none) && image.same_around(&image, area, none));
    }
    #[test]
    fn agrandir_un_morceau() {
        // 3 × 2 pixels, chacun d'une teinte unie.
        let pixels = [0u8, 100, 200, 10, 110, 210].iter().flat_map(|v| [*v; 4]).collect();
        let image = Image { w: 3, h: 2, pixels };
        let (all, x, y) = image.enlarge(0.0, 0.0, 3.0, 2.0, 1.0);
        assert_eq!((all, x, y), (image.clone(), 0.0, 0.0));
        let (part, x, y) = image.enlarge(1.0, -5.0, 50.0, 50.0, 2.0);
        assert_eq!((part.w, part.h, x, y, part.pixels.len()), (4, 4, 1.0, 0.0, 64));
        assert_eq!((part.pixels[0], part.pixels[12]), (100, 200));
        assert_eq!(image.enlarge(9.0, 9.0, 5.0, 5.0, 2.0).0, Image::default());
        let word = Word { text: "a".into(), x: 20.0, y: 8.0, w: 4.0, h: 2.0 };
        let back = replace(vec![vec![word]], 100.0, 50.0, 2.0);
        assert_eq!((back[0][0].x, back[0][0].y, back[0][0].w), (110.0, 54.0, 2.0));
    }
    #[test]
    fn agrandir_melange_chaque_point_avec_ses_voisins() {
        let image = Image { w: 13, h: 9, pixels: (0..13 * 9 * 4).map(|i| (i * 97 % 251) as u8).collect() };
        for (x, y, w, h, scale) in [(0.0, 0.0, 13.0, 9.0, 2.7), (3.0, 2.0, 7.0, 6.0, 1.5), (5.0, 1.0, 4.0, 8.0, 3.4), (0.0, 0.0, 13.0, 9.0, 0.6)] {
            let (part, ..) = image.enlarge(x, y, w, h, scale);
            assert_eq!((part.w, part.h), ((w * scale) as usize, (h * scale) as usize));
            let place = |i: usize, max: f32| -> (usize, usize, u32) {
                let at = ((i as f32 + 0.5) / scale - 0.5).max(0.0);
                ((at as usize).min(max as usize - 1), (at as usize + 1).min(max as usize - 1), (at.fract() * 256.0) as u32)
            };
            for i in 0..part.w * part.h * 4 {
                let ((x0, x1, fx), (y0, y1, fy)) = (place(i / 4 % part.w, w), place(i / 4 / part.w, h));
                let at = |px: usize, py: usize| u32::from(image.pixels[((y as usize + py) * 13 + x as usize + px) * 4 + i % 4]);
                let row = |py: usize| at(x0, py) * (256 - fx) + at(x1, py) * fx;
                assert_eq!(u32::from(part.pixels[i]), (row(y0) * (256 - fy) + row(y1) * fy) >> 16, "point {i} à {scale}");
            }
        }
    }
    #[test]
    fn infobulle_nom_et_prix_moyen() {
        let c = catalog();
        let seen = read(&tooltip(), &c);
        assert_eq!(seen.len(), 1);
        assert_eq!((seen[0].item, seen[0].average, seen[0].kind), (id(&c, "Anneau Ouroboulos"), Some(41_500), Kind::Tip));
        assert_eq!((seen[0].x, seen[0].y), (100.0, 60.0));
    }
    #[test]
    fn hdv_prix_le_plus_bas_par_lot() {
        let seen = read(&market(), &catalog());
        assert_eq!(seen[0].average, Some(125_000));
        assert_eq!(seen[0].kind, Kind::Market);
        assert_eq!(seen[0].offers, BTreeMap::from([(1, Some(5900)), (10, Some(50_000)), (100, None)]));
    }
    #[test]
    fn un_prix_ampute_est_ecarte() {
        let mut lines = market();
        lines[7] = line(346.0, &[("10", 99.0), ("624", 264.0), ("ACHETER", 361.0)]);
        lines.truncate(8);
        assert_eq!(read(&lines, &catalog())[0].offers, BTreeMap::from([(1, Some(5900))]));
    }
    #[test]
    fn lot_de_mille_en_deux_morceaux() {
        let mut lines = market();
        lines.push(line(438.0, &[("1", 91.0), ("000", 103.0), ("999", 267.0), ("000", 292.0)]));
        assert_eq!(read(&lines, &catalog())[0].offers.get(&1000), Some(&Some(999_000)));
    }
    #[test]
    fn moyen_mal_lu() {
        for words in [&[("mo", 136.0), ("en", 160.0)][..], &[("moyen", 136.0)], &[("moyer", 136.0)], &[("MOYEN:", 136.0)]] {
            let mut lines = tooltip();
            let mut all = vec![("Prix", 100.0)];
            all.extend(words);
            all.extend([(":", 181.0), ("41", 195.0), ("500", 213.0)]);
            lines[2] = line(300.0, &all);
            assert_eq!(read(&lines, &catalog())[0].average, Some(41_500), "{words:?}");
        }
    }
    #[test]
    fn le_prix_moyen_du_lot_n_est_pas_le_prix_unitaire() {
        let mut lines = tooltip();
        lines[2] = line(300.0, &[("Prix", 100.0), ("moyen", 136.0), ("du", 176.0), ("lot", 194.0), (":", 218.0), ("9", 230.0), ("000", 241.0)]);
        assert_eq!(read(&lines, &catalog())[0].average, None);
    }
    #[test]
    fn lettres_mal_lues() {
        let c = catalog();
        let ring = id(&c, "Anneau Ouroboulos");
        assert_eq!(identify(&c, "Anneau 0uroboulos", Some(80)), Some(ring));
        assert_eq!(identify(&c, "Anneau Ourobouios", Some(80)), Some(ring));
        assert_eq!(identify(&c, "Anneau Ouroboulos", Some(8)), Some(ring), "niveau mal lu, nom unique");
        assert_eq!(identify(&c, "Bague de Machin", Some(80)), None);
        assert_eq!(identify(&c, "", None), None);
        // Même choix que si chaque nom était comparé en entier.
        for (n, item) in c.items().enumerate().filter(|(n, _)| n % 211 == 0) {
            let read: String = item.name.chars().enumerate().filter(|(i, _)| *i != n % 7 + 1).map(|(_, c)| c).collect();
            let bare = |t: &str| { let mut out = Vec::new(); skeleton(&fold(t), &mut out); out.into_iter().collect::<String>() };
            let wanted = bare(&read);
            if wanted.chars().count() < 5 || c.items().any(|i| i.folded == fold(&read)) {
                continue;
            }
            let mut all: Vec<(usize, ItemId)> = c.items().map(|i| (bare(&i.name), i.id)).filter(|(s, _)| s.len().abs_diff(wanted.len()) <= 3).map(|(s, id)| (distance(&s, &wanted), id)).collect();
            all.sort_unstable();
            let sure = all.first().filter(|(e, _)| *e <= (wanted.chars().count() / 8).clamp(1, 3) && all.get(1).is_none_or(|(next, _)| *next >= e + 2));
            assert_eq!(identify(&c, &read, None), sure.map(|(_, id)| *id), "{read}");
        }
    }
    #[test]
    fn lettres_coupees_ou_collees() {
        let c = catalog();
        let bow = c.named("Bave de Mol Usk").unwrap();
        for read in ["Bave de MOI LJsk", "Bave de MOI I-Jsk", "Bave de MOI IJsk", "Bave de MOI Cisk"] {
            assert_eq!(identify(&c, read, Some(bow.level)), Some(bow.id), "{read}");
            assert_eq!((identify(&c, read, None), identify(&c, read, Some(bow.level - 1))), (None, None), "{read} : sans son niveau, rien");
        }
        // Une seule faute d'un autre genre, et le nom n'est plus expliqué.
        assert_eq!(identify(&c, "Bave de MOI Cizk", Some(bow.level)), None);
        // Chaque nom du jeu, chaque confusion à chaque endroit (un nom sur neuf, pour aller vite) : jamais un autre objet.
        let (mut found, mut all) = (0, 0);
        for item in c.items().step_by(9) {
            for (seen, real) in [("lj", "u"), ("ij", "u"), ("ci", "u"), ("rn", "m"), ("m", "rn")] {
                for (at, _) in item.folded.match_indices(real) {
                    let read = format!("{}{seen}{}", &item.folded[..at], &item.folded[at + real.len()..]);
                    if c.items().any(|i| i.folded == read) {
                        continue;
                    }
                    let got = identify(&c, &read, Some(item.level));
                    let same = |id: ItemId| c.item(id).is_some_and(|i| (&i.folded, i.level) == (&item.folded, item.level));
                    assert!(got.is_none_or(same), "{} lu {read}", item.name);
                    (found, all) = (found + usize::from(got.is_some()), all + 1);
                }
            }
        }
        // Le reste a un voisin presque pareil : fragments et cartes numérotés.
        assert!(found * 100 >= 90 * all, "{found} sur {all}");
    }
    #[test]
    fn niveau_un_lu_comme_une_lettre() {
        let c = catalog();
        let lines = vec![line(60.0, &[("Blé", 100.0)]), line(84.0, &[("Niv.l", 100.0), ("Céréale", 150.0)])];
        assert_eq!(read(&lines, &c).first().map(|s| s.item), Some(id(&c, "Blé")));
    }
    #[test]
    fn infobulle_a_cote_d_une_fiche_hdv() {
        let c = catalog();
        let mut lines = market();
        // Même hauteur, autre colonne : chacune garde son prix.
        lines.push(line(60.0, &[("Anneau", 700.0), ("Ouroboulos", 751.0)]));
        lines.push(line(84.0, &[("Niveau", 700.0), ("80", 749.0)]));
        lines.push(line(130.0, &[("Prix", 700.0), ("moyen", 736.0), ("62", 790.0)]));
        let seen = read(&lines, &c);
        let ring = seen.iter().find(|s| s.item == id(&c, "Anneau Ouroboulos")).unwrap();
        assert_eq!((ring.average, ring.kind), (Some(62), Kind::Tip));
        assert_eq!(seen.iter().find(|s| s.kind == Kind::Market).unwrap().average, Some(125_000));
    }
    #[test]
    fn zones_a_relire() {
        let (x, y, w, h) = market_area(&market()).unwrap();
        assert!(x < 75.0 && y <= 60.0 && x + w > 417.0 && y + h > 392.0);
        let mut small = market();
        small.remove(3);
        let (x, y, w, h) = market_area(&small).unwrap();
        assert!(x < 91.0 && y < 60.0 && x + w > 417.0 && y + h > 392.0);
        assert!(market_area(&tooltip()).is_none());
        let chat = vec![
            line(500.0, &[("[21:04]", 10.0), ("Kiwi", 70.0)]),
            line(518.0, &[("[21:05]", 10.0), ("1", 70.0), ("x", 80.0), ("(321", 200.0)]),
            line(536.0, &[("223", 10.0), ("kamas)", 40.0)]),
            line(554.0, &[("[21:06]", 10.0), ("salut", 70.0)]),
        ];
        let found = chat_areas(&chat);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "[21:05] 1 x (321 223 kamas)");
        let (_, y, _, h) = found[0].1;
        assert!(y < 518.0 && y > 512.0 && y + h > 548.0 && y + h < 554.0, "les deux lignes, pas leurs voisines");
        assert_eq!(sentence(&chat[2..3]), "223 kamas)");
    }
    #[test]
    fn infobulle_la_plus_proche() {
        let c = catalog();
        let mut seen = read(&market(), &c);
        assert!(pointed(&seen, 0.0, 0.0).is_none(), "une fiche HDV n'est pas une infobulle");
        seen.extend(read(&tooltip(), &c));
        seen.push(Seen { x: 900.0, item: 1, ..seen[1].clone() });
        assert_eq!(pointed(&seen, 880.0, 90.0).map(|s| s.item), Some(1));
    }
    #[test]
    fn le_prix_d_un_objet_inconnu_ne_va_pas_a_son_voisin() {
        let c = catalog();
        let mut lines = tooltip();
        lines.truncate(2);
        lines.push(line(160.0, &[("Truc", 110.0), ("Inconnu", 142.0)]));
        lines.push(line(184.0, &[("Niv.", 110.0), ("12", 142.0)]));
        lines.push(line(230.0, &[("Prix", 110.0), ("moyen", 146.0), ("999", 190.0)]));
        let seen = read(&lines, &c);
        assert_eq!((seen.len(), seen[0].average), (1, None));
        // Une condition « Niveau 50 » dans l'infobulle n'est pas un nouvel objet.
        let mut lines = tooltip();
        lines.insert(2, line(250.0, &[("Niveau", 100.0), ("50", 150.0)]));
        assert_eq!(read(&lines, &c)[0].average, Some(41_500));
    }
    #[test]
    fn une_infobulle_epinglee_n_est_pas_survolee() {
        let tip = read(&tooltip(), &catalog())[0].clone();
        let mut pinned = Pinned::default();
        assert_eq!(pinned.moving(vec![tip.clone()], (500.0, 500.0)).len(), 1);
        assert_eq!(pinned.moving(vec![tip.clone()], (540.0, 510.0)).len(), 1, "même case de l'inventaire");
        let other = Seen { item: 1, x: 600.0, ..tip.clone() };
        assert_eq!(pinned.moving(vec![tip.clone(), other.clone()], (900.0, 500.0)), [other]);
        assert!(pinned.moving(Vec::new(), (900.0, 500.0)).is_empty());
        assert_eq!(pinned.moving(vec![tip], (900.0, 500.0)).len(), 1, "refermée puis rouverte");
    }
    #[test]
    fn deux_images_de_suite() {
        let t = |price| ChatTrade { item: 7, quantity: 1, price, bought: true, minute: 5 };
        assert_eq!(confirmed(&[t(1), t(1), t(2)], &[t(1), t(1), t(1), t(3)]), [t(1), t(1)]);
        assert!(confirmed(&[], &[t(1)]).is_empty());
    }
    #[test]
    fn deux_lectures_doivent_concorder() {
        let c = catalog();
        let a = read(&market(), &c);
        let mut b = a.clone();
        b[0].average = Some(25_000);
        b[0].offers.insert(10, Some(5000));
        let kept = agree(&a, &b);
        assert_eq!((kept[0].average, kept[0].offers.clone()), (None, BTreeMap::from([(1, Some(5900)), (100, None)])));
        assert!(agree(&a, &[]).is_empty());
    }
    #[test]
    fn chat_achats_et_ventes() {
        let c = catalog();
        let sand = id(&c, "Sable Fin");
        let trade = |bought, quantity, price, minute| Some(ChatTrade { item: sand, quantity, price, bought, minute });
        assert_eq!(read_chat("[23:18] 100 x [Sable Fin] (321 223 kamas)", &c), trade(true, 100, 321_223, 23 * 60 + 18));
        assert_eq!(read_chat("123:181 100 x [Sable Fin] (321 223 kamas)", &c), trade(true, 100, 321_223, 23 * 60 + 18));
        assert_eq!(read_chat("[09:07] Banque : + 11 Kamas (vente : 1 [Sable Fin]).", &c), trade(false, 1, 11, 9 * 60 + 7));
        assert_eq!(read_chat("[09:07] Banque : + 11 Kamas (vente : 10 1Sable Fin]).", &c), trade(false, 10, 11, 9 * 60 + 7), "crochet lu 1");
        for other in ["[21:04] 7 x [Sable Fin] (5 kamas)", "[21:04] Kiwi : salut", "", "[25:99] 1 x [Sable Fin] (5 kamas)", "[21:04] 1 x [Truc inconnu] (5 kamas)", "é:à"] {
            assert_eq!(read_chat(other, &c), None, "{other}");
        }
        // « İ » grandit en minuscules et « ẞ » rétrécit : même longueur au total, mais une position au milieu du « é ».
        assert_eq!(read_chat("[21:04] + 5 kama İventeé1 ẞ", &c), None);
    }
}
