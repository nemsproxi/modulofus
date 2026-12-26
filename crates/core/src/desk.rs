//! Pense-bête et minuteurs.

use crate::files;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const MAX_TEXT: usize = 200;
const MAX_COORDINATE: i32 = 999;
const MAX_NOTES: usize = 200_000;
const MAX_SECONDS: i64 = 30 * 86_400;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    #[default]
    Never,
    Daily,
    Weekly,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: u32,
    pub text: String,
    #[serde(default)]
    pub repeat: Repeat,
    /// Jour local où la tâche a été faite, « 2026-12-25 ». L'interface en déduit si elle est à refaire.
    #[serde(default)]
    pub done_on: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Timer {
    pub id: u32,
    pub text: String,
    #[serde(deserialize_with = "files::moment")]
    pub seconds: i64,
    /// Fin prévue, en secondes depuis 1970. `None` : arrêté.
    #[serde(default, deserialize_with = "files::moment_or_none")]
    pub ends_at: Option<i64>,
    /// Terminé, pas encore vu par le joueur.
    #[serde(default)]
    pub rang: bool,
}

/// Lieu ajouté par le joueur.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub id: u32,
    pub name: String,
    pub x: i32,
    pub y: i32,
}

/// Une séance de jeu, pour les kamas par heure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    #[serde(deserialize_with = "files::moment")]
    pub started_at: i64,
    #[serde(default, deserialize_with = "files::moment_or_none")]
    pub ended_at: Option<i64>,
    pub before: u64,
    pub after: Option<u64>,
    #[serde(default)]
    pub text: String,
    /// Les kamas viennent du jeu, rien n'est à taper.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
}

/// Offrande de l'Almanax, par personnage.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Almanax {
    /// Jour des offrandes cochées, « 2026-12-25 ». Celles d'un autre jour ne comptent plus.
    pub day: String,
    pub done: BTreeSet<String>,
    /// Personnages qui ne la font pas.
    pub away: BTreeSet<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Content {
    pub notes: String,
    pub tasks: Vec<Task>,
    pub timers: Vec<Timer>,
    /// Lieux favoris du module Déplacements, tels que l'interface les nomme.
    pub favorites: Vec<String>,
    pub places: Vec<Place>,
    /// Archimonstres capturés, par personnage. Le module a été retiré en 0.1.24 : la liste est gardée, et copiée une fois
    /// dans un fichier lisible.
    pub captures: BTreeMap<String, BTreeSet<u32>>,
    pub captures_saved: bool,
    /// La plus récente à la fin.
    pub sessions: Vec<Session>,
    pub almanax: Almanax,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeskChange {
    Notes(String),
    AddTask { text: String, repeat: Repeat },
    Done { id: u32, day: Option<String> },
    RemoveTask(u32),
    AddTimer { text: String, seconds: i64 },
    Start(u32),
    Stop(u32),
    RemoveTimer(u32),
    Favorite { place: String, on: bool },
    AddPlace { name: String, x: i32, y: i32 },
    RemovePlace(u32),
    /// Offrande du jour faite, ou décochée.
    Offered { character: String, day: String, on: bool },
    /// Ce personnage fait-il l'Almanax ?
    AlmanaxFor { character: String, on: bool },
    StartSession {
        kamas: u64,
        text: String,
        #[serde(default)]
        auto: bool,
    },
    /// `before` : départ corrigé, quand un personnage n'était pas encore suivi au début.
    EndSession {
        kamas: u64,
        #[serde(default)]
        before: Option<u64>,
    },
    /// Désignée par son heure de début.
    RemoveSession(i64),
}

pub struct Desk {
    content: Content,
    path: PathBuf,
    writable: bool,
}

impl Desk {
    /// Ouvre le pense-bête. Le second résultat est un avertissement à afficher.
    pub fn open(dir: &Path) -> (Self, Option<String>) {
        let path = dir.join("pense-bete.json");
        let parse = |t: &str| serde_json::from_str::<Content>(t).map_err(|_| "Le pense-bête est abîmé.".to_string());
        let loaded = files::load(&path, parse);
        (Self { content: loaded.value.unwrap_or_default(), path, writable: loaded.writable }, loaded.warning)
    }

    pub fn content(&self) -> &Content {
        &self.content
    }

    /// Remplace tout par une sauvegarde, ou ne change rien.
    pub fn restore(&mut self, content: Content) -> Result<(), String> {
        let before = std::mem::replace(&mut self.content, content);
        let saved = self.save();
        if saved.is_err() {
            self.content = before;
        }
        saved
    }

    /// Écrit une seule fois les captures dans ce dossier. Rend le fichier s'il vient d'être créé.
    pub fn export_captures(&mut self, folder: &Path) -> Result<Option<PathBuf>, String> {
        let c = &self.content;
        if c.captures_saved || c.captures.values().all(BTreeSet::is_empty) {
            return Ok(None);
        }
        let all: Vec<(u32, String)> = serde_json::from_str(include_str!("../data/archimonstres.json")).expect("liste fournie");
        let mut text = String::from("Archimonstres cochés dans ModuloFus\r\n");
        for (character, owned) in &c.captures {
            let names = |have: bool| all.iter().filter(|(id, _)| owned.contains(id) == have).map(|(_, name)| format!("- {name}\r\n")).collect::<String>();
            text += &format!("\r\n{character}, {} sur {}\r\n\r\nCapturés :\r\n{}\r\nManquants :\r\n{}", owned.len(), all.len(), names(true), names(false));
        }
        let path = folder.join("ModuloFus - Archimonstres.txt");
        std::fs::write(&path, text).map_err(|e| format!("Liste d'archimonstres non écrite : {e}"))?;
        self.content.captures_saved = true;
        self.save()?;
        Ok(Some(path))
    }

    fn save(&self) -> Result<(), String> {
        if !self.writable {
            return Err("Pense-bête non enregistré : son fichier était inaccessible au lancement.".into());
        }
        files::save(&self.path, &self.content).map_err(|e| format!("Pense-bête non enregistré : {e}"))
    }

    fn next_id(&self) -> u32 {
        let c = &self.content;
        let used = c.tasks.iter().map(|t| t.id).chain(c.timers.iter().map(|t| t.id)).chain(c.places.iter().map(|p| p.id));
        used.max().unwrap_or(0).saturating_add(1)
    }

    pub fn apply(&mut self, change: DeskChange, now: i64) -> Result<(), String> {
        let id = self.next_id();
        let c = &mut self.content;
        let timer = |c: &mut Content, id: u32, ends: bool| {
            if let Some(t) = c.timers.iter_mut().find(|t| t.id == id) {
                t.ends_at = ends.then_some(now + t.seconds);
                t.rang = false;
            }
        };
        match change {
            DeskChange::Notes(text) => c.notes = text.chars().take(MAX_NOTES).collect(),
            DeskChange::AddTask { text, repeat } => c.tasks.push(Task { id, text: label(&text)?, repeat, done_on: None }),
            DeskChange::Done { id, day } => {
                if let Some(t) = c.tasks.iter_mut().find(|t| t.id == id) {
                    t.done_on = day;
                }
            }
            DeskChange::RemoveTask(id) => c.tasks.retain(|t| t.id != id),
            DeskChange::AddTimer { text, seconds } => {
                if !(1..=MAX_SECONDS).contains(&seconds) {
                    return Err("Choisis une durée entre 1 seconde et 30 jours.".into());
                }
                c.timers.push(Timer { id, text: label(&text)?, seconds, ends_at: Some(now + seconds), rang: false });
            }
            DeskChange::Start(id) => timer(c, id, true),
            DeskChange::Stop(id) => timer(c, id, false),
            DeskChange::RemoveTimer(id) => c.timers.retain(|t| t.id != id),
            DeskChange::Favorite { place, on } => {
                c.favorites.retain(|p| *p != place);
                if on {
                    c.favorites.push(label(&place)?);
                }
            }
            DeskChange::AddPlace { name, x, y } => {
                let name = label(&name)?;
                if [x, y].iter().any(|n| !(-MAX_COORDINATE..=MAX_COORDINATE).contains(n)) {
                    return Err("Cette position n'existe pas.".into());
                }
                if c.places.iter().any(|p| (&p.name, p.x, p.y) == (&name, x, y)) {
                    return Err("Ce lieu est déjà enregistré.".into());
                }
                c.places.push(Place { id, name, x, y });
            }
            DeskChange::RemovePlace(id) => c.places.retain(|p| p.id != id),
            DeskChange::StartSession { kamas, text, auto } => {
                if c.sessions.last().is_some_and(|s| s.ended_at.is_none()) {
                    return Err("Une session est déjà en cours.".into());
                }
                // Le début sert d'identifiant : deux sessions ne partagent pas la même seconde.
                let started_at = c.sessions.last().map_or(now, |s| now.max(s.started_at + 1));
                let text = text.trim().chars().take(MAX_TEXT).collect();
                c.sessions.push(Session { started_at, ended_at: None, before: kamas, after: None, text, auto });
            }
            DeskChange::EndSession { kamas, before } => {
                let open = c.sessions.last_mut().filter(|s| s.ended_at.is_none()).ok_or("Aucune session en cours.")?;
                open.ended_at = Some(now.max(open.started_at));
                open.after = Some(kamas);
                open.before = before.unwrap_or(open.before);
            }
            DeskChange::RemoveSession(start) => c.sessions.retain(|s| s.started_at != start),
            DeskChange::Offered { character, day, on } => {
                let character = label(&character)?;
                if c.almanax.day != day {
                    (c.almanax.day, c.almanax.done) = (label(&day)?, BTreeSet::new());
                }
                put(&mut c.almanax.done, character, on);
            }
            DeskChange::AlmanaxFor { character, on } => put(&mut c.almanax.away, label(&character)?, !on),
        }
        self.save()
    }

    /// Noms des minuteurs qui viennent de finir. Chacun n'est rendu qu'une fois.
    pub fn ring(&mut self, now: i64) -> Vec<String> {
        let mut names = Vec::new();
        for t in self.content.timers.iter_mut().filter(|t| t.ends_at.is_some_and(|end| end <= now)) {
            t.ends_at = None;
            t.rang = true;
            names.push(t.text.clone());
        }
        if !names.is_empty() {
            // Un échec d'écriture sera signalé au prochain changement ; la sonnerie, elle, ne doit pas attendre.
            let _ = self.save();
        }
        names
    }
}

fn put(list: &mut BTreeSet<String>, name: String, on: bool) {
    if on {
        list.insert(name);
    } else {
        list.remove(&name);
    }
}

fn label(text: &str) -> Result<String, String> {
    let text: String = text.trim().chars().take(MAX_TEXT).collect();
    if text.is_empty() {
        return Err("Écris un nom.".into());
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desk() -> (Desk, tempfile::TempDir) {
        let d = tempfile::tempdir().unwrap();
        (Desk::open(d.path()).0, d)
    }

    #[test]
    fn notes_et_taches_retrouvees() {
        let (mut desk, dir) = desk();
        desk.apply(DeskChange::Notes("Rendez-vous 21 h".into()), 0).unwrap();
        desk.apply(DeskChange::AddTask { text: "  Almanax ".into(), repeat: Repeat::Daily }, 0).unwrap();
        let id = desk.content().tasks[0].id;
        desk.apply(DeskChange::Done { id, day: Some("2026-12-25".into()) }, 0).unwrap();
        let again = Desk::open(dir.path()).0;
        assert_eq!(again.content().notes, "Rendez-vous 21 h");
        assert_eq!((again.content().tasks[0].text.as_str(), again.content().tasks[0].done_on.as_deref()), ("Almanax", Some("2026-12-25")));
    }
    #[test]
    fn identifiants_jamais_repris() {
        let (mut desk, _d) = desk();
        for text in ["a", "b"] {
            desk.apply(DeskChange::AddTask { text: text.into(), repeat: Repeat::Never }, 0).unwrap();
        }
        let first = desk.content().tasks[0].id;
        desk.apply(DeskChange::RemoveTask(first), 0).unwrap();
        desk.apply(DeskChange::AddTimer { text: "c".into(), seconds: 60 }, 0).unwrap();
        assert_ne!(desk.content().tasks[0].id, desk.content().timers[0].id);
    }
    #[test]
    fn refuse_le_vide_et_les_durees_absurdes() {
        let (mut desk, _d) = desk();
        assert!(desk.apply(DeskChange::AddTask { text: "  ".into(), repeat: Repeat::Never }, 0).is_err());
        for seconds in [0, -5, MAX_SECONDS + 1] {
            assert!(desk.apply(DeskChange::AddTimer { text: "x".into(), seconds }, 0).is_err());
        }
    }
    #[test]
    fn favoris() {
        let (mut desk, dir) = desk();
        for on in [true, true] {
            desk.apply(DeskChange::Favorite { place: "0|Enileda|2|-16".into(), on }, 0).unwrap();
        }
        assert_eq!(Desk::open(dir.path()).0.content().favorites, ["0|Enileda|2|-16"]);
    }
    #[test]
    fn captures_exportees_une_seule_fois() {
        let (mut desk, dir) = desk();
        assert_eq!(desk.export_captures(dir.path()), Ok(None), "rien à garder");
        desk.restore(Content { captures: BTreeMap::from([("Kiwi".to_string(), BTreeSet::from([2354]))]), ..Content::default() }).unwrap();
        assert!(desk.export_captures(&dir.path().join("absent")).is_err());
        let path = desk.export_captures(dir.path()).unwrap().expect("fichier créé après un échec");
        let text = std::fs::read_to_string(path).unwrap();
        let (owned, missing) = text.split_once("Manquants").unwrap();
        assert!(owned.contains("Kiwi, 1 sur 286") && owned.contains("- Sousourizoto le Collant"));
        assert_eq!(missing.matches("- ").count(), 285);
        let mut again = Desk::open(dir.path()).0;
        assert_eq!(again.export_captures(dir.path()), Ok(None));
        assert_eq!(again.content().captures["Kiwi"].len(), 1, "la liste reste aussi dans ModuloFus");
    }
    #[test]
    fn offrandes_par_personnage_oubliees_le_lendemain() {
        let (mut desk, dir) = desk();
        let offer = |character: &str, day: &str, on| DeskChange::Offered { character: character.into(), day: day.into(), on };
        for c in [offer("Kiwi-Bleu", "2026-12-25", true), offer("Prune", "2026-12-25", true), offer("Prune", "2026-12-25", false)] {
            desk.apply(c, 0).unwrap();
        }
        desk.apply(DeskChange::AlmanaxFor { character: "Mangue".into(), on: false }, 0).unwrap();
        let set = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<BTreeSet<_>>();
        let saved = || Desk::open(dir.path()).0.content().almanax.clone();
        assert_eq!(saved(), Almanax { day: "2026-12-25".into(), done: set(&["Kiwi-Bleu"]), away: set(&["Mangue"]) });
        desk.apply(offer("Prune", "2026-12-26", true), 0).unwrap();
        desk.apply(DeskChange::AlmanaxFor { character: "Mangue".into(), on: true }, 0).unwrap();
        assert_eq!(saved(), Almanax { day: "2026-12-26".into(), done: set(&["Prune"]), away: set(&[]) });
        assert!(desk.apply(offer(" ", "2026-12-26", true), 0).is_err());
    }
    #[test]
    fn lieux_personnels() {
        let (mut desk, dir) = desk();
        let add = |name: &str, x, y| DeskChange::AddPlace { name: name.into(), x, y };
        desk.apply(add(" Mon enclos ", -12, 5), 0).unwrap();
        desk.apply(add("Banque de guilde", 3, -5), 0).unwrap();
        assert!(desk.apply(add("Mon enclos", -12, 5), 0).is_err(), "déjà enregistré");
        assert!(desk.apply(add("Mon enclos", -12, 6), 0).is_ok(), "même nom, autre position");
        assert!(desk.apply(add("", 1, 1), 0).is_err());
        assert!(desk.apply(add("Loin", 5000, 1), 0).is_err());
        let id = desk.content().places[1].id;
        desk.apply(DeskChange::RemovePlace(id), 0).unwrap();
        let places = Desk::open(dir.path()).0.content().places.clone();
        assert_eq!(places.iter().map(|p| (p.name.as_str(), p.x, p.y)).collect::<Vec<_>>(), [("Mon enclos", -12, 5), ("Mon enclos", -12, 6)]);
        assert_ne!(places[0].id, places[1].id);
    }
    #[test]
    fn restaure_une_sauvegarde() {
        let ((mut a, _d), (mut b, dir)) = (desk(), desk());
        a.apply(DeskChange::Notes("Rendez-vous".into()), 0).unwrap();
        b.restore(a.content().clone()).unwrap();
        assert_eq!(Desk::open(dir.path()).0.content(), a.content());
    }
    #[test]
    fn sessions_de_jeu() {
        let (mut desk, dir) = desk();
        assert!(desk.apply(DeskChange::EndSession { kamas: 5, before: None }, 10).is_err());
        desk.apply(DeskChange::StartSession { kamas: 1000, text: " Farm ".into(), auto: false }, 100).unwrap();
        assert!(desk.apply(DeskChange::StartSession { kamas: 1, text: String::new(), auto: false }, 101).is_err());
        desk.apply(DeskChange::EndSession { kamas: 500, before: None }, 3700).unwrap();
        desk.apply(DeskChange::StartSession { kamas: 500, text: String::new(), auto: false }, 100).unwrap();
        let sessions = Desk::open(dir.path()).0.content().sessions.clone();
        assert_eq!((sessions[0].text.as_str(), sessions[0].after, sessions[0].ended_at), ("Farm", Some(500), Some(3700)));
        assert_eq!(sessions[1].started_at, 101);
        desk.apply(DeskChange::RemoveSession(100), 0).unwrap();
        assert_eq!(desk.content().sessions.len(), 1);
    }
    #[test]
    fn une_session_automatique_corrige_son_depart() {
        let (mut desk, dir) = desk();
        let change = |text: &str| serde_json::from_str::<DeskChange>(text).unwrap();
        desk.apply(change(r#"{"startSession":{"kamas":1000,"text":"","auto":true}}"#), 100).unwrap();
        desk.apply(change(r#"{"endSession":{"kamas":5200,"before":5000}}"#), 200).unwrap();
        desk.apply(change(r#"{"startSession":{"kamas":7,"text":""}}"#), 300).unwrap();
        desk.apply(change(r#"{"endSession":{"kamas":9}}"#), 400).unwrap();
        let sessions = Desk::open(dir.path()).0.content().sessions.clone();
        assert_eq!(sessions.iter().map(|s| (s.auto, s.before, s.after)).collect::<Vec<_>>(), [(true, 5000, Some(5200)), (false, 7, Some(9))]);
    }
    #[test]
    fn un_minuteur_sonne_une_seule_fois() {
        let (mut desk, dir) = desk();
        desk.apply(DeskChange::AddTimer { text: "Enclos".into(), seconds: 60 }, 100).unwrap();
        let id = desk.content().timers[0].id;
        assert_eq!(desk.content().timers[0].ends_at, Some(160), "démarre à la création");
        assert!(desk.ring(159).is_empty());
        assert_eq!(desk.ring(160), ["Enclos"]);
        assert!(desk.ring(161).is_empty());
        assert!(Desk::open(dir.path()).0.content().timers[0].rang);
        desk.apply(DeskChange::Start(id), 200).unwrap();
        assert_eq!((desk.content().timers[0].ends_at, desk.content().timers[0].rang), (Some(260), false));
        desk.apply(DeskChange::Stop(id), 210).unwrap();
        assert!(desk.ring(1000).is_empty());
    }
    #[test]
    fn un_minuteur_fini_pendant_que_l_appli_etait_fermee_sonne_au_retour() {
        let (mut desk, dir) = desk();
        desk.apply(DeskChange::AddTimer { text: "Enclos".into(), seconds: 60 }, 100).unwrap();
        assert_eq!(Desk::open(dir.path()).0.ring(5000), ["Enclos"]);
    }
}
