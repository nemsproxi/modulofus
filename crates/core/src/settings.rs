use crate::geometry::Rect;
use crate::input::{Action, MouseButton, Router, Trigger};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};

pub const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModuleId {
    Windows,
    Craft,
    Jobs,
    Ganymede,
}

impl ModuleId {
    pub const ALL: [ModuleId; 4] = [ModuleId::Windows, ModuleId::Craft, ModuleId::Jobs, ModuleId::Ganymede];
}

/// Manière de refaire un clic dans les autres fenêtres.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClickMethod {
    /// Envoyé à la fenêtre sans l'afficher.
    #[default]
    Background,
    /// Chaque fenêtre passe devant le temps du clic.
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
    pub repeat_unchecked: Vec<String>,
    pub click_method: ClickMethod,
}

impl Default for Settings {
    fn default() -> Self {
        let panel = |id| (id, PanelState { enabled: id == ModuleId::Windows, ..PanelState::default() });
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
            repeat_unchecked: Vec::new(),
            click_method: ClickMethod::default(),
        }
    }
}

fn parse(text: &str) -> Result<Settings, String> {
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
    Ok(settings)
}

/// Lit les réglages. Un fichier illisible est mis de côté, et un avertissement est renvoyé.
pub fn load(path: &Path) -> (Settings, Option<String>) {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (Settings::default(), None),
        Err(e) => return (Settings::default(), Some(format!("Réglages inaccessibles : {e}"))),
    };
    match parse(&text) {
        Ok(settings) => (settings, None),
        Err(reason) => {
            let backup = path.with_extension("abime.json");
            let kept = fs::rename(path, &backup).is_ok();
            let end = if kept { format!(" L'ancien fichier est gardé : {}", backup.display()) } else { String::new() };
            (Settings::default(), Some(format!("{reason} Les réglages de départ sont utilisés.{end}")))
        }
    }
}

/// Écrit à côté puis renomme : le fichier en place n'est jamais à moitié écrit.
pub fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let draft = path.with_extension("tmp");
    fs::write(&draft, serde_json::to_string_pretty(settings)?)?;
    fs::rename(draft, path)
}

pub fn import(path: &Path) -> Result<Settings, String> {
    parse(&fs::read_to_string(path).map_err(|e| format!("Lecture impossible : {e}"))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn valeurs_par_defaut() {
        let s = Settings::default();
        assert!(s.panels[&ModuleId::Windows].enabled && s.panels[&ModuleId::Windows].visible);
        assert!(!s.panels[&ModuleId::Craft].enabled);
        assert!(s.panels.values().all(|p| p.pinned) && s.launcher.pinned);
        assert_eq!(s.panels.len(), 4);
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
