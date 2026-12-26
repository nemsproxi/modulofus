//! L'écoute réseau comprend-elle encore le jeu ? Une mise à jour de Dofus peut changer la forme de ses messages.
//!
//! Ne rien reconnaître ne suffit pas à le dire : un personnage arrêté ne reçoit presque rien, et un joueur qui se bat
//! sans ouvrir l'HDV ne reçoit rien que ModuloFus connaisse. Trois signes ne trompent pas :
//! 1. des paquets arrivent en nombre pendant plusieurs minutes, mais pas un seul message ne s'y découpe ;
//! 2. la connexion est suivie depuis son début, donc l'inventaire a été envoyé, et le personnage a joué dix minutes
//!    sans que rien n'ait été reconnu. Une minute compte comme jouée si le jeu a envoyé au moins trois sortes de
//!    messages : arrêté, il n'envoie que son signal de présence ;
//! 3. l'écran montre des fiches de l'HDV que l'écoute n'a pas reçues (`MISSED`, suivi par l'appli).

use crate::wire::Talk;
use std::collections::{HashMap, HashSet};

const MINUTE: u64 = 60_000;
const KINDS: usize = 3;
const PLAYED: u32 = 10;
const PACKETS: u32 = 20;
const OPAQUE: u32 = 3;
/// Minutes sans un seul paquet : le jeu envoie un signal de présence, cette connexion est fermée. Son inventaire et ses offres
/// ne servent plus à rien.
const SILENT: u32 = 60;
/// Fiches différentes vues à l'écran sans être reçues. Une seule pouvait être ouverte avant le début de l'écoute.
pub const MISSED: usize = 3;

/// Une connexion.
#[derive(Default)]
pub struct Pulse {
    /// Suivie depuis son début, sans rien manquer.
    whole: bool,
    understood: bool,
    /// Quelque chose a été reconnu depuis le dernier bilan.
    news: bool,
    minute: u64,
    heard: bool,
    silent: u32,
    sent: HashSet<String>,
    packets: u32,
    framed: bool,
    played: u32,
    opaque: u32,
}

impl Pulse {
    pub(crate) fn new() -> Self {
        Self { whole: true, ..Self::default() }
    }
    pub(crate) fn recognized(&mut self) {
        self.news = true;
    }
    /// Un morceau a été perdu : l'inventaire était peut-être dedans.
    pub(crate) fn torn(&mut self) {
        self.whole = false;
    }
    /// Un paquet non vide, et les messages complets qu'il apporte.
    pub(crate) fn beat<'a>(&mut self, incoming: bool, names: impl Iterator<Item = &'a str>) {
        self.heard = true;
        if self.understood {
            return;
        }
        if incoming {
            self.packets += 1;
            self.framed |= names.count() > 0;
        } else {
            self.sent.extend(names.map(String::from));
        }
    }
    /// Vrai à la fin d'une minute qui confirme que rien n'est compris.
    fn lost(&mut self, ms: u64) -> bool {
        if ms / MINUTE == self.minute {
            return false;
        }
        self.minute = ms / MINUTE;
        self.silent = if std::mem::take(&mut self.heard) { 0 } else { self.silent + 1 };
        self.played += u32::from(self.sent.len() >= KINDS);
        if self.framed {
            self.opaque = 0;
        } else if self.packets >= PACKETS {
            self.opaque += 1;
        }
        self.sent.clear();
        (self.packets, self.framed) = (0, false);
        !self.understood && (self.opaque >= OPAQUE || self.whole && self.played >= PLAYED)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Review {
    Nothing,
    /// Au moins un message vient d'être reconnu.
    Understood,
    /// Ports des connexions qui ne sont plus comprises.
    Lost(Vec<u16>),
}

/// Bilan de toutes les connexions. Une seule comprise suffit : tous les personnages jouent à la même version.
pub fn review(talks: &mut HashMap<u16, Talk>, ms: u64) -> Review {
    let lost: Vec<u16> = talks.iter_mut().filter_map(|(port, t)| t.pulse.lost(ms).then_some(*port)).collect();
    talks.retain(|_, t| t.pulse.silent < SILENT);
    if talks.values().any(|t| t.pulse.news) {
        for talk in talks.values_mut() {
            (talk.pulse.news, talk.pulse.understood) = (false, true);
        }
        return Review::Understood;
    }
    if lost.is_empty() { Review::Nothing } else { Review::Lost(lost) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;
    use crate::wire::Segment;

    /// Une connexion simulée, minute après minute.
    struct Game {
        catalog: Catalog,
        talks: HashMap<u16, Talk>,
        seq: HashMap<(u16, bool), u32>,
        minute: u64,
    }

    /// Message du jeu. `body` : son contenu déjà encodé, de moins de 100 octets.
    fn message(name: &str, body: &[u8]) -> Vec<u8> {
        let part = |field: u8, v: &[u8]| [&[field << 3 | 2, v.len() as u8], v].concat();
        let any = [part(1, format!("type.ankama.com/{name}").as_bytes()), part(2, body)].concat();
        let frame = part(3, &part(2, &any));
        [&[frame.len() as u8], &frame[..]].concat()
    }

    impl Game {
        fn new() -> Self {
            Self { catalog: Catalog::embedded(), talks: HashMap::new(), seq: HashMap::new(), minute: 0 }
        }
        fn send(&mut self, local: u16, incoming: bool, start: bool, data: &[u8]) {
            let seq = self.seq.entry((local, incoming)).or_insert(1);
            let segment = Segment { local, incoming, start, seq: *seq, data: data.to_vec() };
            *seq += if start { 1 } else { data.len() as u32 };
            self.talks.entry(local).or_default().push(&segment, &self.catalog);
        }
        fn connect(&mut self, local: u16) {
            self.send(local, false, true, &[]);
            self.send(local, true, true, &[]);
        }
        /// Le bilan d'une minute de jeu.
        fn minute(&mut self, local: u16, sent: &[&str], received: &[u8], times: usize) -> Review {
            for name in sent {
                self.send(local, false, false, &message(name, &[8, 1]));
            }
            for _ in 0..times {
                self.send(local, true, false, received);
            }
            self.minute += 1;
            review(&mut self.talks, self.minute * MINUTE)
        }
        fn play(&mut self, local: u16, minutes: u32) -> Vec<Review> {
            (0..minutes).map(|_| self.minute(local, &["a", "b", "c"], &message("x", &[8, 1]), 30)).collect()
        }
    }
    /// Kamas du joueur, le plus simple des messages reconnus.
    fn kamas() -> Vec<u8> {
        message("crcy", &[8, 100])
    }

    #[test]
    fn dix_minutes_de_jeu_sans_rien_reconnaitre_depuis_la_connexion() {
        let mut g = Game::new();
        g.connect(1);
        let all = g.play(1, 10);
        assert!(all[..9].iter().all(|r| *r == Review::Nothing), "{all:?}");
        assert_eq!(all[9], Review::Lost(vec![1]));
        // Reconnu de nouveau : l'alerte tombe tout de suite, et ne revient pas.
        assert_eq!(g.minute(1, &[], &kamas(), 1), Review::Understood);
        assert!(g.play(1, 30).iter().all(|r| *r == Review::Nothing));
    }
    #[test]
    fn un_personnage_arrete_ne_dit_rien() {
        let mut g = Game::new();
        g.connect(1);
        for _ in 0..200 {
            assert_eq!(g.minute(1, &["ping", "ping", "ping", "ping"], &message("chat", &[8, 1]), 40), Review::Nothing);
        }
    }
    #[test]
    fn rejoint_en_cours_de_partie_ou_troue_l_inventaire_a_pu_manquer() {
        let mut g = Game::new();
        assert!(g.play(1, 60).iter().all(|r| *r == Review::Nothing), "ModuloFus lancé après le jeu");
        g.connect(2);
        g.talks.get_mut(&2).unwrap().pulse.torn();
        assert!(g.play(2, 60).iter().all(|r| *r == Review::Nothing));
    }
    #[test]
    fn une_connexion_fermee_est_oubliee() {
        let mut g = Game::new();
        g.connect(1);
        g.connect(2);
        assert_eq!(g.minute(1, &[], &kamas(), 1), Review::Understood);
        // Le premier personnage est parti, le second ne fait que rester là.
        for _ in 0..SILENT {
            g.minute(2, &[], &message("ping", &[8, 1]), 1);
        }
        assert_eq!(g.talks.keys().copied().collect::<Vec<_>>(), [2]);
    }
    #[test]
    fn plus_aucun_message_ne_se_decoupe() {
        let mut g = Game::new();
        let noise = [7u8; 60];
        let all: Vec<Review> = (0..3).map(|_| g.minute(1, &[], &noise, 40)).collect();
        assert_eq!(all, [Review::Nothing, Review::Nothing, Review::Lost(vec![1])], "même rejoint en cours de partie");
        let mut g = Game::new();
        for _ in 0..60 {
            assert_eq!(g.minute(1, &[], &noise, 5), Review::Nothing, "trop peu de paquets pour juger");
        }
    }
    #[test]
    fn un_seul_personnage_compris_suffit() {
        let mut g = Game::new();
        g.connect(1);
        g.connect(2);
        g.play(1, 9);
        assert_eq!(g.minute(2, &[], &kamas(), 1), Review::Understood);
        assert!(g.play(1, 30).iter().all(|r| *r == Review::Nothing));
    }
}
