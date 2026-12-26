//! Remet ses ventes au bon prix dans l'onglet Vente de l'HDV. Ici : lire l'écran, décider, et choisir le geste suivant.
//!
//! Tout ce qui touche aux kamas vient du jeu lui-même, par l'écoute réseau : ses ventes, les offres, le prix moyen.
//! L'écran, qui peut être mal lu, dit seulement où cliquer et confirme ce qui y est écrit. Au moindre doute, la ligne est
//! laissée ou tout s'arrête : un prix faux coûte plus cher qu'un prix en retard.

use crate::catalog::{fold, Catalog, ItemId};
use crate::prices::LOTS;
use crate::figures::{light, Figures, Number, Strip};
use crate::screen::{distance, identify, Image, Line, Word};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

pub type Spot = (i32, i32);

/// Une vente. Deux lots identiques ont la même clé : l'un vaut l'autre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Key {
    pub item: ItemId,
    pub lot: u32,
    pub price: u64,
}

/// Une ligne de la liste, telle que lue. Elle ne vaut rien tant qu'elle ne correspond pas à une vente connue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub item: ItemId,
    pub lot: Option<u32>,
    pub price: u64,
    pub at: Spot,
}

/// Partie gauche : le lot choisi.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub item: ItemId,
    /// Taille de lot écrite sous « Quantité ».
    pub lot: Option<u32>,
    /// Nombre lu dans le champ du prix. `whole` : il commence bien au bord du champ.
    pub shown: Option<u64>,
    pub whole: bool,
    /// Les deux lectures ont vu ce même nombre.
    pub sure: bool,
    /// Rien n'est écrit dans le champ. Un champ illisible n'est pas vide.
    pub blank: bool,
    pub field: Spot,
    pub modify: Spot,
    /// Intérieur du champ, sans son cadre ni le symbole du kama.
    pub inside: (f32, f32, f32, f32),
}

impl Panel {
    /// Le champ relu seul et de près, à deux échelles : son cadre et le surlignage gênent la lecture de l'ensemble.
    /// `ink` : part de l'intérieur qui n'est pas du fond.
    pub fn reread(self, near: &[Line], nearer: &[Line], ink: f32) -> Panel {
        let see = |lines: &[Line]| {
            let words: Vec<Word> = lines.iter().flatten().filter_map(uncaret).collect();
            let refs: Vec<&Word> = words.iter().collect();
            let edge = words.first().is_some_and(|w| w.x - self.inside.0 < 0.09 * self.inside.2);
            number(&refs).map(|n| (n, edge))
        };
        let blank = self.shown.is_none() && ink < BLANK;
        let (shown, whole, sure) = match (see(near), see(nearer)) {
            (Some(a), Some(b)) if a == b => (Some(a.0), a.1, true),
            (Some(_), Some(_)) => (None, false, false),
            (Some(one), None) | (None, Some(one)) if self.shown.is_none_or(|n| n == one.0) => (Some(one.0), one.1, self.sure),
            (None, None) => (self.shown, self.whole, self.sure),
            _ => (None, false, false),
        };
        // Deux lectures sûres mais différentes : aucune n'est crue.
        let clash = self.sure && sure && self.shown != shown;
        Panel { shown: shown.filter(|_| !clash), whole, sure: sure && !clash, blank, ..self }
    }

    /// Le champ montre-t-il ce prix ? Un « 1 » isolé en tête échappe souvent à la lecture : il est admis seulement si le
    /// reste est écrit à sa place, plus loin que le bord du champ.
    fn shows(&self, price: u64) -> bool {
        match self.shown {
            Some(n) if self.whole => n == price,
            Some(n) => lost_one(price) == Some(n),
            None => false,
        }
    }
}

/// Le curseur seul dans un champ vide couvre moins que ça ; le plus petit prix, bien plus.
const BLANK: f32 = 0.02;

/// Part des points qui se détachent du fond, pris dans un coin. `area` : gauche, haut, largeur, hauteur.
pub fn ink(image: &Image, area: (f32, f32, f32, f32)) -> f32 {
    let (x, y) = (area.0.max(0.0) as usize, area.1.max(0.0) as usize);
    let (right, bottom) = (x.saturating_add(area.2 as usize).min(image.w), y.saturating_add(area.3 as usize).min(image.h));
    if x >= right || y >= bottom {
        return 1.0;
    }
    let at = |x: usize, y: usize| image.pixels[(y * image.w + x) * 4..][..3].iter().map(|v| i32::from(*v)).collect::<Vec<_>>();
    let ground = at(right - 1, y);
    let marked = (y..bottom).flat_map(|y| (x..right).map(move |x| (x, y))).filter(|(x, y)| at(*x, *y).iter().zip(&ground).any(|(a, b)| (a - b).abs() > 40)).count();
    marked as f32 / ((right - x) * (bottom - y)) as f32
}

/// Sans le curseur, lu comme une barre après le nombre. Une barre collée à un groupe de trois chiffres ne peut pas être un 1.
fn uncaret(w: &Word) -> Option<Word> {
    let text = match w.text.strip_suffix('|') {
        Some(rest) if rest.is_empty() || rest.len() == 3 => rest,
        _ => &w.text,
    };
    (!text.is_empty()).then(|| Word { text: text.to_string(), ..w.clone() })
}

/// « 1 874 » dont le premier groupe n'est pas lu.
fn lost_one(price: u64) -> Option<u64> {
    let text = price.to_string();
    let rest = text.strip_prefix('1').filter(|r| !r.is_empty() && r.len() % 3 == 0 && !r.starts_with('0'))?;
    rest.parse().ok()
}

/// Onglet Vente tel qu'il est lu.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub rows: Vec<Row>,
    pub panel: Option<Panel>,
    /// Milieu de la liste, pour la faire défiler.
    pub list: Spot,
}

fn is(word: &Word, text: &str) -> bool {
    fold(&word.text) == text
}
fn middle(w: &Word) -> f32 {
    w.y + w.h / 2.0
}
fn near(a: &Word, b: &Word) -> bool {
    (middle(a) - middle(b)).abs() <= 0.8 * a.h.max(b.h)
}
fn spot(x: f32, y: f32) -> Spot {
    (x.round() as i32, y.round() as i32)
}

/// Nombre écrit par groupes de trois chiffres, suivi du symbole du kama lu n'importe comment. `None` au moindre doute.
fn number(words: &[&Word]) -> Option<u64> {
    let text = words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
    let start = text.find(|c: char| c.is_ascii_digit())?;
    // Une lettre avant : c'est peut-être un chiffre lu de travers.
    if text[..start].contains(char::is_alphanumeric) {
        return None;
    }
    let end = text[start..].find(|c: char| !c.is_ascii_digit() && !matches!(c, ' ' | '\u{a0}' | '\u{202f}')).map_or(text.len(), |i| start + i);
    // Lettre qui ressemble à un chiffre, collée au nombre, ou un chiffre de plus ensuite.
    if text[end..].starts_with(['o', 'O', 'l', 'I', 'S', 's', 'B', 'Z', 'z', 'q', 'g', 'b', '|']) && !text[..end].ends_with(' ') || text[end..].contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let groups: Vec<&str> = text[start..end].split([' ', '\u{a0}', '\u{202f}']).filter(|g| !g.is_empty()).collect();
    let (first, rest) = groups.split_first()?;
    let whole = if rest.is_empty() { first.len() <= 9 } else { first.len() <= 3 && rest.iter().all(|g| g.len() == 3) };
    groups.concat().parse().ok().filter(|n| whole && *n > 0 && !first.starts_with('0'))
}

/// Partie de l'image à relire de près : tout l'onglet Vente.
pub fn area(lines: &[Line]) -> Option<(f32, f32, f32, f32)> {
    let words: Vec<&Word> = lines.iter().flatten().collect();
    let (name, price) = words.iter().filter(|w| is(w, "nom")).find_map(|n| {
        let price = words.iter().find(|w| is(w, "prix") && near(w, n) && w.x > n.x + 10.0 * n.h)?;
        Some((*n, *price))
    })?;
    let h = name.h;
    let left = (name.x - 32.0 * h).max(0.0);
    let top = (name.y - 12.0 * h).max(0.0);
    Some((left, top, price.x + 10.0 * h - left, 72.0 * h))
}

/// Lit l'onglet Vente. `None` s'il n'est pas affiché.
pub fn read(lines: &[Line], catalog: &Catalog) -> Option<Tab> {
    let words: Vec<&Word> = lines.iter().flatten().collect();
    // Titres de la liste : « Nom … Lot … Prix » sur la même hauteur.
    let title = |name: &str, like: &Word, after: f32| words.iter().find(|w| is(w, name) && near(w, like) && w.x > after).copied();
    let (name, lot, price) = words.iter().filter(|w| is(w, "nom")).find_map(|n| {
        let lot = title("lot", n, n.x + n.w)?;
        Some((*n, lot, title("prix", n, lot.x + lot.w)?))
    })?;
    words.iter().find(|w| is(w, "vente") && w.y < name.y)?;
    let h = name.h;
    let left = name.x - 5.0 * h;
    let end = price.x + price.w + 6.0 * h;
    let inside = |w: &&&Word| w.x > lot.x + 4.0 * h && w.x < end && w.y > name.y + h && w.y < name.y + 80.0 * h && w.text.contains(|c: char| c.is_ascii_digit());
    // Une ligne se repère à son prix, toujours écrit en plusieurs caractères.
    let mut digits: Vec<&Word> = words.iter().filter(inside).copied().collect();
    digits.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut costs: Vec<&Word> = Vec::new();
    for w in digits {
        if costs.iter().all(|c| (middle(c) - middle(w)).abs() > 1.5 * h) {
            costs.push(w);
        }
    }
    let mut rows = Vec::new();
    for cost in costs {
        let y = middle(cost);
        let mut line: Vec<&Word> = words.iter().filter(|w| (middle(w) - y).abs() <= h && w.x > left && w.x < end).copied().collect();
        line.sort_by(|a, b| a.x.total_cmp(&b.x));
        // Avant le nom, l'icône est souvent lue comme quelques signes ; après, il y a le temps restant.
        let label: Vec<&str> = line.iter().filter(|w| w.x + w.w > name.x - 0.8 * h && w.x < lot.x - 2.5 * h).map(|w| w.text.as_str()).collect();
        let label: Vec<&str> = label.into_iter().skip_while(|t| t.chars().filter(|c| c.is_alphabetic()).count() < 2).collect();
        let long = label.iter().rposition(|t| t.starts_with(|c: char| c.is_ascii_digit())).unwrap_or(label.len());
        let Some(item) = identify(catalog, &label[..long].join(" "), None) else { continue };
        let Some(price) = number(&line.iter().filter(|w| w.x > lot.x + 4.0 * h).copied().collect::<Vec<_>>()) else { continue };
        let cell: Vec<&Word> = line.iter().filter(|w| (w.x - lot.x).abs() < 3.5 * h).copied().collect();
        // Une lettre dans la case : « 1OO » n'est pas 1.
        let lot = number(&cell).filter(|_| !cell.iter().any(|w| w.text.contains(char::is_alphabetic))).and_then(|n| u32::try_from(n).ok()).filter(|l| LOTS.contains(l));
        rows.push(Row { item, lot, price, at: spot(name.x + 4.0 * h, y) });
    }
    Some(Tab { rows, panel: panel(&words, left, catalog), list: spot(lot.x - 8.0 * h, name.y + 22.0 * h) })
}

fn panel(words: &[&Word], right: f32, catalog: &Catalog) -> Option<Panel> {
    let side: Vec<&Word> = words.iter().filter(|w| w.x < right).copied().collect();
    let find = |name: &str| side.iter().find(|w| fold(&w.text).starts_with(name)).copied();
    let (modify, remove) = (find("modifier")?, find("retirer")?);
    let h = remove.h;
    // Deux boutons distincts, côte à côte.
    if !near(modify, remove) || modify.x < remove.x + remove.w {
        return None;
    }
    // « Prix du lot », puis le champ juste dessous.
    let title = side.iter().find(|w| is(w, "prix") && side.iter().any(|d| is(d, "du") && near(d, w))).copied()?;
    let mut field: Vec<&Word> = side.iter().filter(|w| w.y > title.y + 1.2 * h && w.y < title.y + 4.6 * h && w.x < title.x + 13.0 * h).copied().collect();
    field.sort_by(|a, b| a.x.total_cmp(&b.x));
    // À droite du champ se trouve le symbole du kama, souvent lu comme un chiffre.
    let amount: Vec<&Word> = field.iter().filter(|w| w.h < 2.2 * h).copied().collect();
    let lot = quantity(&side, h);
    let item = heading(&side, h, catalog)?;
    let first = amount.iter().find(|w| w.text.starts_with(|c: char| c.is_ascii_digit()));
    Some(Panel {
        item,
        lot,
        shown: number(&amount).filter(|_| amount.len() == field.len()),
        sure: false,
        blank: field.is_empty(),
        whole: first.is_some_and(|w| w.x - title.x < 1.6 * h),
        // Après le dernier chiffre : au milieu, le curseur couperait le nombre en deux.
        field: spot(title.x + 13.0 * h, title.y + 3.4 * h),
        modify: spot(modify.x + modify.w / 2.0, middle(modify)),
        inside: (title.x + 0.4 * h, title.y + 2.8 * h, 12.6 * h, 2.1 * h),
    })
}

/// Ne garde que ce que deux lectures disent pareil.
pub fn agree(a: Tab, b: &Tab) -> Tab {
    let same = |r: &Row, o: &Row| (o.item, o.price) == (r.item, r.price) && (o.at.1 - r.at.1).abs() < 12;
    let rows = a.rows.into_iter().filter_map(|r| b.rows.iter().find(|o| same(&r, o)).map(|o| Row { lot: r.lot.filter(|l| o.lot == Some(*l)), ..r })).collect();
    let panel = a.panel.zip(b.panel.as_ref()).filter(|(a, b)| a.item == b.item).map(|(a, b)| {
        let sure = a.shown.is_some() && (a.shown, a.whole) == (b.shown, b.whole);
        // Une seule des deux lectures a réussi : c'est admis pour regarder, jamais pour valider.
        let (shown, whole) = if sure || b.shown.is_none() { (a.shown, a.whole) } else if a.shown.is_none() { (b.shown, b.whole) } else { (None, false) };
        Panel { lot: a.lot.filter(|l| b.lot == Some(*l)), shown, whole, sure, blank: a.blank && b.blank, ..a }
    });
    Tab { rows, panel, list: a.list }
}

/// Vente connue qui correspond à une ligne lue. `None` s'il n'y en a pas, ou plusieurs.
fn resolve(row: &Row, own: &[Key]) -> Option<Key> {
    let fits = |k: &&Key| k.item == row.item && (k.price == row.price || lost_one(k.price) == Some(row.price)) && row.lot.is_none_or(|l| l == k.lot);
    let mut found: Vec<Key> = own.iter().filter(fits).copied().collect();
    found.dedup();
    let first = *found.first()?;
    found.iter().all(|k| *k == first).then_some(first)
}

/// Lot choisi à gauche de l'onglet Vente, qu'il soit déjà en vente ou à y mettre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub item: ItemId,
    /// Écrit sous « Quantité ». `None` : pas lu avec certitude.
    pub lot: Option<u32>,
}

/// Titre « Prix du lot », et taille des capitales du jeu, d'après laquelle tout est placé.
fn price_title<'a>(words: &[&'a Word]) -> Option<(&'a Word, f32)> {
    let beside = |w: &Word, text: &str| words.iter().any(|d| is(d, text) && near(d, w) && d.x > w.x && d.x < w.x + 8.0 * w.h);
    words.iter().find(|w| is(w, "prix") && beside(w, "du") && beside(w, "lot")).map(|w| (*w, 0.76 * w.h))
}

/// Hauteur des capitales du jeu dans l'onglet Vente. `None` s'il n'est pas affiché.
pub fn letter(lines: &[Line]) -> Option<f32> {
    price_title(&lines.iter().flatten().collect::<Vec<_>>()).map(|(_, h)| h)
}

/// Partie à relire de près pour `chosen`.
pub fn chosen_area(lines: &[Line]) -> Option<(f32, f32, f32, f32)> {
    let words: Vec<&Word> = lines.iter().flatten().collect();
    let (title, h) = price_title(&words)?;
    // Large : à un demi-point près sur la taille du titre, la fin d'un nom long serait coupée. La liste de droite est ignorée ensuite.
    Some(((title.x - 2.0 * h).max(0.0), (title.y - 14.0 * h).max(0.0), 32.0 * h, 27.0 * h))
}

/// Partie de la fenêtre à photographier pour suivre ce panneau : l'objet choisi et son tableau, sans la liste de droite. Une
/// marge : rien ne doit toucher le bord. `area` : voir `chosen_area`.
pub fn frame((x, y, w, h): Area) -> Area {
    let edge = 0.05 * w;
    let (left, top) = ((x - edge).max(0.0), (y - edge).max(0.0));
    (left, top, x + w + edge - left, y + 3.0 * h - top)
}

/// L'onglet est resté au même endroit, à quelques points près : la lecture n'est pas plus précise. `field` : place connue du champ
/// du prix, voir `price_field`.
pub fn still_there(lines: &[Line], field: Area) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() < field.2 / 40.0;
    price_field(lines).is_some_and(|f| near(f.0, field.0) && near(f.1, field.1) && near(f.2, field.2))
}

/// Même endroit, compté depuis un autre coin.
pub fn moved((x, y, w, h): Area, (dx, dy): (f32, f32)) -> Area {
    (x + dx, y + dy, w, h)
}

/// Champ « Prix du lot » et son titre.
pub fn price_field(lines: &[Line]) -> Option<Area> {
    let words: Vec<&Word> = lines.iter().flatten().collect();
    let (title, h) = price_title(&words)?;
    Some((title.x - h, title.y - 0.5 * h, 18.0 * h, 6.4 * h))
}

/// Objet et taille de lot affichés à gauche de l'onglet Vente.
pub fn chosen(lines: &[Line], catalog: &Catalog) -> Option<Chosen> {
    chosen_near(lines, catalog, None)
}

/// `asked` : l'objet dont le jeu vient d'envoyer les offres. Il départage deux objets du même nom, et rattrape un nom mal lu.
pub fn chosen_near(lines: &[Line], catalog: &Catalog, asked: Option<ItemId>) -> Option<Chosen> {
    let words: Vec<&Word> = lines.iter().flatten().collect();
    let (title, h) = price_title(&words)?;
    let side: Vec<&Word> = words.into_iter().filter(|w| w.x < title.x + 26.0 * h && w.x > title.x - 3.0 * h).collect();
    let (name, level) = label(&side, h)?;
    Some(Chosen { item: named(catalog, &name, level, asked)?, lot: quantity(&side, h) })
}

/// Quantité seule, pour un objet que le catalogue ne connaît pas.
pub fn lot_read(lines: &[Line]) -> Option<u32> {
    let words: Vec<&Word> = lines.iter().flatten().collect();
    let (title, h) = price_title(&words)?;
    let side: Vec<&Word> = words.into_iter().filter(|w| w.x < title.x + 26.0 * h && w.x > title.x - 3.0 * h).collect();
    quantity(&side, h)
}

/// Le nom et le niveau lus sont exactement ceux de cet objet : une seule lecture suffit.
pub fn exactly(lines: &[Line], catalog: &Catalog, item: ItemId) -> bool {
    let words: Vec<&Word> = lines.iter().flatten().collect();
    let Some((title, h)) = price_title(&words) else { return false };
    let side: Vec<&Word> = words.into_iter().filter(|w| w.x < title.x + 26.0 * h && w.x > title.x - 3.0 * h).collect();
    let same = |i: &crate::catalog::Item| label(&side, h).is_some_and(|(name, level)| i.folded == fold(&name) && level == Some(i.level));
    catalog.item(item).is_some_and(same) && catalog.items().filter(|i| same(i)).count() == 1
}

/// Nom affiché à gauche de l'onglet Vente, tel qu'il est lu, reconnu ou non.
pub fn chosen_name(lines: &[Line]) -> Option<String> {
    let words: Vec<&Word> = lines.iter().flatten().collect();
    let (title, h) = price_title(&words)?;
    let side: Vec<&Word> = words.into_iter().filter(|w| w.x < title.x + 26.0 * h && w.x > title.x - 3.0 * h).collect();
    label(&side, h).map(|(name, _)| name).filter(|n| !n.is_empty())
}

fn named(catalog: &Catalog, name: &str, level: Option<u16>, asked: Option<ItemId>) -> Option<ItemId> {
    let asked = asked.and_then(|id| catalog.item(id));
    let read = fold(name);
    if read.is_empty() {
        return None;
    }
    // Le début ou la fin d'un nom long peut manquer.
    let part = |i: &&crate::catalog::Item| i.folded == read || read.chars().count() >= 5 && i.folded.contains(&read) && level.is_none_or(|l| l == i.level);
    if let Some(item) = asked.filter(part) {
        return Some(item.id);
    }
    // Un nom auquel il manque une ligne peut être celui d'un autre objet : un nom plus long, de ce niveau, le trahit.
    let longer = || catalog.items().any(|i| Some(i.level) == level && i.folded != read && i.folded.contains(&read));
    let fits = |id: &ItemId| level.is_none() || catalog.item(*id).map(|i| i.level) == level || !longer();
    level.and_then(|_| identify(catalog, name, level)).filter(fits).or_else(|| identify(catalog, name, None).filter(fits)).or_else(|| asked.filter(|i| resembles(&read, &i.folded)).map(|i| i.id))
}

/// Un tiers des lettres au plus sont mal lues.
fn resembles(read: &str, name: &str) -> bool {
    let letters = |t: &str| t.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let (read, name) = (letters(read), letters(name));
    read.chars().count() >= 3 && distance(&read, &name) * 3 <= name.chars().count()
}

/// Tableau « Actuellement en vente » et prix moyen, tels qu'affichés sous l'objet choisi. Sert quand le réseau ne dit rien.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// Taille de lot, prix, et l'espace vide entre les deux : de l'encre à cet endroit, et un chiffre n'a pas été lu.
    pub offers: Vec<(u32, u64, Area)>,
    pub loose: Vec<Loose>,
    /// Aucun nombre sous « Actuellement en vente » : personne n'en vend.
    pub empty: bool,
    /// Ce qui suit chaque nombre à l'écran : le symbole du kama, ou la fin d'un nombre lu à moitié.
    pub tails: Vec<(u64, Area)>,
    pub average: Option<u64>,
    /// L'objet choisi est déjà en vente.
    pub listed: bool,
    /// Prix de la vente choisie. Absent pour un objet pas encore en vente : son champ contient une proposition du jeu.
    pub price: Option<u64>,
    /// Nombre de lignes dessinées, lues ou non.
    pub rows: Option<usize>,
    /// Toutes les lignes dessinées sont là : une taille de lot absente n'est pas en vente.
    pub whole: bool,
    pub marks: Option<Marks>,
    /// Chaque ligne aperçue, même mal lue : son milieu, sa taille de lot, son prix.
    pub hints: Vec<(f32, Option<u32>, Option<u64>)>,
}
/// Gauche, haut, largeur, hauteur.
pub type Area = (f32, f32, f32, f32);

/// Partie à relire de près pour `shown` : de l'objet jusqu'au bas du tableau.
pub fn shown_area(lines: &[Line]) -> Option<Area> {
    let words: Vec<&Word> = lines.iter().flatten().collect();
    let (title, h) = price_title(&words)?;
    Some(((title.x - 2.0 * h).max(0.0), (title.y - 1.5 * h).max(0.0), 30.0 * h, 62.0 * h))
}

/// Repères du tableau. `None` si son en-tête n'est pas lu.
pub fn marks(lines: &[Line]) -> Option<Marks> {
    let words: Vec<&Word> = lines.iter().flatten().collect();
    let (title, h) = price_title(&words)?;
    let lot = words.iter().find(|w| is(w, "lot") && w.y > title.y + 25.0 * h && w.x > title.x && w.x < title.x + 10.0 * h)?;
    let price = words.iter().find(|w| is(w, "prix") && near(w, lot) && w.x > lot.x && w.x < lot.x + 14.0 * h)?;
    Some(Marks { lot: (lot.x, lot.y), price: price.x, average: words.iter().find(|w| is(w, "moyen")).map(|w| w.y), unit: (price.x - lot.x) / 107.0 })
}

pub fn shown(lines: &[Line]) -> Option<Shown> {
    let words: Vec<&Word> = lines.iter().flatten().collect();
    let (title, h) = price_title(&words)?;
    let side: Vec<&Word> = words.into_iter().filter(|w| w.x < title.x + 26.0 * h && w.x > title.x - 3.0 * h).collect();
    let row = |from: f32, to: f32| {
        let mut list: Vec<&Word> = side.iter().filter(|w| middle(w) > from && middle(w) < to).copied().collect();
        list.sort_by(|a, b| a.x.total_cmp(&b.x));
        list
    };
    let mut tails = Vec::new();
    // Aligné sur « Prix moyen » : plus loin, le premier groupe de chiffres manque.
    let average = side.iter().find(|w| is(w, "moyen")).and_then(|w| {
        let line = row(w.y + 1.8 * h, w.y + 4.4 * h);
        number(&line).filter(|_| line[0].x < title.x + 1.0 * h && line[0].text.starts_with(|c: char| c.is_ascii_digit())).inspect(|n| tails.push((*n, tail(&line, h))))
    });
    let field: Vec<&Word> = row(title.y + 1.6 * h, title.y + 4.4 * h).into_iter().filter(|w| w.x < title.x + 13.0 * h && w.h < 2.2 * h).collect();
    let listed = side.iter().any(|w| is(w, "retirer"));
    let price = number(&field).filter(|_| listed && field[0].x < title.x + 1.6 * h);
    let (mut offers, mut loose, mut hints) = (Vec::new(), Vec::new(), Vec::new());
    let digit = |w: &Word| w.text.contains(|c: char| c.is_ascii_digit());
    if let Some(head) = side.iter().find(|w| is(w, "lot") && w.y > title.y + 25.0 * h) {
        let split = head.x + 2.6 * h;
        // Une ligne se repère à son prix : la taille de lot, souvent un seul chiffre, peut échapper à la lecture.
        let mut costs: Vec<&Word> = Vec::new();
        for w in side.iter().filter(|w| w.x >= split && w.y > head.y + 2.0 * h && w.y < head.y + 26.0 * h && digit(w)) {
            if costs.iter().all(|c| (middle(c) - middle(w)).abs() > 1.5 * h) {
                costs.push(w);
            }
        }
        for cost in costs {
            let y = middle(cost);
            let (left, right): (Vec<&Word>, Vec<&Word>) = row(y - 0.9 * h, y + 0.9 * h).into_iter().filter(|w| w.x > head.x - 3.0 * h).partition(|w| w.x < split);
            let lot = number(&left).filter(|_| !left.iter().any(|w| w.text.contains(char::is_alphabetic))).and_then(|n| u32::try_from(n).ok()).filter(|l| LOTS.contains(l));
            hints.push((y, lot, number(&right)));
            let (Some(price), Some(first)) = (number(&right), right.first()) else { continue };
            tails.push((price, tail(&right, h)));
            let gap = |from: f32| (from, first.y, (first.x - 0.4 * h - from).max(1.0), first.h);
            match lot {
                Some(lot) => offers.push((lot, price, gap(left.iter().map(|w| w.x + w.w).fold(0.0, f32::max) + 0.4 * h))),
                None => loose.push(Loose { price, cell: (head.x - 2.8 * h, y - 0.85 * h, 5.3 * h, 1.7 * h), gap: gap(split) }),
            }
        }
        offers.sort_by_key(|o| o.0);
    }
    let table = side.iter().find(|w| fold(&w.text).starts_with("actuellement"));
    let empty = table.is_some_and(|t| !side.iter().any(|w| w.y > t.y + 1.5 * h && w.y < t.y + 30.0 * h && digit(w)));
    Some(Shown { offers, loose, empty, tails, average, listed, price, rows: None, whole: false, marks: marks(lines), hints })
}

/// Place qui suit le dernier chiffre d'un nombre.
fn tail(words: &[&Word], h: f32) -> Area {
    let last = words.iter().filter(|w| w.text.starts_with(|c: char| c.is_ascii_digit())).max_by(|a, b| a.x.total_cmp(&b.x)).or(words.last());
    last.map_or((0.0, 0.0, 0.0, 0.0), |w| {
        // Le symbole du kama est parfois collé aux derniers chiffres : seuls ceux-ci comptent.
        let (all, digits) = (w.text.chars().count(), w.text.chars().take_while(char::is_ascii_digit).count());
        // Largeur d'un chiffre, d'après les groupes de trois du même nombre.
        let clean = words.iter().find(|o| o.text.len() == 3 && o.text.chars().all(|c| c.is_ascii_digit())).map_or(0.0, |o| o.w / 3.0).max(1.08 * h);
        let end = if digits < all { w.x + (digits as f32 * clean).min(w.w) } else { w.x + w.w };
        (end + 0.15 * h, middle(w) - 0.6 * h, 7.0 * h, 1.2 * h)
    })
}

/// Le nombre est lu en entier : il n'est suivi que du symbole du kama, bien plus étroit que trois chiffres.
fn ended(image: &Image, (x, y, w, tall): Area) -> bool {
    let h = tall / 1.2;
    let (left, right) = (x.max(0.0) as usize, ((x + w) as usize).min(image.w));
    let (top, bottom) = (y.max(0.0) as usize, ((y + tall) as usize).min(image.h));
    if left >= right || top >= bottom {
        return false;
    }
    let at = |x: usize, y: usize| image.pixels[(y * image.w + x) * 4..][..3].iter().map(|v| i32::from(*v)).sum::<i32>();
    // Le fond est celui de la ligne, juste après le nombre : à droite du panneau, il peut être tout autre.
    let near = (left + (0.45 * h).ceil() as usize).min(right).max(left + 1);
    let mut all: Vec<i32> = (left..near).flat_map(|x| (top..bottom).map(move |y| at(x, y))).collect();
    let middle = all.len() / 2;
    let ground = *all.select_nth_unstable(middle).1;
    let above = (0.45 * h).ceil() as usize;
    let (mut first, mut last) = (None, 0);
    for x in left..right {
        let marked = (top..bottom).filter(|y| (at(x, *y) - ground).abs() > 90).count();
        // Le bord de la ligne ou du panneau continue bien au-dessus et au-dessous. Un chiffre, non.
        let beyond = [top.saturating_sub(above), (bottom + above).min(image.h - 1)];
        if marked == bottom - top && beyond.iter().all(|y| (at(x, *y) - ground).abs() > 90) {
            break;
        }
        if marked == 0 {
            continue;
        }
        // Un grand vide : la suite n'est plus ce nombre.
        if first.is_some() && (x - last) as f32 > 1.5 * h {
            break;
        }
        first = first.or(Some(x));
        last = x;
    }
    first.is_none_or(|first| ((last - first + 1) as f32) < 2.6 * h)
}

/// Ligne du tableau dont la taille de lot n'a pas été lue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loose {
    pub price: u64,
    /// Case où la taille de lot est dessinée.
    pub cell: Area,
    /// Espace vide entre elle et le prix.
    pub gap: Area,
}

impl Shown {
    /// Complète les lignes dont la taille de lot n'est pas lue, d'après son dessin, et retire celles dont un chiffre a pu échapper.
    pub fn complete(mut self, image: &Image) -> Self {
        for row in std::mem::take(&mut self.loose) {
            let (x, y, w, h) = row.cell;
            let lot = drawn(image, (x.max(0.0) as usize, (x + w) as usize), (y.max(0.0) as usize, (y + h) as usize), h / 1.7);
            if let Some(lot) = lot.filter(|l| self.offers.iter().all(|o| o.0 != *l)) {
                self.offers.push((lot, row.price, row.gap));
            }
        }
        self.offers.sort_by_key(|o| o.0);
        // Une lecture sur quatre où le symbole du kama gêne ne condamne pas la ligne. Un même nombre peut être écrit ailleurs.
        let whole = |price: u64, y: Option<f32>| self.tails.iter().filter(|t| t.0 == price && y.is_none_or(|y| (t.1 .1 - y).abs() < t.1 .3)).any(|t| ended(image, t.1));
        self.offers.retain(|(_, price, gap)| ink(image, *gap) <= TRACE && whole(*price, Some(gap.1)));
        self.average = self.average.filter(|a| whole(*a, None));
        self
    }
    /// Vérifie et complète d'après le dessin des chiffres. Il départage ou complète la lecture ; quand elle dit clairement autre chose,
    /// la ligne est laissée de côté. `refused` : nombres déjà démentis dans cette image.
    fn drawn(mut self, image: &Image, figures: &mut Figures, refused: &mut Vec<u64>) -> Self {
        let Some(marks) = self.marks else { return self };
        let average = drawn_average(image, &marks);
        let rows = drawn_rows(image, &marks);
        let beside = |row: &Drawn, y: f32| (row.y - y).abs() < 8.0 * marks.unit;
        let line = |o: &(u32, u64, Area)| rows.iter().flat_map(|r| &r.0).find(|r| beside(r, o.2 .1 + o.2 .3 / 2.0));
        self.offers.retain(|o| line(o).and_then(|r| r.lot).is_none_or(|lot| lot == o.0));
        let numbers: Vec<(&Number, u64)> = average.iter().zip(self.average).chain(self.offers.iter().filter_map(|o| Some((&line(o)?.number, o.1)))).collect();
        for (i, (number, read)) in numbers.iter().enumerate() {
            let wrong = if figures.ready() {
                figures.denies(number, *read)
            } else {
                // Au début, les nombres d'un même tableau se vérifient entre eux.
                let mut known = figures.clone();
                numbers.iter().enumerate().filter(|(other, _)| *other != i).for_each(|(_, (number, read))| known.learn(number, *read));
                known.denies(number, *read)
            };
            if wrong {
                refused.push(*read);
            }
        }
        for (number, read) in &numbers {
            // Une première lecture fausse a pu tromper : ses dessins sont oubliés avec celui-ci.
            if !refused.contains(read) || !figures.ready() {
                figures.learn(number, *read);
            }
        }
        self.average = self.average.filter(|a| !refused.contains(a)).or_else(|| figures.read(average.as_ref().filter(|_| self.average.is_none())?));
        self.offers.retain(|o| !refused.contains(&o.1));
        let Some((rows, full)) = rows else { return self };
        self.empty &= full && rows.is_empty() && clear(image, &marks, 0);
        let known: Vec<bool> = rows.iter().map(|r| self.offers.iter().any(|o| beside(r, o.2 .1 + o.2 .3 / 2.0))).collect();
        for row in rows.iter().zip(known).filter(|(_, known)| !known).map(|(r, _)| r) {
            let hints: Vec<_> = self.hints.iter().filter(|h| beside(row, h.0)).collect();
            let lots: Vec<u32> = hints.iter().filter_map(|h| h.1).chain(row.lot).collect();
            let Some(lot) = lots.first().filter(|l| lots.iter().all(|o| o == *l) && (row.lot.is_some() || lots.len() > 1)) else { continue };
            let costs: Vec<u64> = hints.iter().filter_map(|h| h.2).collect();
            let price = figures.read(&row.number).or_else(|| costs.iter().copied().find(|c| figures.check(&row.number, *c) == Some(true)));
            // Une lecture qui a seulement perdu le début du nombre ne contredit rien.
            let agrees = |price: u64, read: u64| {
                let (price, read) = (price.to_string(), read.to_string());
                price == read || read.len() % 3 == 0 && price.ends_with(&read)
            };
            let Some(price) = price.filter(|p| costs.iter().all(|c| agrees(*p, *c))) else { continue };
            // Un chiffre mal appris ne se voit pas dans son dessin : le reste du tableau doit au moins donner le même ordre de prix.
            let mut others = self.offers.iter().map(|o| o.1 / u64::from(o.0)).chain(self.average).filter(|unit| *unit > 0);
            let unit = price / u64::from(*lot);
            if !others.any(|o| unit <= o.saturating_mul(3) && o <= unit.saturating_mul(3).max(3)) {
                continue;
            }
            if self.offers.iter().all(|o| o.0 != *lot) {
                self.offers.push((*lot, price, (0.0, row.y - 1.0, 1.0, 2.0)));
            }
        }
        self.offers.sort_by_key(|o| o.0);
        // Le jeu range les lots du plus petit au plus grand.
        let sorted = self.offers.windows(2).all(|two| two[0].2 .1 < two[1].2 .1);
        let seen = full && spaced(&rows, &marks) && clear(image, &marks, rows.len());
        (self.rows, self.whole) = (full.then_some(rows.len()), seen && sorted && !rows.is_empty() && self.offers.len() == rows.len());
        self
    }
    pub fn prices(&self) -> Vec<(u32, u64)> {
        self.offers.iter().map(|o| (o.0, o.1)).collect()
    }
    /// Personne ne vend cette taille de lot : c'est certain. La sienne y serait si l'objet choisi est déjà en vente.
    pub fn lacks(&self, lot: u32) -> bool {
        self.empty || self.whole && !self.listed && self.offers.iter().all(|o| o.0 != lot)
    }
    /// `later` ne change rien pour ce lot : une ligne de plus, mieux lue, n'est pas un changement.
    pub fn holds(&self, later: &Self, lot: u32) -> bool {
        let (before, now) = (self.prices(), later.prices());
        let has = |rows: &[(u32, u64)]| rows.iter().any(|o| o.0 == lot);
        before.iter().all(|row| now.contains(row)) && has(&before) == has(&now) && self.lacks(lot) == later.lacks(lot)
    }
    /// Les mêmes nombres, où qu'ils soient à l'écran.
    pub fn same(&self, other: &Self) -> bool {
        (self.prices(), self.average, self.price) == (other.prices(), other.average, other.price)
    }
}

/// Repères de l'en-tête du tableau : « Lot » et « Prix ». Leur écart donne l'échelle bien mieux que la hauteur d'une lettre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marks {
    lot: (f32, f32),
    price: f32,
    /// Haut de « Prix moyen ».
    average: Option<f32>,
    /// Un point de l'écran relevé.
    unit: f32,
}

/// Une ligne du tableau telle qu'elle est dessinée, lue ou non.
pub struct Drawn {
    /// Milieu de la ligne.
    pub y: f32,
    /// Taille de lot d'après son dessin.
    pub lot: Option<u32>,
    pub number: Number,
}

/// Lignes dessinées sous l'en-tête, de haut en bas, et si elles y sont toutes : l'une d'elles peut ne pas avoir le dessin attendu.
/// `None` si le bas du tableau ne se voit pas.
pub fn drawn_rows(image: &Image, m: &Marks) -> Option<(Vec<Drawn>, bool)> {
    let u = m.unit;
    let x = |x: f32| (m.price + x * u).round().max(0.0) as usize;
    let y = |y: f32| (m.lot.1 + y * u).round().max(0.0) as usize;
    // Quatre lignes au plus, une par taille de lot.
    let (top, bottom, left, right) = (y(24.0), y(186.0), x(-150.0), x(46.5));
    if right >= image.w || bottom >= image.h || left >= x(-129.0) || top >= bottom || !(0.4..6.0).contains(&u) {
        return None;
    }
    // Rien n'est jamais écrit entre l'image de l'objet et la taille de lot.
    let ground = grounds(image, (left, top, x(-129.0), bottom));
    let split = x(-78.0);
    let inked = |y: usize| (split..right).any(|x| (light(image, x, y) - ground[y - top]).abs() > 90);
    let mut bands: Vec<(usize, usize)> = Vec::new();
    for y in (top..bottom).filter(|y| inked(*y)) {
        match bands.last_mut() {
            Some((_, end)) if *end == y => *end = y + 1,
            _ => bands.push((y, y + 1)),
        }
    }
    let row = |&(from, to): &(usize, usize)| {
        let (tall, middle) = ((to - from) as f32 / u, (from + to) as f32 / 2.0);
        let (above, below) = ((middle - 9.0 * u) as usize, (middle + 9.0 * u) as usize);
        if !(8.0..18.0).contains(&tall) || above < top || below > bottom {
            return None;
        }
        let strip = Strip::new(image, (split, above, right, below), &ground[above - top..below - top], 10.8 * u)?;
        // Le symbole du kama a toujours la même place ; le nombre s'arrête toujours au même endroit.
        let place = |edge: usize| ((split + edge) as f32 - m.price) / u;
        let (runs, sign): (Vec<_>, Vec<_>) = strip.runs(0.0).into_iter().partition(|run| place(run.0) < 26.0);
        let ends = [(place(runs.last()?.1), 22.8), (place(sign.first()?.0), 30.0)];
        (runs[0].0 as f32 > 4.0 * u && ends.iter().all(|(seen, usual)| (seen - usual).abs() < 4.0)).then_some(())?;
        let cell = (x(-137.0), x(-79.0));
        // `drawn` compte en hauteurs du titre, un peu plus petites que celle d'un chiffre.
        Some(Drawn { y: middle, lot: drawn(image, cell, (above, below), 9.12 * u), number: Number { strip, runs } })
    };
    let rows: Vec<Drawn> = bands.iter().filter_map(row).collect();
    let full = rows.len() == bands.len();
    Some((rows, full))
}

/// Les lignes se suivent sans trou depuis l'en-tête.
fn spaced(rows: &[Drawn], m: &Marks) -> bool {
    rows.iter().enumerate().all(|(i, r)| (r.y - m.lot.1 - (47.3 + 39.2 * i as f32) * m.unit).abs() < 6.0 * m.unit)
}

/// Sous la dernière ligne, le fond est celui du panneau, vu juste sous l'en-tête : rien ne cache la suite.
fn clear(image: &Image, m: &Marks, rows: usize) -> bool {
    let at = |v: f32| (m.lot.1 + v * m.unit).round().max(0.0) as usize;
    let (left, right) = ((m.price - 150.0 * m.unit).max(0.0) as usize, (m.price + 46.5 * m.unit) as usize);
    let panel = grounds(image, (left, at(18.0), right, at(26.0)));
    let below = grounds(image, (left, at(31.0 + 39.2 * rows as f32), right, at(186.0)));
    let Some(ground) = panel.get(panel.len() / 2) else { return false };
    below.iter().all(|b| (b - ground).abs() < 12)
}

/// Prix moyen tel qu'il est dessiné : aligné à gauche, suivi du symbole du kama.
fn drawn_average(image: &Image, m: &Marks) -> Option<Number> {
    let u = m.unit;
    let x = |x: f32| (m.price + x * u).round().max(0.0) as usize;
    let middle = m.average? + 31.5 * u;
    let (top, bottom, left, right) = ((middle - 9.0 * u) as usize, (middle + 9.0 * u) as usize, x(-174.0), x(-50.0));
    if right >= image.w || bottom >= image.h || left >= right || !(0.4..6.0).contains(&u) {
        return None;
    }
    let strip = Strip::new(image, (left, top, right, bottom), &grounds(image, (left, top, right, bottom)), 10.8 * u)?;
    let clusters = strip.runs(0.42 * 10.8 * u);
    let sign = clusters.last().filter(|c| clusters.len() > 1 && (10.0..18.0).contains(&((c.1 - c.0) as f32 / u)))?.0;
    let runs: Vec<_> = strip.runs(0.0).into_iter().filter(|run| run.1 <= sign).collect();
    let apart = (sign - runs.last()?.1) as f32 / u;
    ((runs[0].0 as f32) < 7.0 * u && apart < 11.0).then_some(Number { strip, runs })
}

/// Le fond change d'une ligne à l'autre : chaque ligne de points a le sien.
fn grounds(image: &Image, (left, top, right, bottom): (usize, usize, usize, usize)) -> Vec<i32> {
    (top..bottom).map(|y| {
        let mut all: Vec<i32> = (left..right).map(|x| light(image, x, y)).collect();
        let middle = all.len() / 2;
        *all.select_nth_unstable(middle).1
    }).collect()
}

/// Lit le tableau et le prix moyen à plusieurs échelles, et encore à d'autres tant qu'il manque une ligne. `figures` : dessins des
/// chiffres du jeu, appris au passage.
pub fn table(image: &Image, figures: &mut Figures, mut read: impl FnMut(f32) -> Vec<Line>) -> Shown {
    let mut reads: Vec<Shown> = [2.0, 2.7, 3.4, 1.5].into_iter().filter_map(|scale| shown(&read(scale))).collect();
    let mut refused = Vec::new();
    let mut all = agreed(&reads).complete(image).drawn(image, figures, &mut refused);
    for scale in [2.35, 3.0, 4.0] {
        let glimpsed = reads.iter().map(|r| r.offers.len() + r.loose.len()).max().unwrap_or(0);
        if all.average.is_some() && (all.empty || all.whole || all.rows.is_none() && glimpsed > 0 && all.offers.len() >= glimpsed) {
            break;
        }
        reads.extend(shown(&read(scale)));
        all = agreed(&reads).complete(image).drawn(image, figures, &mut refused);
    }
    all
}

/// Ce que deux lectures au moins disent pareil.
pub fn agreed(reads: &[Shown]) -> Shown {
    // Une autre valeur lue aussi souvent : rien n'est affirmé.
    fn twice<T: PartialEq + Copy>(list: impl Iterator<Item = T>) -> Option<T> {
        let all: Vec<T> = list.collect();
        let count = |a: &T| all.iter().filter(|b| *b == a).count();
        let best = all.iter().max_by_key(|a| count(a))?;
        (count(best) >= 2 && all.iter().all(|a| a == best || count(a) < count(best))).then_some(*best)
    }
    let offer = |lot: u32| {
        let price = twice(reads.iter().filter_map(|r| r.offers.iter().find(|o| o.0 == lot).map(|o| o.1)))?;
        reads.iter().flat_map(|r| &r.offers).find(|o| (o.0, o.1) == (lot, price)).copied()
    };
    let offers: Vec<(u32, u64, Area)> = LOTS.into_iter().filter_map(offer).collect();
    // Vue deux fois au même prix, à la même hauteur, sans que sa taille ne soit jamais lue deux fois.
    let mut loose: Vec<Loose> = Vec::new();
    for l in reads.iter().flat_map(|r| &r.loose) {
        let same = |o: &Loose| o.price == l.price && (o.cell.1 - l.cell.1).abs() < l.cell.3 / 2.0;
        // Le prix de cette ligne dans chaque lecture. Un autre prix vu aussi souvent : rien n'est affirmé.
        let beside = |y: f32| (y - l.gap.1).abs() < l.cell.3 / 2.0;
        let costs = reads.iter().filter_map(|r| r.offers.iter().filter(|o| beside(o.2 .1)).map(|o| o.1).chain(r.loose.iter().filter(|o| beside(o.gap.1)).map(|o| o.price)).next());
        if twice(costs) == Some(l.price) && !loose.iter().any(same) && !offers.iter().any(|o| (o.2 .1 - l.gap.1).abs() < l.cell.3 / 2.0) {
            loose.push(*l);
        }
    }
    let empty = !reads.is_empty() && reads.iter().all(|r| r.empty);
    let tails = reads.iter().flat_map(|r| r.tails.iter().copied()).collect();
    Shown { offers, loose, empty, tails, average: twice(reads.iter().filter_map(|r| r.average)), listed: reads.iter().any(|r| r.listed), price: twice(reads.iter().filter_map(|r| r.price)),
        rows: None, whole: false, marks: reads.iter().find_map(|r| r.marks), hints: reads.iter().flat_map(|r| r.hints.iter().copied()).collect() }
}

/// Nom de l'objet : les lignes au-dessus de « Niv. ».
fn heading(side: &[&Word], h: f32, catalog: &Catalog) -> Option<ItemId> {
    let (name, level) = label(side, h)?;
    named(catalog, &name, level, None)
}

/// Nom et niveau. Un nom long tient sur deux ou trois lignes : elles se suivent de près, en remontant depuis « Niv. ».
fn label(side: &[&Word], h: f32) -> Option<(String, Option<u16>)> {
    // « NIV.100 » peut être lu d'un seul tenant.
    let whole = |w: &Word| w.text.trim_start_matches(|c: char| c.is_alphabetic() || c == '.').trim_end_matches('.').parse::<u16>().ok().filter(|l| (1..=200).contains(l));
    // « Niv. » mal lu : la ligne au-dessus de « Prix du lot » qui finit par un niveau.
    let level_row = || {
        let (title, _) = price_title(side)?;
        let number = side.iter().filter(|w| whole(w).is_some() && w.y < title.y - h && title.y - w.y < 5.0 * h).max_by(|a, b| a.y.total_cmp(&b.y))?;
        side.iter().filter(|w| near(w, number) && w.x <= number.x).min_by(|a, b| a.x.total_cmp(&b.x))
    };
    let mark = side.iter().find(|w| fold(&w.text).starts_with("niv")).or_else(level_row)?;
    let mut above: Vec<&Word> = side.iter().filter(|w| w.y + 0.5 * h < mark.y && w.x > mark.x - h && w.text.chars().any(char::is_alphanumeric)).copied().collect();
    above.sort_by(|a, b| middle(b).total_cmp(&middle(a)));
    let mut rows: Vec<Vec<&Word>> = Vec::new();
    let mut last = middle(mark);
    for w in above {
        let gap = last - middle(w);
        if gap > 0.9 * h {
            if gap > 3.6 * h || rows.len() == 6 {
                break;
            }
            rows.push(Vec::new());
            last = middle(w);
        }
        if let Some(row) = rows.last_mut() {
            row.push(w);
        }
    }
    rows.iter_mut().for_each(|r| r.sort_by(|a, b| a.x.total_cmp(&b.x)));
    let name = rows.iter().rev().flatten().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
    let level = side.iter().filter(|w| near(w, mark) && w.x >= mark.x).find_map(|w| whole(w));
    Some((name, level))
}

/// Taille de lot d'après la largeur du nombre dessiné, en capitales du jeu : 1, 10, 100 et 1 000 ne se confondent pas. Un « 1 »
/// tout seul échappe souvent à la reconnaissance de texte. `None` si le champ contient autre chose.
pub fn drawn_lot(image: &Image, lines: &[Line]) -> Option<u32> {
    let words: Vec<&Word> = lines.iter().flatten().collect();
    let (title, h) = price_title(&words)?;
    let label = words.iter().find(|w| is(w, "quantite") && (w.x - title.x).abs() < 2.0 * h)?;
    // L'intérieur du champ, sans son cadre ni sa flèche.
    let (left, right) = ((label.x + 0.4 * h) as usize, (label.x + 9.4 * h) as usize);
    let row = middle(label) + 3.24 * h;
    let (top, bottom) = ((row - 0.85 * h) as usize, (row + 0.85 * h) as usize);
    drawn(image, (left, right), (top, bottom), h)
}

/// `h` : hauteur d'une capitale.
fn drawn(image: &Image, (left, right): (usize, usize), (top, bottom): (usize, usize), h: f32) -> Option<u32> {
    if right >= image.w || bottom >= image.h {
        return None;
    }
    let at = |x: usize, y: usize| image.pixels[(y * image.w + x) * 4..][..3].iter().map(|v| i32::from(*v)).sum::<i32>();
    let ground = at(right, (top + bottom) / 2);
    let mark = |x: usize| (top..bottom).filter(|y| (at(x, *y) - ground).abs() > 45).count();
    // Suites de colonnes marquées. Deux zéros peuvent se toucher.
    let mut parts: Vec<(usize, usize)> = Vec::new();
    for x in left..right {
        match (mark(x), parts.last_mut()) {
            (0, _) => {}
            // Pleine de haut en bas : un cadre, pas un chiffre.
            (n, _) if n + 1 >= bottom - top => return None,
            (_, Some((_, end))) if *end + 1 == x => *end = x,
            _ => parts.push((x, x)),
        }
    }
    let (first, last) = (*parts.first()?, *parts.last()?);
    let size = |a: usize, b: usize| (b - a + 1) as f32 / h;
    // Le nombre commence au bord du champ. Le pied du 1 peut toucher le zéro qui suit.
    if size(left, first.0) > 2.0 {
        return None;
    }
    let space = parts.get(1).map_or(0.0, |next| size(first.1, next.0) - 2.0 / h);
    match size(first.0, last.1) {
        w if (0.2..0.9).contains(&w) => Some(1),
        w if (1.3..2.0).contains(&w) => Some(10),
        w if (2.15..3.15).contains(&w) => Some(100),
        w if (3.4..5.0).contains(&w) && space > 0.2 => Some(1000),
        _ => None,
    }
}

/// Le texte lu et le dessin se vérifient l'un l'autre. Un seul des deux suffit s'il est clair.
pub fn sure_lot(read: Option<u32>, drawn: Option<u32>) -> Option<u32> {
    match (read, drawn) {
        (Some(a), Some(b)) => (a == b).then_some(a),
        (one, other) => one.or(other),
    }
}

/// Partie du champ « Quantité » à droite du nombre lu. De l'encre à cet endroit : « 1 000 » dont seul le 1 a été lu.
pub fn after_quantity(lines: &[Line]) -> Option<(f32, f32, f32, f32)> {
    let words: Vec<&Word> = lines.iter().flatten().collect();
    let (title, h) = price_title(&words)?;
    let label = words.iter().find(|w| is(w, "quantite") && (w.x - title.x).abs() < 2.0 * h)?;
    let row = |w: &&&Word| w.y > label.y + 1.8 * h && w.y < label.y + 5.0 * h && w.x < label.x + 8.0 * h && w.x > label.x - h;
    let last = words.iter().filter(row).max_by(|a, b| (a.x + a.w).total_cmp(&(b.x + b.w)))?;
    let from = last.x + last.w + 0.3 * h;
    Some((from, last.y, (label.x + 8.4 * h - from).max(1.0), last.h))
}

/// Trop pour un simple grain de l'image, moins que le plus fin des chiffres.
pub const TRACE: f32 = 0.01;

/// Taille de lot sous « Quantité ». Une lettre, ou un nombre qui n'est pas une taille de lot : rien n'est affirmé.
fn quantity(side: &[&Word], h: f32) -> Option<u32> {
    let title = side.iter().find(|w| is(w, "quantite"))?;
    let mut lots: Vec<&Word> = side.iter().filter(|w| w.y > title.y + 1.8 * h && w.y < title.y + 5.0 * h && w.x < title.x + 8.0 * h).copied().collect();
    lots.sort_by(|a, b| a.x.total_cmp(&b.x));
    // Le nombre commence au bord du champ : plus loin, son début manque.
    lots.first().filter(|w| w.x < title.x + 2.0 * h && !lots.iter().any(|w| w.text.contains(char::is_alphabetic)))?;
    number(&lots).and_then(|n| u32::try_from(n).ok()).filter(|l| LOTS.contains(l))
}

/// Prix à copier pour ce lot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Advice {
    Put(u64),
    /// À copier aussi, en prévenant : nettement sous le prix moyen.
    Low(u64),
    /// À copier aussi, en prévenant : bien au-dessus du prix moyen. Le marché est peut-être vraiment là, au joueur de voir.
    High(u64),
    /// À copier aussi : le prix moyen est inconnu, rien ne permet de juger.
    Blind(u64),
    /// Personne n'en vend dans cette taille de lot : prix tiré du prix moyen ou des autres tailles.
    Alone(u64),
    /// Personne n'en vend, et rien ne dit ce que ça vaut.
    NoOffer,
    /// Bien trop bas : souvent un lot de 100 mis au prix d'un seul, pour piéger celui qui passe dessous.
    TooLow(u64),
    /// Prix moyen inconnu, pour un gros lot ou un gros prix : au joueur de juger.
    Unchecked(u64),
    /// Le tableau affiché n'a pas été lu avec certitude.
    Unread,
}

impl Advice {
    /// Prix à copier.
    pub fn price(&self) -> Option<u64> {
        match self {
            Self::Put(p) | Self::Low(p) | Self::High(p) | Self::Blind(p) | Self::Alone(p) => Some(*p),
            _ => None,
        }
    }
}

/// Au-delà de ce multiple du prix moyen, une offre est signalée.
const ABSURD: u64 = 5;
/// Sous cette part du prix habituel, en pour cent, c'est un piège ou une erreur.
const TRAP: u64 = 33;
/// Sans prix moyen, un prix plus haut n'est pas copié.
const BLIND: u64 = 1_000_000;

/// 1 kama sous le moins cher de la même taille de lot, ou au même prix si c'est le sien.
pub fn advise(item: ItemId, lot: u32, sheet: &Sheet, own: &[Key], floor: u64) -> Advice {
    let size = u64::from(lot);
    // Ce que vaut le lot : d'après le prix moyen, sinon d'après les autres tailles de lot.
    let others: Vec<u64> = sheet.offers.iter().filter(|(l, _)| **l != lot).filter_map(|(l, p)| Some(p.as_ref()?.saturating_mul(size) / u64::from(*l))).filter(|p| *p > 0).collect();
    let (least, most) = (others.iter().min().copied(), others.iter().max().copied());
    let usual = sheet.average.map(|a| a.saturating_mul(size));
    let Some(lowest) = sheet.offers.get(&lot).copied().flatten() else {
        // Une seule autre offre peut être un piège : il en faut deux du même ordre.
        let agreed = least.zip(most).filter(|(a, b)| others.len() > 1 && *b <= a.saturating_mul(2)).map(|(a, _)| a);
        return usual.or(agreed).filter(|p| *p > 0).map_or(Advice::NoOffer, Advice::Alone);
    };
    let usual = usual.or(least);
    let target = if own.contains(&Key { item, lot, price: lowest }) { lowest } else { (lowest - 1).max(1) };
    let blind = if lot == 1 && target <= BLIND { Advice::Blind(target) } else { Advice::Unchecked(target) };
    let Some(usual) = usual else { return blind };
    let under = |percent: u64| target < usual.saturating_mul(percent).div_ceil(100);
    if under(floor.min(TRAP)) {
        Advice::TooLow(target)
    } else if target > usual.saturating_mul(ABSURD) {
        Advice::High(target)
    } else if sheet.average.is_none() {
        // Les autres tailles de lot confirment : un gros lot peut être copié.
        Advice::Blind(target)
    } else if under(floor) {
        Advice::Low(target)
    } else {
        Advice::Put(target)
    }
}

/// Une vente du joueur. `since` : quand son prix a été fixé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mine {
    pub uid: u64,
    pub key: Key,
    pub since: i64,
}

/// Où en est le lot que ce personnage vend déjà, dans la même quantité.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Standing {
    /// Déjà le moins cher.
    Best,
    /// `gap` : ce qui le sépare du moins cher. `fee` : taxe à payer pour passer devant. `days` : jours sans se vendre à ce prix.
    Behind { mine: u64, gap: u64, fee: u64, days: i64, wait: bool },
}

/// Sans vente pendant ce temps, attendre son tour ne marche pas.
const UNSOLD: i64 = 2;

/// Faut-il payer la taxe pour repasser devant ? Elle est perdue à coup sûr, alors qu'on n'y gagne qu'une meilleure place :
/// le moins cher part d'abord, puis vient notre tour, au prix qu'on voulait.
/// La règle : attendre tant que l'écart est plus petit que la taxe, sauf si le lot ne s'est pas vendu en deux jours.
/// Deux vendeurs qui baissent chacun leur tour d'un kama ne paient donc rien. `tax` : en centièmes de pour cent.
pub fn standing(item: ItemId, lot: u32, lowest: u64, own: &[Mine], tax: u64, now: i64) -> Option<Standing> {
    // Un lot à nous sous le moins cher n'est plus en vente : il vient de partir.
    let same = own.iter().filter(|m| (m.key.item, m.key.lot) == (item, lot) && m.key.price >= lowest);
    // Le mieux placé des nôtres, et parmi ses égaux celui qui attend depuis le plus longtemps.
    let best = same.min_by_key(|m| (m.key.price, m.since))?;
    let mine = best.key.price;
    if mine == lowest {
        return Some(Standing::Best);
    }
    let (gap, fee) = (mine - lowest, ((lowest - 1).max(1) * tax.min(10_000)).div_ceil(10_000));
    let days = (now - best.since).max(0) / 86_400;
    Some(Standing::Behind { mine, gap, fee, days, wait: gap < fee && days < UNSOLD })
}

/// Offres et prix moyen d'un objet, envoyés par le jeu à ce personnage.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    /// Moins chère de chaque taille de lot, les siennes comprises.
    pub offers: BTreeMap<u32, Option<u64>>,
    /// À l'unité.
    pub average: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    /// Déjà le moins cher.
    Best,
    /// À ce prix.
    Change(u64),
    /// Il faudrait descendre sous le minimum.
    TooLow(u64),
    /// Trop loin de son prix actuel pour le faire sans lui : souvent un équipement aux jets plus faibles.
    TooFar(u64),
    /// Prix moyen inconnu.
    NoAverage,
    /// Le marché a encore baissé depuis la vérification.
    Moved(u64),
    /// Ligne ou fiche pas lue avec certitude.
    Unread,
}

/// Baisse la plus forte faite sans le joueur, en pour cent de son prix actuel.
const DROP: u64 = 30;

/// `own` : ses ventes. On ne passe jamais sous soi-même. `floor` : jamais sous cette part du prix moyen, en pour cent.
pub fn decide(key: Key, sheet: &Sheet, own: &[Key], floor: u64) -> Verdict {
    let Some(lowest) = sheet.offers.get(&key.lot).copied().flatten() else { return Verdict::Unread };
    if lowest >= key.price {
        return Verdict::Best;
    }
    let Some(average) = sheet.average else { return Verdict::NoAverage };
    let target = if own.contains(&Key { price: lowest, ..key }) { lowest } else { lowest - 1 };
    let least = |price: u64, percent: u64| (price * percent).div_ceil(100).max(1);
    if target < least(average * u64::from(key.lot), floor) {
        Verdict::TooLow(target)
    } else if target < least(key.price, 100 - DROP) {
        Verdict::TooFar(target)
    } else {
        Verdict::Change(target)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// Regarder de nouveau après un court instant.
    Look,
    Click(Spot),
    /// Vider le champ où est le curseur.
    Clear,
    Type(u64),
    /// Faire défiler la liste, la souris à cet endroit.
    Up(Spot),
    Down(Spot),
    Stop(End),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum End {
    /// Toute la liste a été vue.
    Finished,
    /// L'onglet Vente n'est pas affiché.
    NoTab,
    /// Ses ventes ne sont pas connues : l'écoute réseau n'a pas vu l'onglet s'ouvrir.
    NoSales,
    /// Le nombre maximum de changements est atteint.
    Enough,
    /// Le champ ne montre pas ce qu'il devrait : rien n'a été validé.
    NotTyped,
    /// Le changement n'est pas confirmé par le jeu.
    NotConfirmed,
    /// Le jeu a changé d'autres ventes en même temps.
    Several,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note {
    #[serde(flatten)]
    pub key: Key,
    pub verdict: Verdict,
    /// Lots identiques concernés.
    pub count: usize,
}

/// Ce que le jeu a dit et ce que l'écran montre, à un instant.
pub struct View<'a> {
    pub tab: Option<Tab>,
    /// Ses ventes dans cet HDV, à jour.
    pub own: &'a [Key],
    /// Fiche de cet objet reçue depuis le dernier clic.
    pub sheet: &'a dyn Fn(ItemId) -> Option<Sheet>,
}

pub enum Job {
    /// Montre ce qui serait fait, sans rien changer.
    Check,
    /// Applique seulement ce que le joueur a validé, jamais plus bas que le prix montré.
    Apply(HashMap<Key, u64>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    /// Remonte en haut de la liste.
    Top,
    Pick,
    /// Ligne cliquée : sa fiche doit s'afficher.
    Opening(Key),
    /// Le champ vient d'être cliqué.
    Focused(Key, u64),
    Cleared(Key, u64),
    Typed(Key, u64),
    /// « Modifier » cliqué.
    Sent(Key, u64),
    Scrolled,
}

pub struct Robot {
    job: Job,
    floor: u64,
    most: usize,
    phase: Phase,
    /// Regards sans résultat dans cette étape.
    waits: u32,
    decided: HashMap<Key, Verdict>,
    before: Vec<Row>,
    /// Ses ventes juste avant « Modifier ».
    sold: Vec<Key>,
    /// Défilements de suite sans rien de nouveau.
    still: u32,
    last: Option<Tab>,
    changes: usize,
    notes: Vec<Note>,
}

const PATIENCE: u32 = 10;
/// Une page de lots identiques ressemble à la précédente : la fin de la liste demande plusieurs défilements sans effet.
const STILL: u32 = 4;

impl Robot {
    pub fn new(job: Job, floor: u64, most: usize) -> Self {
        Self { job, floor, most, phase: Phase::Top, waits: 0, decided: HashMap::new(), before: Vec::new(), sold: Vec::new(), still: 0, last: None, changes: 0, notes: Vec::new() }
    }

    pub fn changes(&self) -> usize {
        self.changes
    }
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    fn to(&mut self, phase: Phase, gesture: Gesture) -> Gesture {
        (self.phase, self.waits, self.last) = (phase, 0, None);
        gesture
    }
    fn wait(&mut self, end: End) -> Gesture {
        self.waits += 1;
        if self.waits > PATIENCE { Gesture::Stop(end) } else { Gesture::Look }
    }
    fn note(&mut self, key: Key, verdict: Verdict, own: &[Key]) {
        if self.decided.insert(key, verdict).is_none() {
            self.notes.push(Note { key, verdict, count: own.iter().filter(|k| **k == key).count() });
        }
    }
    /// Fin de la liste : ce qui n'a pas été vu est dit.
    fn finish(&mut self, own: &[Key]) -> Gesture {
        for key in own.iter().copied().collect::<HashSet<_>>() {
            let asked = if let Job::Apply(approved) = &self.job { approved.contains_key(&key) } else { true };
            if asked && !self.decided.contains_key(&key) {
                self.note(key, Verdict::Unread, own);
            }
        }
        Gesture::Stop(End::Finished)
    }

    pub fn next(&mut self, view: View) -> Gesture {
        if view.own.is_empty() {
            return self.wait(End::NoSales);
        }
        if let Phase::Sent(key, target) = self.phase {
            return self.sent(key, target, view.own);
        }
        let lost = match self.phase {
            Phase::Focused(..) | Phase::Cleared(..) | Phase::Typed(..) => End::NotTyped,
            _ => End::NoTab,
        };
        // Deux regards de suite doivent dire la même chose : le jeu est peut-être en train de changer d'affichage.
        let Some(tab) = view.tab else { return self.wait(lost) };
        if self.last.as_ref() != Some(&tab) {
            self.last = Some(tab);
            return self.wait(lost);
        }
        let own = view.own;
        match self.phase {
            Phase::Top => {
                self.still = if tab.rows == self.before { self.still + 1 } else { 0 };
                if self.still >= STILL {
                    self.still = 0;
                    return self.to(Phase::Pick, Gesture::Look);
                }
                self.before = tab.rows;
                self.to(Phase::Top, Gesture::Up(tab.list))
            }
            Phase::Pick | Phase::Scrolled => {
                if self.phase == Phase::Scrolled {
                    self.still = if tab.rows == self.before { self.still + 1 } else { 0 };
                }
                let todo = |key: &Key| match (self.decided.get(key), &self.job) {
                    (None, Job::Check) => true,
                    (None | Some(Verdict::Change(_)), Job::Apply(approved)) => approved.contains_key(key),
                    _ => false,
                };
                if let Some((key, at)) = tab.rows.iter().filter_map(|r| Some((resolve(r, own)?, r.at))).find(|(k, _)| todo(k)) {
                    if matches!(self.job, Job::Apply(_)) && self.changes >= self.most {
                        return Gesture::Stop(End::Enough);
                    }
                    return self.to(Phase::Opening(key), Gesture::Click(at));
                }
                if self.still >= STILL {
                    return self.finish(own);
                }
                self.before = tab.rows;
                self.to(Phase::Scrolled, Gesture::Down(tab.list))
            }
            Phase::Opening(key) => {
                let open = tab.panel.filter(|p| p.item == key.item && p.lot.is_none_or(|l| l == key.lot) && (matches!(self.job, Job::Check) || p.shows(key.price)));
                // Un lot identique est déjà décidé : le jeu ne renvoie pas toujours la fiche.
                let verdict = self.decided.get(&key).copied().or_else(|| (view.sheet)(key.item).map(|s| decide(key, &s, own, self.floor)));
                let (Some(panel), Some(mut verdict)) = (open, verdict) else {
                    if self.wait(End::NoTab) == Gesture::Look {
                        return Gesture::Look;
                    }
                    // Fiche illisible ou pas reçue : la ligne est laissée telle quelle.
                    self.note(key, Verdict::Unread, own);
                    return self.to(Phase::Pick, Gesture::Look);
                };
                if let (Verdict::Change(target), Job::Apply(approved)) = (verdict, &self.job) {
                    if approved.get(&key).is_none_or(|least| target < *least) {
                        verdict = Verdict::Moved(target);
                    }
                }
                self.note(key, verdict, own);
                match verdict {
                    Verdict::Change(target) if matches!(self.job, Job::Apply(_)) => self.to(Phase::Focused(key, target), Gesture::Click(panel.field)),
                    _ => self.to(Phase::Pick, Gesture::Look),
                }
            }
            Phase::Focused(key, target) => match &tab.panel {
                // Toujours le même lot, et son prix intact.
                Some(p) if p.item == key.item && p.lot == Some(key.lot) && p.shows(key.price) => self.to(Phase::Cleared(key, target), Gesture::Clear),
                _ => self.wait(End::NotTyped),
            },
            Phase::Cleared(key, target) => match &tab.panel {
                // Le champ a changé : le curseur y est bien. Sinon, les chiffres lanceraient des raccourcis du jeu.
                Some(p) if p.item == key.item && p.lot == Some(key.lot) && p.blank => self.to(Phase::Typed(key, target), Gesture::Type(target)),
                _ => self.wait(End::NotTyped),
            },
            Phase::Typed(key, target) => match &tab.panel {
                Some(p) if p.item == key.item && p.lot == Some(key.lot) && p.sure && p.shows(target) && own.contains(&key) => {
                    let modify = p.modify;
                    self.sold = own.to_vec();
                    self.to(Phase::Sent(key, target), Gesture::Click(modify))
                }
                _ => self.wait(End::NotTyped),
            },
            Phase::Sent(..) => Gesture::Look,
        }
    }

    /// La preuve vient du jeu, pas de l'écran : cette vente a changé, et elle seule.
    fn sent(&mut self, key: Key, target: u64, own: &[Key]) -> Gesture {
        let changed = Key { price: target, ..key };
        let sorted = |mut list: Vec<Key>| {
            list.sort_unstable_by_key(|k| (k.item, k.lot, k.price));
            list
        };
        let (now, mut wanted) = (sorted(own.to_vec()), self.sold.clone());
        if now == sorted(wanted.clone()) {
            return self.wait(End::NotConfirmed);
        }
        if let Some(one) = wanted.iter_mut().find(|k| **k == key) {
            *one = changed;
        }
        if now != sorted(wanted) {
            return Gesture::Stop(End::Several);
        }
        self.changes += 1;
        self.decided.insert(changed, Verdict::Best);
        self.to(Phase::Pick, Gesture::Look)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(item: ItemId, price: u64) -> Key {
        Key { item, lot: 1, price }
    }
    fn sheet(lot: u32, lowest: u64, average: Option<u64>) -> Sheet {
        Sheet { offers: [(lot, Some(lowest))].into(), average }
    }

    #[test]
    fn decision() {
        let say = |price, lowest, average| decide(key(1, price), &sheet(1, lowest, average), &[], 70);
        assert_eq!(say(7970, 7875, Some(7655)), Verdict::Change(7874));
        assert_eq!((say(7970, 7970, Some(7655)), say(7970, 8000, None)), (Verdict::Best, Verdict::Best));
        assert_eq!((say(7970, 787, Some(7655)), say(7970, 7875, None)), (Verdict::TooLow(786), Verdict::NoAverage));
        assert_eq!(decide(key(1, 7970), &sheet(1, 7875, Some(7655)), &[key(1, 7875)], 70), Verdict::Change(7875), "jamais sous soi-même");
        // Un équipement bien jeté n'est pas aligné sur le pire.
        assert_eq!(say(5_000_000, 300_000, Some(350_000)), Verdict::TooFar(299_999));
        let hundred = Key { item: 1, lot: 100, price: 7970 };
        assert_eq!(decide(hundred, &sheet(100, 7000, Some(80)), &[], 70), Verdict::Change(6999));
        assert_eq!(decide(hundred, &sheet(1, 60, Some(80)), &[], 70), Verdict::Unread, "l'offre à l'unité ne vaut pas pour le lot");
    }
    #[test]
    fn nombres_du_jeu() {
        let read = |text: &str| {
            let words: Vec<Word> = text.split(' ').map(|t| Word { text: t.into(), x: 0.0, y: 0.0, w: 10.0, h: 10.0 }).collect();
            number(&words.iter().collect::<Vec<_>>())
        };
        for (text, n) in [("7 970€ M", 7970), ("10 440& [|]", 10_440), ("6660x.]", 6660), ("6 660k€.]", 6660), ("649 998 &", 649_998), ("7 655 K", 7655), ("(= 7 970", 7970)] {
            assert_eq!(read(text), Some(n), "{text}");
        }
        for text in ["e66oxl]", "l 970", "97o", "050 000", "7 8754", "78 75", "1874 000", "7 875 & 3", "1OO", "", "&"] {
            assert_eq!(read(text), None, "{text}");
        }
        assert_eq!([1874, 1_250_000, 874, 10_874, 1050, 11_000].map(lost_one), [Some(874), Some(250_000), None, None, None, None]);
    }
    #[test]
    fn une_ligne_mal_lue_ne_correspond_a_rien() {
        let own = [key(1, 7970), key(1, 7970), Key { item: 2, lot: 100, price: 7970 }, Key { item: 3, lot: 1, price: 500 }, Key { item: 3, lot: 10, price: 500 }, key(4, 1874)];
        let row = |item, lot, price| resolve(&Row { item, lot, price, at: (0, 0) }, &own);
        assert_eq!((row(1, None, 7970), row(1, Some(1), 7970)), (Some(own[0]), Some(own[0])));
        assert_eq!((row(1, None, 970), row(2, Some(1), 7970)), (None, None), "chiffre perdu, ou lot de 100 lu 1");
        assert_eq!((row(3, None, 500), row(3, Some(10), 500)), (None, Some(own[4])), "deux tailles de lot au même prix");
        assert_eq!(row(4, None, 874), Some(own[5]));
    }

    #[test]
    fn champ_relu_de_pres() {
        let line = |texts: &[(&str, f32)]| vec![texts.iter().map(|(t, x)| Word { text: (*t).into(), x: *x, y: 5.0, w: 8.0 * t.len() as f32, h: 10.0 }).collect::<Line>()];
        let panel = Panel { item: 1, lot: Some(1), shown: None, whole: false, sure: false, blank: false, field: (0, 0), modify: (0, 0), inside: (28.0, 200.0, 120.0, 20.0) };
        let see = |a: &[(&str, f32)], b: &[(&str, f32)], ink| {
            let p = panel.clone().reread(&line(a), &line(b), ink);
            (p.shown, p.whole, p.sure, p.blank)
        };
        let good = [("7", 35.0), ("874", 46.0)];
        assert_eq!(see(&good, &[("7", 35.0), ("874|", 46.0)], 0.1), (Some(7874), true, true, false), "curseur après le nombre");
        assert_eq!(see(&good, &[("7", 35.0), ("824", 46.0)], 0.1), (None, false, false, false));
        assert_eq!(see(&good, &[], 0.1), (Some(7874), true, false, false), "une seule lecture : pas sûr");
        assert!(see(&[("874", 35.0)], &[("874", 35.0)], 0.1).1 && !see(&[("874", 45.0)], &[("874", 45.0)], 0.1).1, "le premier chiffre manque");
        assert_eq!(see(&[("87|", 35.0)], &[("87|", 35.0)], 0.1).0, None, "87 ou 871 ?");
        assert_eq!((see(&[("|", 35.0)], &[], 0.008), see(&[], &[], 0.05)), ((None, false, false, true), (None, false, false, false)), "vide seulement si l'image l'est");
        let known = Panel { shown: Some(970), sure: true, ..panel };
        assert_eq!(known.reread(&line(&good), &line(&good), 0.1).shown, None, "deux lectures sûres qui se contredisent");
    }
    #[test]
    fn encre_du_champ() {
        let mut image = Image { w: 100, h: 20, pixels: vec![10; 100 * 20 * 4] };
        assert_eq!(ink(&image, (0.0, 0.0, 100.0, 20.0)), 0.0);
        (0..14).for_each(|y| image.pixels[(y * 100 + 5) * 4] = 250);
        assert!(ink(&image, (0.0, 0.0, 100.0, 20.0)) < BLANK, "un curseur");
        (0..14).for_each(|y| (8..14).for_each(|x| image.pixels[(y * 100 + x) * 4 + 1] = 90));
        assert!(ink(&image, (0.0, 0.0, 100.0, 20.0)) > BLANK, "un chiffre surligné");
        assert_eq!(ink(&image, (500.0, 0.0, 10.0, 10.0)), 1.0);
    }

    #[test]
    fn prix_a_copier_selon_la_taille_du_lot() {
        let sheet = Sheet { offers: [(1, Some(60)), (10, Some(550)), (100, Some(5000)), (1000, None)].into(), average: Some(55) };
        let say = |lot| advise(1, lot, &sheet, &[Key { item: 1, lot: 10, price: 550 }], 70);
        assert_eq!([say(1), say(10), say(100), say(1000)], [Advice::Put(59), Advice::Put(550), Advice::Put(4999), Advice::Alone(55_000)], "jamais l'offre d'une autre taille");
        assert_eq!(advise(1, 100, &Sheet { offers: [(1, Some(40)), (10, Some(420)), (100, None)].into(), average: None }, &[], 70), Advice::Alone(4000));
        assert_eq!(advise(1, 1, &Sheet { offers: [(1, None), (10, Some(1000))].into(), average: None }, &[], 70), Advice::NoOffer, "une seule autre offre peut être un piège");
        let alone = |lot: u32, price| advise(1, lot, &Sheet { offers: [(lot, Some(price))].into(), average: None }, &[], 70);
        assert_eq!((alone(100, 60), alone(1, 900_000_000)), (Advice::Unchecked(59), Advice::Unchecked(899_999_999)));
        // À quelques kamas, l'unité vaut souvent bien plus que la moyenne.
        assert_eq!(advise(1, 1, &Sheet { offers: [(1, Some(20))].into(), average: Some(3) }, &[], 70), Advice::High(19));
        assert_eq!(advise(1, 1, &Sheet::default(), &[], 70), Advice::NoOffer);
        let low = Sheet { offers: [(1, Some(31))].into(), average: Some(55) };
        assert_eq!((advise(1, 1, &low, &[], 70), Advice::Low(30).price(), Advice::TooLow(9).price()), (Advice::Low(30), Some(30), None), "copié, mais signalé");
        let trap = Sheet { offers: [(100, Some(60))].into(), average: Some(55) };
        assert_eq!(advise(1, 100, &trap, &[], 70), Advice::TooLow(59), "un lot de 100 au prix d'un seul");
        assert_eq!(advise(1, 100, &Sheet { offers: [(1, Some(55)), (100, Some(60))].into(), average: None }, &[], 70), Advice::TooLow(59), "même sans prix moyen : les autres lots le disent");
        assert_eq!(advise(1, 1, &Sheet { offers: [(1, Some(60))].into(), average: None }, &[], 70), Advice::Blind(59));
        let dream = Sheet { offers: [(1, Some(900_000_000)), (10, Some(2700))].into(), average: Some(50) };
        assert_eq!([1, 10].map(|lot| advise(1, lot, &dream, &[], 70)), [Advice::High(899_999_999), Advice::High(2699)], "au joueur de voir");
        // Nez de Pipisteuse, à 1 339 en moyenne : toutes les tailles se vendent sept fois plus cher, et c'est le prix à suivre.
        let rare = Sheet { offers: [(1, Some(11_999)), (10, Some(99_993)), (100, Some(819_999))].into(), average: Some(1339) };
        assert_eq!([1, 10, 100].map(|lot| advise(1, lot, &rare, &[], 70).price()), [Some(11_998), Some(99_992), Some(819_998)]);
        assert_eq!(advise(1, 1, &Sheet { offers: [(1, Some(1))].into(), average: Some(1) }, &[], 70), Advice::Put(1));
    }
    #[test]
    fn changer_de_prix_seulement_si_la_taxe_en_vaut_la_peine() {
        const DAY: i64 = 86_400;
        let mine = |lot, price, since| Mine { uid: price, key: Key { item: 1, lot, price }, since };
        let say = |lowest, own: &[Mine], tax| standing(1, 10, lowest, own, tax, 10 * DAY);
        let behind = |mine, gap, fee, days, wait| Some(Standing::Behind { mine, gap, fee, days, wait });
        assert_eq!(say(5000, &[mine(100, 6000, 0), Mine { key: Key { item: 2, lot: 10, price: 6000 }, ..mine(10, 0, 0) }], 200), None, "autre quantité, autre objet");
        assert_eq!(say(5000, &[mine(10, 5400, 0), mine(10, 5000, 0)], 200), Some(Standing::Best));
        let now = 10 * DAY;
        assert_eq!(say(5000, &[mine(10, 5001, now)], 200), behind(5001, 1, 100, 0, true), "un kama d'écart ne vaut pas la taxe");
        assert_eq!(say(5000, &[mine(10, 5100, now)], 200), behind(5100, 100, 100, 0, false), "le marché a vraiment baissé");
        assert_eq!(say(5000, &[mine(10, 5001, now - 2 * DAY)], 200), behind(5001, 1, 100, 2, false), "il ne se vend pas");
        assert_eq!(say(5000, &[mine(10, 5001, now)], 0), behind(5001, 1, 0, 0, false), "sans taxe, rien à perdre");
        assert_eq!(say(5000, &[mine(10, 5060, now)], 100), behind(5060, 60, 50, 0, false), "la taxe est celle du serveur");
        // Plusieurs lots : le mieux placé compte, et le plus ancien à prix égal.
        assert_eq!(say(5000, &[mine(10, 9000, 0), mine(10, 5001, now), mine(10, 5001, now - DAY)], 200), behind(5001, 1, 100, 1, true));
        assert_eq!(say(5000, &[mine(10, 4000, 0)], 200), None, "déjà vendu");
        assert_eq!(say(1, &[mine(10, 2, now)], 200), behind(2, 1, 1, 0, false));
    }
    #[test]
    fn quantite_affirmee_seulement_si_elle_est_certaine() {
        let word = |text: &str, x: f32, y: f32| Word { text: text.into(), x, y, w: 8.0 * text.len() as f32, h: 10.0 };
        let see = |texts: &[(&str, f32)]| {
            let mut words = vec![word("Quantité", 25.0, 238.0)];
            words.extend(texts.iter().map(|(t, x)| word(t, *x, 270.0)));
            quantity(&words.iter().collect::<Vec<_>>(), 10.0)
        };
        assert_eq!([see(&[("1", 36.0)]), see(&[("100", 36.0)]), see(&[("1", 36.0), ("000", 48.0)])], [Some(1), Some(100), Some(1000)]);
        for bad in [vec![], vec![("1OO", 36.0)], vec![("l", 36.0)], vec![("000", 48.0)], vec![("50", 36.0)], vec![("1", 36.0), ("OO", 48.0)], vec![("10", 60.0)]] {
            assert_eq!(see(&bad), None, "{bad:?}");
        }
    }

    /// Un faux HDV : il réagit aux gestes comme le jeu, et l'écran peut mentir.
    struct Fake {
        rows: Vec<Key>,
        rivals: HashMap<ItemId, u64>,
        top: usize,
        chosen: Option<usize>,
        field: String,
        focus: bool,
        silent: bool,
        /// Ce que le champ devient à la place de ce qui est tapé.
        typo: Option<&'static str>,
        /// « Modifier » reste sans effet.
        deaf: bool,
        /// Un clic dans le champ ne lui donne pas le curseur.
        lost_focus: bool,
        /// Le champ devient illisible une fois cliqué.
        hidden: bool,
        /// Les cases cochées s'accumulent : « Modifier » vaut pour toutes.
        boxes: bool,
        /// Les deux lectures du champ ne disent jamais pareil.
        blurry: bool,
        clicks: usize,
    }
    const VISIBLE: usize = 5;
    impl Fake {
        fn new(rows: &[(ItemId, u64)], rivals: &[(ItemId, u64)]) -> Self {
            Self {
                rows: rows.iter().map(|(i, p)| key(*i, *p)).collect(), rivals: rivals.iter().copied().collect(), top: 0, chosen: None,
                field: String::new(), focus: false, silent: false, typo: None, deaf: false, lost_focus: false, hidden: false, boxes: false, blurry: false, clicks: 0,
            }
        }
        fn tab(&self) -> Tab {
            let shown = self.rows.iter().enumerate().skip(self.top).take(VISIBLE);
            let panel = self.chosen.map(|i| Panel {
                item: self.rows[i].item, lot: Some(1), shown: self.field.parse().ok(), whole: true, sure: !self.blurry, blank: self.field.is_empty() && !self.hidden, field: (1, 1), modify: (2, 2), inside: (0.0, 0.0, 0.0, 0.0) });
            Tab { rows: shown.map(|(i, k)| Row { item: k.item, lot: None, price: k.price, at: (100, (i - self.top) as i32) }).collect(), panel, list: (100, 100) }
        }
        fn run(&mut self, job: Job, most: usize) -> (End, Robot) {
            let mut robot = Robot::new(job, 70, most);
            for _ in 0..5000 {
                let own = self.rows.clone();
                let sheet = |item: ItemId| {
                    let mine = own.iter().filter(|k| k.item == item).map(|k| k.price).min()?;
                    let lowest = self.rivals.get(&item).map_or(mine, |r| mine.min(*r));
                    (!self.silent).then(|| Sheet { offers: [(1, Some(lowest))].into(), average: Some(1000) })
                };
                let gesture = robot.next(View { tab: Some(self.tab()), own: &own, sheet: &sheet });
                match gesture {
                    Gesture::Look => {}
                    Gesture::Click((1, 1)) => self.focus = !self.lost_focus,
                    Gesture::Click((2, 2)) => {
                        self.clicks += 1;
                        if !self.deaf {
                            let price = self.field.parse().unwrap();
                            self.rows[self.chosen.unwrap()].price = price;
                            if self.boxes {
                                self.rows.iter_mut().for_each(|r| r.price = price);
                            }
                        }
                    }
                    Gesture::Click((_, y)) => {
                        let i = self.top + y as usize;
                        (self.chosen, self.field, self.focus) = (Some(i), self.rows[i].price.to_string(), false);
                    }
                    Gesture::Clear => {
                        if self.focus || self.hidden {
                            self.field.clear();
                        }
                    }
                    Gesture::Type(n) => {
                        assert!(self.focus, "tapé hors du champ : les chiffres lanceraient des raccourcis du jeu");
                        self.field = self.typo.map_or(n.to_string(), Into::into);
                    }
                    Gesture::Up(_) => self.top = self.top.saturating_sub(3),
                    Gesture::Down(_) => self.top = (self.top + 3).min(self.rows.len().saturating_sub(VISIBLE)),
                    Gesture::Stop(end) => return (end, robot),
                }
            }
            panic!("ne s'arrête pas");
        }
        /// Vérifie, puis applique tout ce qui est proposé.
        fn both(&mut self, most: usize) -> (End, Robot) {
            let (_, check) = self.run(Job::Check, most);
            let approved = check.notes().iter().filter_map(|n| if let Verdict::Change(to) = n.verdict { Some((n.key, to)) } else { None }).collect();
            self.run(Job::Apply(approved), most)
        }
        fn prices(&self) -> Vec<u64> {
            self.rows.iter().map(|r| r.price).collect()
        }
    }

    #[test]
    fn toute_la_liste_au_bon_prix_meme_plus_longue_que_l_ecran() {
        // 1 : concurrent moins cher, trois lots identiques. 2 : déjà le moins cher. 3 : trop bas. 4 : deux prix à soi.
        let rows = [(1, 1000), (1, 1000), (2, 900), (3, 950), (4, 990), (4, 980), (1, 1000), (5, 800), (6, 1200)];
        let mut f = Fake::new(&rows, &[(1, 950), (2, 1500), (3, 100), (6, 1100)]);
        let (end, robot) = f.both(50);
        assert_eq!((end, robot.changes()), (End::Finished, 5));
        assert_eq!(f.prices(), [949, 949, 900, 950, 980, 980, 949, 800, 1099], "les lots identiques ne se battent pas entre eux");
    }
    #[test]
    fn beaucoup_de_lots_identiques_n_arretent_pas_la_liste() {
        let mut rows = vec![(1, 1000); 12];
        rows.extend([(2, 1000), (3, 1000)]);
        let mut f = Fake::new(&rows, &[(2, 950), (3, 950)]);
        assert_eq!((f.both(50).0, f.prices()[12..].to_vec()), (End::Finished, vec![949, 949]));
    }
    #[test]
    fn la_verification_ne_change_rien_et_montre_tout() {
        let mut f = Fake::new(&[(1, 1000), (1, 1000), (2, 900), (3, 950)], &[(1, 950), (3, 100)]);
        let (end, robot) = f.run(Job::Check, 1);
        assert_eq!((end, f.clicks, f.focus), (End::Finished, 0, false));
        let say = |item, price, verdict, count| Note { key: key(item, price), verdict, count };
        assert_eq!(robot.notes(), [say(1, 1000, Verdict::Change(949), 2), say(2, 900, Verdict::Best, 1), say(3, 950, Verdict::TooLow(99), 1)]);
    }
    #[test]
    fn seul_ce_qui_est_valide_change_et_jamais_plus_bas_que_montre() {
        let mut f = Fake::new(&[(1, 1000), (2, 1000), (3, 1000)], &[(1, 950), (2, 950), (3, 950)]);
        // 1 : validé. 2 : pas coché. 3 : validé, mais le marché a encore baissé.
        f.rivals.insert(3, 900);
        let (end, robot) = f.run(Job::Apply([(key(1, 1000), 949), (key(3, 1000), 949)].into()), 50);
        assert_eq!((end, f.prices()), (End::Finished, vec![949, 1000, 1000]));
        let said: HashMap<Key, Verdict> = robot.notes().iter().map(|n| (n.key, n.verdict)).collect();
        assert_eq!(said, [(key(1, 1000), Verdict::Change(949)), (key(3, 1000), Verdict::Moved(899))].into(), "rien sur ce qui n'est pas coché");
    }
    #[test]
    fn un_champ_qui_ne_montre_pas_le_bon_prix_n_est_jamais_valide() {
        for typo in ["94", "9490", "1949", ""] {
            let mut f = Fake::new(&[(1, 1000)], &[(1, 950)]);
            f.typo = Some(typo);
            assert_eq!((f.both(50).0, f.clicks), (End::NotTyped, 0), "{typo}");
        }
    }
    #[test]
    fn un_prix_lu_une_seule_fois_n_est_jamais_valide() {
        let mut f = Fake::new(&[(1, 1000)], &[(1, 950)]);
        f.blurry = true;
        assert_eq!((f.both(50).0, f.clicks), (End::NotTyped, 0));
    }
    #[test]
    fn taille_de_lot_gardee_seulement_si_les_deux_lectures_la_voient() {
        let tab = |lot| Tab {
            rows: vec![Row { item: 1, lot, price: 500, at: (5, 5) }],
            panel: Some(Panel { item: 1, lot, shown: Some(500), whole: true, sure: false, blank: false, field: (1, 1), modify: (2, 2), inside: (0.0, 0.0, 0.0, 0.0) }),
            list: (0, 0),
        };
        for (a, b, kept) in [(Some(100), Some(100), Some(100)), (Some(1), Some(100), None), (Some(1), None, None), (None, Some(1), None)] {
            let both = agree(tab(a), &tab(b));
            assert_eq!((both.rows[0].lot, both.panel.unwrap().lot), (kept, kept), "{a:?} {b:?}");
        }
    }
    #[test]
    fn sans_curseur_dans_le_champ_rien_n_est_tape() {
        let mut f = Fake::new(&[(1, 1000)], &[(1, 950)]);
        f.lost_focus = true;
        assert_eq!((f.both(50).0, f.clicks), (End::NotTyped, 0));
    }
    #[test]
    fn un_champ_illisible_n_est_pas_un_champ_vide() {
        let mut f = Fake::new(&[(1, 1000)], &[(1, 950)]);
        (f.lost_focus, f.hidden) = (true, true);
        assert_eq!((f.both(50).0, f.clicks), (End::NotTyped, 0));
    }
    #[test]
    fn plusieurs_ventes_changees_d_un_coup_arretent_tout() {
        let mut f = Fake::new(&[(1, 1000), (2, 1000), (3, 1000)], &[(1, 950), (2, 950)]);
        f.boxes = true;
        assert_eq!((f.both(50).0, f.clicks), (End::Several, 1));
    }
    #[test]
    fn sans_confirmation_du_jeu_tout_s_arrete() {
        let mut f = Fake::new(&[(1, 1000), (2, 1000)], &[(1, 950), (2, 950)]);
        f.deaf = true;
        assert_eq!((f.both(50).0, f.clicks), (End::NotConfirmed, 1), "un seul essai");
    }
    #[test]
    fn nombre_maximum() {
        let mut f = Fake::new(&[(1, 1000), (2, 1000), (3, 1000)], &[(1, 950), (2, 950), (3, 950)]);
        assert_eq!((f.both(2).0, f.prices()), (End::Enough, vec![949, 949, 1000]));
    }
    #[test]
    fn sans_le_reseau_rien_n_est_decide() {
        let mut f = Fake::new(&[(1, 1000)], &[(1, 950)]);
        f.silent = true;
        let (end, robot) = f.run(Job::Check, 50);
        assert_eq!((end, robot.notes()[0].verdict), (End::Finished, Verdict::Unread));
        let mut robot = Robot::new(Job::Check, 70, 50);
        let last = (0..=PATIENCE).map(|_| robot.next(View { tab: Some(f.tab()), own: &[], sheet: &|_| None })).last();
        assert_eq!(last, Some(Gesture::Stop(End::NoSales)));
    }
    #[test]
    fn onglet_ferme() {
        let mut robot = Robot::new(Job::Check, 70, 50);
        let gestures: Vec<Gesture> = (0..=PATIENCE).map(|_| robot.next(View { tab: None, own: &[key(1, 5)], sheet: &|_| None })).collect();
        assert_eq!((gestures[0], *gestures.last().unwrap()), (Gesture::Look, Gesture::Stop(End::NoTab)));
    }
}
