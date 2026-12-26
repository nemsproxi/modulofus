//! Fenêtres masquées : quand leur page peut rendre sa mémoire, et quand elle la reprend.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Masquée depuis quand, et si sa page est au repos.
type Nap = (Instant, bool);

#[derive(Debug, Default)]
pub struct Naps(BTreeMap<String, Nap>);

impl Naps {
    pub const fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// Cette fenêtre se voit, ou non. Rend vrai s'il faut mettre sa page au repos, faux s'il faut la réveiller. `after` : fermée
    /// puis rouverte aussitôt, elle ne doit rien avoir à reprendre.
    pub fn see(&mut self, name: &str, hidden: bool, after: Duration, now: Instant) -> Option<bool> {
        if !hidden {
            return self.wake(name).then_some(false);
        }
        let (since, resting) = self.0.entry(name.into()).or_insert((now, false));
        let tired = !*resting && now.saturating_duration_since(*since) >= after;
        *resting |= tired;
        tired.then_some(true)
    }

    /// Elle va se montrer. Vrai si sa page était au repos.
    pub fn wake(&mut self, name: &str) -> bool {
        self.0.remove(name).is_some_and(|(_, resting)| resting)
    }

    pub fn resting(&self, name: &str) -> bool {
        self.0.get(name).is_some_and(|(_, resting)| *resting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AFTER: Duration = Duration::from_secs(8);

    #[test]
    fn au_repos_une_seule_fois_puis_reveillee_avant_de_se_montrer() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut naps = Naps::default();
        assert_eq!(naps.see("craft", false, AFTER, at(0)), None);
        assert_eq!(naps.see("craft", true, AFTER, at(2)), None, "masquée à l'instant");
        assert_eq!(naps.see("craft", true, AFTER, at(8)), None);
        assert_eq!(naps.see("craft", true, AFTER, at(10)), Some(true));
        assert!(naps.resting("craft") && !naps.resting("notes"));
        assert_eq!(naps.see("craft", true, AFTER, at(60)), None, "demandé une seule fois");
        assert!(naps.wake("craft") && !naps.resting("craft"));
        assert!(!naps.wake("craft"), "déjà réveillée");
        // Regardée juste avant d'apparaître à l'écran : le compte repart de zéro.
        assert_eq!(naps.see("craft", true, AFTER, at(61)), None);
        assert_eq!(naps.see("craft", false, AFTER, at(63)), None);
    }
    #[test]
    fn montree_autrement_elle_se_reveille_quand_meme() {
        let start = Instant::now();
        let mut naps = Naps::default();
        naps.see("craft", true, AFTER, start);
        naps.see("craft", true, AFTER, start + AFTER);
        assert_eq!(naps.see("craft", false, AFTER, start + AFTER * 2), Some(false));
        assert!(!naps.wake("craft"), "fermée et rouverte vite, elle n'a rien à reprendre");
        naps.see("craft", true, AFTER, start + AFTER * 3);
        assert!(!naps.wake("craft"));
    }
}
