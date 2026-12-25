use crate::accounts::{Account, WindowId};

/// Zone cliente d'une fenêtre de jeu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Client {
    pub id: WindowId,
    pub w: i32,
    pub h: i32,
}

/// Même position relative dans une autre fenêtre, en coordonnées de zone cliente.
pub fn map_point(x: i32, y: i32, from: &Client, to: &Client) -> (i32, i32) {
    let scale = |v: i32, from: i32, to: i32| {
        if from <= 0 || to <= 0 {
            return 0;
        }
        (i64::from(v) * i64::from(to) / i64::from(from)).clamp(0, i64::from(to) - 1) as i32
    };
    (scale(x, from.w, to.w), scale(y, from.h, to.h))
}

/// Vrai si les proportions sont les mêmes à 1 % près. Sinon, le clic peut tomber à côté.
pub fn same_shape(a: &Client, b: &Client) -> bool {
    let (p, q) = (i64::from(a.w) * i64::from(b.h), i64::from(b.w) * i64::from(a.h));
    (p - q).abs() * 100 <= p.max(q)
}

/// Fenêtres où refaire le clic : ni la source, ni les réduites, ni les décochées, ni les écrans de connexion.
pub fn targets(source: WindowId, accounts: &[Account], unchecked: &[String]) -> Vec<WindowId> {
    accounts
        .iter()
        .filter(|a| a.id != source && !a.minimized)
        .filter(|a| a.name.as_ref().is_some_and(|n| !unchecked.contains(n)))
        .map(|a| a.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(id: WindowId, w: i32, h: i32) -> Client {
        Client { id, w, h }
    }

    #[test]
    fn meme_position_relative() {
        assert_eq!(map_point(400, 300, &c(1, 1600, 900), &c(2, 800, 450)), (200, 150));
    }
    #[test]
    fn reste_dans_la_fenetre() {
        assert_eq!(map_point(1599, 899, &c(1, 1600, 900), &c(2, 100, 100)), (99, 99));
    }
    #[test]
    fn source_vide() {
        assert_eq!(map_point(5, 5, &c(1, 0, 0), &c(2, 100, 100)), (0, 0));
    }
    #[test]
    fn formes_differentes() {
        assert!(!same_shape(&c(1, 1600, 900), &c(2, 800, 600)));
        assert!(same_shape(&c(1, 1600, 900), &c(2, 1601, 900)));
    }
    #[test]
    fn cibles() {
        let a = |id, name: &str, minimized| Account { id, name: Some(name.into()), minimized };
        let login = Account { id: 5, name: None, minimized: false };
        let all = [a(1, "A", false), a(2, "B", true), a(3, "C", false), a(4, "D", false), login];
        assert_eq!(targets(1, &all, &["C".into()]), vec![4]);
    }
}
