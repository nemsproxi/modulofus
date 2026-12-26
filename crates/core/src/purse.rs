//! Kamas de chaque personnage au fil du temps, d'après le jeu.

use crate::trades::{State, Trade};
use crate::vault::{Move, Why, BIG, LINK};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

const DAY: i64 = 86_400;
/// Au-delà, il ne reste que le dernier montant d'un personnage, mis à part.
const KEPT: i64 = 90 * DAY;
const DAYS_SHOWN: i64 = 7;
/// Plus ancien que cela avant le dernier montant d'un personnage, seul le dernier de chaque jour est gardé. Les jours montrés ont
/// besoin du détail, et ce qui a été noté juste avant de fermer aussi, même relu bien plus tard.
const DETAILED: i64 = (DAYS_SHOWN + 1) * DAY;
/// Un personnage jamais vu qui reçoit des kamas les annonce aussitôt.
const AT_ONCE: i64 = 5;
/// Aucun montant ni aucune heure ne va au-delà : c'est un fichier abîmé.
pub(crate) const MOST: u64 = 1_000_000_000_000_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Point {
    name: String,
    at: i64,
    kamas: u64,
    /// Rien n'était suivi juste avant : la différence avec le montant précédent n'est pas datée.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    cut: bool,
    /// Rang parmi tous les montants, dans l'ordre où ils ont été notés : l'horloge du PC, elle, peut reculer. Zéro : noté par une
    /// ancienne version.
    #[serde(default)]
    n: i64,
    /// Heure du PC à ce moment-là, si elle avait reculé.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clock: Option<i64>,
    /// Ce qui explique la différence avec le montant précédent.
    #[serde(default, skip_serializing_if = "Why::unknown")]
    why: Why,
    /// Tout premier montant : ce qu'un autre personnage venait de donner.
    #[serde(default, skip_serializing_if = "none")]
    gift: u64,
}

/// Explication trouvée après coup, pour un montant déjà écrit. Les anciennes versions ignorent cette ligne.
#[derive(Serialize, Deserialize)]
struct Fix {
    name: String,
    n: i64,
    #[serde(default)]
    why: Why,
    #[serde(default)]
    gift: u64,
}

impl Point {
    /// Écart avec cette heure du PC.
    fn off(&self, clock: i64) -> i64 {
        (self.clock.unwrap_or(self.at) - clock).abs()
    }
    fn possible(&self) -> bool {
        let time = |at: i64| at.unsigned_abs() < MOST;
        self.kamas < MOST && self.gift <= self.kamas && time(self.at) && time(self.n) && self.clock.is_none_or(time)
    }
}

fn none(n: &u64) -> bool {
    *n == 0
}

/// Place d'un montant : personnage, puis rang dans sa liste.
type Place = (String, usize);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Hand {
    pub name: String,
    pub kamas: u64,
    pub today: i64,
    /// Dernière fois que ce montant a été vu, à un jour près.
    pub at: i64,
}

/// Kamas d'un personnage : la première fois qu'il a été vu, et maintenant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    pub first: u64,
    pub last: u64,
    /// Vu pour la première fois.
    at: i64,
}

impl Held {
    /// Le départ de ce jour, pour un personnage qui vient d'apparaître. Vu depuis plus longtemps, il n'a pas tout gagné aujourd'hui.
    pub fn new_on(&self, today: i64, shift: i64) -> Option<u64> {
        ((self.at + shift).div_euclid(DAY) == today).then_some(self.first)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Day {
    /// Un instant de ce jour.
    pub at: i64,
    pub gain: i64,
}

/// Ce que chaque personnage a gagné depuis un instant.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Run {
    pub before: u64,
    pub after: u64,
    pub gains: Vec<(String, i64)>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct View {
    pub hands: Vec<Hand>,
    /// Personnages pas vus depuis longtemps : leurs kamas comptent toujours, mais ils ne jouent sans doute plus.
    pub asleep: Vec<Hand>,
    /// Le plus récent d'abord.
    pub days: Vec<Day>,
    /// Personnages dont le jeu annonce les changements de kamas en ce moment.
    pub heard: BTreeSet<String>,
}

pub struct Purse {
    path: PathBuf,
    hands: BTreeMap<String, Vec<Point>>,
    heard: BTreeSet<String>,
    /// Personnages dont un montant est connu depuis le début de l'écoute.
    seen: BTreeSet<String>,
    /// Achats et taxes pas encore retrouvés dans un montant : personnage, prix, heure.
    paid: Vec<(String, u64, i64)>,
    /// Rang du dernier montant noté.
    top: i64,
}

fn gap(after: u64, before: u64) -> i64 {
    after as i64 - before as i64
}

/// Dernier montant connu à cet instant.
fn value(points: &[Point], at: i64) -> Option<&Point> {
    points[..points.partition_point(|p| p.at <= at)].last()
}

/// Différence entre deux instants. Avant le premier montant connu, rien n'est compté.
fn gain(points: &[Point], from: i64, to: i64) -> i64 {
    let Some(last) = value(points, to) else { return 0 };
    gap(last.kamas, value(points, from).unwrap_or(&points[0]).kamas)
}

/// Différence avec le montant précédent. Rien pour le premier.
fn change(points: &[Point], i: usize) -> Option<i64> {
    Some(gap(points[i].kamas, points[i.checked_sub(1)?].kamas))
}

/// Kamas venus d'un autre personnage du joueur, moins ceux qu'il lui a donnés : rien n'est gagné ni perdu.
fn swapped(points: &[Point], after: i64, to: i64) -> i64 {
    points.windows(2).filter(|p| p[1].why == Why::Given && p[1].at > after && p[1].at <= to).map(|p| gap(p[1].kamas, p[0].kamas)).sum()
}

impl Purse {
    /// `shift` : avance de l'heure du joueur sur l'heure universelle, en secondes.
    pub fn open(dir: &Path, now: i64, shift: i64) -> Self {
        let path = dir.join("kamas.jsonl");
        let text = crate::files::read(&path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let mut hands: BTreeMap<String, Vec<Point>> = BTreeMap::new();
        let mut read = 0;
        let mut places: HashMap<(String, i64), usize> = HashMap::new();
        for line in text.lines() {
            if let Ok(mut point) = serde_json::from_str::<Point>(line) {
                read += 1;
                if !point.possible() {
                    continue;
                }
                if point.n == 0 {
                    (point.n, point.why) = (point.at, Why::Old);
                }
                let points = hands.entry(point.name.clone()).or_default();
                places.insert((point.name.clone(), point.n), points.len());
                points.push(point);
            } else if let Ok(fix) = serde_json::from_str::<Fix>(line) {
                read += 1;
                let points = hands.entry(fix.name.clone()).or_default();
                if let Some(point) = places.get(&(fix.name, fix.n)).map(|i| &mut points[*i]).filter(|p| fix.gift <= p.kamas) {
                    (point.why, point.gift) = (fix.why, fix.gift);
                }
            }
        }
        hands.retain(|_, points| !points.is_empty());
        let day = |p: &Point| (p.at + shift).div_euclid(DAY);
        for points in hands.values_mut() {
            points.sort_by_key(|p| (p.at, p.n));
            let last_of_day: Vec<bool> = (0..points.len()).map(|i| points.get(i + 1).is_none_or(|next| day(next) != day(&points[i]))).collect();
            let mut last_of_day = last_of_day.into_iter();
            let recent = points.last().map_or(now, |p| p.at.min(now));
            let (mut left, mut gone) = (points.len(), false);
            points.retain_mut(|p| {
                left -= 1;
                let last = last_of_day.next() == Some(true);
                let kept = left == 0 || recent - p.at < DETAILED || last && now - p.at < KEPT;
                // Plusieurs changements réunis en un seul ne sont plus un mouvement : il a déjà été compté.
                p.why = if kept && gone { Why::Folded } else { p.why };
                gone = !kept;
                kept
            });
        }
        let top = hands.values().flatten().map(|p| p.n).max().unwrap_or(0);
        let purse = Self { path, hands, heard: BTreeSet::new(), seen: BTreeSet::new(), paid: Vec::new(), top };
        if purse.hands.values().map(Vec::len).sum::<usize>() < read {
            // Un échec laisse le fichier entier, relu la prochaine fois.
            let _ = purse.rewrite();
        }
        purse
    }

    fn rewrite(&self) -> std::io::Result<()> {
        let lines: String = self.hands.values().flatten().filter_map(|p| serde_json::to_string(p).ok()).map(|l| l + "\n").collect();
        let draft = self.path.with_extension("tmp");
        std::fs::write(&draft, lines)?;
        std::fs::rename(draft, &self.path)
    }

    /// Montant annoncé à chaque changement. Vrai s'il y a du nouveau. Sans nom, deux personnages se mélangeraient.
    pub fn record(&mut self, name: &str, kamas: u64, at: i64) -> Result<bool, String> {
        let first = !name.is_empty() && self.heard.insert(name.to_string());
        Ok(self.held(name, kamas, at)? || first)
    }

    /// Montant vu en passant : il ne dit pas que les prochains changements seront suivis.
    pub fn held(&mut self, name: &str, kamas: u64, at: i64) -> Result<bool, String> {
        if name.is_empty() || kamas >= MOST {
            return Ok(false);
        }
        let cut = self.seen.insert(name.to_string());
        let points = self.hands.entry(name.to_string()).or_default();
        // Le même montant est noté une fois par jour, pour savoir de quand il date.
        if points.last().is_some_and(|p| p.kamas == kamas && at - p.at < DAY) {
            return Ok(cut);
        }
        // L'horloge du PC a pu reculer.
        let clock = at;
        let at = points.last().map_or(at, |p| at.max(p.at));
        self.top = at.max(self.top + 1);
        points.push(Point { name: name.to_string(), at, kamas, cut, n: self.top, clock: (clock != at).then_some(clock), why: Why::Unknown, gift: 0 });
        let last = (name.to_string(), points.len() - 1);
        let mut fixed = self.pay(name);
        if fixed.is_empty() {
            fixed = self.pair(&last);
        }
        fixed.retain(|place| *place != last);
        let point = serde_json::to_string(&self.hands[name][last.1]).map_err(|e| e.to_string())?;
        self.write(format!("\n{point}") + &self.fixes(&fixed)).map(|()| true)
    }

    fn fixes(&self, places: &[Place]) -> String {
        let fix = |(name, i): &Place| {
            let Point { n, why, gift, .. } = self.hands[name][*i];
            serde_json::to_string(&Fix { name: name.clone(), n, why, gift }).ok()
        };
        places.iter().filter_map(fix).map(|line| format!("\n{line}")).collect()
    }

    /// Le retour à la ligne vient d'abord : une écriture interrompue ne gâche pas la suivante.
    fn write(&self, lines: String) -> Result<(), String> {
        let written = OpenOptions::new().create(true).append(true).open(&self.path).and_then(|mut f| f.write_all(lines.as_bytes()));
        written.map_err(|e| format!("Kamas non enregistrés : {e}"))
    }

    /// Rang du dernier montant noté.
    pub fn top(&self) -> i64 {
        self.top
    }

    /// Les prochains montants passent après ce rang, donné ailleurs.
    pub fn reach(&mut self, rank: i64) {
        self.top = self.top.max(rank);
    }

    /// Achat, ou taxe de mise en vente : ces kamas-là ne sont pas allés en banque.
    pub fn paid(&mut self, name: &str, price: u64, at: i64) -> Result<(), String> {
        self.paid.retain(|(.., then)| (at - then).abs() <= 2 * LINK);
        if !(1..MOST).contains(&price) {
            return Ok(());
        }
        self.paid.push((name.to_string(), price, at));
        let fixed = self.pay(name);
        if fixed.is_empty() { Ok(()) } else { self.write(self.fixes(&fixed)) }
    }

    /// Retrouve les baisses qui sont des achats ou des taxes. Le jeu peut n'annoncer qu'un montant pour plusieurs.
    fn pay(&mut self, name: &str) -> Vec<Place> {
        let mut new = Vec::new();
        while let Some((i, bills)) = self.bill(name) {
            let place = (name.to_string(), i);
            // Pris à tort pour un don à un autre personnage.
            let other = if self.hands[name][i].why == Why::Given { self.partner(&place, Why::Given) } else { None };
            let freed = other.map(|other| self.tie(&place, other, Why::Unknown));
            self.hands.get_mut(name).expect("connu")[i].why = Why::Paid;
            new.push(place);
            if let Some(freed) = freed {
                new.extend(self.pair(&freed));
                new.push(freed);
            }
            bills.iter().rev().for_each(|b| drop(self.paid.remove(*b)));
        }
        new
    }

    /// Une baisse de ce personnage, et les achats qui font la même somme.
    fn bill(&self, name: &str) -> Option<(usize, Vec<usize>)> {
        let points = self.hands.get(name)?;
        let own: Vec<usize> = (0..self.paid.len()).filter(|i| self.paid[*i].0 == name).collect();
        // Le jeu arrondit chaque taxe à sa façon : à un kama près par achat, si rien d'autre n'explique la baisse.
        let same = |i: usize, round: u64| {
            let amount = change(points, i).filter(|c| *c < 0)?.unsigned_abs();
            let (mut from, mut sum) = (0, 0);
            let mut best: Option<(usize, usize)> = None;
            for (to, bill) in own.iter().enumerate() {
                let (_, price, at) = &self.paid[*bill];
                if points[i].off(*at) > LINK {
                    (from, sum) = (to + 1, 0);
                    continue;
                }
                sum += price;
                while sum > amount + round * (to + 1 - from) as u64 {
                    sum -= self.paid[own[from]].1;
                    from += 1;
                }
                let count = to + 1 - from;
                if count > 0 && sum + round * count as u64 >= amount && best.is_none_or(|(a, b)| count < b - a) {
                    best = Some((from, to + 1));
                }
            }
            best.map(|(from, to)| (i, own[from..to].to_vec()))
        };
        let recent = |why: Why| (1..points.len()).rev().take_while(|i| points[*i].n >= self.top - 4 * LINK).filter(move |i| points[*i].why == why);
        let mut exact = recent(Why::Unknown).chain(recent(Why::Given)).filter_map(|i| same(i, 0));
        exact.next().or_else(|| recent(Why::Unknown).find_map(|i| same(i, 1)))
    }

    /// Relie un montant à celui d'un autre personnage, qui a donné ou reçu autant au même moment.
    fn pair(&mut self, place: &Place) -> Vec<Place> {
        let Some(other) = self.partner(place, Why::Unknown) else { return Vec::new() };
        vec![self.tie(place, other, Why::Given), place.clone()]
    }

    /// Note les deux côtés d'un don, ou les sépare. Rend le second.
    fn tie(&mut self, place: &Place, other: Place, why: Why) -> Place {
        let amount = [place, &other].into_iter().find_map(|(name, i)| change(&self.hands[name], *i)).map_or(0, i64::unsigned_abs);
        for (name, i) in [place, &other] {
            let point = &mut self.hands.get_mut(name).expect("connu")[*i];
            if *i == 0 {
                point.gift = if why == Why::Given { amount } else { 0 };
            } else {
                point.why = why;
            }
        }
        other
    }

    /// L'autre côté d'un don : `why` dit s'il est déjà relié. Un personnage jamais vu a pu le recevoir juste avant son premier montant.
    fn partner(&self, (name, i): &Place, why: Why) -> Option<Place> {
        let (points, own) = (&self.hands[name], &self.hands[name][*i]);
        let clock = own.clock.unwrap_or(own.at);
        let moved = change(points, *i);
        let first = |p: &Point, drop: i64, off: i64| {
            let amount = drop.unsigned_abs();
            let free = if why == Why::Given { p.gift == amount } else { p.gift == 0 && p.kamas >= amount };
            drop < 0 && amount >= BIG && off <= AT_ONCE && p.cut && p.why == Why::Unknown && free
        };
        let fits = |points: &[Point], j: usize| match (moved, change(points, j)) {
            (Some(a), Some(b)) => a != 0 && a == -b && points[j].why == why,
            (Some(drop), None) => first(&points[j], drop, points[j].off(clock)),
            (None, Some(drop)) => points[j].why == why && first(own, drop, points[j].off(clock)),
            (None, None) => false,
        };
        let others = self.hands.iter().filter(|(who, _)| *who != name);
        let near = others.flat_map(|(who, points)| (0..points.len()).rev().take_while(|j| points[*j].n >= own.n - LINK).filter(|j| points[*j].off(clock) <= LINK && fits(points, *j)).map(move |j| (who, j)));
        near.min_by_key(|(who, j)| (self.hands[*who][*j].n - own.n).abs()).map(|(who, j)| (who.clone(), j))
    }

    /// Personnage supprimé, ou qui a changé de nom. S'il rejoue, il revient tout seul.
    pub fn forget(&mut self, name: &str) -> Result<(), String> {
        self.hands.remove(name);
        self.seen.remove(name);
        self.heard.remove(name);
        self.rewrite().map_err(|e| format!("Kamas non enregistrés : {e}"))
    }

    /// Plus rien n'est écouté.
    pub fn pause(&mut self) {
        self.heard.clear();
        self.seen.clear();
    }

    /// Un personnage qui n'était pas suivi à cet instant compte à partir de son premier montant.
    pub fn since(&self, start: i64) -> Run {
        let mut run = Run::default();
        for (name, points) in &self.hands {
            let next = &points[points.partition_point(|p| p.at <= start)..];
            let base = match (value(points, start), next.first()) {
                (_, Some(first)) if first.cut => first,
                (Some(before), _) => before,
                (None, Some(first)) => first,
                (None, None) => continue,
            };
            let last = points.last().unwrap_or(base);
            let gain = gap(last.kamas, base.kamas) - swapped(points, base.at.max(start), i64::MAX);
            run.after += last.kamas;
            run.before += last.kamas.saturating_add_signed(-gain);
            run.gains.push((name.clone(), gain));
        }
        run
    }

    /// Chaque changement à partir de ce rang. Tant que l'horloge ne recule pas, c'est une heure.
    pub fn moves(&self, since: i64) -> Vec<Move> {
        let pairs = self.hands.values().flat_map(|points| points.windows(2)).filter(|p| p[1].n >= since && p[1].why != Why::Folded);
        let make = |p: &[Point]| Move { name: p[1].name.clone(), at: p[1].at, n: p[1].n, change: gap(p[1].kamas, p[0].kamas), cut: p[1].cut, why: p[1].why };
        pairs.map(make).filter(|m| m.change != 0).collect()
    }

    /// Dernier montant connu de chaque personnage, même ancien : le perdre ferait baisser la fortune sans raison.
    pub fn amounts(&self) -> BTreeMap<String, Held> {
        let held = |points: &[Point]| Some(Held { first: points[0].kamas - points[0].gift, last: points.last()?.kamas, at: points[0].at });
        self.hands.iter().filter_map(|(name, points)| Some((name.clone(), held(points)?))).collect()
    }

    pub fn view(&self, now: i64, shift: i64) -> View {
        let midnight = now - (now + shift).rem_euclid(DAY);
        // Le premier montant connu sert de départ : ce qui venait d'arriver y est déjà.
        let gain = |points: &[Point], from: i64, to: i64| gain(points, from, to) - swapped(points, from.max(points[0].at), to);
        let hand = |(name, points): (&String, &Vec<Point>)| {
            let last = points.last()?;
            Some(Hand { name: name.clone(), kamas: last.kamas, today: gain(points, midnight - 1, now), at: last.at })
        };
        let day = |back: i64| {
            let (from, to) = (midnight - back * DAY - 1, midnight - back * DAY + DAY - 1);
            let moved = self.hands.values().any(|points| points.iter().any(|p| p.at > from && p.at <= to));
            moved.then(|| Day { at: from + 1 + DAY / 2, gain: self.hands.values().map(|points| gain(points, from, to)).sum() })
        };
        let mut hands: Vec<Hand> = self.hands.iter().filter_map(hand).collect();
        hands.sort_by(|a, b| b.kamas.cmp(&a.kamas).then_with(|| a.name.cmp(&b.name)));
        let (asleep, hands) = hands.into_iter().partition(|h| now - h.at >= KEPT);
        View { hands, asleep, days: (0..DAYS_SHOWN).filter_map(day).collect(), heard: self.heard.clone() }
    }
}

/// Ventes faites entre deux instants. Celles déduites d'une liste n'ont pas d'heure sûre.
pub fn sold_between(trades: &[Trade], from: i64, to: i64) -> u64 {
    let counts = |t: &&Trade| t.state == State::Sold && !t.guessed && t.closed_at.is_some_and(|at| (from..=to).contains(&at));
    trades.iter().filter(counts).map(|t| t.price).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trades::{TradeChange, Trades};

    /// Midi, un jour quelconque.
    const NOON: i64 = 20_000 * DAY + DAY / 2;

    fn purse() -> (Purse, tempfile::TempDir) {
        let d = tempfile::tempdir().unwrap();
        (Purse::open(d.path(), NOON, 0), d)
    }

    #[test]
    fn une_session_compte_tous_les_personnages() {
        let (mut p, dir) = purse();
        p.record("Kiwi-Bleu", 1000, NOON).unwrap();
        p.record("Prune", 500, NOON).unwrap();
        // Départ. Prune donne 200 à Kiwi-Bleu, qui en gagne 50.
        let start = NOON + 10;
        p.record("Prune", 300, NOON + 20).unwrap();
        p.record("Kiwi-Bleu", 1250, NOON + 21).unwrap();
        let run = Run { before: 1500, after: 1550, gains: vec![("Kiwi-Bleu".into(), 250), ("Prune".into(), -200)] };
        assert_eq!(p.since(start), run);
        assert_eq!(p.moves(start), [("Kiwi-Bleu", 21, 250), ("Prune", 20, -200)].map(|(name, at, change)| Move { name: name.into(), at: NOON + at, n: NOON + at, change, ..Move::default() }));
        assert_eq!(Purse::open(dir.path(), NOON + 30, 0).since(start), run, "retrouvée au redémarrage");
        assert!(!p.record("", 9, NOON + 30).unwrap(), "personnage non suivi");
        assert_eq!(p.since(start), run);
        let mut again = Purse::open(dir.path(), NOON + 40, 0);
        again.record("Prune", 900, NOON + 50).unwrap();
        again.record("Prune", 950, NOON + 60).unwrap();
        assert_eq!(again.moves(NOON + 40).iter().map(|m| (m.change, m.cut)).collect::<Vec<_>>(), [(600, true), (50, false)]);
    }
    #[test]
    fn des_kamas_donnes_a_un_autre_personnage_ne_sont_ni_gagnes_ni_perdus() {
        let (mut p, _d) = purse();
        p.record("Kiwi-Bleu", 900_000, NOON - DAY).unwrap();
        p.record("Prune", 5000, NOON - DAY).unwrap();
        let start = NOON;
        p.record("Kiwi-Bleu", 700_000, NOON + 20).unwrap();
        p.record("Prune", 205_000, NOON + 21).unwrap();
        p.record("Prune", 205_300, NOON + 900).unwrap();
        // Mangue, jamais vue, en reçoit aussi : son premier montant les contient déjà.
        p.record("Mangue", 150_010, NOON + 1000).unwrap();
        p.record("Kiwi-Bleu", 550_000, NOON + 1001).unwrap();
        let v = p.view(NOON + 2000, 0);
        assert_eq!(v.hands.iter().map(|h| (h.name.as_str(), h.today)).collect::<Vec<_>>(), [("Kiwi-Bleu", 0), ("Prune", 300), ("Mangue", 0)]);
        assert_eq!(v.days[0].gain, 300);
        let run = p.since(start);
        assert_eq!(run.gains, [("Kiwi-Bleu".to_string(), 0), ("Mangue".into(), 0), ("Prune".into(), 300)]);
        assert_eq!((run.after - run.before, run.after), (300, 550_000 + 205_300 + 150_010));
        assert_eq!((p.amounts()["Mangue"].first, p.amounts()["Mangue"].last), (10, 150_010));
        assert_eq!(p.moves(start).iter().filter(|m| m.why == Why::Unknown).map(|m| m.change).collect::<Vec<_>>(), [300], "rien n'est parti en banque");
    }
    fn whys(p: &Purse) -> Vec<Why> {
        p.moves(0).iter().map(|m| m.why).collect()
    }
    #[test]
    fn un_achat_se_reconnait_a_son_prix() {
        let (mut p, dir) = purse();
        let mut left = 6_000_000;
        let mut spend = |p: &mut Purse, amount: u64, at| {
            left -= amount;
            p.record("Kiwi-Bleu", left, NOON + at).unwrap();
        };
        spend(&mut p, 0, 0);
        spend(&mut p, 200_000, 10);
        p.paid("Kiwi-Bleu", 200_000, NOON + 11).unwrap();
        spend(&mut p, 200_000, 200);
        // Deux achats, ou deux taxes que le jeu arrondit, annoncés par un seul montant.
        p.paid("Kiwi-Bleu", 150_000, NOON + 400).unwrap();
        p.paid("Kiwi-Bleu", 250_000, NOON + 401).unwrap();
        spend(&mut p, 400_000, 401);
        spend(&mut p, 246_915, 600);
        p.paid("Kiwi-Bleu", 123_457, NOON + 600).unwrap();
        p.paid("Kiwi-Bleu", 123_457, NOON + 600).unwrap();
        // Un achat ne sert qu'une fois, et pas pour un autre personnage.
        spend(&mut p, 200_000, 640);
        p.paid("Prune", 200_000, NOON + 641).unwrap();
        let all = [Why::Paid, Why::Unknown, Why::Paid, Why::Paid, Why::Unknown];
        assert_eq!(whys(&p), all);
        assert_eq!(whys(&Purse::open(dir.path(), NOON + 700, 0)), all, "gardé si ModuloFus se ferme aussitôt");
    }
    #[test]
    fn un_don_n_a_qu_un_donneur_et_qu_un_receveur() {
        let (mut p, dir) = purse();
        for (name, kamas) in [("Kiwi-Bleu", 5_000_000), ("Mangue", 5_000_000), ("Prune", 0)] {
            p.record(name, kamas, NOON - 1000).unwrap();
        }
        p.record("Kiwi-Bleu", 4_000_000, NOON).unwrap();
        p.record("Mangue", 4_000_000, NOON + 20).unwrap();
        p.record("Prune", 1_000_000, NOON + 21).unwrap();
        let by = |p: &Purse| p.moves(0).into_iter().map(|m| (m.name, m.why)).collect::<Vec<_>>();
        let first = [("Kiwi-Bleu".to_string(), Why::Unknown), ("Mangue".into(), Why::Given), ("Prune".into(), Why::Given)];
        assert_eq!(by(&p), first, "le plus proche");
        // C'était un achat, annoncé juste après : l'autre avait donné.
        p.paid("Mangue", 1_000_000, NOON + 22).unwrap();
        p.paid("Mangue", 1_000_000, NOON + 22).unwrap();
        let bought = [("Kiwi-Bleu".to_string(), Why::Given), ("Mangue".into(), Why::Paid), ("Prune".into(), Why::Given)];
        assert_eq!((by(&p), by(&Purse::open(dir.path(), NOON + 30, 0))), (bought.to_vec(), bought.to_vec()));
    }
    #[test]
    fn un_achat_pendant_qu_un_personnage_apparait_n_est_pas_un_don() {
        let (mut p, _d) = purse();
        p.record("Kiwi-Bleu", 5_000_000, NOON).unwrap();
        p.record("Mangue", 900_000, NOON + 37).unwrap();
        p.record("Kiwi-Bleu", 4_800_000, NOON + 40).unwrap();
        assert_eq!(p.amounts()["Mangue"].first, 700_000);
        p.paid("Kiwi-Bleu", 200_000, NOON + 40).unwrap();
        assert_eq!((p.amounts()["Mangue"].first, whys(&p)), (900_000, vec![Why::Paid]));
        // Plusieurs personnages lancés, puis un dépôt : personne n'a rien reçu.
        p.record("Prune", 3_000_000, NOON + 100).unwrap();
        p.record("Kiwi-Bleu", 2_800_000, NOON + 110).unwrap();
        assert_eq!((p.amounts()["Prune"].first, whys(&p)), (3_000_000, vec![Why::Paid, Why::Unknown]));
        assert_eq!([20_000, 20_001].map(|day| p.amounts()["Prune"].new_on(day, 0)), [Some(3_000_000), None], "le lendemain, son départ est dans la courbe");
    }
    #[test]
    fn un_don_a_un_nouveau_personnage_ne_devient_pas_une_perte_plus_tard() {
        let (mut p, dir) = purse();
        p.record("Kiwi-Bleu", 900_000, NOON - DAY).unwrap();
        p.record("Mangue", 150_010, NOON + 10).unwrap();
        p.record("Kiwi-Bleu", 750_000, NOON + 11).unwrap();
        for d in 1..=6 {
            for (name, kamas) in [("Kiwi-Bleu", 750_000 + d), ("Mangue", 150_010 + d)] {
                p.record(name, kamas, NOON + d as i64 * DAY).unwrap();
            }
            let now = NOON + d as i64 * DAY + 60;
            p = Purse::open(dir.path(), now, 0);
            let days = p.view(now, 0).days;
            assert!(days.iter().all(|day| (0..=2).contains(&day.gain)), "{d} jours après : {days:?}");
        }
    }
    #[test]
    fn des_changements_reunis_ne_sont_plus_un_mouvement() {
        let (mut p, dir) = purse();
        for (kamas, at) in [(6_000_000, NOON - DAY), (5_000_000, NOON), (1_000_000, NOON + 60)] {
            p.record("Kiwi-Bleu", kamas, at).unwrap();
        }
        let mut p = Purse::open(dir.path(), NOON + 60 * DAY, 0);
        assert_eq!(p.moves(0).len(), 2, "tout y est encore, même bien plus tard");
        p.record("Kiwi-Bleu", 1_000_500, NOON + 60 * DAY).unwrap();
        let p = Purse::open(dir.path(), NOON + 60 * DAY + 60, 0);
        assert_eq!(p.moves(0).iter().map(|m| m.change).collect::<Vec<_>>(), [500]);
        assert_eq!(p.hands["Kiwi-Bleu"].len(), 3);
    }
    #[test]
    fn l_horloge_qui_recule_garde_l_ordre() {
        let (mut p, dir) = purse();
        p.record("Kiwi-Bleu", 10, NOON + 3600).unwrap();
        p.record("Kiwi-Bleu", 20, NOON + 3700).unwrap();
        let mut p = Purse::open(dir.path(), NOON, 0);
        p.record("Kiwi-Bleu", 30, NOON).unwrap();
        p.record("Prune", 5, NOON + 1).unwrap();
        p.record("Prune", 6, NOON + 2).unwrap();
        assert_eq!(p.moves(0).iter().map(|m| (m.change, m.n - NOON)).collect::<Vec<_>>(), [(10, 3700), (10, 3701), (1, 3703)]);
        p.record("Kiwi-Bleu", 25, NOON + 5).unwrap();
        p.paid("Kiwi-Bleu", 5, NOON + 5).unwrap();
        assert_eq!(p.moves(NOON + 3704)[0].why, Why::Paid, "un achat se reconnaît encore");
    }
    #[test]
    fn un_fichier_d_avant_reste_lu() {
        let dir = tempfile::tempdir().unwrap();
        // Deux changements dans la même seconde.
        let lines: String = [100, 50, 70].map(|kamas| format!("\n{{\"name\":\"Prune\",\"at\":{NOON},\"kamas\":{kamas}}}")).concat();
        std::fs::write(dir.path().join("kamas.jsonl"), lines).unwrap();
        assert_eq!(Purse::open(dir.path(), NOON, 0).moves(NOON).iter().map(|m| (m.change, m.why)).collect::<Vec<_>>(), [(-50, Why::Old), (20, Why::Old)]);
    }
    /// Ce qu'une version d'avant lit dans le même fichier.
    #[test]
    fn une_ancienne_version_relit_le_bon_montant() {
        #[derive(Deserialize)]
        struct Before {
            kamas: u64,
        }
        let (mut p, dir) = purse();
        for kamas in [900_000, 800_000, 700_000] {
            p.record("Prune", kamas, NOON).unwrap();
        }
        p.paid("Prune", 100_000, NOON).unwrap();
        p.paid("Prune", 100_000, NOON).unwrap();
        let text = std::fs::read_to_string(dir.path().join("kamas.jsonl")).unwrap();
        let all: Vec<u64> = text.lines().filter_map(|l| serde_json::from_str::<Before>(l).ok()).map(|p| p.kamas).collect();
        assert_eq!(all, [900_000, 800_000, 700_000]);
        assert_eq!(whys(&Purse::open(dir.path(), NOON, 0)), [Why::Paid; 2]);
    }
    #[test]
    fn deux_cents_taxes_d_un_coup() {
        let (mut p, _d) = purse();
        p.record("Kiwi-Bleu", 900_000_000, NOON).unwrap();
        for i in 1..=5 {
            p.record("Kiwi-Bleu", 800_000_000 - i * 7, NOON + 1).unwrap();
        }
        let clock = std::time::Instant::now();
        for i in 0..200 {
            p.paid("Kiwi-Bleu", 1000 + i * 13, NOON + 1).unwrap();
        }
        let total: u64 = (0..200).map(|i| 1000 + i * 13).sum();
        p.record("Kiwi-Bleu", 799_999_965 - total, NOON + 2).unwrap();
        assert_eq!(whys(&p).last(), Some(&Why::Paid));
        assert!(clock.elapsed().as_millis() < 700, "l'écoute attend pendant ce temps : {:?}", clock.elapsed());
    }
    #[test]
    fn des_nombres_impossibles_sont_laisses() {
        let (mut p, dir) = purse();
        p.record("Prune", 5, NOON).unwrap();
        assert!(!p.record("Prune", u64::MAX, NOON + 1).unwrap());
        p.paid("Prune", u64::MAX, NOON + 1).unwrap();
        let path = dir.path().join("kamas.jsonl");
        let text = std::fs::read_to_string(&path).unwrap();
        let bad = [("kamas", "18446744073709551615"), ("at", "-9223372036854775808"), ("n", "9223372036854775807")].map(|(key, value)| {
            let fine = [("kamas", "7"), ("at", "1"), ("n", "1")].map(|(k, v)| format!("\"{k}\":{}", if k == key { value } else { v }));
            format!("\n{{\"name\":\"Prune\",{}}}", fine.join(","))
        });
        std::fs::write(&path, text + &bad.concat()).unwrap();
        let mut p = Purse::open(dir.path(), NOON + 5, 0);
        p.record("Prune", 9, NOON + 5).unwrap();
        assert_eq!((p.view(NOON + 5, 0).hands[0].today, p.moves(0).len()), (4, 1));
    }
    #[test]
    fn ce_qui_a_bouge_sans_etre_suivi_n_est_pas_gagne_pendant_la_session() {
        let (mut p, _d) = purse();
        p.record("Kiwi-Bleu", 1000, NOON - DAY).unwrap();
        p.record("Prune", 700, NOON - DAY).unwrap();
        p.pause();
        // Départ avant le premier montant du jour.
        let start = NOON;
        p.record("Kiwi-Bleu", 90_000, NOON + 5).unwrap();
        p.record("Kiwi-Bleu", 90_400, NOON + 50).unwrap();
        p.record("Prune", 700, NOON + 6).unwrap();
        p.record("Prune", 710, NOON + 7).unwrap();
        p.record("Mangue", 40, NOON + 60).unwrap();
        p.record("Mangue", 45, NOON + 61).unwrap();
        assert_eq!(p.since(start).gains, [("Kiwi-Bleu".to_string(), 400), ("Mangue".into(), 5), ("Prune".into(), 10)]);
        // Une coupure pendant la session ne fait rien perdre.
        p.pause();
        p.record("Kiwi-Bleu", 91_000, NOON + 500).unwrap();
        assert_eq!(p.since(start).gains[0].1, 1000);
    }
    #[test]
    fn un_montant_vu_en_passant_ne_suit_pas_le_personnage() {
        let (mut p, _d) = purse();
        assert!(p.held("Kiwi-Bleu", 1000, NOON).unwrap());
        let v = p.view(NOON, 0);
        assert_eq!((v.hands[0].kamas, v.heard.len()), (1000, 0));
        assert!(p.record("Kiwi-Bleu", 1000, NOON + 5).unwrap(), "suivi à partir de maintenant");
        assert_eq!(p.view(NOON + 5, 0).heard.len(), 1);
        p.record("Kiwi-Bleu", 1200, NOON + 9).unwrap();
        assert_eq!(p.since(NOON + 1).gains, [("Kiwi-Bleu".to_string(), 200)]);
    }
    #[test]
    fn par_personnage_et_par_jour_a_l_heure_du_joueur() {
        let (mut p, _d) = purse();
        let shift = 3600;
        // 23 h 30 à l'heure universelle : déjà le lendemain pour le joueur.
        let late = NOON - DAY / 2 - 1800;
        p.record("Kiwi-Bleu", 100, late - DAY).unwrap();
        p.record("Kiwi-Bleu", 150, late - 3600).unwrap();
        p.record("Kiwi-Bleu", 180, late).unwrap();
        p.record("Prune", 1000, NOON - 5).unwrap();
        p.record("Prune", 900, NOON).unwrap();
        let v = p.view(NOON, shift);
        assert_eq!(v.hands, [Hand { name: "Prune".into(), kamas: 900, today: -100, at: NOON }, Hand { name: "Kiwi-Bleu".into(), kamas: 180, today: 30, at: late }]);
        assert_eq!(v.days.iter().map(|d| d.gain).collect::<Vec<_>>(), [-70, 50]);
        assert_eq!(v.heard.len(), 2);
        // Le lendemain, sans jouer.
        let v = p.view(NOON + DAY, shift);
        assert_eq!((v.hands[0].today, v.days.len()), (0, 2));
    }
    #[test]
    fn les_vieux_jours_sont_resumes_et_un_fichier_abime_reste_lisible() {
        let (mut p, dir) = purse();
        for i in 0..50 {
            p.record("Kiwi-Bleu", 1000 + i, NOON + i as i64).unwrap();
        }
        let path = dir.path().join("kamas.jsonl");
        std::fs::write(&path, std::fs::read_to_string(&path).unwrap() + "\n{\"name\":\"Kiw").unwrap();
        let mut again = Purse::open(dir.path(), NOON + 60, 0);
        again.record("Kiwi-Bleu", 5, NOON + 61).unwrap();
        assert_eq!(Purse::open(dir.path(), NOON + 62, 0).hands["Kiwi-Bleu"].len(), 51);
        again.record("Kiwi-Bleu", 6, NOON + 9 * DAY).unwrap();
        let later = Purse::open(dir.path(), NOON + 10 * DAY, 0);
        assert_eq!(later.hands["Kiwi-Bleu"].iter().map(|p| p.kamas).collect::<Vec<_>>(), [5, 6]);
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 2);
    }
    #[test]
    fn un_personnage_pas_vu_depuis_longtemps_garde_ses_kamas() {
        let (mut p, dir) = purse();
        p.record("Prune", 700, NOON - 10 * DAY).unwrap();
        p.record("Prune", 900, NOON).unwrap();
        p.record("Kiwi-Bleu", 50, NOON).unwrap();
        // Kiwi-Bleu rejoue, sans rien gagner : son montant est revu, et ce n'est pas un changement.
        let later = NOON + 60 * DAY;
        let mut p = Purse::open(dir.path(), later, 0);
        p.record("Kiwi-Bleu", 50, later).unwrap();
        p.record("Kiwi-Bleu", 50, later + 60).unwrap();
        assert!(p.moves(NOON + 1).is_empty());
        let now = NOON + 100 * DAY;
        let mut p = Purse::open(dir.path(), now, 0);
        let v = p.view(now, 0);
        assert_eq!(v.hands, [Hand { name: "Kiwi-Bleu".into(), kamas: 50, today: 0, at: later }]);
        assert_eq!(v.asleep, [Hand { name: "Prune".into(), kamas: 900, today: 0, at: NOON }]);
        assert_eq!(p.amounts().values().map(|h| h.last).collect::<Vec<_>>(), [50, 900]);
        assert_eq!(p.hands["Prune"].len(), 1, "le reste est oublié comme avant");
        // De retour, son dernier montant sert de départ.
        p.record("Prune", 1000, now).unwrap();
        assert_eq!((p.view(now, 0).hands[0].today, p.view(now, 0).asleep.len()), (100, 0));
        p.forget("Prune").unwrap();
        let p = Purse::open(dir.path(), now, 0);
        assert_eq!(p.hands.keys().collect::<Vec<_>>(), ["Kiwi-Bleu"]);
    }
    #[test]
    fn ventes_de_la_session() {
        let dir = tempfile::tempdir().unwrap();
        let mut book = Trades::open(dir.path()).0;
        for (id, at) in [(1, 10), (2, 20), (3, 30)] {
            book.apply(TradeChange::List { item: 7, quantity: 1, price: 100 * u64::from(id) }, 0, 1).unwrap();
            book.apply(TradeChange::Sold(id), 0, at).unwrap();
        }
        assert_eq!(sold_between(book.all(), 15, 30), 500);
    }
}
