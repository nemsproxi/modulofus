//! Monter un métier au moindre coût.
//!
//! La formule d'XP vient de l'ancien client et reste à confirmer en jeu : l'interface affiche « XP estimée ».

use crate::catalog::ItemId;
use std::collections::HashMap;

pub const MAX_LEVEL: u16 = 200;

/// XP gagnée en fabriquant un objet.
pub fn craft_xp(item_level: u16, job_level: u16, ratio: Option<u32>) -> u64 {
    if item_level > job_level || job_level - item_level > 100 {
        return 0;
    }
    let gap = f64::from(job_level - item_level);
    let xp = 20.0 * f64::from(item_level) / (gap.powf(1.1) / 10.0 + 1.0);
    (xp * f64::from(ratio.unwrap_or(100)) / 100.0) as u64
}

/// XP totale pour atteindre un niveau.
pub fn level_xp(level: u16) -> u64 {
    let n = u64::from(level);
    10 * n * n.saturating_sub(1)
}

pub fn level_at(xp: u64) -> u16 {
    (1..=MAX_LEVEL).rev().find(|l| level_xp(*l) <= xp).unwrap_or(1)
}

/// Recette dont tous les prix sont connus.
#[derive(Clone, Copy, Debug)]
pub struct Candidate {
    pub item: ItemId,
    pub level: u16,
    pub xp_ratio: Option<u32>,
    /// Coût d'un craft moins sa revente. Négatif : bénéfice.
    pub net: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub item: ItemId,
    pub count: u64,
    pub from: u16,
    pub to: u16,
}

#[derive(Clone, Debug)]
pub struct LevelPlan {
    pub steps: Vec<Step>,
    /// Niveau atteint : inférieur à l'objectif quand les recettes manquent.
    pub reached: u16,
}

/// Fabrique un objet à la fois, toujours celui qui coûte le moins par point d'XP au niveau du moment.
/// `bonus` : pourcentage d'XP en plus (Almanax, événement).
pub fn level_up(from: u16, to: u16, candidates: &[Candidate], cap: u64, bonus: u64) -> LevelPlan {
    let (mut xp, goal) = (level_xp(from), level_xp(to.min(MAX_LEVEL)));
    let mut made: HashMap<ItemId, u64> = HashMap::new();
    let mut steps: Vec<Step> = Vec::new();
    while xp < goal {
        let level = level_at(xp);
        let best = candidates
            .iter()
            .filter(|c| made.get(&c.item).copied().unwrap_or(0) < cap)
            .map(|c| (c, craft_xp(c.level, level, c.xp_ratio) * (100 + bonus) / 100))
            .filter(|(_, gain)| *gain > 0)
            .min_by(|(a, x), (b, y)| {
                let cost = |c: &Candidate, gain: u64| c.net as f64 / gain as f64;
                cost(a, *x).total_cmp(&cost(b, *y)).then(y.cmp(x)).then(a.item.cmp(&b.item))
            });
        let Some((choice, gain)) = best else { break };
        *made.entry(choice.item).or_default() += 1;
        xp += gain;
        let to = level_at(xp);
        match steps.last_mut().filter(|s| s.item == choice.item) {
            Some(step) => (step.count, step.to) = (step.count + 1, to),
            None => steps.push(Step { item: choice.item, count: 1, from: level, to }),
        }
    }
    LevelPlan { steps, reached: level_at(xp) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xp_d_un_craft() {
        assert_eq!(craft_xp(60, 60, None), 1200);
        // 1200 ÷ (10^1,1 ÷ 10 + 1) = 1200 ÷ 2,2589 = 531,2
        assert_eq!(craft_xp(60, 70, None), 531);
        assert_eq!(craft_xp(60, 160, None), 71);
        assert_eq!(craft_xp(60, 161, None), 0, "plus de 100 niveaux d'écart");
        assert_eq!(craft_xp(60, 59, None), 0, "niveau insuffisant");
        assert_eq!(craft_xp(60, 60, Some(50)), 600);
        assert_eq!(craft_xp(60, 60, Some(0)), 0);
        assert_eq!(craft_xp(60, 60, Some(200)), 2400);
    }
    #[test]
    fn xp_des_niveaux() {
        assert_eq!((level_xp(1), level_xp(2), level_xp(200)), (0, 20, 398_000));
        // Un objet de son niveau fait gagner tout juste un niveau.
        assert_eq!(level_xp(61) - level_xp(60), craft_xp(60, 60, None));
        assert_eq!((level_at(0), level_at(19), level_at(20), level_at(398_000), level_at(9_999_999)), (1, 1, 2, 200, 200));
    }

    fn c(item: ItemId, level: u16, net: i64) -> Candidate {
        Candidate { item, level, xp_ratio: None, net }
    }

    #[test]
    fn choisit_le_moins_cher_par_point_d_xp() {
        // Au niveau 60 : 1200 XP pour 2400 kamas (2 par point) contre 442 XP pour 500 kamas (1,13 par point).
        let p = level_up(60, 61, &[c(1, 60, 2400), c(2, 50, 500)], 30, 0);
        assert_eq!(p.steps.iter().map(|s| s.item).collect::<Vec<_>>(), [2]);
        assert_eq!(p.steps[0].count, 3);
        assert_eq!((p.steps[0].from, p.steps[0].to, p.reached), (60, 61, 61));
    }
    #[test]
    fn un_gain_passe_avant_une_perte() {
        let p = level_up(60, 61, &[c(1, 60, 10), c(2, 60, -500)], 30, 0);
        assert_eq!(p.steps[0].item, 2);
    }
    #[test]
    fn limite_par_objet() {
        let p = level_up(60, 65, &[c(1, 60, 100), c(2, 60, 200)], 2, 0);
        assert_eq!(p.steps.iter().map(|s| (s.item, s.count)).collect::<Vec<_>>(), [(1, 2), (2, 2)]);
        assert!(p.reached < 65, "plus de recette : le plan s'arrête et le dit");
    }
    #[test]
    fn une_recette_attend_son_niveau() {
        let p = level_up(60, 62, &[c(1, 60, 100), c(2, 61, 1)], 30, 0);
        assert_eq!((p.steps[0].item, p.steps[0].from, p.steps[0].to), (1, 60, 61));
        assert_eq!((p.steps[1].item, p.steps[1].from, p.steps[1].to), (2, 61, 62));
    }
    #[test]
    fn bonus_d_xp() {
        // 1200 XP au lieu de 600 : un craft suffit au lieu de deux.
        let half = Candidate { xp_ratio: Some(50), ..c(1, 60, 100) };
        assert_eq!(level_up(60, 61, &[half], 30, 0).steps[0].count, 2);
        assert_eq!(level_up(60, 61, &[half], 30, 100).steps[0].count, 1);
    }
    #[test]
    fn rien_a_faire() {
        assert!(level_up(60, 60, &[c(1, 60, 1)], 30, 0).steps.is_empty());
        assert_eq!(level_up(60, 70, &[], 30, 0).reached, 60);
    }
}
