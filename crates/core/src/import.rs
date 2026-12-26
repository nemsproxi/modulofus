//! Import d'une sauvegarde : tout, ou rien.

use crate::desk::{Content, Desk};
use crate::trades::{Trade, Trades};
use crate::workshop::{Backup, Workshop};

/// Ce qu'un export contient, en plus des réglages. Une partie absente laisse ce qui est là.
#[derive(Default)]
pub struct Parts {
    pub workshop: Option<Backup>,
    pub desk: Option<Content>,
    pub trades: Option<Vec<Trade>>,
}

/// Si une partie ne s'enregistre pas, celles d'avant reviennent. L'atelier passe en dernier : ses prix ne s'effacent pas.
pub fn restore(parts: Parts, shop: &mut Workshop, desk: &mut Desk, trades: &mut Trades) -> Result<(), String> {
    let (notes, sales) = (desk.content().clone(), trades.all().to_vec());
    parts.desk.map_or(Ok(()), |content| desk.restore(content))?;
    let done = parts.trades.map_or(Ok(()), |list| trades.restore(list)).and_then(|()| {
        let done = parts.workshop.map_or(Ok(()), |backup| shop.restore(backup));
        if done.is_err() {
            let _ = trades.replace(sales);
        }
        done
    });
    if done.is_err() {
        let _ = desk.restore(notes);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prices::{Reading, Source};
    use crate::trades::TradeChange;
    use crate::workshop::Change;
    use std::fs;
    use std::path::Path;

    fn open(dir: &Path) -> (Workshop, Desk, Trades) {
        (Workshop::open(dir).0, Desk::open(dir).0, Trades::open(dir).0)
    }
    /// Ce qui se voit de chaque partie : la taxe, le nombre de prix, les personnages du pense-bête, les ventes.
    fn view((shop, desk, trades): &(Workshop, Desk, Trades)) -> (u64, usize, usize, usize) {
        (shop.prefs().tax, shop.readings().len(), desk.content().captures.len(), trades.all().len())
    }
    fn parts() -> Parts {
        let dir = tempfile::tempdir().unwrap();
        let (mut shop, _, mut trades) = open(dir.path());
        shop.apply(Change::Tax(150));
        let mut workshop = shop.backup();
        workshop.prices = [5, 6].map(|at| Reading { item: 312, lot: 1, price: Some(9), at, source: Source::Network, world: 0 }).to_vec();
        trades.apply(TradeChange::Buy { item: 312, quantity: 1, price: 9 }, 0, 5).unwrap();
        let desk = Content { captures: [("Prune".to_string(), [2354].into())].into(), ..Content::default() };
        Parts { workshop: Some(workshop), desk: Some(desk), trades: Some(trades.all().to_vec()) }
    }

    #[test]
    fn tout_ou_rien() {
        // Un dossier à la place d'un fichier : cette partie-là ne peut plus s'écrire.
        for blocked in ["pense-bete.tmp", "ventes.tmp", "atelier.tmp", "prix.jsonl"] {
            let dir = tempfile::tempdir().unwrap();
            let mut all = open(dir.path());
            let before = view(&all);
            fs::create_dir(dir.path().join(blocked)).unwrap();
            assert!(restore(parts(), &mut all.0, &mut all.1, &mut all.2).is_err(), "{blocked}");
            assert_eq!(view(&all), before, "{blocked}");
            fs::remove_dir(dir.path().join(blocked)).unwrap();
            assert_eq!(view(&open(dir.path())), before, "{blocked}, au redémarrage");
            restore(parts(), &mut all.0, &mut all.1, &mut all.2).unwrap();
            assert_eq!(view(&all), (150, 2, 1, 1));
            assert_eq!(view(&open(dir.path())), (150, 2, 1, 1), "enregistré");
        }
    }
}
