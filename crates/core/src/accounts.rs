use serde::{Deserialize, Serialize};

pub type WindowId = isize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameWindow {
    pub id: WindowId,
    pub title: String,
    pub minimized: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: WindowId,
    /// `None` sur l'écran de connexion.
    pub name: Option<String>,
    pub minimized: bool,
}

/// Dofus 3 seulement, d'après le nom du programme.
pub fn is_dofus(process: &str) -> bool {
    let name = process.to_lowercase();
    name.starts_with("dofus") && !name.contains("retro") && !name.contains("touch")
}

/// Nouvel ordre des comptes connectés, suivi des personnages absents pour ne pas les oublier.
pub fn merge_order(old: &[String], names: Vec<String>) -> Vec<String> {
    let absent: Vec<String> = old.iter().filter(|n| !names.contains(n)).cloned().collect();
    names.into_iter().chain(absent).collect()
}

/// Le titre commence par le nom du personnage, ou par « Dofus » (et parfois sa version) avant la connexion.
pub fn character_name(title: &str) -> Option<String> {
    let name = title.split(" - ").next().unwrap_or_default().trim();
    let login = name == "Dofus"
        || name.strip_prefix("Dofus ").is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    (!name.is_empty() && !login).then(|| name.to_string())
}

/// Range les fenêtres selon `order` ; les personnages inconnus suivent, par identifiant.
pub fn sort_accounts(open: Vec<GameWindow>, order: &[String]) -> Vec<Account> {
    let mut accounts: Vec<Account> = open
        .into_iter()
        .map(|w| Account { id: w.id, name: character_name(&w.title), minimized: w.minimized })
        .collect();
    let rank = |a: &Account| order.iter().position(|n| Some(n) == a.name.as_ref()).unwrap_or(usize::MAX);
    accounts.sort_by_key(|a| (rank(a), a.id));
    accounts
}

/// Compte suivant ou précédent, à partir de la fenêtre active ou du dernier compte affiché.
pub fn step(accounts: &[Account], active: Option<WindowId>, last: Option<WindowId>, forward: bool) -> Option<WindowId> {
    let find = |id: Option<WindowId>| id.and_then(|id| accounts.iter().position(|a| a.id == id));
    let count = accounts.len();
    let index = match find(active).or_else(|| find(last)) {
        Some(i) if forward => (i + 1) % count,
        Some(i) => (i + count - 1) % count,
        None if forward => 0,
        None => count.checked_sub(1)?,
    };
    accounts.get(index).map(|a| a.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(id: WindowId, title: &str) -> GameWindow {
        GameWindow { id, title: title.into(), minimized: false }
    }
    fn ids(accounts: &[Account]) -> Vec<WindowId> {
        accounts.iter().map(|a| a.id).collect()
    }
    fn trois() -> Vec<Account> {
        sort_accounts(vec![w(1, "A - Iop - 3"), w(2, "B - Cra - 3"), w(3, "C - Eni - 3")], &[])
    }

    #[test]
    fn lit_le_nom() {
        assert_eq!(character_name("Kiwi-Bleu - Iop - 3.8.4.9 - Release"), Some("Kiwi-Bleu".into()));
    }
    #[test]
    fn un_personnage_peut_commencer_par_dofus() {
        assert_eq!(character_name("Dofusien - Iop - 3"), Some("Dofusien".into()));
    }
    #[test]
    fn connexion_sans_nom() {
        for title in ["Dofus", "Dofus - 3.8.4.9 - Release", "", "Dofus 3.8.4", "Dofus 3 - Release"] {
            assert_eq!(character_name(title), None, "{title}");
        }
    }
    #[test]
    fn suit_l_ordre_choisi() {
        let open = vec![w(1, "A - Iop - 3"), w(2, "B - Cra - 3"), w(3, "C - Eni - 3")];
        assert_eq!(ids(&sort_accounts(open, &["C".into(), "A".into()])), [3, 1, 2]);
    }
    #[test]
    fn boucle() {
        assert_eq!(step(&trois(), Some(3), None, true), Some(1));
        assert_eq!(step(&trois(), Some(1), None, false), Some(3));
    }
    #[test]
    fn repart_du_dernier_compte_vu() {
        assert_eq!(step(&trois(), None, Some(2), true), Some(3));
    }
    #[test]
    fn dernier_compte_ferme() {
        assert_eq!(step(&trois(), None, Some(99), true), Some(1));
        assert_eq!(step(&trois(), None, Some(99), false), Some(3));
    }
    #[test]
    fn deux_ecrans_de_connexion() {
        let a = sort_accounts(vec![w(8, "Dofus"), w(5, "Dofus")], &[]);
        assert_eq!(ids(&a), [5, 8]);
        assert_eq!(step(&a, Some(5), None, true), Some(8));
    }
    #[test]
    fn reconnait_le_programme() {
        assert!(is_dofus("Dofus.exe") && is_dofus("dofus-beta.exe"));
        for other in ["Dofus Retro.exe", "DofusTouch.exe", "Ankama Launcher.exe", "modulofus.exe"] {
            assert!(!is_dofus(other), "{other}");
        }
    }
    #[test]
    fn l_ordre_garde_les_absents() {
        let old = ["A".to_string(), "B".into(), "C".into()];
        assert_eq!(merge_order(&old, vec!["C".into(), "A".into()]), ["C", "A", "B"]);
    }
    #[test]
    fn aucun_compte() {
        assert_eq!(step(&[], None, None, true), None);
    }
}
