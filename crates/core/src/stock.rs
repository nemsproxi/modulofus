//! Ce que possède chaque personnage, d'après le jeu.

use crate::catalog::ItemId;
use crate::files;
use crate::sell::{Key, Mine};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub type Items = BTreeMap<ItemId, u64>;
/// En plus, ou en moins.
pub type Shift = BTreeMap<ItemId, i64>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Holder {
    bag: Items,
    /// Banque et havre-sac.
    bank: Items,
    at: i64,
}

/// Où se trouve une partie d'un objet.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Place {
    pub name: String,
    /// Dans la banque ou le havre-sac de ce personnage.
    pub bank: bool,
    pub count: u64,
}

#[derive(Default)]
pub struct Stocks {
    path: PathBuf,
    holders: BTreeMap<String, Holder>,
}

impl Stocks {
    /// Un fichier abîmé est oublié : le jeu renvoie tout à la prochaine ouverture de l'HDV.
    pub fn open(dir: &Path) -> Self {
        let path = dir.join("stock.json");
        let holders = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { path, holders }
    }

    pub fn is_empty(&self) -> bool {
        self.holders.is_empty()
    }

    /// Le fichier garde le stock d'une autre fois : il n'est à jour que si le jeu est écouté et compris (`heard`).
    pub fn current(&self, heard: bool) -> bool {
        heard && !self.is_empty()
    }

    fn save(&self) -> Result<(), String> {
        files::save(&self.path, &self.holders).map_err(|e| format!("Stock non enregistré : {e}"))
    }

    /// Le stock d'au moins un personnage est connu.
    pub fn known(&self) -> bool {
        self.holders.keys().any(|name| !name.is_empty())
    }

    /// Rend ce qui a changé pour ce personnage, sa banque comprise, même vue en dernier par un autre du compte. `None` : première fois.
    pub fn set(&mut self, name: &str, bag: &HashMap<ItemId, u64>, bank: &HashMap<ItemId, u64>, at: i64) -> Result<Option<Shift>, String> {
        let mut before = self.sides(name).filter(|_| !name.is_empty()).map(Vec::from);
        let sorted = |m: &HashMap<ItemId, u64>| m.iter().map(|(i, n)| (*i, *n)).collect::<Items>();
        let mut new = Holder { bag: sorted(bag), bank: sorted(bank), at };
        // Le personnage inconnu d'avant est sans doute celui-ci.
        self.holders.remove("");
        // Les personnages d'un même compte partagent leur banque : la dernière vue compte pour tous. Sans nom, elle reste à celui
        // qui l'avait.
        for other in self.holders.values_mut().filter(|o| same_bank(&o.bank, &new.bank)) {
            if name.is_empty() {
                new.bank.clear();
                break;
            }
            let bank = std::mem::take(&mut other.bank);
            if let Some(before) = &mut before {
                before.push(bank);
            }
        }
        let shift = before.map(|before| {
            let mut shift = Shift::new();
            let sides = before.iter().map(|side| (side, false)).chain([(&new.bag, true), (&new.bank, true)]);
            for (side, now) in sides {
                for (item, count) in side {
                    let n = shift.entry(*item).or_default();
                    *n = if now { n.saturating_add_unsigned(*count) } else { n.saturating_sub_unsigned(*count) };
                }
            }
            shift
        });
        self.holders.insert(name.to_string(), new);
        self.save()?;
        Ok(shift)
    }

    /// Achat, mise en vente ou lot repris, avant que le jeu renvoie tout.
    pub fn add(&mut self, name: &str, item: ItemId, change: i64) -> Result<(), String> {
        let Some(holder) = self.holders.get_mut(name) else { return Ok(()) };
        let had = holder.bag.get(&item).copied().unwrap_or(0);
        // L'HDV vend aussi ce qui est en banque : ce que le sac ne couvre pas vient de là.
        let missing = change.min(0).unsigned_abs().saturating_sub(had);
        for (side, count) in [(&mut holder.bag, change.saturating_add_unsigned(missing)), (&mut holder.bank, 0i64.saturating_sub_unsigned(missing))] {
            let left = side.get(&item).copied().unwrap_or(0).saturating_add_signed(count);
            if left == 0 {
                side.remove(&item);
            } else {
                side.insert(item, left);
            }
        }
        self.save()
    }

    /// Ce que ce personnage possède de cet objet, banque comprise.
    pub fn count(&self, name: &str, item: ItemId) -> u64 {
        self.holders.get(name).map_or(0, |h| [&h.bag, &h.bank].iter().filter_map(|side| side.get(&item)).fold(0, |all, n| all.saturating_add(*n)))
    }
    /// Son sac, puis sa banque.
    pub fn sides(&self, name: &str) -> Option<[Items; 2]> {
        self.holders.get(name).map(|h| [h.bag.clone(), h.bank.clone()])
    }
    pub fn names(&self) -> Vec<String> {
        self.holders.keys().cloned().collect()
    }

    /// Où trouver un objet, la plus grosse part d'abord.
    pub fn places(&self, item: ItemId) -> Vec<Place> {
        let sides = self.holders.iter().flat_map(|(name, h)| [(name, false, &h.bag), (name, true, &h.bank)]);
        let mut list: Vec<Place> = sides.filter_map(|(name, bank, items)| Some(Place { name: name.clone(), bank, count: *items.get(&item)? })).collect();
        list.sort_by_key(|p| std::cmp::Reverse(p.count));
        list
    }

    /// Tout ce que possèdent les personnages retenus par `here`.
    pub fn total(&self, here: impl Fn(&str) -> bool) -> HashMap<ItemId, u64> {
        let mut all: HashMap<ItemId, u64> = HashMap::new();
        let holders = self.holders.iter().filter(|(name, _)| here(name)).map(|(_, h)| h);
        for (item, count) in holders.flat_map(|h| h.bag.iter().chain(&h.bank)) {
            let held = all.entry(*item).or_default();
            *held = held.saturating_add(*count);
        }
        all
    }
}

/// Ventes de chaque compte dans le dernier HDV ouvert.
#[derive(Default)]
pub struct OnSale(HashMap<String, Vec<Mine>>);

impl OnSale {
    pub fn set(&mut self, account: &str, list: Vec<Mine>) {
        self.0.insert(account.into(), list);
    }
    pub fn add(&mut self, account: &str, sale: Mine) {
        if let Some(list) = self.0.get_mut(account) {
            list.push(sale);
        }
    }
    pub fn reprice(&mut self, account: &str, uid: u64, price: u64, now: i64) {
        if let Some(sale) = self.0.get_mut(account).and_then(|l| l.iter_mut().find(|m| m.uid == uid)) {
            (sale.key.price, sale.since) = (price, now);
        }
    }
    /// Lot repris, qui revient dans le sac.
    pub fn take(&mut self, account: &str, uid: u64) -> Option<Key> {
        let list = self.0.get_mut(account)?;
        let at = list.iter().position(|m| m.uid == uid)?;
        Some(list.remove(at).key)
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    /// `None` : liste pas reçue.
    pub fn of(&self, account: &str) -> Option<Vec<Mine>> {
        self.0.get(account).cloned()
    }
}

/// La même banque, vue à deux moments : presque les mêmes objets, et quelques quantités qui n'ont pas bougé. Vidée ou remplie
/// d'un coup, elle garde assez de lignes identiques pour que ce ne soit pas un hasard.
fn same_bank(a: &Items, b: &Items) -> bool {
    let items = a.keys().filter(|item| b.contains_key(item)).count();
    let same = a.iter().filter(|(item, count)| b.get(item) == Some(count)).count();
    let (small, big) = (a.len().min(b.len()), a.len().max(b.len()));
    same > 0 && items * 3 >= big * 2 && same * 4 >= items || same >= 5 && same * 2 >= small
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(list: &[(u32, u64)]) -> HashMap<ItemId, u64> {
        list.iter().copied().collect()
    }

    #[test]
    fn plusieurs_comptes_et_redemarrage() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Stocks::open(d.path());
        s.set("", &m(&[(1, 5)]), &m(&[(2, 100), (3, 7)]), 1).unwrap();
        s.set("Kiwi", &m(&[(1, 5)]), &m(&[(2, 100), (3, 7)]), 2).unwrap();
        assert_eq!(s.total(|_| true), m(&[(1, 5), (2, 100), (3, 7)]), "le personnage inconnu était Kiwi");
        s.set("Prune", &m(&[(1, 1)]), &m(&[(2, 40), (9, 9)]), 3).unwrap();
        assert_eq!(s.total(|_| true), m(&[(1, 6), (2, 140), (3, 7), (9, 9)]));
        // Mangue partage la banque de Kiwi, où il a pris un peu.
        s.set("Mangue", &m(&[(2, 10)]), &m(&[(2, 90), (3, 7)]), 4).unwrap();
        assert_eq!(s.total(|_| true), m(&[(1, 6), (2, 140), (3, 7), (9, 9)]));
        let places = s.places(2).into_iter().map(|p| (p.name, p.bank, p.count)).collect::<Vec<_>>();
        assert_eq!(s.sides("Mangue"), Some([Items::from([(2, 10)]), Items::from([(2, 90), (3, 7)])]));
        assert_eq!((s.count("Mangue", 2), s.count("Kiwi", 2), s.count("Inconnu", 2)), (100, 0, 0));
        assert_eq!(places, [("Mangue".to_string(), true, 90), ("Prune".into(), true, 40), ("Mangue".into(), false, 10)]);
        s.add("Prune", 1, 10).unwrap();
        s.add("Prune", 9, -20).unwrap();
        s.add("Inconnu", 1, 50).unwrap();
        let again = Stocks::open(d.path());
        assert_eq!(again.total(|_| true), m(&[(1, 16), (2, 140), (3, 7)]), "retrouvé au redémarrage");
        assert_eq!((again.current(false), again.current(true), Stocks::default().current(true)), (false, true, false), "sans écoute, il date");
    }
    #[test]
    fn la_banque_partagee_ne_compte_qu_une_fois() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Stocks::open(d.path());
        s.set("Kiwi", &m(&[(1, 5)]), &m(&[(312, 100), (3, 7), (4, 50), (5, 9)]), 1).unwrap();
        // Le même compte, après avoir touché à trois objets sur quatre.
        s.set("Prune", &m(&[]), &m(&[(312, 180), (3, 20), (4, 75), (5, 9)]), 2).unwrap();
        assert_eq!(s.total(|_| true), m(&[(1, 5), (312, 180), (3, 20), (4, 75), (5, 9)]));
        // Une petite banque qui a une ligne en commun est celle d'un autre compte.
        s.set("Mangue", &m(&[]), &m(&[(5, 9)]), 3).unwrap();
        assert_eq!((s.count("Prune", 312), s.count("Mangue", 5)), (180, 9));
        // Mêmes ressources, mais aucune quantité pareille.
        s.set("Mangue", &m(&[]), &m(&[(312, 10), (3, 2), (4, 5), (5, 1)]), 4).unwrap();
        assert_eq!(s.count("Prune", 312), 180);
        // Une grande banque presque vidée d'un coup.
        let full: Vec<(u32, u64)> = (1000..1040).map(|i| (i, u64::from(i))).collect();
        s.set("Kiwi", &m(&[]), &m(&full), 5).unwrap();
        s.set("Prune", &m(&[]), &m(&full[..10]), 6).unwrap();
        assert_eq!((s.count("Kiwi", 1030), s.count("Prune", 1009)), (0, 1009));
    }
    #[test]
    fn ce_qui_change_compte_la_banque_du_compte_qui_que_ce_soit_l_ait_vue() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Stocks::open(d.path());
        let bank = [(312, 100), (3, 7), (4, 50), (5, 9)];
        assert!(!s.known());
        s.set("", &m(&[(1, 5)]), &m(&[]), 0).unwrap();
        assert!(!s.known(), "sans nom, on ne sait pas à qui");
        assert_eq!(s.set("Kiwi", &m(&[(1, 5)]), &m(&[]), 1).unwrap(), None, "première fois");
        assert!(s.known());
        s.set("Prune", &m(&[(1, 1)]), &m(&bank), 2).unwrap();
        // Kiwi a fabriqué avec la banque que Prune avait vue.
        let shift = s.set("Kiwi", &m(&[(1, 5), (18424, 2)]), &m(&[(312, 60), (3, 7), (4, 50), (5, 9)]), 3).unwrap().unwrap();
        assert_eq!(shift.into_iter().filter(|(_, n)| *n != 0).collect::<Vec<_>>(), [(312, -40), (18424, 2)]);
        assert_eq!(s.set("", &m(&[(1, 1)]), &m(&[]), 4).unwrap(), None, "sans nom, rien à comparer");
    }
    #[test]
    fn une_fenetre_sans_nom_ne_prend_la_banque_de_personne() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Stocks::open(d.path());
        s.set("Kiwi", &m(&[]), &m(&[(312, 100), (3, 7)]), 1).unwrap();
        s.set("", &m(&[(1, 1)]), &m(&[(312, 100), (3, 7)]), 2).unwrap();
        assert_eq!((s.count("Kiwi", 312), s.count("", 312), s.count("", 1)), (100, 0, 1));
    }
    #[test]
    fn le_stock_d_un_autre_serveur_ne_compte_pas() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Stocks::open(d.path());
        s.set("Kiwi", &m(&[(1, 5)]), &m(&[(2, 100)]), 1).unwrap();
        s.set("Mangue", &m(&[(1, 900)]), &m(&[(3, 7)]), 2).unwrap();
        assert_eq!(s.total(|name| name == "Kiwi"), m(&[(1, 5), (2, 100)]));
    }
    #[test]
    fn un_lot_repris_revient_dans_le_stock() {
        let sale = |uid, lot, price, since| Mine { uid, key: Key { item: 1, lot, price }, since };
        let mut sales = OnSale::default();
        sales.add("Kiwi", sale(7, 10, 90, 5));
        assert_eq!(sales.of("Kiwi"), None, "sans la liste complète, rien n'est affirmé");
        sales.set("Kiwi", vec![sale(7, 10, 90, 5), sale(8, 1, 9, 5)]);
        sales.add("Kiwi", sale(9, 100, 800, 6));
        sales.reprice("Kiwi", 9, 700, 60);
        assert_eq!((sales.take("Kiwi", 7), sales.take("Kiwi", 7), sales.take("Prune", 8)), (Some(Key { item: 1, lot: 10, price: 90 }), None, None));
        assert_eq!(sales.of("Kiwi"), Some(vec![sale(8, 1, 9, 5), sale(9, 100, 700, 60)]), "un nouveau prix repart de zéro");
    }
    #[test]
    fn une_vente_depuis_la_banque_baisse_le_stock() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Stocks::open(d.path());
        s.set("Kiwi", &m(&[(1, 30)]), &m(&[(1, 1000), (2, 5)]), 1).unwrap();
        s.add("Kiwi", 1, -100).unwrap();
        assert_eq!(s.total(|_| true), m(&[(1, 930), (2, 5)]));
        s.add("Kiwi", 1, 100).unwrap();
        s.add("Kiwi", 1, -10).unwrap();
        s.add("Kiwi", 2, -100).unwrap();
        assert_eq!(s.total(|_| true), m(&[(1, 1020)]));
    }
}
