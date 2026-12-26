//! Kamas de chaque personnage au fil du temps, d'après le jeu.

use crate::trades::{State, Trade};
use crate::vault::{given, Move, BIG, LINK};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

const DAY: i64 = 86_400;
/// Au-delà, seul le dernier montant de chaque jour est gardé.
const DETAILED: i64 = 3 * DAY;
/// Au-delà, il ne reste que le dernier montant d'un personnage, mis à part.
const KEPT: i64 = 90 * DAY;
const DAYS_SHOWN: i64 = 7;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Point {
    name: String,
    at: i64,
    kamas: u64,
    /// Rien n'était suivi juste avant : la différence avec le montant précédent n'est pas datée.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    cut: bool,
}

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
    /// Achats récents : personnage, prix, heure.
    paid: Vec<(String, u64, i64)>,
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

fn swapped(swaps: &[Move], name: &str, after: i64, to: i64) -> i64 {
    swaps.iter().filter(|m| m.name == name && m.at > after && m.at <= to).map(|m| m.change).sum()
}

impl Purse {
    /// `shift` : avance de l'heure du joueur sur l'heure universelle, en secondes.
    pub fn open(dir: &Path, now: i64, shift: i64) -> Self {
        let path = dir.join("kamas.jsonl");
        let text = crate::files::read(&path).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let mut hands: BTreeMap<String, Vec<Point>> = BTreeMap::new();
        let mut read = 0;
        for point in text.lines().filter_map(|l| serde_json::from_str::<Point>(l).ok()) {
            read += 1;
            hands.entry(point.name.clone()).or_default().push(point);
        }
        let day = |p: &Point| (p.at + shift).div_euclid(DAY);
        for points in hands.values_mut() {
            points.sort_by_key(|p| p.at);
            let last_of_day: Vec<bool> = (0..points.len()).map(|i| points.get(i + 1).is_none_or(|next| day(next) != day(&points[i]))).collect();
            let mut last_of_day = last_of_day.into_iter();
            let mut left = points.len();
            points.retain(|p| {
                left -= 1;
                let last = last_of_day.next() == Some(true);
                left == 0 || now - p.at < DETAILED || last && now - p.at < KEPT
            });
        }
        let purse = Self { path, hands, heard: BTreeSet::new(), seen: BTreeSet::new(), paid: Vec::new() };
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
        if name.is_empty() {
            return Ok(false);
        }
        let cut = self.seen.insert(name.to_string());
        let points = self.hands.entry(name.to_string()).or_default();
        // Le même montant est noté une fois par jour, pour savoir de quand il date.
        if points.last().is_some_and(|p| p.kamas == kamas && at - p.at < DAY) {
            return Ok(cut);
        }
        // L'horloge du PC a pu reculer.
        let at = points.last().map_or(at, |p| at.max(p.at));
        let point = Point { name: name.to_string(), at, kamas, cut };
        let line = serde_json::to_string(&point).map_err(|e| e.to_string())?;
        points.push(point);
        // Le retour à la ligne vient d'abord : une écriture interrompue ne gâche pas la suivante.
        let written = OpenOptions::new().create(true).append(true).open(&self.path).and_then(|mut f| f.write_all(format!("\n{line}").as_bytes()));
        written.map(|()| true).map_err(|e| format!("Kamas non enregistrés : {e}"))
    }

    /// Achat en HDV : ces kamas-là ne sont pas allés en banque.
    pub fn paid(&mut self, name: &str, price: u64, at: i64) {
        self.paid.retain(|(.., then)| (at - then).abs() < 3600);
        self.paid.push((name.to_string(), price, at));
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
        let swaps = self.swaps(start);
        for (name, points) in &self.hands {
            let next = &points[points.partition_point(|p| p.at <= start)..];
            let base = match (value(points, start), next.first()) {
                (_, Some(first)) if first.cut => first,
                (Some(before), _) => before,
                (None, Some(first)) => first,
                (None, None) => continue,
            };
            let last = &points[points.len() - 1];
            let gain = gap(last.kamas, base.kamas) - swapped(&swaps, name, base.at.max(start), i64::MAX);
            run.after += last.kamas;
            run.before += last.kamas.saturating_add_signed(-gain);
            run.gains.push((name.clone(), gain));
        }
        run
    }

    /// Chaque changement depuis un instant.
    pub fn moves(&self, since: i64) -> Vec<Move> {
        let paid = |name: &str, change: i64, at: i64| self.paid.iter().any(|(who, price, then)| who == name && *price as i64 == -change && (at - then).abs() <= LINK);
        let make = |p: &Point, change: i64| Move { name: p.name.clone(), at: p.at, change, cut: p.cut, paid: paid(&p.name, change, p.at) };
        let pairs = self.hands.values().flat_map(|points| points.windows(2));
        let pairs = pairs.filter(|p| p[1].at >= since && p[1].kamas != p[0].kamas).map(|p| make(&p[1], gap(p[1].kamas, p[0].kamas)));
        let firsts = self.hands.values().map(|points| &points[0]).filter(|p| p.at >= since);
        pairs.chain(firsts.filter_map(|p| self.gift(p).map(|gift| make(p, gift as i64)))).collect()
    }

    /// Ce qu'un personnage venait de recevoir d'un autre quand son tout premier montant a été vu.
    fn gift(&self, first: &Point) -> Option<u64> {
        let others = self.hands.iter().filter(|(name, _)| **name != first.name).flat_map(|(_, points)| points.windows(2));
        let near = others.filter(|p| first.cut && (p[1].at - first.at).abs() <= LINK);
        near.filter_map(|p| p[0].kamas.checked_sub(p[1].kamas)).filter(|n| (BIG..=first.kamas).contains(n)).max()
    }

    /// Kamas passés d'un personnage à l'autre du joueur depuis un instant : rien n'est gagné ni perdu.
    fn swaps(&self, since: i64) -> Vec<Move> {
        let moves = self.moves(since - LINK);
        let swap = given(&moves);
        moves.into_iter().zip(swap).filter(|(_, swap)| *swap).map(|(m, _)| m).collect()
    }

    /// Dernier montant connu de chaque personnage, même ancien : le perdre ferait baisser la fortune sans raison.
    pub fn amounts(&self) -> BTreeMap<String, Held> {
        let held = |points: &[Point]| Held { first: points[0].kamas - self.gift(&points[0]).unwrap_or(0), last: points[points.len() - 1].kamas };
        self.hands.iter().map(|(name, points)| (name.clone(), held(points))).collect()
    }

    pub fn view(&self, now: i64, shift: i64) -> View {
        let midnight = now - (now + shift).rem_euclid(DAY);
        let swaps = self.swaps(midnight - DAYS_SHOWN * DAY);
        // Le premier montant connu sert de départ : ce qui venait d'arriver y est déjà.
        let gain = |name: &str, points: &[Point], from: i64, to: i64| gain(points, from, to) - swapped(&swaps, name, from.max(points[0].at), to);
        let hand = |(name, points): (&String, &Vec<Point>)| {
            let last = &points[points.len() - 1];
            Hand { name: name.clone(), kamas: last.kamas, today: gain(name, points, midnight - 1, now), at: last.at }
        };
        let day = |back: i64| {
            let (from, to) = (midnight - back * DAY - 1, midnight - back * DAY + DAY - 1);
            let moved = self.hands.values().any(|points| points.iter().any(|p| p.at > from && p.at <= to));
            moved.then(|| Day { at: from + 1 + DAY / 2, gain: self.hands.iter().map(|(name, points)| gain(name, points, from, to)).sum() })
        };
        let mut hands: Vec<Hand> = self.hands.iter().map(hand).collect();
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
        assert_eq!(p.moves(start), [("Kiwi-Bleu", 21, 250), ("Prune", 20, -200)].map(|(name, at, change)| Move { name: name.into(), at: NOON + at, change, ..Move::default() }));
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
        assert_eq!(p.amounts()["Mangue"], Held { first: 10, last: 150_010 });
        assert!(given(&p.moves(start)).iter().filter(|g| **g).count() == 4, "rien n'est parti en banque");
    }
    #[test]
    fn un_achat_se_reconnait_a_son_prix() {
        let (mut p, _d) = purse();
        p.record("Kiwi-Bleu", 900_000, NOON).unwrap();
        p.record("Kiwi-Bleu", 700_000, NOON + 10).unwrap();
        p.paid("Kiwi-Bleu", 200_000, NOON + 11);
        p.record("Kiwi-Bleu", 500_000, NOON + 200).unwrap();
        assert_eq!(p.moves(NOON).iter().map(|m| m.paid).collect::<Vec<_>>(), [true, false]);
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
        let later = Purse::open(dir.path(), NOON + 10 * DAY, 0);
        assert_eq!(later.hands["Kiwi-Bleu"].iter().map(|p| p.kamas).collect::<Vec<_>>(), [5]);
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 1);
    }
    #[test]
    fn un_personnage_pas_vu_depuis_longtemps_garde_ses_kamas() {
        let (mut p, dir) = purse();
        p.record("Prune", 700, NOON - DAY).unwrap();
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
