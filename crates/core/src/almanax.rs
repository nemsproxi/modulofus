//! Bonus de l'Almanax utiles à un métier, lus dans la phrase que le jeu en donne.

use crate::catalog::fold;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// Plus loin, attendre n'a pas de sens.
const AHEAD: usize = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// XP du métier en plus.
    Xp,
    /// Ingrédients économisés, en moyenne.
    Saves,
    /// Objets fabriqués en plus, en moyenne.
    More,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Perk {
    pub kind: Kind,
    pub percent: u64,
    /// Jour du bonus, « 2027-02-02 », et dans combien de jours. Zéro : aujourd'hui.
    pub day: String,
    pub ahead: usize,
}

#[derive(Deserialize)]
struct Raw {
    days: Vec<(String, u32, String, u32, String, String, u64)>,
}

/// Jour et bonus, dans l'ordre.
fn days() -> &'static [(String, String)] {
    static DAYS: OnceLock<Vec<(String, String)>> = OnceLock::new();
    DAYS.get_or_init(|| {
        let raw: Raw = serde_json::from_str(include_str!("../../../ui/src/data/almanax.json")).expect("almanax fourni valide");
        raw.days.into_iter().map(|d| (d.0, d.5)).collect()
    })
}

/// Ce que cette phrase donne à ce métier.
fn read(bonus: &str, job: &str) -> Option<(Kind, u64)> {
    let job = fold(job);
    bonus.split(". ").find_map(|sentence| {
        let percent = sentence.split('%').next().and_then(|s| s.split_whitespace().last()).and_then(|n| n.parse().ok()).filter(|_| sentence.contains('%'))?;
        let text = fold(sentence);
        let named = text.split(' ').any(|word| word.strip_suffix('s').unwrap_or(word) == job);
        let xp = text.contains("gains d experience");
        if !named && !(xp && text.contains("tous les metiers")) {
            return None;
        }
        let kind = if xp {
            Kind::Xp
        } else if text.contains("ingredients") {
            Kind::Saves
        } else if text.contains("objet fabrique") || text.contains("objets fabriques") {
            Kind::More
        } else {
            return None;
        };
        Some((kind, percent))
    })
}

/// Bonus de ce métier le plus proche, à partir d'aujourd'hui. `today` : jour de l'Almanax, « 2027-02-02 ».
pub fn perk(job: &str, today: &str) -> Option<Perk> {
    let start = days().iter().position(|(day, _)| day == today)?;
    days()[start..].iter().take(AHEAD + 1).enumerate().find_map(|(ahead, (day, bonus))| {
        let (kind, percent) = read(bonus, job)?;
        Some(Perk { kind, percent, day: day.clone(), ahead })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;

    fn on(job: &str, day: &str) -> Option<(Kind, u64, usize)> {
        perk(job, day).map(|p| (p.kind, p.percent, p.ahead))
    }

    #[test]
    fn chaque_facon_de_le_dire() {
        assert_eq!(on("Paysan", "2027-02-02"), Some((Kind::Xp, 50, 0)), "après une phrase sur les challenges");
        assert_eq!(on("Bijoutier", "2027-05-21"), Some((Kind::Xp, 50, 0)), "entre parenthèses, au singulier");
        assert_eq!(on("Bricoleur", "2027-05-01"), Some((Kind::Xp, 50, 0)), "pour tous les métiers");
        assert_eq!(on("Mineur", "2027-08-08"), Some((Kind::Saves, 15, 0)));
        assert_eq!(on("Forgeron", "2027-02-06"), Some((Kind::Saves, 15, 0)));
        assert_eq!(on("Alchimiste", "2027-01-21"), Some((Kind::More, 25, 0)));
        assert_eq!(on("Chasseur", "2027-10-21"), Some((Kind::More, 25, 0)));
    }
    #[test]
    fn ce_qui_ne_concerne_pas_le_metier() {
        // Récolte des pêcheurs, XP des monstres et des donjons.
        assert_eq!(read("Les quantités d'Anguille et de Dorade Grise récupérées par les Pêcheurs sont augmentées de 125 %.", "Pêcheur"), None);
        assert_eq!(read("Les gains d'expérience sont augmentés de 75 % sur tous les gardiens de donjon.", "Mineur"), None);
        assert_eq!(on("Tailleur", "2027-02-02"), None, "un autre métier");
        assert_eq!(read("La qualité des objets fabriqués dans la ville de Bonta est augmentée.", "Mineur"), None);
    }
    #[test]
    fn le_prochain_a_venir() {
        assert_eq!(perk("Paysan", "2027-01-28").map(|p| (p.kind, p.ahead, p.day)), Some((Kind::Xp, 5, "2027-02-02".into())));
        assert_eq!(on("Paysan", "2027-01-10"), None, "trop loin pour attendre");
        assert_eq!(on("Paysan", "2099-01-01"), None);
    }
    /// Une phrase tournée autrement dans les fichiers d'une prochaine version doit se voir ici.
    #[test]
    fn tous_les_jours_de_metier_sont_compris() {
        let jobs = Catalog::embedded().jobs;
        for (day, bonus) in days() {
            let text = fold(bonus);
            let craft = text.contains("objet fabrique") || text.contains("lorsqu ils fabriquent") || (text.contains("gains d experience") && text.contains("metiers"));
            assert!(!craft || jobs.values().any(|j| read(bonus, j).is_some()), "{day} : {bonus}");
        }
    }
}
