use crate::files::{self, Loaded};
use crate::geometry::Rect;
use crate::input::{Action, MouseButton, Router, Trigger};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{collections::BTreeMap, io};

pub const VERSION: u32 = 1;
const LAYOUT: u32 = 3;
/// Ctrl + Maj + F.
const SEARCH: Trigger = Trigger::Key { vk: 0x46, ctrl: true, alt: false, shift: true };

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
    Hunt,
    Share,
    Sell,
    Stock,
}

impl ModuleId {
    pub const ALL: [ModuleId; 24] = [
        ModuleId::Windows,
        ModuleId::Craft,
        ModuleId::Jobs,
        ModuleId::Ganymede,
        ModuleId::Notes,
        ModuleId::Timers,
        ModuleId::Travel,
        ModuleId::Almanax,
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
        ModuleId::Hunt,
        ModuleId::Share,
        ModuleId::Sell,
        ModuleId::Stock,
    ];

    /// Fenêtre où ce module s'affiche : la sienne, ou celle dont il est un onglet. `None` : il travaille en arrière-plan et
    /// se règle dans la fenêtre principale.
    pub fn home(self) -> Option<ModuleId> {
        match self {
            ModuleId::Screen | ModuleId::Network | ModuleId::Share => None,
            ModuleId::Deals | ModuleId::Jobs | ModuleId::Stock => Some(ModuleId::Ideas),
            ModuleId::Sell | ModuleId::Session => Some(ModuleId::Trades),
            ModuleId::Loot => Some(ModuleId::Harvest),
            ModuleId::Travel | ModuleId::Quests => Some(ModuleId::Search),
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
    /// Rangement des modules dans les fenêtres. Absent avant la 0.1.24.
    pub layout: u32,
    pub launcher: PanelState,
    pub panels: BTreeMap<ModuleId, PanelState>,
    pub bindings: Vec<(Trigger, Action)>,
    pub order: Vec<String>,
    /// Personnages déjà choisis, repris au lancement.
    pub remembered: Vec<String>,
    /// Personnages montrés au joueur, qui n'en a pas voulu : ils ne sont plus proposés d'office.
    pub refused: Vec<String>,
    pub repeat_unchecked: Vec<String>,
    pub click_method: ClickMethod,
    pub companion: Companion,
    pub auto_update: bool,
    pub theme: String,
    /// Petite fenêtre de prix au survol d'un objet.
    pub glance: bool,
    /// Copie le prix à mettre dès qu'un objet est choisi dans l'onglet Vente.
    pub copy_price: bool,
    /// Jamais de prix proposé sous cette part du prix moyen, en pour cent.
    pub price_floor: u64,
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
    /// Ouverte et suivie avec ModuloFus. Absent avant la 0.1.23, où le module activé suffisait.
    pub auto: Option<bool>,
}

impl Default for Companion {
    fn default() -> Self {
        Self { path: None, pinned: true, rect: None, auto: None }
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
            layout: LAYOUT,
            launcher: PanelState { enabled: true, ..PanelState::default() },
            panels: ModuleId::ALL.into_iter().map(panel).collect(),
            bindings: vec![
                (Trigger::Mouse(MouseButton::X2), Action::Next),
                (Trigger::Mouse(MouseButton::X1), Action::Previous),
                (Trigger::Key { vk: 0x77, ctrl: false, alt: false, shift: false }, Action::StopRepeat),
                (SEARCH, Action::Search),
            ],
            order: Vec::new(),
            remembered: Vec::new(),
            refused: Vec::new(),
            repeat_unchecked: Vec::new(),
            click_method: ClickMethod::default(),
            companion: Companion { auto: Some(false), ..Companion::default() },
            auto_update: true,
            theme: String::new(),
            glance: true,
            copy_price: true,
            price_floor: 70,
            update_attempt: None,
            last_version: None,
        }
    }
}

/// Avant la 0.1.23, les fenêtres avaient d'autres largeurs : celles qui se touchaient se touchent encore.
fn repack(s: &mut Settings) {
    let Some(bar) = s.launcher.rect.filter(|r| r.w >= 200) else { return };
    let px = |points: i32| (f64::from(points * bar.w) / 256.0).round() as i32;
    let mut old: Vec<(Option<ModuleId>, Rect, i32)> = vec![(None, bar, px(48))];
    for (id, panel) in s.panels.iter().filter(|(_, p)| p.enabled) {
        let width = |r: Rect| match id {
            ModuleId::Hunt => r.w,
            ModuleId::Windows => px(320),
            _ => px(364),
        };
        old.extend(panel.rect.map(|r| (Some(*id), r, width(r))));
    }
    old.sort_by_key(|(_, r, _)| r.x);
    let mut placed: Vec<(Rect, i32)> = Vec::new();
    for (id, was, width) in old {
        let touching = |(o, _): &&(Rect, i32)| (o.right() - was.x).abs() <= 2 && o.y < was.bottom() && was.y < o.bottom();
        let x = placed.iter().find(touching).map_or(was.x, |(_, right)| *right);
        placed.push((was, x + width));
        let panel = match id {
            Some(id) => s.panels.get_mut(&id),
            None => Some(&mut s.launcher),
        };
        if let Some(panel) = panel {
            panel.rect = Some(Rect { x, w: width, ..was });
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
    let mut value: serde_json::Value =
        serde_json::from_str(text).map_err(|_| "Ce fichier de réglages est illisible.".to_string())?;
    match value.get("version").and_then(|v| v.as_u64()) {
        Some(v) if v == u64::from(VERSION) => {}
        Some(_) => return Err("Ces réglages viennent d'une autre version de ModuloFus.".into()),
        None => return Err("Ce fichier ne contient pas de réglages ModuloFus.".into()),
    }
    // Un module retiré depuis, ou venu d'une version plus récente, ne rend pas le fichier illisible.
    if let Some(panels) = value.get_mut("panels").and_then(|p| p.as_object_mut()) {
        panels.retain(|id, _| serde_json::from_value::<ModuleId>(id.as_str().into()).is_ok());
    }
    let layout = value.get("layout").and_then(|v| v.as_u64()).unwrap_or(0);
    let mut settings: Settings =
        serde_json::from_value(value).map_err(|_| "Ce fichier de réglages est abîmé.".to_string())?;
    if Router::new(settings.bindings.clone()).is_err() {
        return Err("Un même bouton est attribué deux fois dans ces réglages.".into());
    }
    for (id, panel) in Settings::default().panels {
        settings.panels.entry(id).or_insert(panel);
    }
    if settings.companion.auto.is_none() {
        settings.companion.auto = Some(settings.panels[&ModuleId::Ganymede].enabled);
        repack(&mut settings);
    }
    if layout < 2 {
        // La 0.1.23 l'activait avec Quêtes : seul le choix du joueur compte.
        let wanted = settings.companion.auto == Some(true);
        settings.panels.entry(ModuleId::Ganymede).or_default().enabled = wanted;
    }
    gather(&mut settings.panels);
    if layout < 3 && !settings.bindings.iter().any(|(t, a)| *t == SEARCH || *a == Action::Search) {
        settings.bindings.push((SEARCH, Action::Search));
    }
    settings.layout = LAYOUT;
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
    fn un_onglet_ajoute_suit_sa_fenetre() {
        // Réglages d'avant l'onglet Mon stock.
        let mut s = Settings::default();
        s.panels.remove(&ModuleId::Stock);
        for id in [ModuleId::Ideas, ModuleId::Deals] {
            let panel = s.panels.get_mut(&id).unwrap();
            (panel.enabled, panel.pinned) = (true, false);
        }
        let s = parse(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(s.panels[&ModuleId::Stock], s.panels[&ModuleId::Ideas]);
        assert!(s.panels[&ModuleId::Stock].enabled);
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
        // Avant : Prix de vente ouvert, Achats & ventes coupé, Butin actif mais masqué, écoute réseau affichée.
        for (id, visible, rect) in [(ModuleId::Sell, true, place), (ModuleId::Loot, false, None), (ModuleId::Network, true, None)] {
            s.panels.insert(id, PanelState { enabled: true, visible, rect, ..PanelState::default() });
        }
        let s = parse(&serde_json::to_string(&s).unwrap()).unwrap();
        for id in [ModuleId::Trades, ModuleId::Sell, ModuleId::Session] {
            assert_eq!((s.panels[&id].enabled, s.panels[&id].visible, s.panels[&id].rect), (true, true, place), "{id:?}");
        }
        assert_eq!((s.panels[&ModuleId::Harvest].enabled, s.panels[&ModuleId::Harvest].visible), (true, false));
        assert_eq!((s.panels[&ModuleId::Network].enabled, s.panels[&ModuleId::Network].visible), (true, false), "en arrière-plan");
        assert!(!s.panels[&ModuleId::Ideas].enabled && !s.panels[&ModuleId::Deals].enabled);
        assert_eq!(parse(&serde_json::to_string(&s).unwrap()).unwrap(), s, "une seule fois");
        let windows: Vec<ModuleId> = ModuleId::ALL.into_iter().filter(|id| id.home() == Some(*id)).collect();
        assert_eq!(windows.len(), 12);
        assert!(ModuleId::ALL.iter().filter_map(|id| id.home()).all(|h| windows.contains(&h)));
    }
    #[test]
    fn passage_a_la_0_1_23() {
        let mut s = Settings { companion: Companion::default(), ..Settings::default() };
        let at = |x, y, w| Some(Rect { x, y, w, h: 300 });
        s.launcher.rect = at(100, 0, 256);
        // Collées à la suite, et une autre posée ailleurs.
        for (id, rect) in [(ModuleId::Craft, at(356, 0, 340)), (ModuleId::Windows, at(696, 50, 280)), (ModuleId::Quests, at(1400, 500, 340))] {
            s.panels.insert(id, PanelState { enabled: true, rect, ..PanelState::default() });
        }
        let s = parse(&serde_json::to_string(&s).unwrap()).unwrap();
        let x = |id| s.panels[&id].rect.unwrap().x;
        assert_eq!((s.launcher.rect.unwrap().x, x(ModuleId::Craft), x(ModuleId::Windows), x(ModuleId::Quests)), (100, 148, 512, 1400));
        assert_eq!(s.companion.auto, Some(false), "Ganymède coupé : il ne se lance pas parce que Quêtes est actif");
        assert!(!s.panels[&ModuleId::Ganymede].enabled && s.panels[&ModuleId::Search].enabled, "Quêtes est dans Recherche");
        assert_eq!(parse(&serde_json::to_string(&s).unwrap()).unwrap(), s, "une seule fois");
        let mut s = Settings { companion: Companion::default(), ..Settings::default() };
        s.panels.get_mut(&ModuleId::Ganymede).unwrap().enabled = true;
        let s = parse(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!((s.companion.auto, s.panels[&ModuleId::Ganymede].enabled), (Some(true), true), "comme avant");
    }
    #[test]
    fn passage_a_la_0_1_24() {
        // Fichier de la 0.1.23 : deux modules retirés depuis, et Ganymède activé seulement parce que Quêtes l'était.
        let on = r#"{"enabled":true,"visible":true,"pinned":true}"#;
        let text = |auto: bool| format!(r#"{{"version":1,"companion":{{"auto":{auto}}},"panels":{{"turn":{on},"archi":{on},"quests":{on},"ganymede":{on},"jobs":{on}}}}}"#);
        let s = parse(&text(false)).unwrap();
        for id in [ModuleId::Search, ModuleId::Travel, ModuleId::Quests, ModuleId::Ideas, ModuleId::Deals, ModuleId::Jobs] {
            assert!(s.panels[&id].enabled, "{id:?}");
        }
        assert!(!s.panels[&ModuleId::Ganymede].enabled && parse(&text(true)).unwrap().panels[&ModuleId::Ganymede].enabled);
        let mut kept = s.clone();
        kept.panels.get_mut(&ModuleId::Ganymede).unwrap().enabled = true;
        assert_eq!(parse(&serde_json::to_string(&kept).unwrap()).unwrap(), kept, "ensuite, le choix du joueur tient");
    }
    #[test]
    fn raccourci_de_recherche_propose_une_seule_fois() {
        let search = |s: &Settings| s.bindings.iter().filter(|(_, a)| *a == Action::Search).map(|(t, _)| *t).collect::<Vec<_>>();
        let old = |bindings: &str| parse(&format!(r#"{{"version":1,"layout":2,"bindings":{bindings}}}"#)).unwrap();
        assert_eq!(search(&old("[]")), [SEARCH]);
        assert_eq!(search(&old(r#"[[{"mouse":"middle"},"search"]]"#)), [Trigger::Mouse(MouseButton::Middle)], "le sien est gardé");
        assert!(search(&old(r#"[[{"key":{"vk":70,"ctrl":true,"alt":false,"shift":true}},"next"]]"#)).is_empty(), "la touche sert déjà");
        let mut s = old("[]");
        s.bindings.clear();
        assert!(search(&parse(&serde_json::to_string(&s).unwrap()).unwrap()).is_empty(), "retiré par le joueur, il ne revient pas");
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
