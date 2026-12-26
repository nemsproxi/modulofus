//! Bonnes affaires parmi les annonces vues à l'HDV.

use crate::catalog::ItemId;
use crate::crush::{Coef, Crusher};
use crate::fair::Rate;
use crate::prices::World;
use crate::wire::Stall;
use crate::workshop::{ItemView, Workshop};
use serde::Serialize;
use std::collections::HashMap;

/// Une annonce lue il y a plus d'une demi-heure a sans doute été vendue.
const FRESH: i64 = 1800;
/// Gain minimum, en part du prix : en dessous, une seule vente à perte l'efface.
const MARGIN: f64 = 0.1;
/// Il faut plusieurs annonces équivalentes : une seule peut être hors de prix.
const RIVALS: usize = 2;
const SHOWN: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// Des jets équivalents ou moins bons se vendent plus cher.
    Jets,
    /// Ses runes valent plus que lui.
    Runes,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Deal {
    pub item: ItemView,
    pub price: u64,
    /// Ce qu'il rapporterait, taxe déduite.
    pub worth: u64,
    pub gain: u64,
    pub reason: Reason,
    /// Pour des runes : le coefficient compté, récent.
    pub coef: Option<Coef>,
    /// En pour cent d'un jet parfait.
    pub quality: u32,
    pub jets: Vec<String>,
    pub at: i64,
}

/// Annonces des équipements ouverts dernièrement.
#[derive(Default)]
pub struct Market(HashMap<(World, ItemId), (i64, Vec<Stall>)>);

impl Market {
    pub fn set(&mut self, world: World, item: ItemId, stalls: Vec<Stall>, now: i64) {
        self.0.retain(|_, (at, _)| now - *at < FRESH);
        self.0.insert((world, item), (now, stalls));
    }

    /// `own` : ventes en cours du joueur, objet et prix. Les numéros diffèrent d'une liste à l'autre : seuls ces deux-là comptent.
    pub fn deals(&self, shop: &Workshop, crusher: &Crusher, own: &[(ItemId, u64)], now: i64) -> Vec<Deal> {
        let mut list = Vec::new();
        for ((_, item), (at, stalls)) in self.0.iter().filter(|((world, _), (at, _))| *world == shop.market() && now - at < FRESH) {
            let Some(view) = shop.view_id(*item) else { continue };
            let mut own: Vec<u64> = own.iter().filter(|o| o.0 == *item).map(|o| o.1).collect();
            let mut mine = |price: u64| own.iter().position(|p| *p == price).map(|i| own.swap_remove(i)).is_some();
            let rated: Vec<(&Stall, Rate)> = stalls.iter().filter(|s| !mine(s.price)).filter_map(|s| Some((s, crusher.rate(*item, &s.effects)?))).collect();
            for (i, (stall, rate)) in rated.iter().enumerate() {
                // Ce qu'un acheteur devrait payer ailleurs pour un jet au moins équivalent.
                let rivals = || rated.iter().enumerate().filter(|(j, (_, r))| *j != i && r.covers(rate)).map(|(_, (s, _))| s.price);
                let resale = rivals().min().filter(|_| rivals().count() >= RIVALS).map(|p| shop.prefs().after_tax(p.saturating_sub(1)));
                let runes = crusher.runes(shop, *item, &stall.effects, now);
                let best = [(resale, Reason::Jets), (runes.map(|r| r.0), Reason::Runes)].into_iter().filter_map(|(v, r)| Some((v?, r))).max_by_key(|(v, _)| *v);
                let Some((worth, reason)) = best else { continue };
                if worth as f64 <= stall.price as f64 * (1.0 + MARGIN) {
                    continue;
                }
                list.push(Deal {
                    item: view.clone(),
                    price: stall.price,
                    worth,
                    gain: worth - stall.price,
                    reason,
                    coef: runes.map(|r| r.1).filter(|_| reason == Reason::Runes),
                    quality: (crusher.quality(*item, &stall.effects).unwrap_or(0.0) * 100.0).round() as u32,
                    jets: crusher.describe(&stall.effects),
                    at: *at,
                });
            }
        }
        list.sort_by(|a, b| b.gain.cmp(&a.gain).then_with(|| a.item.name.cmp(&b.item.name)).then(a.price.cmp(&b.price)));
        list.truncate(SHOWN);
        list
    }

    /// Annonces de cet objet, et quand elles ont été reçues, si c'est il y a moins de `within` secondes.
    pub fn stalls(&self, world: World, item: ItemId, within: i64, now: i64) -> Option<(&[Stall], i64)> {
        self.0.get(&(world, item)).filter(|(at, _)| now - at <= within).map(|(at, stalls)| (&stalls[..], *at))
    }

    /// Équipements dont les annonces sont suivies.
    pub fn len(&self, now: i64) -> usize {
        self.0.values().filter(|(at, _)| now - at < FRESH).count()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workshop::Change;

    const FORCE: u32 = 118;
    const VITA: u32 = 125;

    fn bench() -> (tempfile::TempDir, Workshop, Crusher, ItemId) {
        let dir = tempfile::tempdir().unwrap();
        let mut shop = Workshop::open(dir.path()).0;
        shop.apply(Change::Tax(200));
        let crusher = Crusher::open(dir.path());
        let ring = shop.catalog.named("Anneau Ouroboulos").unwrap().id;
        (dir, shop, crusher, ring)
    }
    fn stall(price: u64, force: u32) -> Stall {
        Stall { price, effects: vec![(FORCE, force), (VITA, 25)] }
    }

    #[test]
    fn moins_cher_que_des_jets_equivalents() {
        let (_dir, shop, crusher, ring) = bench();
        let mut market = Market::default();
        market.set(0, ring, vec![stall(5000, 25), stall(9000, 1), stall(10_000, 25), stall(12_000, 25)], 100);
        let deals = market.deals(&shop, &crusher, &[], 200);
        assert_eq!(deals.len(), 1, "{deals:?}");
        let d = &deals[0];
        // Revendu 1 kama sous le prochain équivalent, moins 2 % de taxe.
        assert_eq!((d.price, d.worth, d.gain, d.reason), (5000, 9799, 4799, Reason::Jets));
        assert_eq!(d.jets, ["25 Force", "25 Vitalité"]);
        market.set(295, ring, vec![stall(100, 25), stall(9000, 25), stall(12_000, 25)], 100);
        assert_eq!(market.deals(&shop, &crusher, &[], 200).len(), 1, "les annonces d'un autre serveur ne comptent pas");
    }
    #[test]
    fn ses_propres_ventes_sont_ecartees_meme_connues_apres_coup() {
        let (_dir, shop, crusher, ring) = bench();
        let mut market = Market::default();
        market.set(0, ring, vec![stall(5000, 25), stall(10_000, 25), stall(12_000, 25)], 100);
        assert_eq!(market.deals(&shop, &crusher, &[(ring + 1, 5000)], 200).len(), 1);
        assert!(market.deals(&shop, &crusher, &[(ring, 5000)], 200).is_empty());
        // Un autre joueur vend au même prix : son annonce reste.
        market.set(0, ring, vec![stall(5000, 25), stall(5000, 25), stall(10_000, 25), stall(12_000, 25)], 100);
        assert_eq!(market.deals(&shop, &crusher, &[(ring, 5000)], 200).len(), 1);
    }
    #[test]
    fn une_seule_annonce_hors_de_prix_ne_suffit_pas() {
        let (_dir, shop, crusher, ring) = bench();
        let mut market = Market::default();
        market.set(0, ring, vec![stall(5000, 25), stall(900_000, 25)], 100);
        assert!(market.deals(&shop, &crusher, &[], 200).is_empty());
        // Une différence de prix qui couvre à peine la taxe non plus.
        market.set(0, ring, vec![stall(5000, 25), stall(5400, 25), stall(5500, 25)], 100);
        assert!(market.deals(&shop, &crusher, &[], 200).is_empty());
    }
    #[test]
    fn un_malus_n_est_pas_un_jet_equivalent() {
        let (_dir, shop, crusher, ring) = bench();
        let mut market = Market::default();
        let bad = |price| Stall { price, effects: vec![(FORCE, 25), (VITA, 25), (157, 20)] };
        market.set(0, ring, vec![stall(3000, 25), bad(6000), bad(6100)], 100);
        assert!(market.deals(&shop, &crusher, &[], 200).is_empty());
        market.set(0, ring, vec![stall(4000, 25), stall(6000, 25), stall(6100, 25)], 100);
        assert_eq!(market.deals(&shop, &crusher, &[], 200).len(), 1);
        assert_eq!(market.stalls(0, ring, 60, 160).map(|(list, at)| (list.len(), at)), Some((3, 100)));
        assert!(market.stalls(0, ring, 60, 161).is_none() && market.stalls(1, ring, 60, 100).is_none());
    }
    #[test]
    fn runes_plus_cheres_que_l_objet_et_annonces_anciennes() {
        let (_dir, mut shop, mut crusher, ring) = bench();
        let rune = shop.catalog.named("Rune Fo").unwrap().id;
        shop.set_price(rune, 1, Some(1000), 100).unwrap();
        let mut market = Market::default();
        market.set(0, ring, vec![stall(5000, 25)], 100);
        assert!(market.deals(&shop, &crusher, &[], 200).is_empty(), "coefficient inconnu");
        crusher.set_coef(ring, Some(100.0), 100).unwrap();
        let deals = market.deals(&shop, &crusher, &[], 200);
        assert_eq!((deals.len(), deals[0].reason, deals[0].coef.map(|c| c.at)), (1, Reason::Runes, Some(100)));
        // Relevé hier : pas de quoi dépenser des kamas.
        crusher.set_coef(ring, Some(100.0), 200 - 86_400).unwrap();
        assert!(market.deals(&shop, &crusher, &[], 200).is_empty());
        assert_eq!((market.len(200), market.len(100 + FRESH)), (1, 0));
        assert!(market.deals(&shop, &crusher, &[], 100 + FRESH).is_empty());
    }
    #[test]
    fn lots_a_redecouper() {
        let (_dir, mut shop, _, _) = bench();
        let iron = shop.catalog.named("Fer").unwrap().id;
        shop.set_price(iron, 100, Some(1000), 100).unwrap();
        shop.set_price(iron, 10, Some(201), 100).unwrap();
        shop.set_price(iron, 1, Some(900), 100).unwrap();
        // 10 lots de 10 à 200, moins 2 % : 1960. Cent ventes à l'unité ne tiennent pas dans un HDV.
        let list = shop.splits(100);
        assert_eq!((list.len(), list[0].buy.lot, list[0].sell.lot, list[0].gain), (1, 10, 1, 8810 - 201));
        shop.set_price(iron, 1, Some(20), 200).unwrap();
        let list = shop.splits(100);
        assert_eq!((list[0].buy.lot, list[0].sell.lot, list[0].gain), (100, 10, 960));
        assert!(shop.splits(300).is_empty(), "prix trop anciens");
    }
}
