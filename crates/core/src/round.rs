//! Tournée : une liste d'objets à passer en revue dans l'HDV. Le nom du prochain est copié, et l'achat vu dans le jeu fait
//! passer au suivant.

use crate::catalog::ItemId;
use crate::cost;
use crate::prices::{Offer, LOTS};
use crate::screen::ChatTrade;
use crate::trades::{State, Trade};
use crate::workshop::{ItemView, Workshop};
use serde::Serialize;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Un achat plus ancien était dans le chat avant d'être fait : il est déjà compté.
const FRESH: i64 = 3;

/// Des lots d'une même taille, et le prix d'un seul.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Pile {
    pub size: u32,
    pub count: u64,
    pub price: Option<u64>,
}

/// Une étape : un objet.
#[derive(Clone, Debug, Serialize)]
pub struct Leg {
    pub item: ItemView,
    /// Ce qu'il en reste à prendre.
    pub quantity: u64,
    /// Les plus gros lots d'abord.
    pub lots: Vec<Pile>,
    pub total: Option<u64>,
    /// D'après un prix moyen, ou le relevé d'un autre joueur.
    pub estimated: bool,
    pub old: bool,
}

/// Découpe en gros lots d'abord, comme le jeu la propose.
fn greedy(mut quantity: u64, gear: bool) -> Vec<(u32, u64)> {
    let mut lots = Vec::new();
    for size in LOTS.into_iter().rev().filter(|size| !gear || *size == 1) {
        let count = quantity / u64::from(size);
        quantity %= u64::from(size);
        if count > 0 {
            lots.push((size, count));
        }
    }
    lots
}

/// Famille d'HDV. Le jeu ne la dit pas : une erreur ne change que l'ordre des étapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum House {
    Gear,
    Creatures,
    Runes,
    Consumables,
    Resources,
}

fn house(item: &ItemView) -> House {
    let kind = item.kind.as_str();
    let starts = |list: &[&str]| list.iter().any(|k| kind.starts_with(k));
    if starts(&["Familier", "Montilier", "Dragodinde", "Muldo", "Volkorne", "Monture"]) {
        House::Creatures
    } else if item.equipment {
        House::Gear
    } else if starts(&["Rune", "Orbe de forgemagie", "Potion de forgemagie"]) {
        House::Runes
    } else if starts(&["Potion", "Pain", "Friandise", "Bière", "Boisson", "Parchemin", "Viande comestible", "Poisson comestible", "Objet utilisable", "Fée d'artifice"]) {
        House::Consumables
    } else {
        House::Resources
    }
}

#[derive(Clone, Debug)]
struct Want {
    item: ItemView,
    /// À posséder à la fin.
    total: u64,
    /// Plus petite quantité vue en stock depuis le départ.
    base: u64,
    /// Achats vus depuis le départ.
    seen: u64,
}

impl Want {
    /// Le stock du jeu et les achats vus arrivent dans un ordre quelconque : le même achat n'est compté qu'une fois.
    fn owned(&self, stock: u64) -> u64 {
        stock.max(self.base + self.seen)
    }
}

fn held(shop: &Workshop, item: ItemId) -> u64 {
    shop.prefs().stock.get(&item).copied().unwrap_or(0)
}

/// Tournée de courses. La liste est celle du départ : un prix qui change en route ne fait pas abandonner l'objet affiché.
#[derive(Clone, Debug)]
pub struct Buying(Vec<Want>);

impl Buying {
    /// D'un HDV à l'autre, et dans chacun ce qui demande le moins d'achats d'abord.
    pub fn start(shop: &Workshop, now: i64) -> Self {
        let mut list: Vec<(House, u64, Want)> = Vec::new();
        for line in shop.shopping(now).buy {
            let base = held(shop, line.item.id);
            let lots = if line.cost.lots.is_empty() { greedy(line.quantity, line.item.equipment) } else { line.cost.lots };
            list.push((house(&line.item), lots.iter().map(|l| l.1).sum(), Want { item: line.item, total: base + line.quantity, base, seen: 0 }));
        }
        let mut efforts: BTreeMap<House, u64> = BTreeMap::new();
        for (house, effort, _) in &list {
            *efforts.entry(*house).or_default() += effort;
        }
        list.sort_by(|(ha, a, wa), (hb, b, wb)| (efforts[ha], ha, a, &wa.item.name).cmp(&(efforts[hb], hb, b, &wb.item.name)));
        Self(list.into_iter().map(|(.., want)| want).collect())
    }

    /// Un achat vu dans le jeu. Rend la quantité possédée ensuite, si l'objet est dans la tournée.
    pub fn bought(&mut self, shop: &Workshop, item: ItemId, quantity: u64) -> Option<u64> {
        let want = self.0.iter_mut().find(|w| w.item.id == item)?;
        want.seen += quantity;
        Some(want.owned(held(shop, item)))
    }

    /// Passe l'objet en cours.
    pub fn skip(&mut self) {
        if !self.0.is_empty() {
            self.0.remove(0);
        }
    }

    /// Le joueur préfère commencer par celui-ci.
    pub fn take(&mut self, item: ItemId) {
        if let Some(at) = self.0.iter().position(|w| w.item.id == item) {
            self.0[..=at].rotate_right(1);
        }
    }

    /// Retire ce qui est acheté.
    pub fn settle(&mut self, shop: &Workshop) {
        self.0.retain_mut(|w| {
            let stock = held(shop, w.item.id);
            w.base = w.base.min(stock);
            w.owned(stock) < w.total
        });
    }

    pub fn legs(&self, shop: &Workshop, now: i64) -> Vec<Leg> {
        self.0.iter().map(|w| leg(shop, w, now)).collect()
    }
    pub fn first(&self, shop: &Workshop, now: i64) -> Option<Leg> {
        self.0.first().map(|w| leg(shop, w, now))
    }
}

fn leg(shop: &Workshop, want: &Want, now: i64) -> Leg {
    let (id, gear) = (want.item.id, want.item.equipment);
    let quantity = want.total.saturating_sub(want.owned(held(shop, id)));
    let offers: Vec<Offer> = shop.offers(id).into_iter().filter(|o| !gear || o.lot == 1).collect();
    let average = shop.average(id);
    let bought = cost::buy(&offers, quantity);
    let sizes = bought.as_ref().map_or_else(|| greedy(quantity, gear), |p| p.lots.clone());
    let offer = |size: u32| offers.iter().find(|o| o.lot == size);
    let guess = |size: u32| average.map(|a| a.price.saturating_mul(u64::from(size)));
    let used: Vec<&Offer> = if bought.is_some() { sizes.iter().filter_map(|(size, _)| offer(*size)).collect() } else { average.iter().collect() };
    Leg {
        item: want.item.clone(),
        quantity,
        lots: sizes.iter().map(|(size, count)| Pile { size: *size, count: *count, price: offer(*size).map(|o| o.price).or_else(|| guess(*size)) }).collect(),
        total: bought.as_ref().map(|p| p.total).or_else(|| average.map(|a| a.price.saturating_mul(quantity))),
        estimated: bought.is_none() || used.iter().any(|o| o.shared),
        old: used.iter().any(|o| now - o.at > shop.prefs().old_after * 3600),
    }
}

/// Achats que le chat vient d'annoncer. `new` : ce que le journal a ajouté d'après `chat`. `local` : heure du joueur.
pub fn just_bought(new: &[Trade], chat: &[ChatTrade], local: i64) -> Vec<(ItemId, u64)> {
    let age = |c: &ChatTrade| (local.div_euclid(60) - i64::from(c.minute)).rem_euclid(1440);
    let fresh = |t: &&Trade| {
        t.state == State::Bought
            && chat.iter().any(|c| c.bought && (c.item, c.quantity, c.price) == (t.item, t.quantity, t.price) && (age(c) <= FRESH || age(c) >= 1440 - FRESH))
    };
    new.iter().filter(fresh).map(|t| (t.item, t.quantity)).collect()
}

/// Ce que le prix copié fait du presse-papiers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Price {
    /// Objet dont le prix y est.
    pub held: Option<ItemId>,
    /// Objet affiché dans l'onglet Vente : son prix y est, ou va y arriver.
    pub shown: Option<ItemId>,
    /// Prix copiés depuis le lancement.
    pub given: u64,
}

/// Le temps qu'un prix attendu arrive, ou que l'onglet Vente se ferme.
const CALM: Duration = Duration::from_secs(1);

/// Partage le presse-papiers avec le prix copié, qui passe toujours devant.
#[derive(Debug, Default)]
pub struct Clip {
    name: Option<String>,
    /// Prix copiés quand ce nom l'a été.
    given: u64,
    /// Depuis quand aucun prix n'y est, ni attendu.
    free: Option<Instant>,
    asked: bool,
}

impl Clip {
    /// Le joueur vient de le demander : le nom passe devant tout.
    pub fn ask(&mut self) {
        self.asked = true;
    }

    /// Faut-il copier ce nom maintenant ? `spent` : objet dont il ne reste rien à vendre, son prix ne sert plus. `text` : ce
    /// que contient le presse-papiers, lu seulement si un prix a pris la place du nom.
    pub fn wants(&mut self, name: &str, price: Price, spent: impl Fn(ItemId) -> bool, text: impl FnOnce() -> Option<String>, now: Instant) -> bool {
        if self.asked {
            return true;
        }
        if price.held.into_iter().chain(price.shown).any(|item| !spent(item)) {
            self.free = None;
            return false;
        }
        let free = *self.free.get_or_insert(now);
        if self.name.as_deref() != Some(name) {
            return true;
        }
        if price.given == self.given {
            return false;
        }
        if price.held.is_some() {
            return true;
        }
        if now.saturating_duration_since(free) < CALM {
            return false;
        }
        match text() {
            // Le prix a été retiré : la place est libre.
            Some(text) if text.is_empty() => true,
            // Le joueur a copié autre chose : à lui de reprendre le nom.
            Some(_) => {
                self.given = price.given;
                false
            }
            None => {
                self.free = Some(now);
                false
            }
        }
    }

    pub fn wrote(&mut self, name: &str, given: u64) {
        *self = Self { name: Some(name.into()), given, free: None, asked: false };
    }

    /// Fin de la tournée. Rend le nom à retirer, s'il est encore là.
    pub fn end(&mut self) -> Option<String> {
        std::mem::take(self).name
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trades::{TradeChange, Trades};

    const NOW: i64 = 1_000_000;

    struct Bench {
        shop: Workshop,
        dir: tempfile::TempDir,
    }
    fn bench() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        Bench { shop: Workshop::open(dir.path()).0, dir }
    }
    impl Bench {
        /// À acheter, avec les prix de ses lots.
        fn want(&mut self, name: &str, quantity: u64, offers: &[(u32, u64)]) -> ItemId {
            let id = self.shop.catalog.named(name).unwrap().id;
            self.shop.set_basket(id, quantity);
            self.shop.exact(id, &offers.iter().map(|(l, p)| (*l, Some(*p))).collect(), None, NOW).unwrap();
            id
        }
    }
    fn names(b: &Buying, shop: &Workshop) -> Vec<String> {
        b.legs(shop, NOW).into_iter().map(|l| l.item.name).collect()
    }
    fn lots(leg: &Leg) -> Vec<(u32, u64, Option<u64>)> {
        leg.lots.iter().map(|p| (p.size, p.count, p.price)).collect()
    }

    #[test]
    fn un_hdv_apres_l_autre_et_le_plus_court_d_abord() {
        let mut b = bench();
        b.want("Fer", 124, &[(1, 60), (10, 500), (100, 4000)]);
        b.want("Sable Fin", 10, &[(10, 500)]);
        b.want("Rune Fo", 3, &[(1, 90)]);
        // Jamais vu : gros lots d'abord, comme le jeu.
        b.want("Orge", 30, &[]);
        let tour = Buying::start(&b.shop, NOW);
        assert_eq!(names(&tour, &b.shop), ["Rune Fo", "Sable Fin", "Orge", "Fer"]);
        let legs = tour.legs(&b.shop, NOW);
        assert_eq!((lots(&legs[3]), legs[3].total, legs[3].estimated), (vec![(100, 1, Some(4000)), (10, 2, Some(500)), (1, 4, Some(60))], Some(5240), false));
        assert_eq!((lots(&legs[2]), legs[2].total, legs[2].estimated), (vec![(10, 3, None)], None, true));
    }
    #[test]
    fn un_achat_vu_fait_avancer_une_seule_fois() {
        let mut b = bench();
        let iron = b.want("Fer", 120, &[(10, 500), (100, 4000)]);
        let sand = b.want("Sable Fin", 200, &[(100, 500)]);
        b.shop.set_stock(iron, 10);
        let mut tour = Buying::start(&b.shop, NOW);
        assert_eq!(names(&tour, &b.shop), ["Fer", "Sable Fin"]);
        // Le jeu met le stock à jour, puis annonce l'achat.
        b.shop.set_stock(iron, 110);
        tour.settle(&b.shop);
        assert_eq!(tour.bought(&b.shop, iron, 100), Some(110));
        tour.settle(&b.shop);
        assert_eq!(tour.first(&b.shop, NOW).map(|l| (l.quantity, lots(&l))), Some((10, vec![(10, 1, Some(500))])), "le reste seulement");
        // Lu dans le chat, sans stock à jour.
        assert_eq!(tour.bought(&b.shop, iron, 10), Some(120));
        tour.settle(&b.shop);
        assert_eq!(names(&tour, &b.shop), ["Sable Fin"]);
        assert_eq!(tour.bought(&b.shop, iron, 10), None, "déjà fini");
        // Le stock montre qu'il en a déjà assez, même sans achat vu.
        b.shop.set_stock(sand, 500);
        tour.settle(&b.shop);
        assert!(tour.first(&b.shop, NOW).is_none(), "finie toute seule");
    }
    #[test]
    fn passer_et_garder_la_liste_du_depart() {
        let mut b = bench();
        let sub = b.shop.catalog.named("Substrat de Fascine").unwrap().id;
        b.want("Sable Fin", 1, &[(1, 5)]);
        b.shop.set_basket(sub, 1);
        b.shop.apply(crate::workshop::Change::Force { item: sub, way: Some(cost::Force::Buy) });
        let mut tour = Buying::start(&b.shop, NOW);
        assert_eq!(names(&tour, &b.shop), ["Sable Fin", "Substrat de Fascine"]);
        tour.take(sub);
        assert_eq!(names(&tour, &b.shop), ["Substrat de Fascine", "Sable Fin"]);
        tour.take(b.shop.catalog.named("Sable Fin").unwrap().id);
        tour.skip();
        // Le calcul préfère maintenant le fabriquer : la tournée ne change pas d'avis en route.
        b.shop.apply(crate::workshop::Change::Force { item: sub, way: None });
        tour.settle(&b.shop);
        assert_eq!(names(&tour, &b.shop), ["Substrat de Fascine"]);
        tour.skip();
        tour.skip();
        assert!(tour.legs(&b.shop, NOW).is_empty());
    }
    #[test]
    fn prix_moyen_et_vieux_prix_sont_dits() {
        let mut b = bench();
        let iron = b.want("Fer", 30, &[]);
        b.shop.exact(iron, &BTreeMap::new(), Some(60), NOW).unwrap();
        let tour = Buying::start(&b.shop, NOW);
        let leg = tour.first(&b.shop, NOW + 2 * 86_400).unwrap();
        assert_eq!((lots(&leg), leg.total, leg.estimated, leg.old), (vec![(10, 3, Some(600))], Some(1800), true, true));
    }
    #[test]
    fn seuls_les_achats_tout_juste_ecrits_dans_le_chat_comptent() {
        let b = bench();
        let mut book = Trades::open(b.dir.path()).0;
        let chat = |quantity, minute| ChatTrade { item: 312, quantity, price: 500, bought: true, minute };
        // 0 h 01 : une ligne de 23 h 59 vient d'être écrite, celle de 22 h était là avant.
        let (local, now) = (100 * 86_400 + 60, 100 * 86_400);
        let lines = [chat(10, 1439), chat(100, 1320), ChatTrade { bought: false, ..chat(1, 0) }];
        book.apply(TradeChange::Buy { item: 312, quantity: 7, price: 500 }, 0, now).unwrap();
        book.follow_chat(&lines, "Kiwi-Bleu", 0, now, local).unwrap();
        assert_eq!(just_bought(book.all(), &lines, local), [(312, 10)]);
    }

    /// Presse-papiers et prix copié, comme en jeu.
    struct Desk {
        clip: Clip,
        price: Price,
        text: String,
        start: Instant,
    }
    impl Desk {
        fn new() -> Self {
            Self { clip: Clip::default(), price: Price::default(), text: String::new(), start: Instant::now() }
        }
        fn turn(&mut self, name: &str, ms: u64) {
            self.spent(name, ms, &[]);
        }
        fn spent(&mut self, name: &str, ms: u64, spent: &[ItemId]) {
            if self.clip.wants(name, self.price, |i| spent.contains(&i), || Some(self.text.clone()), self.start + Duration::from_millis(ms)) {
                self.clip.wrote(name, self.price.given);
                (self.text, self.price.held) = (name.into(), None);
            }
        }
        fn price(&mut self, item: ItemId, text: &str) {
            self.price = Price { held: Some(item), shown: Some(item), given: self.price.given + 1 };
            self.text = text.into();
        }
    }

    #[test]
    fn le_prix_copie_passe_devant_et_le_nom_revient_apres() {
        let mut d = Desk::new();
        d.turn("Fer", 0);
        assert_eq!(d.text, "Fer");
        d.price(7, "499");
        for ms in [100, 5000] {
            d.turn("Fer", ms);
            assert_eq!(d.text, "499");
        }
        d.turn("Orge", 5100);
        assert_eq!(d.text, "499", "même pour un nouveau nom");
        // Un clic retire le prix, le suivant arrive.
        (d.price.held, d.text) = (None, String::new());
        d.turn("Fer", 5200);
        assert_eq!(d.text, "", "un prix est attendu");
        d.price.shown = None;
        d.turn("Fer", 5300);
        assert_eq!(d.text, "", "peut-être seulement caché");
        d.turn("Fer", 6400);
        assert_eq!(d.text, "Fer");
    }
    #[test]
    fn ce_que_le_joueur_copie_reste() {
        let mut d = Desk::new();
        d.turn("Fer", 0);
        d.text = "Bonjour".into();
        d.turn("Fer", 5000);
        assert_eq!(d.text, "Bonjour");
        d.price(7, "499");
        (d.price.held, d.price.shown, d.text) = (None, None, "Bonjour".into());
        for ms in [5100, 9000, 12_000] {
            d.turn("Fer", ms);
            assert_eq!(d.text, "Bonjour");
        }
        d.turn("Orge", 12_100);
        assert_eq!(d.text, "Orge", "un achat vient d'être vu : c'est le suivant qu'il lui faut");
        assert_eq!(d.clip.end().as_deref(), Some("Orge"));
        assert_eq!(d.clip.end(), None);
    }
    #[test]
    fn demande_par_le_joueur_ou_prix_qui_ne_sert_plus() {
        let mut d = Desk::new();
        d.price(7, "499");
        d.clip.ask();
        d.turn("Fer", 0);
        assert_eq!(d.text, "Fer", "le bouton passe devant");
        d.price(7, "498");
        d.spent("Fer", 100, &[7]);
        assert_eq!(d.text, "Fer", "tout est en vente : ce prix ne sert plus");
        d.price(8, "12");
        d.spent("Fer", 200, &[7]);
        assert_eq!(d.text, "12");
    }
}
