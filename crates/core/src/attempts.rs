//! Journal de la copie des prix : ce qui s'est passé à chaque clic dans l'onglet Vente, pour comprendre ce qui rate.
//! Gardé en mémoire seulement. Il ne contient ni personnage, ni kamas, ni stock.

use crate::sell::{Advice, Chosen};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const KEPT: usize = 100;
/// Deux clics aussi proches n'en font qu'un.
const DOUBLE: Duration = Duration::from_millis(300);
/// Les offres qui suivent un clic sont celles de ce clic.
const TOGETHER: Duration = Duration::from_secs(2);
/// Un clic suivi d'aucune offre n'était pas dans l'HDV.
const ELSEWHERE: Duration = Duration::from_secs(1);
/// Un texte lu de travers n'a pas besoin d'être entier.
const LONGEST: usize = 60;

/// Ce qui a demandé un prix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Click,
    Offers,
    /// L'écran a changé tout seul.
    Screen,
}

/// D'où viennent les prix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    Net,
    Table,
}

/// Étape atteinte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Pas eu le temps d'aller plus loin.
    Early,
    NoTab,
    Name,
    Quantity,
    NoOffers,
    Table,
    TooLow,
    Unchecked,
    NoSeller,
    Clipboard,
    Window,
    Copied,
}

impl Stop {
    /// Ce qu'un conseil veut dire une fois le prix copié, ou pas.
    pub fn of(advice: Option<&Advice>) -> Self {
        match advice {
            None => Self::Quantity,
            Some(Advice::Unread) => Self::Table,
            Some(Advice::NoOffer) => Self::NoSeller,
            Some(Advice::TooLow(_)) => Self::TooLow,
            Some(Advice::Unchecked(_)) => Self::Unchecked,
            Some(Advice::Put(_) | Advice::Low(_) | Advice::High(_) | Advice::Blind(_) | Advice::Alone(_)) => Self::Copied,
        }
    }
    /// L'onglet n'était pas là, ou le joueur est passé à autre chose : la lecture n'y est pour rien.
    fn aside(self) -> bool {
        matches!(self, Self::Early | Self::NoTab | Self::Window)
    }
    fn text(self) -> &'static str {
        match self {
            Self::Early => "interrompu",
            Self::NoTab => "onglet Vente pas trouvé",
            Self::Name => "nom pas reconnu",
            Self::Quantity => "quantité pas sûre",
            Self::NoOffers => "offres pas reçues",
            Self::Table => "tableau pas lu",
            Self::TooLow => "refusé, prix trop bas",
            Self::Unchecked => "montré sans copier, prix moyen inconnu",
            Self::NoSeller => "refusé, personne n'en vend",
            Self::Clipboard => "presse-papiers occupé",
            Self::Window => "fenêtre changée",
            Self::Copied => "copié",
        }
    }
}

/// Dernière lecture de l'écran.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Glimpse {
    pub window: (usize, usize),
    /// Hauteur des capitales du jeu, en points.
    pub letter: Option<f32>,
    /// Objet reconnu, sinon le texte lu.
    pub name: String,
    pub known: bool,
    pub lot: Option<u32>,
    /// De l'encre reste à droite du nombre lu.
    pub cut: bool,
    pub drawn: Option<u32>,
}

/// Tableau affiché : lignes lues, lignes dessinées, et si les dix chiffres sont connus à leur dessin.
type Rows = (usize, Option<usize>, bool);

struct Attempt {
    cause: Cause,
    ms: u128,
    path: Option<Path>,
    stop: Stop,
    table: Option<Rows>,
    seen: Glimpse,
    /// Fois de suite où l'onglet n'a pas été trouvé.
    times: usize,
}

struct Open {
    cause: Cause,
    at: Instant,
    stop: Stop,
    table: Option<Rows>,
}

#[derive(Default)]
pub struct Attempts {
    open: Option<Open>,
    seen: Glimpse,
    /// La plus récente d'abord.
    past: VecDeque<Attempt>,
}

impl Attempts {
    pub fn begin(&mut self, cause: Cause, now: Instant) {
        if let Some(open) = &self.open {
            let age = now.saturating_duration_since(open.at);
            if cause == Cause::Screen || cause == Cause::Offers && age < TOGETHER {
                return;
            }
            if age >= DOUBLE {
                self.close(now);
            }
        }
        self.open = Some(Open { cause, at: now, stop: Stop::Early, table: None });
    }

    pub fn look(&mut self, seen: Glimpse) {
        self.seen = seen;
    }
    /// Ce que cette lecture a donné, en attendant la suite.
    pub fn sight(&mut self, sight: Option<&Chosen>) {
        self.reach(match sight {
            Some(Chosen { lot: Some(_), .. }) => Stop::Early,
            Some(_) => Stop::Quantity,
            None if self.seen.letter.is_some() => Stop::Name,
            None => Stop::NoTab,
        });
    }
    /// Où en est l'essai en cours.
    pub fn reach(&mut self, stop: Stop) {
        if let Some(open) = &mut self.open {
            open.stop = stop;
        }
    }

    pub fn table(&mut self, rows: Rows) {
        if let Some(open) = &mut self.open {
            open.table = Some(rows);
        }
    }

    pub fn end(&mut self, stop: Stop, path: Option<Path>, now: Instant) {
        let Some(open) = self.open.take() else { return };
        if let Some(last) = self.past.front_mut().filter(|l| stop == Stop::NoTab && (l.stop, l.cause) == (stop, open.cause)) {
            last.times += 1;
            return;
        }
        self.past.push_front(Attempt { cause: open.cause, ms: now.saturating_duration_since(open.at).as_millis(), path, stop, table: open.table, seen: self.seen.clone(), times: 1 });
        self.past.truncate(KEPT);
    }
    /// L'essai en cours s'arrête là où il en est.
    pub fn close(&mut self, now: Instant) {
        if let Some(stop) = self.open.as_ref().map(|o| o.stop) {
            self.end(stop, None, now);
        }
    }
    /// Le joueur a quitté cette fenêtre du jeu.
    pub fn away(&mut self, now: Instant) {
        if let Some(open) = self.open.as_mut().filter(|o| o.stop == Stop::Early) {
            open.stop = Stop::Window;
        }
        self.close(now);
    }
    /// L'onglet n'est plus cherché.
    pub fn lost(&mut self, now: Instant) {
        match &self.open {
            Some(open) if now.saturating_duration_since(open.at) < ELSEWHERE => {}
            Some(Open { cause: Cause::Click, stop: Stop::Early, .. }) => self.open = None,
            _ => self.close(now),
        }
    }

    pub fn summary(&self) -> String {
        if self.past.is_empty() {
            return "copie : aucun clic dans l'onglet Vente".into();
        }
        let count = |stops: &[Stop]| self.past.iter().filter(|a| stops.contains(&a.stop)).map(|a| a.times).sum::<usize>();
        let done: Vec<u128> = self.past.iter().filter(|a| a.stop == Stop::Copied).map(|a| a.ms).collect();
        let total = self.past.iter().filter(|a| !a.stop.aside()).count();
        let mut parts = vec![format!("{} réussie{} sur {total}", done.len(), if done.len() > 1 { "s" } else { "" })];
        if !done.is_empty() {
            parts.push(format!("{} ms en moyenne", done.iter().sum::<u128>() / done.len() as u128));
        }
        let kinds: [(&[Stop], &str, &str); 9] = [
            (&[Stop::Name], "nom pas reconnu", "noms pas reconnus"),
            (&[Stop::Quantity], "quantité", "quantités"),
            (&[Stop::NoOffers], "sans offres reçues", "sans offres reçues"),
            (&[Stop::Table], "tableau pas lu", "tableaux pas lus"),
            (&[Stop::TooLow, Stop::NoSeller], "prix refusé", "prix refusés"),
            (&[Stop::Clipboard], "presse-papiers occupé", "presse-papiers occupés"),
            (&[Stop::NoTab], "onglet pas trouvé", "onglets pas trouvés"),
            (&[Stop::Early], "interrompue", "interrompues"),
            (&[Stop::Window], "fenêtre changée", "fenêtres changées"),
        ];
        parts.extend(kinds.iter().map(|(stops, one, many)| (count(stops), one, many)).filter(|(n, ..)| *n > 0).map(|(n, one, many)| format!("{n} {}", if n > 1 { many } else { one })));
        format!("copie : {}", parts.join(", "))
    }

    /// Une ligne par essai, le plus récent d'abord.
    pub fn lines(&self) -> String {
        self.past.iter().map(|a| a.line() + "\n").collect()
    }
}

impl Attempt {
    fn line(&self) -> String {
        let cause = match self.cause {
            Cause::Click => "clic",
            Cause::Offers => "offres",
            Cause::Screen => "écran",
        };
        let window = format!("{}x{}", self.seen.window.0, self.seen.window.1);
        if self.stop == Stop::NoTab {
            let times = if self.times > 1 { format!(", {} fois", self.times) } else { String::new() };
            return format!("{} ms | {cause} | {}{times} | {window}", self.ms, self.stop.text());
        }
        let path = match self.path {
            Some(Path::Net) => "réseau",
            Some(Path::Table) => "tableau",
            None => "aucun prix",
        };
        // Une lecture peut contenir n'importe quoi : la ligne, elle, reste une ligne.
        let name: String = self.seen.name.chars().map(|c| if c.is_control() || c == '|' { ' ' } else { c }).take(LONGEST).collect();
        let name = match (self.seen.known, name.trim()) {
            (true, name) => name.to_string(),
            (false, "") => "rien de lu".into(),
            (false, name) => format!("lu « {name} »"),
        };
        let size = |lot: Option<u32>| lot.map_or("?".into(), |l| l.to_string());
        let stop = if self.stop == Stop::Name && self.seen.known { "nom lu une seule fois" } else { self.stop.text() };
        let letter = self.seen.letter.map_or("?".into(), |h| format!("{h:.1}"));
        let table = self.table.map_or(String::new(), |(read, drawn, known)| {
            format!(" | tableau {read} sur {}, chiffres {}", drawn.map_or("?".into(), |n| n.to_string()), if known { "connus" } else { "à apprendre" })
        });
        format!("{} ms | {cause} | {path} | {name} | lue {}{}, dessinée {} | {stop} | {window}, lettre {letter}{table}", self.ms, size(self.seen.lot), if self.seen.cut { " coupée" } else { "" }, size(self.seen.drawn))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    fn seen(name: &str, known: bool, lot: Option<u32>) -> Glimpse {
        Glimpse { window: (1920, 1080), letter: Some(9.12), name: name.into(), known, lot, cut: false, drawn: lot }
    }
    /// Un clic qui finit ainsi après `ms`.
    fn play(a: &mut Attempts, at: Instant, ms: u32, stop: Stop) {
        a.begin(Cause::Click, at);
        a.end(stop, Some(Path::Net), at + ms * MS);
    }

    #[test]
    fn une_ligne_par_clic_et_un_resume() {
        let (mut a, now) = (Attempts::default(), Instant::now());
        assert_eq!((a.summary().as_str(), a.lines().as_str()), ("copie : aucun clic dans l'onglet Vente", ""));
        a.look(seen("Laine de Bouftou", true, Some(10)));
        play(&mut a, now, 300, Stop::Copied);
        assert_eq!(a.summary(), "copie : 1 réussie sur 1, 300 ms en moyenne");
        play(&mut a, now, 461, Stop::Copied);
        a.look(Glimpse { cut: true, drawn: None, ..seen("Fer", true, Some(1)) });
        play(&mut a, now, 900, Stop::Quantity);
        for text in ["Chcvcux", "Ch|cv\ncux", ""] {
            a.look(seen(text, false, None));
            play(&mut a, now, 1300, Stop::Name);
        }
        a.look(seen("Fer", true, Some(1)));
        play(&mut a, now, 700, Stop::Name);
        play(&mut a, now, 200, Stop::TooLow);
        play(&mut a, now, 200, Stop::NoSeller);
        assert_eq!(a.summary(), "copie : 2 réussies sur 9, 380 ms en moyenne, 4 noms pas reconnus, 1 quantité, 2 prix refusés");
        let text = a.lines();
        let lines: Vec<&str> = text.lines().rev().collect();
        assert_eq!(lines[0], "300 ms | clic | réseau | Laine de Bouftou | lue 10, dessinée 10 | copié | 1920x1080, lettre 9.1");
        assert!(lines[2].contains("| Fer | lue 1 coupée, dessinée ? | quantité pas sûre |"), "{}", lines[2]);
        assert!(lines[3].contains("| lu « Chcvcux » | lue ?, dessinée ? | nom pas reconnu |"), "{}", lines[3]);
        assert!(lines[4].contains("« Ch cv cux »"), "{}", lines[4]);
        assert!(lines[5].contains("| rien de lu |"), "{}", lines[5]);
        assert!(lines[6].contains("| Fer | lue 1, dessinée 1 | nom lu une seule fois |"), "{}", lines[6]);
        assert_eq!(lines.len(), 9);
    }

    #[test]
    fn le_tableau_affiche_dit_ce_qui_en_est_lu() {
        let (mut a, now) = (Attempts::default(), Instant::now());
        a.look(seen("Fer", true, Some(1)));
        a.begin(Cause::Click, now);
        a.table((3, Some(4), false));
        a.end(Stop::Table, Some(Path::Table), now + 2500 * MS);
        assert!(a.lines().ends_with(", lettre 9.1 | tableau 3 sur 4, chiffres à apprendre\n"), "{}", a.lines());
        play(&mut a, now, 300, Stop::Copied);
        assert!(!a.lines().starts_with("300 ms | clic | réseau | Fer | lue 1, dessinée 1 | copié | 1920x1080, lettre 9.1 |"), "celui d'avant ne revient pas");
    }

    #[test]
    fn cent_lignes_au_plus() {
        let (mut a, now) = (Attempts::default(), Instant::now());
        (0..150).for_each(|ms| play(&mut a, now, ms, Stop::Copied));
        assert_eq!(a.lines().lines().count(), 100);
        assert!(a.lines().starts_with("149 ms"));
    }

    #[test]
    fn le_clic_et_ses_offres_ne_font_qu_un() {
        let (mut a, now) = (Attempts::default(), Instant::now());
        a.begin(Cause::Click, now);
        a.begin(Cause::Offers, now + 200 * MS);
        a.begin(Cause::Screen, now + 250 * MS);
        a.end(Stop::Copied, Some(Path::Net), now + 400 * MS);
        // Déjà fini : un prix redonné tout seul ne compte pas.
        a.end(Stop::Copied, Some(Path::Net), now + 500 * MS);
        assert_eq!(a.lines().lines().count(), 1);
        assert!(a.lines().starts_with("400 ms | clic"));
        // Un double clic non plus ; un clic trop rapide garde l'étape atteinte par le précédent.
        a.begin(Cause::Click, now);
        a.begin(Cause::Click, now + 200 * MS);
        a.reach(Stop::NoOffers);
        a.begin(Cause::Click, now + 700 * MS);
        assert!(a.lines().starts_with("500 ms | clic | aucun prix"), "{}", a.lines());
        assert!(a.summary().ends_with("1 réussie sur 2, 400 ms en moyenne, 1 sans offres reçues"), "{}", a.summary());
    }

    #[test]
    fn ce_qui_n_est_pas_dans_l_onglet_ne_compte_pas() {
        let (mut a, now) = (Attempts::default(), Instant::now());
        // Le jeu est écouté : un clic sans offres était ailleurs.
        a.begin(Cause::Click, now);
        a.lost(now + 500 * MS);
        a.begin(Cause::Offers, now + 600 * MS);
        a.end(Stop::Copied, None, now + 700 * MS);
        assert!(a.lines().starts_with("700 ms | clic"), "les offres ont pu tarder : {}", a.lines());
        a.begin(Cause::Click, now);
        a.lost(now + 1500 * MS);
        a.close(now + 1600 * MS);
        assert_eq!(a.lines().lines().count(), 1);
        // Sinon l'onglet est cherché après chaque clic : une seule ligne, qui compte les fois.
        for _ in 0..3 {
            a.begin(Cause::Click, now);
            a.reach(Stop::NoTab);
            a.lost(now + 3000 * MS);
        }
        assert!(a.lines().starts_with("3000 ms | clic | onglet Vente pas trouvé, 3 fois | "), "{}", a.lines());
        a.begin(Cause::Click, now);
        a.away(now + 50 * MS);
        a.begin(Cause::Click, now);
        a.reach(Stop::Name);
        a.away(now + 50 * MS);
        assert_eq!(a.summary(), "copie : 1 réussie sur 2, 700 ms en moyenne, 1 nom pas reconnu, 3 onglets pas trouvés, 1 fenêtre changée");
    }

    #[test]
    fn un_prix_n_est_jamais_ecrit() {
        let stop = |a: Advice| Stop::of(Some(&a));
        assert_eq!([stop(Advice::Put(5)), stop(Advice::Low(5)), stop(Advice::High(5)), stop(Advice::Blind(5)), stop(Advice::Alone(5))], [Stop::Copied; 5]);
        assert_eq!([stop(Advice::TooLow(5)), stop(Advice::NoOffer), stop(Advice::Unread), Stop::of(None)], [Stop::TooLow, Stop::NoSeller, Stop::Table, Stop::Quantity]);
    }
}
