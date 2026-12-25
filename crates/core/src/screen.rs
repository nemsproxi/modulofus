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
    /// Morceau agrandi : la lecture se trompe moins sur des chiffres plus gros. Le morceau est ramené dans l'image.
    pub fn enlarge(&self, x: f32, y: f32, w: f32, h: f32, scale: f32) -> (Image, f32, f32) {
        let (left, top) = (x.clamp(0.0, self.w as f32) as usize, y.clamp(0.0, self.h as f32) as usize);
        let right = (x + w).clamp(left as f32, self.w as f32) as usize;
        let bottom = (y + h).clamp(top as f32, self.h as f32) as usize;
        let (cw, ch) = (right - left, bottom - top);
        let (nw, nh) = ((cw as f32 * scale) as usize, (ch as f32 * scale) as usize);
        let mut pixels = Vec::with_capacity(nw * nh * 4);
        // Pour chaque point : ses deux voisins, et le poids du second sur 256.
        let steps = |n: usize, max: usize| -> Vec<(usize, usize, u32)> {
            let at = |i: usize| ((i as f32 + 0.5) / scale - 0.5).max(0.0);
            (0..n).map(|i| (at(i) as usize, at(i))).map(|(a, p)| (a.min(max - 1), (a + 1).min(max - 1), (p.fract() * 256.0) as u32)).collect()
        };
        if nw > 0 && nh > 0 {
            let columns = steps(nw, cw);
            for (y0, y1, fy) in steps(nh, ch) {
                let (r0, r1) = ((top + y0) * self.w, (top + y1) * self.w);
                for &(x0, x1, fx) in &columns {
                    for c in 0..4 {
                        let p = |row: usize, x: usize| u32::from(self.pixels[(row + left + x) * 4 + c]);
                        let up = p(r0, x0) * (256 - fx) + p(r0, x1) * fx;
                        let down = p(r1, x0) * (256 - fx) + p(r1, x1) * fx;
                        pixels.push(((up * (256 - fy) + down * fy) >> 16) as u8);
                    }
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

/// Objet reconnu à l'écran.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub item: ItemId,
    /// Prix moyen à l'unité.
    pub average: Option<u64>,
    /// Lot et prix le plus bas. `None` : « Aucune offre ».
    pub offers: BTreeMap<u32, Option<u64>>,
    /// Fiche de l'HDV, et non une infobulle.
    pub market: bool,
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

/// Lettres que la lecture confond.
fn skeleton(text: &str) -> String {
    let swap = |c| match c {
        '1' | 'l' | 'j' => 'i',
        '0' => 'o',
        '5' => 's',
        c => c,
    };
    fold(text).chars().filter(|c| *c != ' ').map(swap).collect()
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (corner + usize::from(x != *y)).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], next);
        }
    }
    row[b.len()]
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
    let wanted = skeleton(name);
    if wanted.chars().count() < 5 {
        return None;
    }
    let mut best: Vec<(usize, ItemId)> = catalog
        .items()
        .filter(|i| level.is_none_or(|l| i.level == l))
        .map(|i| (i, skeleton(&i.name)))
        .filter(|(_, s)| s.len().abs_diff(wanted.len()) <= 3)
        .map(|(i, s)| (distance(&s, &wanted), i.id))
        .collect();
    best.sort_unstable();
    let (errors, id) = *best.first()?;
    let clear = best.get(1).is_none_or(|(next, _)| *next >= errors + 2);
    (errors <= (wanted.chars().count() / 8).clamp(1, 3) && clear).then_some(id)
}

/// Montant écrit en groupes de trois chiffres. Le symbole du kama est souvent lu « K » ou « * ».
fn amount<'a>(words: impl Iterator<Item = &'a Word>) -> Option<(u64, f32)> {
    let mut groups: Vec<String> = Vec::new();
    let mut end = 0.0;
    for word in words {
        let text = word.text.as_str();
        if groups.is_empty() && matches!(text, ":" | "•" | "-") {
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
        end = word.right() - if rest.is_empty() { 0.0 } else { word.w / text.chars().count() as f32 };
        groups.extend(digits.split(|c: char| !c.is_ascii_digit()).filter(|g| !g.is_empty()).map(String::from));
        if !rest.is_empty() {
            break;
        }
    }
    let ok = groups.first().is_some_and(|g| groups.len() == 1 || g.len() <= 3) && groups.iter().skip(1).all(|g| g.len() == 3);
    let value = groups.concat().parse().ok().filter(|v| *v > 0)?;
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

fn offers(words: &[Word], lot: &Word, price: &Word) -> BTreeMap<u32, Option<u64>> {
    let h = lot.h;
    let split = lot.x + (price.x - lot.x) * 0.45;
    let left = lot.x - 2.0 * h;
    let mut empty = Vec::new();
    let mut read: Vec<(u32, u64, f32)> = Vec::new();
    let mut anchors: Vec<&Word> = words
        .iter()
        .filter(|w| (left..split).contains(&w.x) && w.middle() > lot.middle() + h && w.middle() < lot.middle() + 40.0 * h)
        .filter(|w| w.text.starts_with(|c: char| c.is_ascii_digit()) || matches!(w.text.as_str(), "l" | "I"))
        .collect();
    anchors.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut rows: Vec<f32> = Vec::new();
    for anchor in anchors {
        // « 1 000 » : ses deux morceaux désignent la même ligne.
        if rows.iter().any(|y| (y - anchor.middle()).abs() < h) {
            continue;
        }
        rows.push(anchor.middle());
        let size = band(words, anchor, left, split);
        let size = if size.len() == 1 && matches!(size[0].text.as_str(), "l" | "I") { Some(1) } else { amount(size.into_iter()).map(|(n, _)| n) };
        let Some(size) = size.and_then(|n| u32::try_from(n).ok()).filter(|n| LOTS.contains(n)) else { continue };
        let cells = band(words, anchor, split, price.x + 20.0 * h);
        if cells.iter().any(|w| is(w, "aucune")) {
            empty.push(size);
        } else if let Some((value, end)) = amount(cells.into_iter()) {
            read.push((size, value, end));
        }
    }
    // Les prix sont alignés à droite : une ligne qui finit plus tôt a perdu ses derniers chiffres.
    let edge = read.iter().map(|r| r.2).fold(0.0, f32::max);
    let mut out: BTreeMap<u32, Option<u64>> = empty.into_iter().map(|size| (size, None)).collect();
    for (size, value, _) in read.into_iter().filter(|r| edge - r.2 <= 1.2 * h) {
        let lowest = out.entry(size).or_insert(Some(value));
        *lowest = Some(lowest.map_or(value, |v| v.min(value)));
    }
    out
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
        .map(|p| Seen { item: p.item.unwrap_or(UNKNOWN), average: None, offers: BTreeMap::new(), market: false, x: p.x, y: p.y, h: p.h })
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
            if next.first().is_some_and(|w| fold(&w.text) == "moyen") {
                // « Prix moyen du lot » n'est pas suivi d'un nombre : il est ignoré.
                let value = amount(next.into_iter().skip(1)).map(|(v, _)| v);
                if let (Some(value), Some(i)) = (value, owner(word, 40.0)) {
                    seen[i].average = seen[i].average.or(Some(value));
                }
            }
        }
        if is(word, "lot") {
            let title = band(&words, word, word.x + 6.0 * word.h, word.x + 36.0 * word.h).into_iter().find(|w| is(w, "prix"));
            if let (Some(price), Some(i)) = (title, owner(word, 30.0)) {
                seen[i].offers = offers(&words, word, price);
                seen[i].market = true;
            }
        }
    }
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

/// L'infobulle la plus proche de la souris.
pub fn pointed(seen: &[Seen], x: f32, y: f32) -> Option<&Seen> {
    let far = |s: &Seen| (s.x - x).powi(2) + (s.y - y).powi(2);
    seen.iter().filter(|s| !s.market).min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// Ne garde que ce que deux lectures différentes de la même image donnent pareil.
pub fn agree(first: &[Seen], second: &[Seen]) -> Vec<Seen> {
    let same = |a: &Seen| {
        let b = second.iter().find(|b| b.item == a.item && b.market == a.market)?;
        let average = a.average.filter(|v| b.average == Some(*v));
        let offers = a.offers.iter().filter(|(lot, price)| b.offers.get(lot) == Some(price)).map(|(l, p)| (*l, *p)).collect();
        Some(Seen { average, offers, ..a.clone() })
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
    // Mettre en minuscules peut changer la longueur de certains caractères : les positions ne valent que si elle est égale.
    if lower.len() != body.len() {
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
    fn infobulle_nom_et_prix_moyen() {
        let c = catalog();
        let seen = read(&tooltip(), &c);
        assert_eq!(seen.len(), 1);
        assert_eq!((seen[0].item, seen[0].average, seen[0].market), (id(&c, "Anneau Ouroboulos"), Some(41_500), false));
        assert_eq!((seen[0].x, seen[0].y), (100.0, 60.0));
    }
    #[test]
    fn hdv_prix_le_plus_bas_par_lot() {
        let seen = read(&market(), &catalog());
        assert_eq!(seen[0].average, Some(125_000));
        assert!(seen[0].market);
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
        lines.push(line(60.0, &[("Sable", 700.0), ("Fin", 742.0)]));
        lines.push(line(84.0, &[("Niv.", 700.0), (&c.named("Sable Fin").unwrap().level.to_string(), 735.0)]));
        lines.push(line(130.0, &[("Prix", 700.0), ("moyen", 736.0), ("62", 790.0)]));
        let seen = read(&lines, &c);
        let sand = seen.iter().find(|s| s.item == id(&c, "Sable Fin")).unwrap();
        assert_eq!((sand.average, sand.market), (Some(62), false));
        assert_eq!(seen.iter().find(|s| s.market).unwrap().average, Some(125_000));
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
    }
}
