use crate::files::{self, Loaded};
use crate::geometry::Rect;
use crate::input::{Action, MouseButton, Router, Trigger};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{collections::BTreeMap, io};

pub const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModuleId {
    Windows,
    Craft,
    Jobs,
    Ganymede,
    Notes,
    Timers,
    Travel,
    Almanax,
    Archi,
    Loot,
    Session,
    Trades,
    Search,
    Screen,
    Network,
    Crush,
    Ideas,
    Dungeons,
    Quests,
    Harvest,
    Deals,
    Turn,
    Hunt,
    Share,
    Sell,
}

impl ModuleId {
    pub const ALL: [ModuleId; 25] = [
        ModuleId::Windows,
        ModuleId::Craft,
        ModuleId::Jobs,
        ModuleId::Ganymede,
        ModuleId::Notes,
        ModuleId::Timers,
        ModuleId::Travel,
        ModuleId::Almanax,
        ModuleId::Archi,
        ModuleId::Loot,
        ModuleId::Session,
        ModuleId::Trades,
        ModuleId::Search,
        ModuleId::Screen,
        ModuleId::Network,
        ModuleId::Crush,
        ModuleId::Ideas,
        ModuleId::Dungeons,
        ModuleId::Quests,
        ModuleId::Harvest,
        ModuleId::Deals,
        ModuleId::Turn,
        ModuleId::Hunt,
        ModuleId::Share,
        ModuleId::Sell,
    ];

    /// Fenêtre où ce module s'affiche : la sienne, ou celle dont il est un onglet. `None` : il travaille en arrière-plan et
    /// se règle dans la fenêtre principale.
    pub fn home(self) -> Option<ModuleId> {
        match self {
            ModuleId::Screen | ModuleId::Network | ModuleId::Share => None,
            ModuleId::Deals => Some(ModuleId::Ideas),
            ModuleId::Sell | ModuleId::Session => Some(ModuleId::Trades),
            ModuleId::Ganymede => Some(ModuleId::Quests),
            ModuleId::Turn => Some(ModuleId::Dungeons),
            ModuleId::Timers => Some(ModuleId::Notes),
            own => Some(own),
        }
    }

    /// Modules activés et coupés ensemble, celui-ci compris.
    pub fn family(self) -> Vec<ModuleId> {
        match self.home() {
            None => vec![self],
            home => ModuleId::ALL.into_iter().filter(|id| id.home() == home).collect(),
        }
    }
}

/// Manière de refaire un clic dans les autres fenêtres.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClickMethod {
    /// Envoyé à la fenêtre sans l'afficher. Dofus 3 l'ignore souvent.
    Background,
    /// Chaque fenêtre passe devant le temps du clic.
    #[default]
    Foreground,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelState {
    pub enabled: bool,
    pub visible: bool,
    pub pinned: bool,
    pub rect: Option<Rect>,
}

impl Default for PanelState {
    fn default() -> Self {
        Self { enabled: false, visible: true, pinned: true, rect: None }
    }
}

/// La répétition du clic n'est volontairement pas enregistrée : elle est coupée à chaque lancement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub launcher: PanelState,
    pub panels: BTreeMap<ModuleId, PanelState>,
    pub bindings: Vec<(Trigger, Action)>,
    pub order: Vec<String>,
    /// Personnages déjà choisis, cochés d'avance au lancement.
    pub remembered: Vec<String>,
    pub repeat_unchecked: Vec<String>,
    pub click_method: ClickMethod,
    pub companion: Companion,
    pub auto_update: bool,
    pub theme: String,
    /// Petite fenêtre de prix au survol d'un objet.
    pub glance: bool,
    /// Dernière version dont l'installation a été lancée.
    pub update_attempt: Option<String>,
    /// Version au dernier lancement, pour montrer les nouveautés une seule fois.
    pub last_version: Option<String>,
}

/// Fenêtre de l'appli Ganymède.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Companion {
    /// Programme choisi à la main, s'il n'est pas à l'endroit habituel.
    pub path: Option<PathBuf>,
    pub pinned: bool,
    pub rect: Option<Rect>,
}

impl Default for Companion {
    fn default() -> Self {
        Self { path: None, pinned: true, rect: None }
    }
}

impl Default for Settings {
    fn default() -> Self {
        let panel = |id| (
            id, PanelState {
            enabled: matches!(id, ModuleId::Windows | ModuleId::Screen),
            visible: id.home().is_some(),
            ..PanelState::default()
        });
        Self {
            version: VERSION,
            launcher: PanelState { enabled: true, ..PanelState::default() },
            panels: ModuleId::ALL.into_iter().map(panel).collect(),
            bindings: vec![
                (Trigger::Mouse(MouseButton::X2), Action::Next),
                (Trigger::Mouse(MouseButton::X1), Action::Previous),
                (Trigger::Key { vk: 0x77, ctrl: false, alt: false, shift: false }, Action::StopRepeat),
            ],
            order: Vec::new(),
            remembered: Vec::new(),
            repeat_unchecked: Vec::new(),
            click_method: ClickMethod::default(),
            companion: Companion::default(),
            auto_update: true,
            theme: String::new(),
            glance: true,
            update_attempt: None,
            last_version: None,
        }
    }
}

/// Met d'accord les modules d'une même fenêtre. Avant la 0.1.23, chacun avait la sienne.
fn gather(panels: &mut BTreeMap<ModuleId, PanelState>) {
    for id in ModuleId::ALL {
        if id.home().is_none() {
            panels.entry(id).or_default().visible = false;
        } else if id.home() == Some(id) {
            let family = id.family();
            let Some(first) = std::iter::once(id).chain(family.clone()).find(|m| panels[m].enabled) else { continue };
            let shown = family.iter().any(|m| panels[m].enabled && panels[m].visible);
            // La fenêtre reste où le joueur avait mis la première qu'il utilisait.
            let window = PanelState { visible: shown, ..panels[&first].clone() };
            for member in family {
                panels.insert(member, window.clone());
            }
        }
    }
}

/// Vérifie et complète des réglages.
pub fn parse(text: &str) -> Result<Settings, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|_| "Ce fichier de réglages est illisible.".to_string())?;
    match value.get("version").and_then(|v| v.as_u64()) {
        Some(v) if v == u64::from(VERSION) => {}
        Some(_) => return Err("Ces réglages viennent d'une autre version de ModuloFus.".into()),
        None => return Err("Ce fichier ne contient pas de réglages ModuloFus.".into()),
    }
    let mut settings: Settings =
        serde_json::from_value(value).map_err(|_| "Ce fichier de réglages est abîmé.".to_string())?;
    if Router::new(settings.bindings.clone()).is_err() {
        return Err("Un même bouton est attribué deux fois dans ces réglages.".into());
    }
    for (id, panel) in Settings::default().panels {
        settings.panels.entry(id).or_insert(panel);
    }
    gather(&mut settings.panels);
    Ok(settings)
}

/// Lit les réglages. `writable` est faux si le fichier en place ne doit pas être remplacé.
pub fn open(path: &Path) -> Loaded<Settings> {
    files::load(path, parse)
}

pub fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    files::save(path, settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn load(path: &Path) -> (Settings, Option<String>) {
        let loaded = open(path);
        (loaded.value.unwrap_or_default(), loaded.warning)
    }
    fn import(path: &Path) -> Result<Settings, String> {
        parse(&fs::read_to_string(path).unwrap())
    }
    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn valeurs_par_defaut() {
        let s = Settings::default();
        assert!(s.panels[&ModuleId::Windows].enabled && s.panels[&ModuleId::Windows].visible);
        assert!(!s.panels[&ModuleId::Craft].enabled);
        assert!(s.panels.values().all(|p| p.pinned) && s.launcher.pinned);
        assert_eq!(s.panels.len(), ModuleId::ALL.len());
        assert!(s.bindings.contains(&(Trigger::Mouse(MouseButton::X2), Action::Next)));
        assert!(s.bindings.contains(&(Trigger::Mouse(MouseButton::X1), Action::Previous)));
        assert!(s.bindings.contains(&(Trigger::Key { vk: 0x77, ctrl: false, alt: false, shift: false }, Action::StopRepeat)));
    }
    #[test]
    fn aller_retour() {
        let (d, mut s) = (dir(), Settings::default());
        let path = d.path().join("sous-dossier").join("settings.json");
        s.order = vec!["Kiwi".into()];
        s.launcher.rect = Some(Rect { x: 1, y: 2, w: 3, h: 4 });
        s.bindings.push((Trigger::Mouse(MouseButton::Middle), Action::Account("Kiwi".into())));
        save(&path, &s).unwrap();
        assert_eq!(load(&path), (s, None));
    }
    #[test]
    fn premier_lancement() {
        assert_eq!(load(&dir().path().join("absent.json")), (Settings::default(), None));
    }
    #[test]
    fn fichier_abime() {
        let d = dir();
        let path = d.path().join("settings.json");
        fs::write(&path, "{oups").unwrap();
        let (s, warning) = load(&path);
        assert_eq!(s, Settings::default());
        assert!(warning.is_some());
        assert_eq!(fs::read_to_string(d.path().join("settings.abime.json")).unwrap(), "{oups");
    }
    #[test]
    fn octets_illisibles_mis_de_cote() {
        let d = dir();
        let path = d.path().join("settings.json");
        fs::write(&path, [0x7b, 0xff, 0xfe, 0x00, 0x9c]).unwrap();
        assert!(load(&path).1.is_some());
        assert_eq!(fs::read(d.path().join("settings.abime.json")).unwrap(), [0x7b, 0xff, 0xfe, 0x00, 0x9c]);
    }
    #[test]
    fn fichier_inaccessible_jamais_ecrase() {
        // Un dossier à la place du fichier : la lecture échoue sans que le fichier soit abîmé.
        let d = dir();
        let path = d.path().join("settings.json");
        fs::create_dir(&path).unwrap();
        let loaded = files::load(&path, parse);
        assert!(loaded.value.is_none() && loaded.warning.is_some() && !loaded.writable);
        fs::remove_dir(&path).unwrap();
        assert!(files::load(&path, parse).writable, "fichier absent");
    }
    #[test]
    fn champ_manquant() {
        let d = dir();
        let path = d.path().join("s.json");
        fs::write(&path, r#"{"version":1,"panels":{"craft":{"enabled":true}}}"#).unwrap();
        let (s, warning) = load(&path);
        assert_eq!(warning, None);
        assert!(s.panels[&ModuleId::Craft].enabled && s.panels[&ModuleId::Craft].pinned);
        assert!(s.panels[&ModuleId::Windows].enabled, "un module absent du fichier garde ses valeurs par défaut");
    }
    #[test]
    fn modules_reunis_dans_une_meme_fenetre() {
        let mut s = Settings::default();
        let place = Some(Rect { x: 7, y: 8, w: 340, h: 200 });
        // Avant : Prix de vente ouvert, Achats & ventes coupé, Tour de jeu actif mais masqué, écoute réseau affichée.
        for (id, visible, rect) in [(ModuleId::Sell, true, place), (ModuleId::Turn, false, None), (ModuleId::Network, true, None)] {
            s.panels.insert(id, PanelState { enabled: true, visible, rect, ..PanelState::default() });
        }
        let s = parse(&serde_json::to_string(&s).unwrap()).unwrap();
        for id in [ModuleId::Trades, ModuleId::Sell, ModuleId::Session] {
            assert_eq!((s.panels[&id].enabled, s.panels[&id].visible, s.panels[&id].rect), (true, true, place), "{id:?}");
        }
        assert_eq!((s.panels[&ModuleId::Dungeons].enabled, s.panels[&ModuleId::Dungeons].visible), (true, false));
        assert_eq!((s.panels[&ModuleId::Network].enabled, s.panels[&ModuleId::Network].visible), (true, false), "en arrière-plan");
        assert!(!s.panels[&ModuleId::Ideas].enabled && !s.panels[&ModuleId::Deals].enabled);
        assert_eq!(parse(&serde_json::to_string(&s).unwrap()).unwrap(), s, "une seule fois");
        let windows: Vec<ModuleId> = ModuleId::ALL.into_iter().filter(|id| id.home() == Some(*id)).collect();
        assert_eq!(windows.len(), 16);
        assert!(ModuleId::ALL.iter().filter_map(|id| id.home()).all(|h| windows.contains(&h)));
    }
    #[test]
    fn import_refuse() {
        let d = dir();
        let path = d.path().join("s.json");
        for content in ["{oups", r#"{"version":99}"#, "[]", "{}"] {
            fs::write(&path, content).unwrap();
            assert!(import(&path).is_err(), "{content}");
        }
        assert!(!d.path().join("s.abime.json").exists());
    }
    #[test]
    fn raccourci_en_double_refuse_a_l_import() {
        let d = dir();
        let path = d.path().join("s.json");
        let mut s = Settings::default();
        s.bindings.push((Trigger::Mouse(MouseButton::X2), Action::Previous));
        save(&path, &s).unwrap();
        assert!(import(&path).is_err());
    }
}
