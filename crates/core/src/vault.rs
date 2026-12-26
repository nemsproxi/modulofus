//! Kamas en banque : le jeu y verse le prix de chaque lot vendu et le joueur en dépose, mais rien ne dit jamais combien il y en a.

use crate::files;
use crate::prices::World;
use crate::trades::{State, Trade};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Écart, en secondes, entre les deux côtés d'un échange.
pub const LINK: i64 = 60;
/// Kamas sortis d'un coup, sans raison connue : à partir d'ici, ils sont peut-être en banque. En dessous, c'est une dépense.
pub const BIG: u64 = 100_000;
/// Ce qui est plus récent peut encore se compléter : ce n'est pas encore noté.
const SETTLED: i64 = 120;
/// Au-delà, une vente notée ne revient plus en arrière.
const KEPT: i64 = 30 * 86_400;

/// Un dépôt retiré sert encore à la courbe des jours où il était en banque.
const SHOWN: i64 = 100 * 86_400;
/// Sans rien de nouveau, le fichier n'est pas réécrit plus souvent.
const REWRITTEN: i64 = 3600;

/// Ce qui explique un changement de kamas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    #[default]
    Unknown,
    /// Achat, ou taxe de mise en vente.
    Paid,
    /// Donné à un autre personnage du joueur, ou reçu de lui.
    Given,
    /// Plusieurs changements réunis.
    Folded,
}

impl Why {
    pub fn unknown(&self) -> bool {
        *self == Why::Unknown
    }
}

/// Kamas du sac qui montent ou qui baissent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Move {
    pub name: String,
    pub at: i64,
    /// Rang, toujours croissant même si l'horloge du PC recule.
    pub n: i64,
    pub change: i64,
    /// Rien n'était suivi juste avant : il a pu se passer autre chose entre les deux montants.
    pub cut: bool,
    pub why: Why,
}

/// Kamas sortis d'un sac sans raison connue, en une fois.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Out {
    pub name: String,
    pub at: i64,
    /// Rang de ce mouvement.
    pub n: i64,
    pub amount: u64,
    /// Retirés à ce moment-là.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
    /// En banque : le joueur l'a dit, ou ils en sont revenus. Sinon, il n'a pas encore répondu.
    #[serde(default)]
    pub banked: bool,
}

/// Ce qu'un personnage avait hors de son sac à cet instant : en banque, puis sans réponse du joueur.
pub fn lying(outs: &[Out], name: &str, at: i64) -> [u64; 2] {
    let there = outs.iter().filter(|o| o.name == name && o.at <= at && o.until.is_none_or(|until| at < until));
    there.fold([0, 0], |[kept, unsure], o| if o.banked { [kept + o.amount, unsure] } else { [kept, unsure + o.amount] })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Banks {
    pub by: BTreeMap<String, Bank>,
    pub outs: Vec<Out>,
}

/// Ce qu'un personnage a sans doute en banque.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bank {
    /// Argent de ses ventes.
    pub sales: u64,
    /// Déposés, d'après le joueur.
    pub kept: u64,
    /// Sortis de son sac : déposés ou dépensés, seul le joueur le sait.
    pub unsure: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    /// Tout est compté jusque-là.
    at: i64,
    amounts: BTreeMap<String, u64>,
    /// Ventes comptées, et leur prix.
    sales: BTreeMap<u32, u64>,
    /// Rang du dernier mouvement compté. L'heure ne suffit pas : l'horloge peut reculer, et tout serait compté deux fois.
    upto: Option<i64>,
    outs: Vec<Out>,
}

enum What {
    Sold(u32, u64),
    Came(u64),
    Left(u64),
    /// Reçus d'un autre de ses personnages.
    Given(u64),
    Cut,
}

pub struct Vault {
    path: PathBuf,
    saved: Saved,
    /// Ce que dit le fichier s'arrête là.
    written: i64,
    /// Dernier rang vu, et quand ; puis celui d'au moins deux minutes avant.
    mark: (i64, i64),
    old: i64,
}

/// Tout ce que le jeu a dit et qui touche à la banque.
#[derive(Clone, Copy)]
pub struct Heard<'a> {
    pub trades: &'a [Trade],
    pub moves: &'a [Move],
    /// Serveur de jeu de chaque personnage.
    pub homes: &'a BTreeMap<String, World>,
}

impl Vault {
    /// Rien n'est supposé des ventes d'avant : leur argent a pu être retiré.
    pub fn open(dir: &Path, now: i64) -> Self {
        let path = dir.join("banque.json");
        let saved = files::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let mut saved = saved.unwrap_or(Saved { at: now, ..Saved::default() });
        saved.upto = saved.upto.or(Some(saved.at));
        let old = saved.upto();
        Self { path, saved, written: 0, mark: (old, now), old }
    }

    /// Le joueur a tout retiré. `here` : personnages concernés.
    pub fn empty(&mut self, heard: Heard, here: impl Fn(&str) -> bool, now: i64) -> Result<(), String> {
        self.answer(heard, now, |saved| {
            saved.amounts.retain(|name, _| !here(name));
            for out in saved.outs.iter_mut().filter(|o| o.banked && o.until.is_none() && here(&o.name)) {
                out.until = Some(now);
            }
        })
    }

    /// Le joueur dit où sont passés les kamas sortis des sacs : en banque, ou dépensés. Ceux déjà revenus ne sont pas concernés.
    pub fn settle(&mut self, heard: Heard, here: impl Fn(&str) -> bool, now: i64, banked: bool) -> Result<(), String> {
        self.answer(heard, now, |saved| {
            let asked = |o: &Out| !o.banked && here(&o.name);
            saved.outs.retain(|o| banked || !asked(o));
            saved.outs.iter_mut().filter(|o| asked(o)).for_each(|o| o.banked = true);
        })
    }

    fn answer(&mut self, heard: Heard, now: i64, change: impl FnOnce(&mut Saved)) -> Result<(), String> {
        self.follow(heard, now)?;
        // Ce qui vient de bouger est compté, pour ne pas revenir.
        self.saved.run(heard, now, |_| true);
        change(&mut self.saved);
        files::save(&self.path, &self.saved).map_err(|e| format!("Kamas en banque non enregistrés : {e}"))
    }

    /// Les mouvements de kamas utiles à `follow` commencent à ce rang.
    pub fn since(&self) -> i64 {
        self.saved.upto() + 1
    }

    /// Ce que chaque personnage a sans doute en banque.
    pub fn follow(&mut self, heard: Heard, now: i64) -> Result<Banks, String> {
        let before = self.saved.clone();
        // L'horloge du PC a pu reculer.
        self.saved.at = self.saved.at.min(now);
        if (now - self.mark.1).abs() >= SETTLED {
            self.old = self.mark.0;
            self.mark = (heard.moves.iter().map(|m| m.n).max().unwrap_or(self.old).max(self.old), now);
        }
        let old = self.old;
        // Une heure encore à venir ne dit pas depuis quand ce mouvement est là : son rang, si.
        self.saved.run(heard, now - SETTLED, |m| m.at <= now - SETTLED || m.at > now && m.n <= old);
        if self.saved != (Saved { at: self.saved.at, ..before }) || (self.saved.at - self.written).abs() > REWRITTEN {
            files::save(&self.path, &self.saved).map_err(|e| format!("Kamas en banque non enregistrés : {e}"))?;
            self.written = self.saved.at;
        }
        let mut live = self.saved.clone();
        live.run(heard, now, |_| true);
        let mut by: BTreeMap<String, Bank> = BTreeMap::new();
        live.amounts.into_iter().for_each(|(name, n)| by.entry(name).or_default().sales = n);
        for out in live.outs.iter().filter(|o| o.until.is_none()) {
            let bank = by.entry(out.name.clone()).or_default();
            *(if out.banked { &mut bank.kept } else { &mut bank.unsure }) += out.amount;
        }
        Ok(Banks { by, outs: live.outs })
    }
}

impl Saved {
    fn upto(&self) -> i64 {
        self.upto.unwrap_or(self.at)
    }

    /// `ready` : ce mouvement ne va plus changer. Les suivants l'attendent.
    fn run(&mut self, Heard { trades, moves, homes }: Heard, to: i64, ready: impl Fn(&Move) -> bool) {
        let mut moves: Vec<&Move> = moves.iter().filter(|m| m.n > self.upto()).collect();
        moves.sort_by_key(|m| m.n);
        let late = moves.split_off(moves.iter().position(|m| !ready(m)).unwrap_or(moves.len()));
        // Une vente ne passe pas devant un mouvement d'avant elle.
        let to = late.iter().map(|m| m.at - 1).min().map_or(to, |at| to.min(at));
        // Une vente déduite à tort : le lot était encore là, ou repris.
        for t in trades.iter().filter(|t| t.state != State::Sold) {
            if let Some(price) = self.sales.remove(&t.id) {
                let amount = self.amounts.entry(t.seller().to_string()).or_default();
                *amount = amount.saturating_sub(price);
            }
        }
        let span = |at: i64| at > self.at && at <= to;
        let sold = trades.iter().filter(|t| t.state == State::Sold && !t.seller().is_empty() && !self.sales.contains_key(&t.id));
        let sold = sold.filter_map(|t| t.closed_at.filter(|at| span(*at)).map(|at| (at, 0, t.seller(), What::Sold(t.id, t.price))));
        let mut events: Vec<(i64, i64, &str, What)> = sold.collect();
        let mut at = i64::MIN;
        for m in &moves {
            // Dans l'ordre où ils ont été notés, même si l'horloge a reculé entre deux.
            at = at.max(m.at.min(to));
            let name = m.name.as_str();
            match m.change {
                1.. if m.why == Why::Given => events.push((at, m.n, name, What::Given(m.change as u64))),
                _ if !m.why.unknown() => {}
                1.. => events.push((at, m.n, name, What::Came(m.change as u64))),
                // Sans suivi, ce sont peut-être des achats.
                _ if m.cut || m.change.unsigned_abs() < BIG => {}
                _ => events.push((at, m.n, name, What::Left(m.change.unsigned_abs()))),
            }
            // Il a pu tout retirer sans que rien ne le dise : seules les ventes annoncées à ce retour sont sûres.
            if m.cut {
                events.push((at, m.n, name, What::Cut));
            }
        }
        // Le tri garde l'ordre des mouvements de même heure.
        events.sort_by_key(|(at, n, ..)| (*at, *n));
        for (at, n, name, what) in events {
            match what {
                What::Cut => {
                    let new = |t: &&Trade| t.seller() == name && self.sales.contains_key(&t.id) && t.closed_at.is_some_and(|sold| (at - LINK..=at).contains(&sold));
                    let sure: u64 = trades.iter().filter(new).map(|t| t.price).sum();
                    if let Some(own) = self.amounts.get_mut(name) {
                        *own = sure.min(*own);
                    }
                }
                What::Sold(id, amount) => {
                    *self.amounts.entry(name.to_string()).or_default() += amount;
                    self.sales.insert(id, amount);
                }
                What::Came(amount) => self.take(name, amount, at, homes),
                What::Given(amount) => {
                    // Le joueur a pu répondre entre les deux côtés du don : ceux du donneur étaient déjà comptés.
                    let same = |o: &Out| o.until.is_none() && o.amount == amount && o.name != name && (o.n - n).abs() <= LINK;
                    if let Some(i) = self.outs.iter().rposition(same) {
                        self.back(i, amount, at);
                    }
                }
                What::Left(amount) => self.outs.push(Out { name: name.to_string(), at, n, amount, until: None, banked: false }),
            }
        }
        self.amounts.retain(|_, amount| *amount > 0);
        self.outs.retain(|o| o.until.is_none_or(|until| until > to - SHOWN));
        let recent = |id: &u32| trades.iter().any(|t| t.id == *id && t.closed_at.is_some_and(|at| at > to - KEPT));
        self.sales.retain(|id, _| recent(id));
        self.at = self.at.max(to);
        self.upto = moves.last().map(|m| m.n).or(self.upto);
    }

    /// Le reste d'un gros retrait vide la banque d'un autre personnage du même serveur : ceux d'un même compte la partagent. D'un
    /// serveur à l'autre, rien ne passe. Si l'un des deux n'est pas connu, seulement les kamas des ventes : mieux vaut les oublier que
    /// les compter deux fois.
    fn take(&mut self, name: &str, amount: u64, at: i64, homes: &BTreeMap<String, World>) {
        let home = |who: &str| homes.get(who).filter(|world| **world > 0);
        let near = |who: &str| who == name || home(who).is_some() && home(who) == home(name);
        let apart = |who: &str| home(who).is_some() && home(name).is_some() && home(who) != home(name);
        let mut lots: Vec<usize> = (0..self.outs.len()).filter(|i| self.outs[*i].until.is_none() && near(&self.outs[*i].name)).collect();
        // Ses dépôts d'abord, puis ceux que le joueur a confirmés, puis les derniers.
        lots.sort_by_key(|i| (self.outs[*i].name != name, !self.outs[*i].banked, Reverse(*i)));
        // Tout juste ce qui était sorti : il revient, ou un autre de ses personnages l'avait reçu sans être suivi.
        if let Some(i) = lots.iter().find(|i| self.outs[**i].amount == amount) {
            return self.back(*i, amount, at);
        }
        let mut left = amount;
        if let Some(own) = self.amounts.get_mut(name) {
            let part = left.min(*own);
            (*own, left) = (*own - part, left - part);
        }
        for (_, other) in self.amounts.iter_mut().filter(|(who, n)| who.as_str() != name && !apart(who) && **n > 0) {
            if left >= *other {
                left -= std::mem::take(other);
            }
        }
        // Un petit gain ne vient pas de ce qui a été déposé, sauf s'il vide tout.
        let all = |own: bool| lots.iter().map(|i| &self.outs[*i]).filter(|o| !own || o.name == name).map(|o| o.amount).sum::<u64>();
        if amount < BIG && left != all(true) && left != all(false) {
            return;
        }
        for i in lots {
            let part = left.min(self.outs[i].amount);
            if part > 0 {
                self.back(i, part, at);
                left -= part;
            }
        }
    }

    /// Une partie de ces kamas est revenue : ils étaient bien en banque jusque-là.
    fn back(&mut self, i: usize, amount: u64, at: i64) {
        let out = &mut self.outs[i];
        if amount < out.amount {
            out.amount -= amount;
            let part = Out { amount, until: Some(at), banked: true, ..out.clone() };
            self.outs.push(part);
        } else {
            (out.until, out.banked) = (Some(at), true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::purse::Purse;
    use crate::trades::{TradeChange, Trades};
    use crate::wire::{Listing, SALE_LASTS};

    const NOW: i64 = 1_800_000_000;

    struct Bench {
        book: Trades,
        purse: Purse,
        vault: Vault,
        homes: BTreeMap<String, World>,
        dir: tempfile::TempDir,
    }
    fn bench() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let mut purse = Purse::open(dir.path(), NOW - 1000, 0);
        for name in ["Kiwi-Bleu", "Prune", "Mangue"] {
            purse.record(name, 100_000_000, NOW - 1000).unwrap();
        }
        // Mangue joue ailleurs.
        let homes = [("Kiwi-Bleu", 295), ("Prune", 295), ("Mangue", 290)].map(|(name, world)| (name.to_string(), world)).into();
        Bench { book: Trades::open(dir.path()).0, purse, vault: Vault::open(dir.path(), NOW), homes, dir }
    }
    impl Bench {
        fn sell(&mut self, name: &str, price: u64, at: i64) {
            let uid = self.book.all().len() as u64 + 1;
            self.book.listed(&Listing { uid, item: 312, quantity: 100, price, left: SALE_LASTS }, &format!("{name}|1"), 0, at - 50).unwrap();
            assert!(self.book.sold(name, 312, 100, price, at).unwrap());
        }
        fn kamas(&mut self, name: &str, change: i64, at: i64) {
            let kamas = self.purse.amounts()[name].last.saturating_add_signed(change);
            self.purse.record(name, kamas, at).unwrap();
        }
        /// Revu après un moment sans suivi.
        fn again(&mut self, name: &str, change: i64, at: i64) {
            let others = self.purse.amounts();
            self.purse.pause();
            for (other, held) in others.iter().filter(|(other, _)| *other != name) {
                self.purse.held(other, held.last, at).unwrap();
            }
            self.kamas(name, change, at);
        }
        fn reopen(&mut self, now: i64) {
            self.purse = Purse::open(self.dir.path(), now, 0);
            self.vault = Vault::open(self.dir.path(), now);
        }
        fn see(&mut self, now: i64) -> Banks {
            let moves = self.purse.moves(self.vault.since());
            self.vault.follow(Heard { trades: self.book.all(), moves: &moves, homes: &self.homes }, now).unwrap()
        }
        fn bank(&mut self, now: i64) -> Vec<(String, u64)> {
            self.banks(now).into_iter().filter(|(_, b)| b.sales > 0).map(|(name, b)| (name, b.sales)).collect()
        }
        fn banks(&mut self, now: i64) -> BTreeMap<String, Bank> {
            self.see(now).by
        }
        /// Déposés d'après le joueur, puis sortis sans raison connue.
        fn put(&mut self, now: i64) -> [u64; 2] {
            self.banks(now).values().fold([0, 0], |[kept, unsure], b| [kept + b.kept, unsure + b.unsure])
        }
        fn settle(&mut self, now: i64, banked: bool) {
            let moves = self.purse.moves(self.vault.since());
            self.vault.settle(Heard { trades: self.book.all(), moves: &moves, homes: &self.homes }, |n| n != "Mangue", now, banked).unwrap();
        }
        fn empty(&mut self, now: i64, here: impl Fn(&str) -> bool) {
            let moves = self.purse.moves(self.vault.since());
            self.vault.empty(Heard { trades: self.book.all(), moves: &moves, homes: &self.homes }, here, now).unwrap();
        }
    }
    fn is(name: &str, amount: u64) -> Vec<(String, u64)> {
        vec![(name.into(), amount)]
    }

    #[test]
    fn une_vente_va_en_banque_jusqu_a_ce_qu_on_la_retire() {
        let mut b = bench();
        b.sell("Kiwi-Bleu", 7000, NOW - 500);
        assert!(b.bank(NOW).is_empty(), "avant l'installation : peut-être déjà retirés");
        b.sell("Kiwi-Bleu", 5000, NOW + 10);
        assert_eq!(b.bank(NOW + 11), is("Kiwi-Bleu", 5000), "tout de suite");
        assert_eq!(b.bank(NOW + 1000), is("Kiwi-Bleu", 5000), "une seule fois");
        b.kamas("Kiwi-Bleu", -300, NOW + 1010);
        b.kamas("Kiwi-Bleu", 2000, NOW + 1020);
        assert_eq!(b.bank(NOW + 1021), is("Kiwi-Bleu", 3000));
        b.vault = Vault::open(b.dir.path(), NOW + 1022);
        assert_eq!(b.bank(NOW + 5000), is("Kiwi-Bleu", 3000), "retrouvé au redémarrage");
        b.kamas("Kiwi-Bleu", 9000, NOW + 5010);
        // Retirés avant : ils ne prennent rien sur la vente suivante.
        b.sell("Kiwi-Bleu", 400, NOW + 5020);
        assert_eq!(b.bank(NOW + 9000), is("Kiwi-Bleu", 400), "jamais moins que rien");
    }
    #[test]
    fn un_echange_entre_ses_personnages_ne_vient_pas_de_la_banque() {
        let mut b = bench();
        b.sell("Kiwi-Bleu", 5000, NOW + 10);
        b.kamas("Kiwi-Bleu", 1000, NOW + 300);
        b.kamas("Prune", -1000, NOW + 302);
        assert_eq!(b.bank(NOW + 1000), is("Kiwi-Bleu", 5000));
        // Prune, du même compte, retire tout. Un petit gain, lui, ne dit rien.
        b.kamas("Prune", 40, NOW + 1010);
        assert_eq!(b.bank(NOW + 2000), is("Kiwi-Bleu", 5000));
        b.kamas("Prune", 5000, NOW + 2010);
        assert!(b.bank(NOW + 3000).is_empty());
    }
    #[test]
    fn une_vente_deduite_a_tort_est_reprise() {
        let mut b = bench();
        let lot = Listing { uid: 9, item: 312, quantity: 100, price: 5000, left: SALE_LASTS };
        b.book.listed(&lot, "Kiwi-Bleu|1", 0, NOW).unwrap();
        b.book.listings(&[], "Kiwi-Bleu|1", 0, NOW + 10, false).unwrap();
        assert_eq!(b.bank(NOW + 1000), is("Kiwi-Bleu", 5000));
        let id = b.book.all()[0].id;
        b.book.apply(TradeChange::NotSold(id), 0, NOW + 1010).unwrap();
        assert!(b.bank(NOW + 1011).is_empty());
    }
    #[test]
    fn ce_qui_n_a_pas_ete_suivi_ne_se_devine_pas() {
        let mut b = bench();
        b.sell("Kiwi-Bleu", 1_000_000, NOW + 10);
        b.sell("Prune", 700, NOW + 20);
        assert_eq!(b.bank(NOW + 1000).len(), 2);
        // ModuloFus fermé, il retire tout et en dépense une partie. Au retour, une vente est annoncée.
        let back = NOW + 90_000;
        b.sell("Kiwi-Bleu", 5000, back - 1);
        b.again("Kiwi-Bleu", 100_000, back);
        let left = [is("Kiwi-Bleu", 5000), is("Prune", 700)].concat();
        assert_eq!(b.bank(back + 1), left);
        assert_eq!(b.bank(back + 9000), left);
        // Suivi, un simple achat ne dit rien.
        b.kamas("Kiwi-Bleu", -900, back + 9010);
        assert_eq!(b.bank(back + 9900), left);
    }
    #[test]
    fn remis_a_zero_par_le_joueur() {
        let mut b = bench();
        b.sell("Kiwi-Bleu", 5000, NOW + 10);
        b.sell("Mangue", 700, NOW + 10);
        b.sell("Kiwi-Bleu", 60, NOW + 990);
        b.bank(NOW + 1000);
        b.empty(NOW + 1000, |n| n != "Mangue");
        assert_eq!(b.bank(NOW + 1001), is("Mangue", 700), "il joue ailleurs");
        b.vault = Vault::open(b.dir.path(), NOW + 1002);
        b.sell("Kiwi-Bleu", 80, NOW + 1010);
        assert_eq!(b.bank(NOW + 5000), [is("Kiwi-Bleu", 80), is("Mangue", 700)].concat());
    }
    #[test]
    fn des_kamas_sortis_sans_raison_sont_peut_etre_en_banque() {
        let mut b = bench();
        b.kamas("Kiwi-Bleu", -5_000_000, NOW + 10);
        assert_eq!(b.put(NOW + 11), [0, 5_000_000], "tout de suite");
        b.kamas("Kiwi-Bleu", -900, NOW + 500);
        b.kamas("Kiwi-Bleu", 40_000, NOW + 510);
        assert_eq!(b.put(NOW + 1000), [0, 5_000_000], "un zaap ou un petit gain n'y change rien");
        b.kamas("Kiwi-Bleu", 2_000_000, NOW + 1010);
        assert_eq!(b.put(NOW + 2000), [0, 3_000_000], "une partie est retirée");
        b.vault = Vault::open(b.dir.path(), NOW + 2001);
        b.settle(NOW + 2002, true);
        assert_eq!(b.put(NOW + 2003), [3_000_000, 0], "retrouvés au redémarrage, puis en banque d'après le joueur");
        // Prune, du même compte, retire le reste.
        b.kamas("Prune", 3_000_000, NOW + 3000);
        assert_eq!(b.put(NOW + 4000), [0, 0]);
        b.kamas("Prune", -200_000, NOW + 4010);
        b.kamas("Mangue", -300_000, NOW + 4200);
        b.settle(NOW + 4210, false);
        assert_eq!(b.banks(NOW + 9000), BTreeMap::from([("Mangue".into(), Bank { unsure: 300_000, ..Bank::default() })]), "dépensés ; Mangue joue ailleurs");
    }
    #[test]
    fn un_achat_ou_un_don_ne_vont_pas_en_banque() {
        let mut b = bench();
        b.kamas("Kiwi-Bleu", -700_000, NOW + 10);
        b.purse.paid("Kiwi-Bleu", 700_000, NOW + 11).unwrap();
        b.kamas("Kiwi-Bleu", -600_000, NOW + 300);
        b.kamas("Prune", 600_000, NOW + 299);
        // Pas suivi à ce moment-là.
        b.again("Prune", -900_000, NOW + 400);
        assert_eq!(b.put(NOW + 1000), [0, 0]);
        // Donnés à un personnage qui n'est pas suivi, puis vus chez lui bien plus tard.
        b.kamas("Kiwi-Bleu", -500_000, NOW + 2000);
        assert_eq!(b.put(NOW + 3000), [0, 500_000]);
        b.again("Prune", 500_000, NOW + 90_000);
        assert_eq!(b.put(NOW + 91_000), [0, 0]);
    }
    #[test]
    fn un_depot_confirme_survit_a_une_absence() {
        let mut b = bench();
        b.sell("Kiwi-Bleu", 7000, NOW + 5);
        b.kamas("Kiwi-Bleu", -5_000_000, NOW + 10);
        b.settle(NOW + 20, true);
        b.again("Kiwi-Bleu", -300, NOW + 90_000);
        assert_eq!((b.bank(NOW + 91_000), b.put(NOW + 91_000)), (vec![], [5_000_000, 0]));
        b.empty(NOW + 91_001, |_| true);
        assert_eq!(b.put(NOW + 91_002), [0, 0]);
    }
    #[test]
    fn un_fichier_d_avant_les_depots_reste_lu() {
        let mut b = bench();
        std::fs::write(b.dir.path().join("banque.json"), format!(r#"{{"at":{NOW},"amounts":{{"Kiwi-Bleu":5000}},"sales":{{}}}}"#)).unwrap();
        b.vault = Vault::open(b.dir.path(), NOW + 1);
        assert_eq!(b.banks(NOW + 1000), BTreeMap::from([("Kiwi-Bleu".into(), Bank { sales: 5000, ..Bank::default() })]));
    }
    #[test]
    fn une_horloge_en_avance_ne_bloque_rien() {
        let mut b = bench();
        b.bank(NOW + 700 * 86_400);
        b.bank(NOW + 5);
        b.sell("Kiwi-Bleu", 5000, NOW + 10);
        assert_eq!(b.bank(NOW + 1000), is("Kiwi-Bleu", 5000));
    }
    #[test]
    fn la_banque_d_un_autre_serveur_ne_bouge_pas() {
        let mut b = bench();
        b.sell("Mangue", 7000, NOW + 5);
        b.kamas("Mangue", -8_000_000, NOW + 10);
        b.kamas("Kiwi-Bleu", 10_000_000, NOW + 500);
        // Pas même au kama près.
        b.kamas("Kiwi-Bleu", 8_000_000, NOW + 600);
        assert_eq!(b.banks(NOW + 1000), BTreeMap::from([("Mangue".into(), Bank { sales: 7000, kept: 0, unsure: 8_000_000 })]));
        b.homes.clear();
        b.kamas("Prune", 9_000_000, NOW + 2000);
        assert_eq!(b.put(NOW + 3000), [0, 8_000_000], "serveurs pas connus");
        assert_eq!(b.banks(NOW + 3000)["Mangue"].sales, 0, "les kamas des ventes, eux, sont peut-être ceux que Prune a retirés");
        b.kamas("Mangue", 8_000_000, NOW + 4000);
        assert_eq!(b.put(NOW + 5000), [0, 0], "elle-même, si");
    }
    #[test]
    fn relu_apres_des_jours_sans_jouer_rien_n_est_compte_deux_fois() {
        let day = 86_400;
        let mut b = bench();
        b.kamas("Kiwi-Bleu", -5_000_000, NOW + 600);
        b.settle(NOW + 900, true);
        b.kamas("Kiwi-Bleu", 200, NOW + 1500);
        for i in 1..=4 {
            b.kamas("Prune", -150_000, NOW + 1500 + i);
            b.purse.paid("Prune", 150_000, NOW + 1500 + i).unwrap();
        }
        // Retirés juste avant de fermer : pas encore compté dans le fichier.
        b.kamas("Kiwi-Bleu", 1_000_000, NOW + 1900);
        b.see(NOW + 1901);
        for back in [NOW + 5 * day, NOW + 30 * day, NOW + 200 * day] {
            b.reopen(back);
            assert_eq!(b.put(back), [4_000_000, 0]);
            b.again("Kiwi-Bleu", -10, back + 60);
            assert_eq!(b.put(back + 600), [4_000_000, 0]);
        }
    }
    #[test]
    fn une_horloge_corrigee_ne_compte_rien_deux_fois() {
        let mut b = bench();
        b.kamas("Kiwi-Bleu", -5_000_000, NOW + 3700);
        assert_eq!(b.put(NOW + 4000), [0, 5_000_000]);
        assert_eq!(b.put(NOW + 500), [0, 5_000_000], "corrigée");
        // Noté à l'heure d'avant, faute de mieux, mais compté.
        b.kamas("Kiwi-Bleu", 1_000_000, NOW + 510);
        b.kamas("Kiwi-Bleu", -300_000, NOW + 520);
        for later in [600, 900, 1200, 4000, 9000] {
            assert_eq!(b.put(NOW + later), [0, 4_300_000], "{later}");
        }
        b.reopen(NOW + 9001);
        assert_eq!(b.put(NOW + 9002), [0, 4_300_000]);
        // Pile vide : des années en arrière, puis de retour.
        assert_eq!(b.put(1000), [0, 4_300_000]);
        assert_eq!(b.put(NOW + 9500), [0, 4_300_000]);
    }
    #[test]
    fn repondre_non_ne_touche_pas_ce_qui_est_deja_revenu() {
        let mut b = bench();
        b.kamas("Kiwi-Bleu", -5_000_000, NOW + 10);
        b.kamas("Kiwi-Bleu", 5_000_000, NOW + 5000);
        b.kamas("Kiwi-Bleu", -300_000, NOW + 9000);
        b.settle(NOW + 9500, false);
        let outs = b.see(NOW + 9999).outs;
        assert_eq!(outs, [Out { name: "Kiwi-Bleu".into(), at: NOW + 10, n: NOW + 10, amount: 5_000_000, until: Some(NOW + 5000), banked: true }]);
        assert_eq!([9, 10, 4999, 5000].map(|at| lying(&outs, "Kiwi-Bleu", NOW + at)), [[0, 0], [5_000_000, 0], [5_000_000, 0], [0, 0]]);
    }
    #[test]
    fn un_don_vu_apres_la_reponse_ne_reste_pas_en_banque() {
        let mut b = bench();
        b.kamas("Kiwi-Bleu", -600_000, NOW + 10);
        b.settle(NOW + 11, true);
        b.kamas("Prune", 600_000, NOW + 12);
        assert_eq!(b.put(NOW + 1000), [0, 0]);
    }
    /// Suite toujours pareille pour une même graine.
    struct Dice(u64);
    impl Dice {
        fn roll(&mut self, sides: u64) -> u64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % sides
        }
    }
    #[test]
    fn au_hasard_la_banque_reste_juste() {
        const NAMES: [&str; 3] = ["Kiwi-Bleu", "Prune", "Mangue"];
        for seed in 0..60 {
            let mut dice = Dice(seed);
            let mut b = bench();
            // Kiwi-Bleu et Prune partagent leur banque. `off` : erreur de l'horloge du PC.
            let (mut bank, mut time, mut off) = ([0u64; 2], NOW, 0);
            for step in 0..60 {
                time += [1, 20, 60, 130, 700, 4000, 6 * 86_400][dice.roll(7) as usize];
                off = if dice.roll(12) == 0 { [0, 3600, -7200, 90_000][dice.roll(4) as usize] } else { off };
                let (now, who) = (time + off, dice.roll(3) as usize);
                let (name, own) = (NAMES[who], usize::from(who == 2));
                let amount = BIG + dice.roll(1_000_000);
                match dice.roll(5) {
                    0 => {
                        b.kamas(name, -(amount as i64), now);
                        bank[own] += amount;
                    }
                    1 if bank[own] > 0 => {
                        let part = if dice.roll(3) == 0 { bank[own] } else { amount.min(bank[own]) };
                        b.kamas(name, part as i64, now);
                        bank[own] -= part;
                    }
                    // Deux achats pour un seul montant, dont un annoncé avant.
                    2 => {
                        b.purse.paid(name, amount, now).unwrap();
                        b.kamas(name, -(amount as i64) - 70_000, now);
                        b.purse.paid(name, 70_000, now).unwrap();
                    }
                    3 if who < 2 => {
                        b.kamas(name, -(amount as i64), now);
                        b.kamas(NAMES[1 - who], amount as i64, now + 2);
                    }
                    _ => {}
                }
                let seen = b.banks(now + 2);
                let of = |name: &str| seen.get(name).map_or(0, |b| b.kept + b.unsure);
                assert_eq!([of(NAMES[0]) + of(NAMES[1]), of(NAMES[2])], bank, "graine {seed}, pas {step}");
                if dice.roll(5) == 0 {
                    b.reopen(now + 3);
                    for (name, held) in b.purse.amounts() {
                        b.purse.record(&name, held.last, now + 3).unwrap();
                    }
                }
                if dice.roll(4) == 0 {
                    b.settle(now + 4, true);
                }
            }
        }
    }
}
