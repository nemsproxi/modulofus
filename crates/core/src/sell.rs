//! Remet ses ventes au bon prix dans l'onglet Vente de l'HDV. Ici : lire l'écran, décider, et choisir le geste suivant.
//!
//! Chaque geste attend sa preuve à l'écran. Au moindre doute, la ligne est laissée ou tout s'arrête : un prix faux coûte
//! plus cher qu'un prix en retard.

use crate::catalog::{fold, Catalog, ItemId};
use crate::prices::LOTS;
use crate::screen::{identify, Line, Word};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

pub type Spot = (i32, i32);

/// Une ligne de la liste. Deux lots identiques ont la même clé : l'un vaut l'autre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub item: ItemId,
    pub lot: u32,
    pub price: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: Key,
    pub at: Spot,
}

/// Partie gauche : le lot choisi.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub item: ItemId,
    /// Contenu du champ du prix, et sa place.
    pub price: Option<u64>,
    pub field: Spot,
    pub modify: Spot,
    /// Prix moyen à l'unité.
    pub average: Option<u64>,
    /// Offre la moins chère de chaque taille de lot, les siennes comprises.
    pub offers: BTreeMap<u32, u64>,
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
fn spot(x: f32, y: f32) -> Spot {
    (x.round() as i32, y.round() as i32)
}

/// Nombre écrit par groupes de trois chiffres, suivi du symbole du kama lu n'importe comment. `None` au moindre doute.
fn number(words: &[&Word]) -> Option<u64> {
    let text = words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
    let start = text.find(|c: char| c.is_ascii_digit())?;
    // Une lettre collée devant : un chiffre a été lu de travers.
    if text[..start].ends_with(char::is_alphanumeric) {
        return None;
    }
    let end = text[start..].find(|c: char| !c.is_ascii_digit() && !matches!(c, ' ' | '\u{a0}' | '\u{202f}')).map_or(text.len(), |i| start + i);
    let groups: Vec<&str> = text[start..end].split([' ', '\u{a0}', '\u{202f}']).filter(|g| !g.is_empty()).collect();
    // Un chiffre de plus, plus loin : c'est peut-être la suite du nombre.
    if text[end..].contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let (first, rest) = groups.split_first()?;
    let whole = if rest.is_empty() { first.len() <= 9 } else { first.len() <= 3 && rest.iter().all(|g| g.len() == 3) };
    groups.concat().parse().ok().filter(|n| whole && *n > 0)
}

/// Taille de lot de ses ventes déjà connues, quand un objet à ce prix n'en a qu'une.
pub type Lots = HashMap<(ItemId, u64), u32>;

pub fn lots(own: impl IntoIterator<Item = Key>) -> Lots {
    let mut all: HashMap<(ItemId, u64), HashSet<u32>> = HashMap::new();
    for key in own {
        all.entry((key.item, key.price)).or_default().insert(key.lot);
    }
    all.into_iter().filter(|(_, l)| l.len() == 1).filter_map(|(k, l)| Some((k, *l.iter().next()?))).collect()
}

/// Lit l'onglet Vente. `None` s'il n'est pas affiché. Un « 1 » seul échappe souvent à la lecture : la taille du lot vient
/// alors de `known`, ou de l'objet, un équipement ne se vendant qu'à l'unité.
pub fn read(lines: &[Line], catalog: &Catalog, known: &Lots) -> Option<Tab> {
    let words: Vec<&Word> = lines.iter().flatten().collect();
    let near = |a: &Word, y: f32, h: f32| (middle(a) - y).abs() <= 0.8 * h;
    // Titres de la liste : « Nom … Lot … Prix » sur la même hauteur.
    let title = |name: &str, y: f32, h: f32, after: f32| words.iter().find(|w| is(w, name) && near(w, y, h) && w.x > after).copied();
    let (name, lot, price) = words.iter().filter(|w| is(w, "nom")).find_map(|n| {
        let lot = title("lot", middle(n), n.h, n.x + n.w)?;
        Some((*n, lot, title("prix", middle(n), n.h, lot.x + lot.w)?))
    })?;
    words.iter().find(|w| is(w, "vente") && w.y < name.y)?;
    let h = name.h;
    let left = name.x - 5.0 * h;
    let end = price.x + price.w + 6.0 * h;

    // Une ligne se repère à son prix, toujours lu en plusieurs caractères.
    let mut costs: Vec<&Word> = Vec::new();
    let mut right: Vec<&Word> = words.iter().filter(|w| w.x > lot.x + 4.0 * h && w.x < end && w.y > name.y + h && w.y < name.y + 80.0 * h).copied().collect();
    right.sort_by(|a, b| a.y.total_cmp(&b.y));
    for w in right.into_iter().filter(|w| w.text.contains(|c: char| c.is_ascii_digit())) {
        if costs.iter().all(|c| (middle(c) - middle(w)).abs() > 1.5 * h) {
            costs.push(w);
        }
    }
    let mut rows: Vec<Row> = Vec::new();
    for cost in costs {
        let y = middle(cost);
        let mut line: Vec<&Word> = words.iter().filter(|w| near(w, y, h * 1.2) && w.x > left && w.x < end).copied().collect();
        line.sort_by(|a, b| a.x.total_cmp(&b.x));
        // Avant le nom, l'icône est souvent lue comme quelques signes ; après, il y a le temps restant.
        let label: Vec<&str> = line.iter().filter(|w| w.x + w.w > name.x - 0.8 * h && w.x < lot.x - 2.5 * h).map(|w| w.text.as_str()).collect();
        let label: Vec<&str> = label.into_iter().skip_while(|t| t.chars().filter(|c| c.is_alphabetic()).count() < 2).collect();
        let long = label.iter().rposition(|t| t.starts_with(|c: char| c.is_ascii_digit())).unwrap_or(label.len());
        let Some(item) = identify(catalog, &label[..long].join(" "), None) else { continue };
        let Some(price) = number(&line.iter().filter(|w| w.x > lot.x + 4.0 * h).copied().collect::<Vec<_>>()) else { continue };
        let cell: Vec<&Word> = line.iter().filter(|w| (w.x - lot.x).abs() < 3.5 * h).copied().collect();
        let size = match &cell[..] {
            [] => known.get(&(item, price)).copied().or(catalog.item(item).filter(|i| i.equipment).map(|_| 1)),
            [one] if matches!(one.text.as_str(), "l" | "I" | "|") => Some(1),
            cell => number(cell).and_then(|n| u32::try_from(n).ok()),
        };
        let Some(lot) = size.filter(|l| LOTS.contains(l)) else { continue };
        rows.push(Row { key: Key { item, lot, price }, at: spot(name.x + 4.0 * h, y) });
    }
    Some(Tab { rows, panel: panel(&words, left, catalog), list: spot(lot.x - 8.0 * h, name.y + 22.0 * h) })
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

fn panel(words: &[&Word], right: f32, catalog: &Catalog) -> Option<Panel> {
    let side: Vec<&Word> = words.iter().filter(|w| w.x < right).copied().collect();
    let find = |name: &str| side.iter().find(|w| fold(&w.text).starts_with(name)).copied();
    let (modify, remove) = (find("modifier")?, find("retirer")?);
    if (middle(modify) - middle(remove)).abs() > modify.h {
        return None;
    }
    let h = remove.h;
    let below = |anchor: &Word, reach: f32| -> Vec<&Word> {
        let mut found: Vec<&Word> = side.iter().filter(|w| w.y > anchor.y + 1.2 * h && w.y < anchor.y + reach * h).copied().collect();
        found.sort_by(|a, b| a.x.total_cmp(&b.x));
        found
    };
    // « Prix du lot », le champ juste dessous, puis « Quantité ».
    let title = side.iter().find(|w| is(w, "prix") && side.iter().any(|d| is(d, "du") && near(d, w))).copied()?;
    let digits = |w: &&Word| w.text.starts_with(|c: char| c.is_ascii_digit());
    let field: Vec<&Word> = below(title, 4.6).into_iter().filter(digits).collect();
    let average = side.iter().find(|w| is(w, "prix") && side.iter().any(|m| is(m, "moyen") && near(m, w)))?;
    // Nom : les lignes au-dessus de « Niv. ».
    let level = find("niv")?;
    let mut names: Vec<&Word> = side.iter().filter(|w| w.y + 0.5 * h < level.y && level.y - w.y < 5.0 * h && w.x > level.x - h).copied().collect();
    names.sort_by(|a, b| (a.y / h).round().total_cmp(&(b.y / h).round()).then(a.x.total_cmp(&b.x)));
    let item = identify(catalog, &names.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "), None)?;
    // « Actuellement en vente » : Lot, Prix.
    let now = find("actuellement")?;
    let lot = side.iter().find(|w| is(w, "lot") && w.y > now.y)?;
    let price = side.iter().find(|w| is(w, "prix") && w.y > now.y && near(w, lot))?;
    let split = lot.x + (price.x - lot.x) * 0.45;
    let mut offers = BTreeMap::new();
    for size in side.iter().filter(|w| w.y > lot.y + h && w.x > lot.x - 3.0 * h && w.x < split) {
        let Some(n) = number(&[size]).and_then(|n| u32::try_from(n).ok()).filter(|n| LOTS.contains(n)) else { continue };
        let mut cost: Vec<&Word> = side.iter().filter(|w| w.x > split && (middle(w) - middle(size)).abs() < h).copied().collect();
        cost.sort_by(|a, b| a.x.total_cmp(&b.x));
        if let Some(value) = number(&cost) {
            // Deux lignes pour la même taille : l'une est mal lue.
            if offers.insert(n, value).is_some() {
                return None;
            }
        }
    }
    let text = |w: &Word| spot(w.x + w.w / 2.0, middle(w));
    Some(Panel {
        item,
        price: number(&field),
        field: spot(title.x + 4.0 * h, title.y + 3.4 * h),
        modify: text(modify),
        average: number(&below(average, 4.0)),
        offers,
    })
}
fn near(a: &Word, b: &Word) -> bool {
    (middle(a) - middle(b)).abs() <= 0.8 * a.h.max(b.h)
}

/// Ne garde que ce que deux lectures disent pareil.
pub fn agree(a: Tab, b: &Tab) -> Tab {
    let rows = a.rows.into_iter().filter(|r| b.rows.iter().any(|o| o.key == r.key && (o.at.1 - r.at.1).abs() < 12)).collect();
    let panel = a.panel.zip(b.panel.as_ref()).filter(|(a, b)| a.item == b.item).map(|(a, b)| Panel {
        price: a.price.filter(|p| b.price == Some(*p)),
        average: a.average.filter(|p| b.average == Some(*p)),
        offers: a.offers.into_iter().filter(|(lot, price)| b.offers.get(lot) == Some(price)).collect(),
        ..a
    });
    Tab { rows, panel, list: a.list }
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
    /// Prix moyen inconnu : rien ne protège d'une mauvaise lecture.
    NoAverage,
}

#[derive(Clone, Copy, Debug)]
pub struct Rules {
    /// Jamais sous cette part du prix moyen, en pour cent.
    pub floor: u64,
    /// Changements au plus.
    pub most: usize,
    /// Montre ce qui serait fait, sans rien changer.
    pub simulate: bool,
}

/// `own` : ses autres prix pour le même lot. On ne passe jamais sous soi-même.
pub fn decide(key: Key, lowest: u64, average: Option<u64>, own: &HashSet<Key>, rules: Rules) -> Verdict {
    if lowest >= key.price {
        return Verdict::Best;
    }
    let Some(average) = average else { return Verdict::NoAverage };
    let mine = own.contains(&Key { price: lowest, ..key });
    let target = if mine { lowest } else { lowest - 1 };
    let floor = (average * u64::from(key.lot) * rules.floor).div_ceil(100).max(1);
    if target < floor { Verdict::TooLow(target) } else { Verdict::Change(target) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// Regarder de nouveau après un court instant.
    Look,
    Click(Spot),
    /// Remplacer le contenu du champ où est le curseur.
    Type(u64),
    /// Faire défiler la liste vers le bas, la souris à cet endroit.
    Scroll(Spot),
    Stop(End),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum End {
    /// Toute la liste a été vue.
    Finished,
    /// L'onglet Vente n'est pas affiché.
    NoTab,
    /// Le nombre maximum de changements est atteint.
    Enough,
    /// Le champ ne montre pas le prix tapé : rien n'a été validé.
    NotTyped,
    /// Le changement n'est pas confirmé par le jeu.
    NotConfirmed,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note {
    pub item: ItemId,
    pub lot: u32,
    pub price: u64,
    pub verdict: Verdict,
    /// Lots identiques concernés.
    pub count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Pick,
    /// Ligne cliquée : sa fiche doit s'afficher.
    Opening(Key),
    /// Le champ vient d'être cliqué.
    Focused(Key, u64),
    Typed(Key, u64),
    /// « Modifier » cliqué. Lots visibles à l'ancien prix avant le clic.
    Sent(Key, u64, usize),
    Scrolled,
}

pub struct Robot {
    rules: Rules,
    phase: Phase,
    /// Regards sans résultat dans cette étape.
    waits: u32,
    decided: HashMap<Key, Verdict>,
    own: HashSet<Key>,
    skipped: HashSet<Key>,
    before_scroll: Vec<Key>,
    last: Option<Tab>,
    changes: usize,
    pub notes: Vec<Note>,
}

const PATIENCE: u32 = 8;

impl Robot {
    /// `own` : ses ventes déjà connues.
    pub fn new(rules: Rules, own: impl IntoIterator<Item = Key>) -> Self {
        Self {
            rules, phase: Phase::Pick, waits: 0, decided: HashMap::new(), own: own.into_iter().collect(), skipped: HashSet::new(),
            before_scroll: Vec::new(), last: None, changes: 0, notes: Vec::new(),
        }
    }

    pub fn changes(&self) -> usize {
        self.changes
    }

    fn to(&mut self, phase: Phase, gesture: Gesture) -> Gesture {
        (self.phase, self.waits, self.last) = (phase, 0, None);
        gesture
    }
    fn wait(&mut self, after: Gesture) -> Gesture {
        self.waits += 1;
        if self.waits > PATIENCE { after } else { Gesture::Look }
    }

    /// `exact` : prix le plus bas reçu du jeu pour ce lot, si l'écoute réseau le connaît.
    pub fn next(&mut self, tab: Option<Tab>, exact: impl Fn(ItemId, u32) -> Option<u64>) -> Gesture {
        let Some(tab) = tab else { return self.wait(Gesture::Stop(End::NoTab)) };
        // Deux regards de suite doivent dire la même chose : le jeu est peut-être en train de changer d'affichage.
        if self.last.as_ref() != Some(&tab) {
            self.last = Some(tab);
            return self.wait(match self.phase {
                Phase::Typed(..) => Gesture::Stop(End::NotTyped),
                Phase::Sent(..) => Gesture::Stop(End::NotConfirmed),
                _ => Gesture::Stop(End::NoTab),
            });
        }
        self.own.extend(tab.rows.iter().map(|r| r.key));
        let count = |key: Key| tab.rows.iter().filter(|r| r.key == key).count();
        match self.phase {
            Phase::Pick | Phase::Scrolled => {
                let seen: Vec<Key> = tab.rows.iter().map(|r| r.key).collect();
                if self.phase == Phase::Scrolled && seen == self.before_scroll {
                    return Gesture::Stop(End::Finished);
                }
                let todo = |r: &&Row| !self.skipped.contains(&r.key) && match self.decided.get(&r.key) {
                    None => true,
                    Some(Verdict::Change(_)) => !self.rules.simulate,
                    Some(_) => false,
                };
                if let Some(row) = tab.rows.iter().find(todo) {
                    if self.changes >= self.rules.most {
                        return Gesture::Stop(End::Enough);
                    }
                    let (key, at) = (row.key, row.at);
                    return self.to(Phase::Opening(key), Gesture::Click(at));
                }
                self.before_scroll = seen;
                self.to(Phase::Scrolled, Gesture::Scroll(tab.list))
            }
            Phase::Opening(key) => {
                let open = tab.panel.as_ref().filter(|p| p.item == key.item && p.price == Some(key.price));
                // L'écran et le réseau, s'ils parlent tous les deux, doivent dire pareil.
                let lowest = open.and_then(|p| match (p.offers.get(&key.lot).copied(), exact(key.item, key.lot)) {
                    (Some(a), Some(b)) => (a == b).then_some(a),
                    (a, b) => a.or(b),
                });
                let (Some(panel), Some(lowest)) = (open, lowest) else {
                    let next = self.wait(Gesture::Stop(End::NoTab));
                    if next == Gesture::Look {
                        return next;
                    }
                    // Fiche illisible : la ligne est laissée telle quelle.
                    self.skipped.insert(key);
                    return self.to(Phase::Pick, Gesture::Look);
                };
                let verdict = decide(key, lowest, panel.average, &self.own, self.rules);
                if self.decided.insert(key, verdict).is_none() {
                    self.notes.push(Note { item: key.item, lot: key.lot, price: key.price, verdict, count: count(key) });
                }
                match verdict {
                    Verdict::Change(target) if !self.rules.simulate => self.to(Phase::Focused(key, target), Gesture::Click(panel.field)),
                    _ => self.to(Phase::Pick, Gesture::Look),
                }
            }
            Phase::Focused(key, target) => self.to(Phase::Typed(key, target), Gesture::Type(target)),
            Phase::Typed(key, target) => match &tab.panel {
                Some(p) if p.item == key.item && p.price == Some(target) => {
                    let (before, modify) = (count(key), p.modify);
                    self.to(Phase::Sent(key, target, before), Gesture::Click(modify))
                }
                _ => self.wait(Gesture::Stop(End::NotTyped)),
            },
            Phase::Sent(key, target, before) => {
                let changed = Key { price: target, ..key };
                if count(key) < before && count(changed) > 0 {
                    self.changes += 1;
                    self.own.insert(changed);
                    self.decided.insert(changed, Verdict::Best);
                    return self.to(Phase::Pick, Gesture::Look);
                }
                self.wait(Gesture::Stop(End::NotConfirmed))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: Rules = Rules { floor: 70, most: 50, simulate: false };
    fn key(item: ItemId, price: u64) -> Key {
        Key { item, lot: 1, price }
    }

    #[test]
    fn decision() {
        let none = HashSet::new();
        let say = |price, lowest, average| decide(key(1, price), lowest, average, &none, RULES);
        assert_eq!(say(7970, 7875, Some(7655)), Verdict::Change(7874));
        assert_eq!((say(7970, 7970, Some(7655)), say(7970, 8000, None)), (Verdict::Best, Verdict::Best));
        assert_eq!(say(7970, 787, Some(7655)), Verdict::TooLow(786), "un chiffre perdu à la lecture");
        assert_eq!(say(7970, 7875, None), Verdict::NoAverage);
        assert_eq!(decide(key(1, 7970), 7875, Some(7655), &HashSet::from([key(1, 7875)]), RULES), Verdict::Change(7875), "jamais sous soi-même");
        let ten = Key { item: 1, lot: 10, price: 60_000 };
        assert_eq!(decide(ten, 53_000, Some(7655), &none, RULES), Verdict::TooLow(52_999), "le minimum suit la taille du lot");
    }
    #[test]
    fn nombres_du_jeu() {
        let word = |text: &str| Word { text: text.into(), x: 0.0, y: 0.0, w: 10.0, h: 10.0 };
        let read = |text: &str| { let words: Vec<Word> = text.split(' ').map(word).collect(); number(&words.iter().collect::<Vec<_>>()) };
        for (text, n) in [("7 970€ M", 7970), ("10 440& [|]", 10_440), ("6660x.]", 6660), ("6 660k€.]", 6660), ("649 998 &", 649_998), ("7 655 K", 7655)] {
            assert_eq!(read(text), Some(n), "{text}");
        }
        for text in ["e66oxl]", "7 8754", "78 75", "7 875 & 3", "", "&"] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    /// Un faux HDV : il réagit aux gestes comme le jeu.
    struct Fake {
        rows: Vec<Key>,
        rivals: HashMap<ItemId, u64>,
        average: Option<u64>,
        top: usize,
        chosen: Option<usize>,
        field: Option<u64>,
        focus: bool,
        /// Ce que le champ montre à la place de ce qui est tapé.
        typo: Option<u64>,
        /// « Modifier » reste sans effet.
        deaf: bool,
        sent: Vec<(Key, u64)>,
        clicks: usize,
    }
    const VISIBLE: usize = 5;
    impl Fake {
        fn new(rows: &[(ItemId, u64)], rivals: &[(ItemId, u64)]) -> Self {
            Self {
                rows: rows.iter().map(|(i, p)| key(*i, *p)).collect(), rivals: rivals.iter().copied().collect(), average: Some(1000), top: 0,
                chosen: None, field: None, focus: false, typo: None, deaf: false, sent: vec![], clicks: 0,
            }
        }
        fn tab(&self) -> Tab {
            let shown = self.rows.iter().enumerate().skip(self.top).take(VISIBLE);
            let panel = self.chosen.map(|i| {
                let k = self.rows[i];
                let mine = self.rows.iter().filter(|r| r.item == k.item).map(|r| r.price).min().unwrap();
                let lowest = self.rivals.get(&k.item).map_or(mine, |r| mine.min(*r));
                Panel { item: k.item, price: self.field, field: (1, 1), modify: (2, 2), average: self.average, offers: [(1, lowest)].into() }
            });
            Tab { rows: shown.map(|(i, k)| Row { key: *k, at: (100, i as i32) }).collect(), panel, list: (100, 100) }
        }
        fn run(&mut self, rules: Rules) -> (End, Robot) {
            let mut robot = Robot::new(rules, self.rows.clone());
            for _ in 0..2000 {
                match robot.next(Some(self.tab()), |_, _| None) {
                    Gesture::Look => {}
                    Gesture::Click((1, 1)) => self.focus = true,
                    Gesture::Click((2, 2)) => {
                        self.clicks += 1;
                        if !self.deaf {
                            let (i, price) = (self.chosen.unwrap(), self.field.unwrap());
                            self.sent.push((self.rows[i], price));
                            self.rows[i].price = price;
                        }
                    }
                    Gesture::Click((_, i)) => (self.chosen, self.field, self.focus) = (Some(i as usize), Some(self.rows[i as usize].price), false),
                    Gesture::Type(n) => {
                        assert!(self.focus, "tapé hors du champ : les chiffres lanceraient des raccourcis du jeu");
                        self.field = Some(self.typo.unwrap_or(n));
                    }
                    Gesture::Scroll(_) => self.top = (self.top + 3).min(self.rows.len().saturating_sub(VISIBLE)),
                    Gesture::Stop(end) => return (end, robot),
                }
            }
            panic!("ne s'arrête pas");
        }
    }

    #[test]
    fn toute_la_liste_au_bon_prix() {
        // 1 : concurrent moins cher, trois lots identiques. 2 : déjà le moins cher. 3 : trop bas. 4 : deux prix à soi.
        let rows = [(1, 1000), (1, 1000), (2, 900), (3, 950), (4, 990), (4, 980), (1, 1000), (5, 800), (6, 1200)];
        let mut f = Fake::new(&rows, &[(1, 950), (2, 1500), (3, 100), (6, 1100)]);
        let (end, robot) = f.run(RULES);
        assert_eq!(end, End::Finished);
        let prices: Vec<u64> = f.rows.iter().map(|r| r.price).collect();
        assert_eq!(prices, [949, 949, 900, 950, 980, 980, 949, 800, 1099], "les lots identiques ne se battent pas entre eux");
        assert_eq!((f.sent.len(), robot.changes()), (5, 5));
        assert!(robot.notes.contains(&Note { item: 3, lot: 1, price: 950, verdict: Verdict::TooLow(99), count: 1 }));
    }
    #[test]
    fn la_simulation_ne_change_rien() {
        let mut f = Fake::new(&[(1, 1000), (1, 1000), (2, 900)], &[(1, 950)]);
        let (end, robot) = f.run(Rules { simulate: true, ..RULES });
        assert_eq!((end, f.clicks, f.focus), (End::Finished, 0, false));
        assert_eq!(robot.notes[0], Note { item: 1, lot: 1, price: 1000, verdict: Verdict::Change(949), count: 2 });
    }
    #[test]
    fn un_prix_mal_tape_n_est_jamais_valide() {
        let mut f = Fake::new(&[(1, 1000)], &[(1, 950)]);
        f.typo = Some(94);
        assert_eq!((f.run(RULES).0, f.clicks), (End::NotTyped, 0));
    }
    #[test]
    fn sans_confirmation_tout_s_arrete() {
        let mut f = Fake::new(&[(1, 1000), (2, 1000)], &[(1, 950), (2, 950)]);
        f.deaf = true;
        assert_eq!((f.run(RULES).0, f.clicks), (End::NotConfirmed, 1), "un seul essai");
    }
    #[test]
    fn nombre_maximum_et_prix_moyen_absent() {
        let mut f = Fake::new(&[(1, 1000), (2, 1000), (3, 1000)], &[(1, 950), (2, 950), (3, 950)]);
        assert_eq!((f.run(Rules { most: 2, ..RULES }).0, f.sent.len()), (End::Enough, 2));
        let mut f = Fake::new(&[(1, 1000)], &[(1, 950)]);
        f.average = None;
        assert_eq!((f.run(RULES).0, f.sent.len()), (End::Finished, 0));
    }
    #[test]
    fn le_prix_du_reseau_doit_confirmer_l_ecran() {
        let mut f = Fake::new(&[(1, 1000)], &[(1, 950)]);
        let mut robot = Robot::new(RULES, []);
        for _ in 0..200 {
            match robot.next(Some(f.tab()), |_, _| Some(960)) {
                Gesture::Click((_, i)) => (f.chosen, f.field) = (Some(i as usize), Some(1000)),
                Gesture::Type(_) => panic!("les deux sources ne disent pas pareil"),
                Gesture::Stop(end) => { assert_eq!(end, End::Finished); return }
                _ => {}
            }
        }
        panic!("ne s'arrête pas");
    }
    #[test]
    fn une_taille_de_lot_mal_lue_se_retrouve_par_le_reseau() {
        let mut f = Fake::new(&[(1, 1000)], &[(1, 950)]);
        let mut robot = Robot::new(Rules { simulate: true, ..RULES }, []);
        for _ in 0..200 {
            let mut tab = f.tab();
            if let Some(p) = &mut tab.panel {
                p.offers.clear();
            }
            match robot.next(Some(tab), |_, _| Some(950)) {
                Gesture::Click((_, i)) => (f.chosen, f.field) = (Some(i as usize), Some(1000)),
                Gesture::Stop(_) => break,
                _ => {}
            }
        }
        assert_eq!(robot.notes[0].verdict, Verdict::Change(949));
    }
    #[test]
    fn onglet_ferme() {
        let mut robot = Robot::new(RULES, []);
        let gestures: Vec<Gesture> = (0..=PATIENCE).map(|_| robot.next(None, |_, _| None)).collect();
        assert_eq!((gestures[0], *gestures.last().unwrap()), (Gesture::Look, Gesture::Stop(End::NoTab)));
    }
}
