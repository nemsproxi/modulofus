//! À rassembler : les ingrédients de la liste de courses que tes personnages ont déjà, et chez qui les prendre.

use crate::cost::Force;
use crate::stock::Place;
use crate::workshop::{ItemView, Workshop};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize)]
pub struct Portion {
    pub item: ItemView,
    pub quantity: u64,
}

/// Un endroit où passer.
#[derive(Clone, Debug, Serialize)]
pub struct Stop {
    pub name: String,
    /// Banque ou havre-sac.
    pub bank: bool,
    pub items: Vec<Portion>,
}

/// Le moins de personnages possible : à chaque tour, celui qui couvre le plus d'objets restants. Vide si tout est déjà dans
/// un seul sac. `places` : où se trouve chaque objet.
pub fn gather(shop: &Workshop, places: impl Fn(u32) -> Vec<Place>, here: &dyn Fn(&str) -> bool, now: i64) -> Vec<Stop> {
    let mut left: BTreeMap<u32, u64> = BTreeMap::new();
    for craft in shop.shopping(now).craft {
        for (item, count) in shop.catalog.recipe(craft.item.id).map_or(&[][..], |r| &r.ingredients) {
            *left.entry(*item).or_default() += count.saturating_mul(craft.quantity);
        }
    }
    // Demandés tels quels : ils viennent aussi du stock.
    let prefs = shop.prefs();
    for (item, count) in &prefs.basket {
        if shop.catalog.recipe(*item).is_none() || prefs.forced.get(item) == Some(&Force::Buy) {
            *left.entry(*item).or_default() += count;
        }
    }
    // Pas plus que le stock montré au joueur, qu'il a pu corriger : le reste est à acheter.
    left.retain(|item, need| {
        *need = (*need).min(prefs.stock.get(item).copied().unwrap_or(0));
        *need > 0
    });
    // Par personnage : ce qu'il a dans son sac, puis en banque.
    let mut holders: BTreeMap<String, Vec<(u32, [u64; 2])>> = BTreeMap::new();
    for item in left.keys() {
        for place in places(*item).into_iter().filter(|p| p.count > 0 && here(&p.name)) {
            let list = holders.entry(place.name).or_default();
            if list.last().is_none_or(|(i, _)| i != item) {
                list.push((*item, [0, 0]));
            }
            if let Some((_, sides)) = list.last_mut() {
                sides[usize::from(place.bank)] += place.count;
            }
        }
    }
    let mut stops: Vec<Stop> = Vec::new();
    while !left.is_empty() {
        let covers = |list: &[(u32, [u64; 2])]| {
            let owned = |all: bool| list.iter().filter(|(i, [bag, bank])| left.get(i).is_some_and(|need| !all || bag + bank >= *need)).count();
            (owned(true), owned(false))
        };
        let Some(name) = holders.iter().map(|(name, list)| (covers(list), Reverse(name.clone()))).max().filter(|((_, some), _)| *some > 0).map(|(_, Reverse(name))| name) else { break };
        let list = holders.remove(&name).unwrap_or_default();
        for side in [0, 1] {
            let mut items = Vec::new();
            for (item, sides) in &list {
                let Some(need) = left.get_mut(item) else { continue };
                let quantity = sides[side].min(*need);
                *need -= quantity;
                if *need == 0 {
                    left.remove(item);
                }
                if let Some(item) = shop.view_id(*item).filter(|_| quantity > 0) {
                    items.push(Portion { item, quantity });
                }
            }
            if !items.is_empty() {
                stops.push(Stop { name: name.clone(), bank: side == 1, items });
            }
        }
    }
    if matches!(&stops[..], [one] if !one.bank) {
        stops.clear();
    }
    stops
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::workshop::Change;

    const NOW: i64 = 1000;

    fn place(name: &str, bank: bool, count: u64) -> Place {
        Place { name: name.into(), bank, count }
    }
    type Told<'a> = (&'a str, bool, Vec<(&'a str, u64)>);
    fn told(stops: &[Stop]) -> Vec<Told<'_>> {
        stops.iter().map(|s| (s.name.as_str(), s.bank, s.items.iter().map(|p| (p.item.name.as_str(), p.quantity)).collect())).collect()
    }

    #[test]
    fn le_moins_de_personnages_possible() {
        let dir = tempfile::tempdir().unwrap();
        let mut shop = Workshop::open(dir.path()).0;
        let id = |shop: &Workshop, name: &str| shop.catalog.named(name).unwrap().id;
        let [ring, scale, ball, sand] = ["Anneau Ouroboulos", "Écailles d'Ouroboulos", "Boule de Boulépique", "Sable Fin"].map(|n| id(&shop, n));
        let needs: BTreeMap<u32, u64> = shop.catalog.recipe(ring).unwrap().ingredients.iter().copied().collect();
        let all = |_: &str| true;
        let everything = |item: u32| if [scale, ball, sand].contains(&item) { vec![place("Prune", true, 5000), place("Kiwi-Bleu", false, 5000)] } else { vec![] };
        assert!(gather(&shop, everything, &all, NOW).is_empty(), "rien à fabriquer");
        shop.set_basket(ring, 2);
        assert!(gather(&shop, |_| vec![place("Prune", true, 5000)], &all, NOW).is_empty(), "le joueur dit ne rien avoir");
        [scale, ball, sand].into_iter().for_each(|i| shop.set_stock(i, 5000));
        assert!(gather(&shop, everything, &all, NOW).is_empty(), "tout est dans un sac : rien à aller chercher");

        // Prune a tout sauf un bout du sable : Mangue ne sert à rien, Kiwi-Bleu complète.
        let split = |item: u32| match item {
            i if i == scale => vec![place("Mangue", false, 5000), place("Prune", true, 3), place("Prune", false, 5000)],
            i if i == ball => vec![place("Prune", true, 5000)],
            i if i == sand => vec![place("Prune", false, 1), place("Kiwi-Bleu", true, 5000)],
            _ => vec![],
        };
        let stops = gather(&shop, split, &all, NOW);
        let need = |item| needs[&item] * 2;
        assert_eq!(told(&stops), [
            ("Prune", false, vec![("Sable Fin", 1), ("Écailles d'Ouroboulos", need(scale))]),
            ("Prune", true, vec![("Boule de Boulépique", need(ball))]),
            ("Kiwi-Bleu", true, vec![("Sable Fin", need(sand) - 1)]),
        ].map(|(name, bank, mut items)| { items.sort_by_key(|(n, _)| id(&shop, n)); (name, bank, items) }));
        shop.set_stock(ball, 3);
        assert_eq!(told(&gather(&shop, split, &all, NOW))[1], ("Prune", true, vec![("Boule de Boulépique", 3)]), "stock corrigé à la main");
        let near = |name: &str| name != "Prune";
        assert!(gather(&shop, split, &near, NOW).iter().all(|s| s.name != "Prune"), "sur un autre serveur, rien ne se transporte");

        // Une ressource, ou un objet à acheter tout fait, mis tels quels dans la liste.
        shop.set_basket(ring, 0);
        shop.set_basket(sand, 100);
        shop.set_stock(sand, 40);
        shop.set_basket(ring, 1);
        shop.set_stock(ring, 1);
        shop.apply(Change::Force { item: ring, way: Some(Force::Buy) });
        let stops = gather(&shop, |_| vec![place("Prune", true, 60)], &all, NOW);
        assert_eq!(told(&stops), [("Prune", true, vec![("Sable Fin", 40), ("Anneau Ouroboulos", 1)])]);
    }
}
