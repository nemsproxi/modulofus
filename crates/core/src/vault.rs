//! Kamas en banque : le jeu y verse le prix de chaque lot vendu et le joueur en dépose, mais rien ne dit jamais combien il y en a.

use crate::files;
use crate::prices::World;
use crate::purse::MOST;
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
/// Sans réponse après ce temps, des kamas sortis d'un sac passent pour dépensés : mieux vaut en oublier que d'en inventer.
/// Assez long pour des vacances : la question attend le retour du joueur.
const ASKED: i64 = 30 * 86_400;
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
    /// Noté par une version qui n'expliquait rien : peut-être un achat.
    Old,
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
    /// Rang du mouvement qui les a ramenés.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
    /// En banque : le joueur l'a dit, ou ils en sont revenus. Sinon dépensés. Rien : il n'a pas encore répondu.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banked: Option<bool>,
}

impl Out {
    fn asked(&self) -> bool {
        self.until.is_none() && self.banked.is_none()
    }
}

/// Une question à poser au joueur. `n` désigne la réponse.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Ask {
    pub n: i64,
    pub name: String,
    pub at: i64,
    pub amount: u64,
}

/// Ce qu'un personnage avait hors de son sac à ce rang : en banque, puis sans réponse du joueur. Par rang et non par heure : un
/// relevé et un mouvement de la même seconde ne se mélangent pas, et l'horloge du PC peut reculer.
pub fn lying(outs: &[Out], name: &str, n: i64) -> [u64; 2] {
    let there = outs.iter().filter(|o| o.name == name && o.n <= n && o.until.is_none_or(|until| n < until));
    there.fold([0, 0], |[kept, unsure], o| match o.banked {
        Some(true) => [kept + o.amount, unsure],
        Some(false) => [kept, unsure],
        None => [kept, unsure + o.amount],
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Banks {
    pub by: BTreeMap<String, Bank>,
    pub outs: Vec<Out>,
    /// Ce qui reste à demander, le plus récent d'abord. Un mouvement encore trop frais attend : un achat a pu l'expliquer.
    pub asks: Vec<Ask>,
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
    writable: bool,
    saved: Saved,
    /// Ce que « J'ai tout retiré » vient d'effacer, et son rang.
    emptied: Option<(BTreeMap<String, u64>, i64)>,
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
    /// Rien n'est supposé des ventes d'avant : leur argent a pu être retiré. `top` : rang du dernier montant connu. Le second résultat
    /// est un avertissement à afficher.
    pub fn open(dir: &Path, now: i64, top: i64) -> (Self, Option<String>) {
        let path = dir.join("banque.json");
        // Une heure ou un rang impossible ne vaut pas mieux qu'un fichier illisible.
        let usable = |s: &Saved| sane(s.at) && s.upto.is_none_or(sane);
        let read = |text: &str| serde_json::from_str(text).ok().filter(usable).ok_or("Le fichier de tes kamas en banque est abîmé.".to_string());
        let loaded = files::load(&path, read);
        let mut saved = loaded.value.map(Saved::possible).unwrap_or(Saved { at: now, upto: Some(top), ..Saved::default() });
        // Une ancienne version ne comptait que par l'heure.
        let old = saved.upto.unwrap_or(saved.at.min(top));
        saved.upto = Some(old);
        (Self { path, writable: loaded.writable, saved, emptied: None, written: 0, mark: (old, now), old }, loaded.warning)
    }

    /// Le joueur a tout retiré. `here` : personnages concernés.
    pub fn empty(&mut self, heard: Heard, here: impl Fn(&str) -> bool, now: i64) -> Result<(), String> {
        self.follow(heard, now)?;
        let mut next = self.saved.clone();
        // Ce qui vient de bouger est compté, pour ne pas revenir.
        next.run(heard, now, |_| true);
        // Un rang à lui : les relevés d'avant ne changent pas.
        let rank = next.upto() + 1;
        next.upto = Some(rank);
        let (gone, left) = std::mem::take(&mut next.amounts).into_iter().partition(|(name, _)| here(name));
        next.amounts = left;
        for out in next.outs.iter_mut().filter(|o| o.banked == Some(true) && o.until.is_none() && here(&o.name)) {
            out.until = Some(rank);
        }
        (self.saved, self.emptied) = (next, Some((gone, rank)));
        self.save()
    }

    /// Revient sur « J'ai tout retiré ».
    pub fn refill(&mut self) -> Result<(), String> {
        let Some((gone, rank)) = self.emptied.take() else { return Ok(()) };
        for (name, amount) in gone {
            *self.saved.amounts.entry(name).or_default() += amount;
        }
        self.saved.outs.iter_mut().filter(|o| o.until == Some(rank)).for_each(|o| o.until = None);
        self.save()
    }

    /// Le joueur dit où sont passés ces kamas : en banque, ou dépensés. Rien : il revient sur sa réponse. Ce qui est déjà revenu ne
    /// change pas.
    pub fn settle(&mut self, n: i64, banked: Option<bool>) -> Result<(), String> {
        self.saved.outs.iter_mut().filter(|o| o.n == n && o.until.is_none()).for_each(|o| o.banked = banked);
        self.save()
    }

    fn save(&self) -> Result<(), String> {
        if !self.writable {
            return Ok(());
        }
        files::save(&self.path, &self.saved).map_err(|e| format!("Kamas en banque non enregistrés : {e}"))
    }

    /// Dernier rang utilisé ici.
    pub fn rank(&self) -> i64 {
        self.saved.upto()
    }

    /// Les mouvements de kamas utiles à `follow` commencent à ce rang.
    pub fn since(&self) -> i64 {
        self.saved.upto() + 1
    }

    /// Ce que chaque personnage a sans doute en banque.
    pub fn follow(&mut self, heard: Heard, now: i64) -> Result<Banks, String> {
        // À part : une erreur en route ne laisse rien à moitié compté.
        let mut next = self.saved.clone();
        // L'horloge du PC a pu reculer.
        next.at = next.at.min(now);
        if (now - self.mark.1).abs() >= SETTLED {
            self.old = self.mark.0;
            self.mark = (heard.moves.iter().map(|m| m.n).max().unwrap_or(self.old).max(self.old), now);
        }
        let old = self.old;
        // Une heure encore à venir ne dit pas depuis quand ce mouvement est là : son rang, si.
        next.run(heard, now - SETTLED, |m| m.at <= now - SETTLED || m.at > now && m.n <= old);
        let before = std::mem::replace(&mut self.saved, next);
        if self.saved != (Saved { at: self.saved.at, ..before }) || (self.saved.at - self.written).abs() > REWRITTEN {
            self.save()?;
            self.written = self.saved.at;
        }
        let mut live = self.saved.clone();
        live.run(heard, now, |_| true);
        let mut by: BTreeMap<String, Bank> = BTreeMap::new();
        live.amounts.into_iter().for_each(|(name, n)| by.entry(name).or_default().sales = n);
        for out in live.outs.iter().filter(|o| o.until.is_none()) {
            let [kept, unsure] = lying(std::slice::from_ref(out), &out.name, i64::MAX);
            let bank = by.entry(out.name.clone()).or_default();
            (bank.kept, bank.unsure) = (bank.kept + kept, bank.unsure + unsure);
        }
        by.retain(|_, bank| *bank != Bank::default());
        let ask = |o: &Out| Ask { n: o.n, name: o.name.clone(), at: o.at, amount: o.amount };
        let old = |o: &&Out| o.asked() && o.n <= self.saved.upto();
        let mut asks: Vec<Ask> = live.outs.iter().filter(old).map(ask).collect();
        asks.sort_by_key(|a| Reverse(a.n));
        Ok(Banks { by, outs: live.outs, asks })
    }
}

/// Un nombre d'un fichier abîmé ferait déborder les calculs.
fn sane(at: i64) -> bool {
    at.unsigned_abs() < MOST
}

impl Saved {
    fn possible(mut self) -> Self {
        self.amounts.retain(|_, n| *n < MOST);
        self.outs.retain(|o| o.amount < MOST && [o.at, o.n, o.until.unwrap_or(0)].into_iter().all(sane));
        self
    }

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
                _ if !matches!(m.why, Why::Unknown | Why::Old) => {}
                1.. => events.push((at, m.n, name, What::Came(m.change as u64))),
                // Sans suivi, ce sont peut-être des achats.
                _ if m.cut || m.why == Why::Old || m.change.unsigned_abs() < BIG => {}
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
                What::Came(amount) => self.take(name, amount, n, homes),
                What::Given(amount) => {
                    // Le joueur a pu répondre entre les deux côtés du don : ceux du donneur étaient déjà comptés.
                    let same = |o: &Out| o.until.is_none() && o.amount == amount && o.name != name && (o.n - n).abs() <= LINK;
                    if let Some(i) = self.outs.iter().rposition(same) {
                        self.back(i, amount, n);
                    }
                }
                What::Left(amount) => self.outs.push(Out { name: name.to_string(), at, n, amount, until: None, banked: None }),
            }
        }
        self.amounts.retain(|_, amount| *amount > 0);
        self.outs.iter_mut().filter(|o| o.asked() && o.at < to - ASKED).for_each(|o| o.banked = Some(false));
        let recent = |id: &u32| trades.iter().any(|t| t.id == *id && t.closed_at.is_some_and(|at| at > to - KEPT));
        self.sales.retain(|id, _| recent(id));
        self.at = self.at.max(to);
        self.upto = moves.last().map(|m| m.n).or(self.upto);
        let shown = self.upto() - SHOWN;
        self.outs.retain(|o| o.until.or((o.banked == Some(false)).then_some(o.n)).is_none_or(|end| end > shown));
    }

    /// Ceux d'un même compte partagent leur banque, et rien ne dit qui va ensemble : d'un serveur à l'autre, rien ne passe. Dans le
    /// doute, mieux vaut oublier des kamas que les compter deux fois.
    fn take(&mut self, name: &str, amount: u64, n: i64, homes: &BTreeMap<String, World>) {
        let home = |who: &str| homes.get(who).filter(|world| **world > 0);
        let apart = |who: &str| home(who).is_some() && home(name).is_some() && home(who) != home(name);
        let there = |o: &Out| o.until.is_none() && o.banked != Some(false) && !apart(&o.name);
        let mut lots: Vec<usize> = (0..self.outs.len()).filter(|i| there(&self.outs[*i])).collect();
        // Ses dépôts d'abord, puis ceux que le joueur a confirmés, puis les derniers.
        lots.sort_by_key(|i| (self.outs[*i].name != name, self.outs[*i].banked.is_none(), Reverse(*i)));
        // Tout juste ce qui était sorti : il revient, ou un autre de ses personnages l'avait reçu sans être suivi.
        if let Some(i) = lots.iter().find(|i| self.outs[**i].amount == amount) {
            return self.back(*i, amount, n);
        }
        // Ce que chacun a en banque, et les dépôts de chacun. Un petit gain ne vient pas d'un dépôt, sauf s'il vide tout.
        let mut names: Vec<&str> = self.amounts.keys().map(String::as_str).chain(lots.iter().map(|i| self.outs[*i].name.as_str())).filter(|who| !apart(who)).collect();
        names.sort_unstable_by_key(|who| (*who != name, *who));
        names.dedup();
        names.truncate(12);
        // Comptés une fois pour toutes : les ventes seules, avec les dépôts confirmés, puis avec ce qui attend une réponse.
        let total = |known: &dyn Fn(&Out) -> bool| -> Vec<u64> {
            let put = |who: &str| lots.iter().map(|i| &self.outs[*i]).filter(|o| o.name == who && known(o)).map(|o| o.amount).sum::<u64>();
            names.iter().map(|who| self.amounts.get(*who).copied().unwrap_or(0).saturating_add(put(who))).collect()
        };
        let (sales, sure, all) = (total(&|_| false), total(&|o| o.banked.is_some()), total(&|_| true));
        // Le compte est vidé : les personnages dont la somme tombe juste, sinon s'en approche le plus, lui d'abord.
        let sum = |set: u32, each: &[u64]| each.iter().enumerate().filter(|(i, _)| set >> i & 1 == 1).fold(0_u64, |n, (_, kamas)| n.saturating_add(*kamas));
        let own = u32::from(names.first() == Some(&name));
        let nearest = |each: &[u64]| {
            let sets = (1..1_u32 << names.len()).filter(|set| set & own == own).map(|set| (sum(set, each), Reverse(set.count_ones()), set));
            // À égalité, la dernière.
            sets.filter(|(kamas, ..)| *kamas <= amount).max().map(|(kamas, _, set)| (kamas, set))
        };
        // Ce qui est sûr passe avant ce qui attend une réponse : la question reste posée.
        let exact = [&sales, &sure, &all].into_iter().find_map(|each| nearest(each).filter(|(kamas, _)| *kamas == amount));
        let near = exact.or_else(|| nearest(if amount < BIG { &sales } else { &all }));
        let (set, big) = (near.map_or(own, |(_, set)| set), amount >= BIG || exact.is_some());
        let near: Vec<String> = names.iter().enumerate().filter(|(i, _)| set >> i & 1 == 1).map(|(_, who)| who.to_string()).collect();
        let mut left = amount;
        for who in &near {
            if let Some(kamas) = self.amounts.get_mut(who) {
                let part = left.min(*kamas);
                (*kamas, left) = (*kamas - part, left - part);
            }
        }
        if !big {
            return;
        }
        lots.sort_by_key(|i| (self.outs[*i].banked.is_none(), !near.contains(&self.outs[*i].name)));
        for i in lots {
            let part = left.min(self.outs[i].amount);
            if part > 0 {
                self.back(i, part, n);
                left -= part;
            }
        }
        // Un gros retrait qui ne tombe juste sur rien vient quand même de quelque part.
        for (_, kamas) in self.amounts.iter_mut().filter(|(who, _)| !apart(who)) {
            if left >= BIG {
                let part = left.min(*kamas);
                (*kamas, left) = (*kamas - part, left - part);
            }
        }
    }

    /// Une partie de ces kamas est revenue : ils étaient bien en banque jusque-là.
    fn back(&mut self, i: usize, amount: u64, n: i64) {
        let out = &mut self.outs[i];
        if amount < out.amount {
            out.amount -= amount;
            let part = Out { amount, until: Some(n), banked: Some(true), ..out.clone() };
            self.outs.push(part);
        } else {
            (out.until, out.banked) = (Some(n), Some(true));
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
        Bench { book: Trades::open(dir.path()).0, purse, vault: Vault::open(dir.path(), NOW, NOW - 998).0, homes, dir }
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
            self.vault = Vault::open(self.dir.path(), now, self.purse.top()).0;
            // Chaque personnage est revu avec ce qu'il avait.
            for (name, held) in self.purse.amounts() {
                self.purse.held(&name, held.last, now).unwrap();
            }
        }
        fn see(&mut self, now: i64) -> Banks {
            self.purse.reach(self.vault.rank());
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
        /// Répond à toutes les questions, sauf pour Mangue.
        fn settle(&mut self, now: i64, banked: bool) {
            for ask in self.see(now).asks.iter().filter(|a| a.name != "Mangue") {
                self.vault.settle(ask.n, Some(banked)).unwrap();
            }
        }
        fn empty(&mut self, now: i64, here: impl Fn(&str) -> bool) {
            let moves = self.purse.moves(self.vault.since());
            self.vault.empty(Heard { trades: self.book.all(), moves: &moves, homes: &self.homes }, here, now).unwrap();
            self.purse.reach(self.vault.rank());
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
        b.reopen(NOW + 1022);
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
        b.reopen(NOW + 1002);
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
        b.reopen(NOW + 2001);
        b.settle(NOW + 2002, true);
        assert_eq!(b.put(NOW + 2003), [3_000_000, 0], "retrouvés au redémarrage, puis en banque d'après le joueur");
        // Prune, du même compte, retire le reste.
        b.kamas("Prune", 3_000_000, NOW + 3000);
        assert_eq!(b.put(NOW + 4000), [0, 0]);
        b.kamas("Prune", -200_000, NOW + 4010);
        b.kamas("Mangue", -300_000, NOW + 4200);
        b.settle(NOW + 5000, false);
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
        b.settle(NOW + 200, true);
        b.again("Kiwi-Bleu", -300, NOW + 90_000);
        assert_eq!((b.bank(NOW + 91_000), b.put(NOW + 91_000)), (vec![], [5_000_000, 0]));
        b.empty(NOW + 91_001, |_| true);
        assert_eq!(b.put(NOW + 91_002), [0, 0]);
    }
    #[test]
    fn un_fichier_d_avant_les_depots_reste_lu() {
        let mut b = bench();
        std::fs::write(b.dir.path().join("banque.json"), format!(r#"{{"at":{NOW},"amounts":{{"Kiwi-Bleu":5000}},"sales":{{}}}}"#)).unwrap();
        b.reopen(NOW + 1);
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
        // Serveurs pas choisis : dans le doute, oubliés plutôt que comptés deux fois.
        b.homes.clear();
        b.kamas("Prune", 9_000_000, NOW + 2000);
        assert!(b.banks(NOW + 3000).is_empty());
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
        assert_eq!(outs[0], Out { name: "Kiwi-Bleu".into(), at: NOW + 10, n: NOW + 10, amount: 5_000_000, until: Some(NOW + 5000), banked: Some(true) });
        assert_eq!([9, 10, 4999, 5000, 9000].map(|n| lying(&outs, "Kiwi-Bleu", NOW + n)), [[0, 0], [5_000_000, 0], [5_000_000, 0], [0, 0], [0, 0]]);
    }
    #[test]
    fn une_question_a_la_fois_et_une_reponse_se_defait() {
        let mut b = bench();
        b.kamas("Kiwi-Bleu", -600_000, NOW + 10);
        assert_eq!((b.put(NOW + 11), b.see(NOW + 11).asks), ([0, 600_000], vec![]), "trop frais : un achat ou un don peut encore l'expliquer");
        b.kamas("Prune", -5_000_000, NOW + 300);
        let asks = b.see(NOW + 1000).asks;
        assert_eq!(asks.iter().map(|a| (a.name.as_str(), a.at - NOW, a.amount)).collect::<Vec<_>>(), [("Prune", 300, 5_000_000), ("Kiwi-Bleu", 10, 600_000)], "la plus récente d'abord");
        b.vault.settle(asks[0].n, Some(true)).unwrap();
        assert_eq!((b.put(NOW + 1001), b.see(NOW + 1001).asks), ([5_000_000, 600_000], asks[1..].to_vec()));
        b.vault.settle(asks[0].n, None).unwrap();
        b.vault.settle(asks[1].n, Some(false)).unwrap();
        b.reopen(NOW + 1002);
        assert_eq!((b.put(NOW + 1003), b.see(NOW + 1003).asks), ([0, 5_000_000], asks[..1].to_vec()));
        b.vault.settle(asks[1].n, None).unwrap();
        assert_eq!((b.put(NOW + 1004), b.see(NOW + 1004).asks), ([0, 5_600_000], asks));
        // Un mois sans réponse : dépensés.
        assert_eq!(b.put(NOW + 29 * 86_400), [0, 5_600_000]);
        assert_eq!((b.put(NOW + 31 * 86_400), b.see(NOW + 31 * 86_400).asks), ([0, 0], vec![]));
    }
    #[test]
    fn un_retrait_vide_d_abord_ce_qui_est_sur() {
        let mut b = bench();
        b.purse.record("Fraise", 100_000_000, NOW).unwrap();
        for (name, amount, at) in [("Kiwi-Bleu", 5_000_000, 200), ("Fraise", 3_000_000, 500), ("Prune", 3_000_000, 800)] {
            b.kamas(name, -amount, NOW + at);
        }
        b.settle(NOW + 1200, true);
        assert_eq!(b.put(NOW + 1201), [11_000_000, 0]);
        // Une dépense hors HDV, pas encore expliquée, puis tout est retiré : 11 millions tout juste, et la question reste.
        b.kamas("Prune", -800_000, NOW + 1500);
        b.kamas("Kiwi-Bleu", 11_000_000, NOW + 2000);
        assert_eq!(b.put(NOW + 2500), [0, 800_000]);
        assert_eq!(b.see(NOW + 2500).asks.len(), 1);
    }
    #[test]
    fn beaucoup_de_personnages_et_de_depots_ne_ralentissent_pas() {
        let mut b = bench();
        let names: Vec<String> = (0..12).map(|i| format!("Perso{}", ["un", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix", "onze", "douze"][i])).collect();
        for (i, name) in names.iter().enumerate() {
            b.purse.record(name, 900_000_000, NOW + i as i64).unwrap();
            b.sell(name, 1000 + i as u64, NOW + 20 + i as i64);
        }
        for i in 0..240 {
            b.kamas(&names[i % 12], -100_001 - i as i64, NOW + 100 + 200 * i as i64);
        }
        let end = NOW + 60_000;
        b.settle(end, true);
        for i in 0..50 {
            b.kamas(&names[i % 12], 37, end + 10 + 100 * i as i64);
        }
        let start = std::time::Instant::now();
        b.see(end + 9000);
        assert!(start.elapsed().as_millis() < 300, "{:?}", start.elapsed());
    }
    #[test]
    fn tout_retire_se_defait() {
        let mut b = bench();
        b.sell("Kiwi-Bleu", 7000, NOW + 5);
        b.kamas("Kiwi-Bleu", -600_000, NOW + 10);
        b.settle(NOW + 200, true);
        let point = b.purse.top();
        b.empty(NOW + 300, |_| true);
        assert!(b.banks(NOW + 301).is_empty());
        let outs = b.see(NOW + 301).outs;
        assert_eq!([point, b.purse.top()].map(|n| lying(&outs, "Kiwi-Bleu", n)[0]), [600_000, 0], "les relevés d'avant gardent ce qu'ils avaient");
        b.sell("Kiwi-Bleu", 50, NOW + 302);
        b.vault.refill().unwrap();
        b.vault.refill().unwrap();
        assert_eq!(b.banks(NOW + 1000)["Kiwi-Bleu"], Bank { sales: 7050, kept: 600_000, unsure: 0 });
        // Le mouvement suivant compte, même à la même seconde.
        b.empty(NOW + 1001, |_| true);
        b.kamas("Kiwi-Bleu", -200_000, NOW + 1001);
        assert_eq!(b.put(NOW + 1002), [0, 200_000]);
    }
    #[test]
    fn un_compte_vide_se_reconnait_a_la_somme() {
        let mut b = bench();
        b.homes.clear();
        b.sell("Mangue", 399_450, NOW + 5);
        b.sell("Prune", 17_751, NOW + 6);
        b.kamas("Kiwi-Bleu", -300_000, NOW + 10);
        b.kamas("Prune", -100_000, NOW + 11);
        // Kiwi-Bleu vide la banque qu'il partage avec Prune.
        b.kamas("Kiwi-Bleu", 417_751, NOW + 300);
        assert_eq!(b.banks(NOW + 1000), BTreeMap::from([("Mangue".into(), Bank { sales: 399_450, ..Bank::default() })]));
    }
    #[test]
    fn un_retrait_qui_ne_tombe_pas_juste_prend_au_plus_pres() {
        let mut b = bench();
        b.homes.clear();
        b.sell("Mangue", 100_000, NOW + 5);
        b.sell("Prune", 460_000, NOW + 6);
        // Gagnés en jouant : rien ne les distingue d'un retrait.
        b.kamas("Prune", 5000, NOW + 100);
        b.kamas("Kiwi-Bleu", 460_000, NOW + 300);
        assert_eq!(b.bank(NOW + 1000), is("Mangue", 100_000), "et pas celle de Mangue d'abord, ce qui laisserait 455 000 de trop");
    }
    /// Fichiers laissés par une version d'avant, avec des achats de la dernière heure.
    fn before(dir: &Path) {
        let point = |kamas: u64, at: i64| format!("\n{{\"name\":\"Prune\",\"at\":{at},\"kamas\":{kamas}}}");
        let lines = [(9_000_000, NOW - 9000), (8_500_000, NOW - 1000), (8_100_000, NOW - 500), (8_103_000, NOW - 300), (7_700_000, NOW - 5)].map(|(kamas, at)| point(kamas, at));
        std::fs::write(dir.join("kamas.jsonl"), lines.concat()).unwrap();
        std::fs::write(dir.join("banque.json"), format!(r#"{{"at":{},"amounts":{{"Prune":5000}},"sales":{{}}}}"#, NOW - 1800)).unwrap();
    }
    #[test]
    fn la_mise_a_jour_ne_demande_rien_sur_ce_qui_s_est_passe_avant() {
        let mut b = bench();
        before(b.dir.path());
        // Fermé aussitôt, puis relancé.
        for now in [NOW, NOW + 30, NOW + 60, NOW + 5000] {
            b.reopen(now);
            assert_eq!((b.bank(now + 1), b.put(now + 1), b.see(now + 1).asks), (is("Prune", 2000), [0, 0], vec![]), "{}", now - NOW);
        }
        b.kamas("Prune", -200_000, NOW + 6000);
        assert_eq!(b.see(NOW + 7000).asks.len(), 1, "un vrai dépôt, lui, se demande");
        // Retour à l'ancienne version, qui réécrit les deux fichiers à sa façon, puis de nouveau celle-ci.
        before(b.dir.path());
        b.reopen(NOW + 8000);
        assert_eq!((b.bank(NOW + 9000), b.put(NOW + 9000)), (is("Prune", 2000), [0, 0]));
    }
    #[test]
    fn un_fichier_abime_est_garde_et_signale() {
        let mut b = bench();
        b.kamas("Kiwi-Bleu", -5_000_000, NOW + 10);
        b.settle(NOW + 200, true);
        std::fs::write(b.dir.path().join("banque.json"), "\0\0\0").unwrap();
        let (vault, warning) = Vault::open(b.dir.path(), NOW + 300, b.purse.top());
        assert!(warning.unwrap().starts_with("Le fichier de tes kamas en banque est abîmé."));
        assert!(b.dir.path().join("banque.abime.json").exists());
        b.vault = vault;
        assert_eq!(b.put(NOW + 1000), [0, 0], "rien n'est demandé une seconde fois");
        assert_eq!(Vault::open(b.dir.path(), NOW, 0).1, None);
    }
    #[test]
    fn premiere_ouverture_avec_une_horloge_en_avance() {
        let mut b = bench();
        std::fs::remove_file(b.dir.path().join("kamas.jsonl")).unwrap();
        b.reopen(NOW + 7200);
        b.see(NOW + 7201);
        b.purse.record("Prune", 6_000_000, NOW + 10).unwrap();
        b.purse.record("Prune", 1_000_000, NOW + 600).unwrap();
        assert_eq!(b.put(NOW + 900), [0, 5_000_000]);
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
            // Une fois sur deux, aucun serveur n'est choisi : seul le total se vérifie.
            let known = seed % 2 == 0;
            if !known {
                b.homes.clear();
            }
            // Kiwi-Bleu et Prune partagent leur banque. `off` : erreur de l'horloge du PC.
            let (mut bank, mut time, mut off) = ([0u64; 2], NOW, 0);
            for step in 0..60 {
                time += [1, 20, 60, 130, 700, 4000, 2 * 86_400][dice.roll(7) as usize];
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
                let found = [of(NAMES[0]) + of(NAMES[1]), of(NAMES[2])];
                assert_eq!(found[0] + found[1], bank[0] + bank[1], "graine {seed}, pas {step}");
                assert!(!known || found == bank, "graine {seed}, pas {step} : {found:?} au lieu de {bank:?}");
                if dice.roll(5) == 0 {
                    b.reopen(now + 3);
                }
                for ask in b.see(now + 4).asks {
                    b.vault.settle(ask.n, Some(true)).unwrap();
                }
            }
        }
    }
}
