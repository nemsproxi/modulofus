//! Objets et recettes du jeu.

use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::{Arc, OnceLock};

/// Version du jeu dont viennent les données fournies.
pub const GAME_VERSION: &str = "3.8.4.9";

pub type ItemId = u32;
pub type JobId = u8;

/// Par numéro d'objet. Les classements y cherchent des centaines de milliers de fois : un mélange simple suffit à des numéros
/// qui viennent du catalogue.
pub type ByItem<T> = HashMap<ItemId, T, BuildHasherDefault<Mix>>;

#[derive(Default)]
pub struct Mix(u64);

impl Hasher for Mix {
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|b| self.write_u32(u32::from(*b)));
    }
    fn write_u32(&mut self, n: u32) {
        self.0 = (self.0.rotate_left(5) ^ u64::from(n)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    fn finish(&self) -> u64 {
        // La table lit les bits du haut et ceux du bas.
        self.0 ^ (self.0 >> 32)
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: ItemId,
    pub name: String,
    pub level: u16,
    pub kind: String,
    pub icon: u32,
    /// Vendu à la pièce, avec des jets différents.
    pub equipment: bool,
    pub(crate) folded: String,
}

#[derive(Clone, Debug)]
pub struct Recipe {
    pub item: ItemId,
    pub job: JobId,
    pub level: u16,
    /// Pourcentage de l'XP normale, quand l'objet en a un.
    pub xp_ratio: Option<u32>,
    pub ingredients: Vec<(ItemId, u64)>,
}

pub struct Catalog {
    pub version: String,
    pub jobs: BTreeMap<JobId, String>,
    /// Rangés par numéro.
    items: Vec<Item>,
    recipes: Vec<Recipe>,
    /// Rang de l'objet et de sa recette d'après son numéro : ils sont cherchés des centaines de milliers de fois par classement.
    places: Vec<(u16, u16)>,
    /// Nom simplifié de la panoplie et ses pièces fabricables.
    sets: HashMap<String, Vec<ItemId>>,
    /// Rangs des objets dans l'ordre de leur nom. Entre homonymes, celui qui se fabrique, puis le plus petit numéro.
    by_name: Vec<u16>,
}

/// Aucun objet, ou aucune recette.
const NOWHERE: u16 = u16::MAX;

#[derive(Deserialize)]
struct Raw {
    version: String,
    kinds: Vec<String>,
    jobs: BTreeMap<JobId, String>,
    items: Vec<(ItemId, String, u16, usize, u32, u8)>,
    recipes: Vec<(ItemId, JobId, u16, i32, Vec<u32>)>,
    sets: Vec<(String, Vec<ItemId>)>,
}

/// Minuscules sans accents ni ponctuation, pour comparer des noms.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.to_lowercase().chars() {
        match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => out.push('a'),
            'é' | 'è' | 'ê' | 'ë' => out.push('e'),
            'î' | 'ï' | 'í' => out.push('i'),
            'ô' | 'ö' | 'ó' => out.push('o'),
            'ù' | 'û' | 'ü' | 'ú' => out.push('u'),
            'ç' => out.push('c'),
            'ñ' => out.push('n'),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            c if c.is_alphanumeric() => out.push(c),
            _ if !out.ends_with(' ') => out.push(' '),
            _ => {}
        }
    }
    out.trim().to_string()
}

impl Catalog {
    /// Le même pour toute l'appli : il est lourd à lire et à garder.
    pub fn shared() -> Arc<Self> {
        static ONE: OnceLock<Arc<Catalog>> = OnceLock::new();
        ONE.get_or_init(|| Arc::new(Self::embedded())).clone()
    }

    /// Catalogue fourni avec l'appli, fabriqué par `tools/catalogue.py`.
    pub fn embedded() -> Self {
        let raw: Raw = serde_json::from_str(include_str!("../data/catalogue.json")).expect("catalogue fourni valide");
        let items = raw.items.into_iter().map(|(id, name, level, kind, icon, equipment)| {
            let folded = fold(&name);
            Item { id, name, level, kind: raw.kinds[kind].clone(), icon, equipment: equipment == 1, folded }
        });
        let recipes = raw.recipes.into_iter().map(|(item, job, level, ratio, list)| {
            let ingredients = list.as_chunks::<2>().0.iter().map(|&[id, n]| (id, u64::from(n))).collect();
            Recipe { item, job, level, xp_ratio: u32::try_from(ratio).ok(), ingredients }
        });
        let (mut items, mut recipes): (Vec<Item>, Vec<Recipe>) = (items.collect(), recipes.collect());
        items.sort_unstable_by_key(|i| i.id);
        recipes.sort_unstable_by_key(|r| r.item);
        let last = items.iter().map(|i| i.id).chain(recipes.iter().map(|r| r.item)).max().unwrap_or(0);
        let mut places = vec![(NOWHERE, NOWHERE); last as usize + 1];
        items.iter().zip(0..).for_each(|(i, at)| places[i.id as usize].0 = at);
        recipes.iter().zip(0..).for_each(|(r, at)| places[r.item as usize].1 = at);
        let mut by_name: Vec<u16> = (0..items.len() as u16).collect();
        by_name.sort_unstable_by_key(|at| {
            let i = &items[usize::from(*at)];
            (&i.folded, places[i.id as usize].1 == NOWHERE, i.id)
        });
        let sets = raw.sets.into_iter().map(|(name, ids)| (fold(&name), ids)).collect();
        Self { version: raw.version, jobs: raw.jobs, items, recipes, places, sets, by_name }
    }

    pub fn item(&self, id: ItemId) -> Option<&Item> {
        self.items.get(usize::from(self.places.get(id as usize)?.0))
    }

    pub fn recipe(&self, id: ItemId) -> Option<&Recipe> {
        self.recipes.get(usize::from(self.places.get(id as usize)?.1))
    }

    pub fn recipes(&self) -> impl Iterator<Item = &Recipe> {
        self.recipes.iter()
    }

    pub fn items(&self) -> impl Iterator<Item = &Item> + Clone {
        self.items.iter()
    }

    /// Objet portant exactement ce nom, sans tenir compte des accents ni des majuscules.
    pub fn named(&self, name: &str) -> Option<&Item> {
        let name = fold(name);
        let item = |at: &u16| &self.items[usize::from(*at)];
        let first = self.by_name.partition_point(|at| item(at).folded < name);
        self.by_name.get(first).map(item).filter(|i| i.folded == name)
    }

    /// Pièces fabricables d'une panoplie.
    pub fn set(&self, name: &str) -> Option<&[ItemId]> {
        self.sets.get(&fold(name)).map(Vec::as_slice)
    }

    /// Objets dont le nom contient chaque mot. Le nom exact puis les débuts de nom passent devant.
    pub fn search(&self, text: &str, craftable: bool, limit: usize) -> Vec<&Item> {
        let query = fold(text);
        if query.is_empty() {
            return Vec::new();
        }
        let words: Vec<&str> = query.split(' ').collect();
        let mut found: Vec<&Item> = self
            .items
            .iter()
            .filter(|i| !craftable || self.recipe(i.id).is_some())
            .filter(|i| words.iter().all(|w| i.folded.contains(w)))
            .collect();
        found.sort_by_key(|i| (i.folded != query, !i.folded.starts_with(&query), i.folded.len(), &i.folded, i.id));
        found.truncate(limit);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tout_ce_qui_se_vend_est_connu() {
        let c = Catalog::embedded();
        for (id, name, gear) in [(468, "Pain d'Incarnam", false), (283, "Potion de Soin", false), (548, "Potion de Rappel", false), (797, "Puissant Parchemin de Force", false), (2469, "Gelano", true), (739, "Dofus Turquoise", true)] {
            let item = c.item(id).unwrap_or_else(|| panic!("{name}"));
            assert_eq!((item.name.as_str(), item.equipment), (name, gear));
        }
        assert!(c.item(12736).is_none(), "les Kolizétons ne se vendent pas");
    }
    #[test]
    fn un_homonyme_qui_se_fabrique_passe_devant() {
        let c = Catalog::embedded();
        for i in c.items() {
            let rank = |o: &Item| (c.recipe(o.id).is_none(), o.id);
            let best = c.items().filter(|o| o.folded == i.folded).min_by_key(|o| rank(o)).unwrap();
            assert_eq!(c.named(&i.name).map(|n| n.id), Some(best.id), "{}", i.name);
        }
        assert!(c.named("rien de tel").is_none() && c.named("").is_none() && c.named("zzzz").is_none());
    }
    #[test]
    fn un_numero_inconnu_ne_donne_rien() {
        let c = Catalog::embedded();
        let last = c.items().map(|i| i.id).max().unwrap();
        for id in [0, last + 1, ItemId::MAX] {
            assert!(c.item(id).is_none() && c.recipe(id).is_none());
        }
        assert!(c.items().all(|i| c.item(i.id).unwrap().id == i.id));
        assert!(c.recipes().all(|r| c.recipe(r.item).unwrap().item == r.item));
        assert!(Arc::ptr_eq(&Catalog::shared(), &Catalog::shared()));
    }
    #[test]
    fn catalogue_complet() {
        let c = Catalog::embedded();
        assert_eq!(c.version, GAME_VERSION);
        assert_eq!(c.recipes().count(), 4768);
        for r in c.recipes() {
            assert!(c.item(r.item).is_some() && c.jobs.contains_key(&r.job) && !r.ingredients.is_empty());
            assert!(r.ingredients.iter().all(|(i, n)| c.item(*i).is_some() && *n > 0));
        }
    }
    #[test]
    fn recette_connue() {
        let c = Catalog::embedded();
        let gelano = &c.search("gelano", true, 5)[0];
        assert_eq!((gelano.name.as_str(), gelano.level, gelano.equipment), ("Gelano", 60, true));
        let r = c.recipe(gelano.id).unwrap();
        assert_eq!((c.jobs[&r.job].as_str(), r.level, r.ingredients.len()), ("Bijoutier", 60, 8));
        assert_eq!(r.ingredients[0].1, 50);
        assert_eq!(r.xp_ratio, None);
    }
    #[test]
    fn recherche_sans_accent_et_par_morceaux() {
        let c = Catalog::embedded();
        let names = |q: &str, craft| c.search(q, craft, 8).iter().map(|i| i.name.clone()).collect::<Vec<_>>();
        assert!(names("ecailles ouroboulos", false).contains(&"Écailles d'Ouroboulos".to_string()));
        assert!(names("ecailles ouroboulos", true).is_empty(), "une ressource sans recette");
        assert_eq!(names("GELANO", true)[0], "Gelano");
        assert_eq!(names("fer", false)[0], "Fer", "le nom exact passe devant");
        assert!(names("   ", false).is_empty());
        assert_eq!(names("anneau", true).len(), 8);
    }
}
