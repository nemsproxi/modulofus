//! Étape affichée dans l'appli Ganymède, d'après les fichiers qu'elle enregistre. Ils sont lus, jamais modifiés.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const CONF: &str = "conf.json";
const FOCUS: &str = "last_focused_guides.json";
/// Dossiers de guides imbriqués au plus.
const DEPTH: u32 = 6;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Conf {
    profile_in_use: String,
    profiles: Vec<Profile>,
}
#[derive(Deserialize)]
struct Profile {
    id: String,
    name: String,
    #[serde(default)]
    progresses: Vec<Progress>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    id: u32,
    current_step: u32,
}
#[derive(Deserialize)]
struct Guide {
    name: String,
    steps: Vec<GuideStep>,
}
#[derive(Deserialize)]
struct GuideStep {
    #[serde(default)]
    map: Option<String>,
    #[serde(default)]
    pos_x: i32,
    #[serde(default)]
    pos_y: i32,
    #[serde(default)]
    web_text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
    /// Zaap conseillé par l'auteur du guide.
    pub zaap: Option<(i32, i32)>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Step {
    pub profile: String,
    pub guide: String,
    /// À partir de 1.
    pub step: u32,
    pub steps: usize,
    /// Celle de l'étape, puis celles du texte, sans doublon.
    pub spots: Vec<Spot>,
}

/// Suit les fichiers de Ganymède, relus seulement quand ils changent.
pub struct Follower {
    dir: PathBuf,
    seen: Option<(Option<SystemTime>, Option<SystemTime>)>,
    pub step: Option<Step>,
}

impl Follower {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, seen: None, step: None }
    }

    /// Vrai si l'étape affichée a changé.
    pub fn refresh(&mut self) -> bool {
        let time = |name: &str| std::fs::metadata(self.dir.join(name)).and_then(|m| m.modified()).ok();
        let now = Some((time(CONF), time(FOCUS)));
        if self.seen == now {
            return false;
        }
        match read(&self.dir) {
            Err(HalfWritten) => false,
            Ok(step) => {
                self.seen = now;
                let changed = self.step != step;
                self.step = step;
                changed
            }
        }
    }
}

fn load<T: for<'a> Deserialize<'a>>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Fichier en cours d'écriture : l'étape connue reste, et la lecture sera retentée.
struct HalfWritten;

/// `None` : aucun guide ouvert, ou Ganymède absent.
fn read(dir: &Path) -> Result<Option<Step>, HalfWritten> {
    if !dir.join(CONF).exists() || !dir.join(FOCUS).exists() {
        return Ok(None);
    }
    let conf: Conf = load(&dir.join(CONF)).ok_or(HalfWritten)?;
    let focus: HashMap<String, Option<u32>> = load(&dir.join(FOCUS)).ok_or(HalfWritten)?;
    let Some(profile) = conf.profiles.into_iter().find(|p| p.id == conf.profile_in_use) else { return Ok(None) };
    let Some(id) = focus.get(&profile.id).copied().flatten() else { return Ok(None) };
    let Some(path) = find(&dir.join("guides"), &format!("{id}.json"), DEPTH) else { return Ok(None) };
    Ok(current(profile, id, load(&path).ok_or(HalfWritten)?))
}

fn current(profile: Profile, id: u32, guide: Guide) -> Option<Step> {
    let at = profile.progresses.iter().find(|p| p.id == id).map_or(0, |p| p.current_step);
    let step = guide.steps.get(at as usize)?;
    let mut spots = spots(&step.web_text);
    // L'étape a aussi une position à elle. « nomap » : aucune.
    let own = step.map.as_deref().is_some_and(|m| !m.is_empty() && !m.eq_ignore_ascii_case("nomap"));
    if own && !spots.iter().any(|s| (s.x, s.y) == (step.pos_x, step.pos_y)) {
        spots.insert(0, Spot { x: step.pos_x, y: step.pos_y, zaap: None });
    }
    Some(Step { profile: profile.name, guide: guide.name, step: at + 1, steps: guide.steps.len(), spots })
}

fn find(dir: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    let direct = dir.join(name);
    if direct.is_file() {
        return Some(direct);
    }
    let folders = std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
    folders.take_while(|_| depth > 0).find_map(|e| find(&e.path(), name, depth - 1))
}

/// Positions entre crochets d'un texte : `[-20,58]`, et `[zaap:-20,40]` collé à l'une d'elles.
fn spots(html: &str) -> Vec<Spot> {
    let mut list: Vec<Spot> = Vec::new();
    // Zaap écrit juste avant la position qu'il dessert, et fin de la dernière position lue.
    let (mut before, mut end) = (None, None);
    let mut from = 0;
    while let Some(open) = html[from..].find('[').map(|i| from + i) {
        from = open + 1;
        let Some(close) = html[from..].find(']').map(|i| from + i).filter(|c| c - open < 40) else { continue };
        let inside = html[from..close].to_lowercase().replace("&nbsp;", " ");
        let (zaap, text) = match inside.trim().strip_prefix("zaap") {
            Some(rest) => (true, rest.trim_start().trim_start_matches(':')),
            None => (false, inside.as_str()),
        };
        let Some((x, y)) = pair(text) else { continue };
        let joined = end.is_some_and(|end: usize| html[end..open].trim().is_empty());
        if zaap {
            match list.last_mut().filter(|_| joined && before.is_none()) {
                Some(last) => last.zaap = Some((x, y)),
                None => before = Some((x, y)),
            }
        } else {
            let zaap = before.take().filter(|_| joined);
            if !list.iter().any(|s| (s.x, s.y) == (x, y)) {
                list.push(Spot { x, y, zaap });
            }
        }
        end = Some(close + 1);
        from = close + 1;
    }
    list
}

fn pair(text: &str) -> Option<(i32, i32)> {
    let (x, y) = text.split_once([',', ';'])?;
    let read = |t: &str| t.trim().replace(['−', '–'], "-").parse::<i32>().ok().filter(|n| (-199..200).contains(n));
    Some((read(x)?, read(y)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn spot(x: i32, y: i32, zaap: Option<(i32, i32)>) -> Spot {
        Spot { x, y, zaap }
    }
    fn conf(step: u32) -> String {
        format!(r#"{{"autoTravelCopy":true,"profileInUse":"b","profiles":[{{"id":"a","name":"Autre","progresses":[]}},
            {{"id":"b","name":"Kiwi","level":50,"progresses":[{{"id":42,"currentStep":{step},"steps":{{}}}}]}}]}}"#)
    }
    fn folder() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("guides/Quêtes/Astrub")).unwrap();
        let guide = r#"{"id":42,"name":"Le Dofus","steps":[
            {"name":null,"map":"nomap","pos_x":0,"pos_y":0,"web_text":"<p>Lis bien.</p>"},
            {"map":"astrub","pos_x":4,"pos_y":-19,"web_text":"<p>Va en [5,-18] puis [4,-19]</p>"}]}"#;
        fs::write(dir.path().join("guides/Quêtes/Astrub/42.json"), guide).unwrap();
        fs::write(dir.path().join(FOCUS), r#"{"a":7,"b":42}"#).unwrap();
        fs::write(dir.path().join(CONF), conf(0)).unwrap();
        dir
    }

    #[test]
    fn positions_du_texte() {
        assert_eq!(spots("<p>Aller en [-20,-58] - parler, puis [ 3 ; 4 ]</p>"), [spot(-20, -58, None), spot(3, 4, None)]);
        assert_eq!(spots("[-20,-58][zaap:-20,40] ensuite [1,2]"), [spot(-20, -58, Some((-20, 40))), spot(1, 2, None)]);
        assert_eq!(spots("[ZAAP : -20 , 40] [-20,-58]"), [spot(-20, -58, Some((-20, 40)))]);
        assert_eq!(spots("[zaap:3,4] puis [1,2] et [1,2]"), [spot(1, 2, None)]);
        assert!(spots("[combat] [12] [é,è] [1,2").is_empty());
    }
    #[test]
    fn suit_l_etape_affichee() {
        let dir = folder();
        let mut f = Follower::new(dir.path().into());
        assert!(f.refresh());
        let step = f.step.clone().unwrap();
        assert_eq!((step.profile.as_str(), step.guide.as_str(), step.step, step.steps), ("Kiwi", "Le Dofus", 1, 2));
        assert!(step.spots.is_empty(), "sans carte");
        assert!(!f.refresh(), "rien n'a changé");
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        fs::write(dir.path().join(CONF), conf(1)).unwrap();
        fs::File::options().write(true).open(dir.path().join(CONF)).unwrap().set_modified(later).unwrap();
        assert!(f.refresh());
        assert_eq!(f.step.as_ref().unwrap().spots, [spot(5, -18, None), spot(4, -19, None)]);
        // À moitié écrit : l'étape connue reste, puis la suite est lue.
        fs::write(dir.path().join(CONF), "{").unwrap();
        assert!(!f.refresh() && f.step.is_some());
        fs::write(dir.path().join(CONF), conf(0)).unwrap();
        assert!(f.refresh() && f.step.as_ref().unwrap().step == 1);
    }
    #[test]
    fn sans_guide_ouvert_l_ancienne_etape_disparait() {
        let dir = folder();
        let mut f = Follower::new(dir.path().into());
        assert!(f.refresh());
        // L'autre profil n'a aucun guide ouvert, puis un guide supprimé, puis une valeur vide.
        for focus in [r#"{"a":7}"#, r#"{"b":999}"#, r#"{"a":42,"b":null}"#] {
            fs::write(dir.path().join(FOCUS), r#"{"b":42}"#).unwrap();
            f.seen = None;
            f.refresh();
            assert!(f.step.is_some());
            fs::write(dir.path().join(FOCUS), focus).unwrap();
            f.seen = None;
            assert!(f.refresh() && f.step.is_none(), "{focus}");
            assert!(f.seen.is_some(), "les fichiers ne sont pas relus sans fin");
        }
    }
    #[test]
    fn guide_en_cours_d_ecriture() {
        let dir = folder();
        let path = dir.path().join("guides/Quêtes/Astrub/42.json");
        let guide = fs::read(&path).unwrap();
        let mut f = Follower::new(dir.path().into());
        fs::write(&path, &guide[..40]).unwrap();
        assert!(!f.refresh() && f.step.is_none());
        fs::write(&path, guide).unwrap();
        assert!(f.refresh() && f.step.is_some(), "la lecture est retentée");
    }
    #[test]
    fn ganymede_absent() {
        let dir = tempfile::tempdir().unwrap();
        let mut f = Follower::new(dir.path().join("rien"));
        assert!(!f.refresh() && f.step.is_none());
    }
}
