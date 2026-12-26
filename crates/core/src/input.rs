use crate::accounts::WindowId;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Trigger {
    Mouse(MouseButton),
    Key { vk: u16, ctrl: bool, alt: bool, shift: bool },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Next,
    Previous,
    Account(String),
    /// Premier de l'ordre.
    First,
    /// Compte affiché juste avant.
    Back,
    /// Prochaine fenêtre qui clignote.
    NextAlert,
    /// Barre de recherche.
    Search,
    StopRepeat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foreground {
    Dofus(WindowId),
    ModuloFus,
    Other,
}

#[derive(Clone, Copy, Debug)]
pub struct InputEvent {
    pub trigger: Trigger,
    pub down: bool,
    pub x: i32,
    pub y: i32,
    pub time_ms: u32,
    pub injected: bool,
    pub under_cursor: Option<WindowId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Pass,
    /// L'événement ne va pas plus loin.
    Swallow,
    /// Comme `Swallow`, et l'action est lancée.
    Run(Action),
    /// L'événement continue, et le clic est refait ailleurs. Coordonnées d'écran.
    Repeat { source: WindowId, x: i32, y: i32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BindingError {
    Duplicate(Trigger),
    Reserved(Trigger),
}

const CLICK_DISTANCE: i32 = 8;
const CLICK_TIME_MS: u32 = 500;

#[derive(Clone, Copy)]
struct Press {
    window: WindowId,
    x: i32,
    y: i32,
    time_ms: u32,
}

/// Décide du sort de chaque clic ou touche. Ne fait aucun appel à Windows.
pub struct Router {
    bindings: Vec<(Trigger, Action)>,
    repeat: bool,
    /// Fenêtres & souris est coupé : seule la recherche répond.
    only_search: bool,
    /// Boutons et touches dont l'appui a été avalé : leur relâchement le sera aussi.
    held: HashSet<Trigger>,
    press: Option<Press>,
}

impl Router {
    pub fn new(bindings: Vec<(Trigger, Action)>) -> Result<Self, BindingError> {
        let mut seen = HashSet::new();
        for (trigger, _) in &bindings {
            if matches!(trigger, Trigger::Mouse(MouseButton::Left | MouseButton::Right)) {
                return Err(BindingError::Reserved(*trigger));
            }
            if !seen.insert(*trigger) {
                return Err(BindingError::Duplicate(*trigger));
            }
        }
        Ok(Self { bindings, repeat: false, only_search: false, held: HashSet::new(), press: None })
    }

    pub fn set_repeat(&mut self, on: bool) {
        self.repeat = on;
        self.press = None;
    }

    pub fn set_only_search(&mut self, on: bool) {
        self.only_search = on;
    }

    pub fn repeat(&self) -> bool {
        self.repeat
    }

    pub fn route(&mut self, event: &InputEvent, foreground: Foreground) -> Decision {
        if event.injected {
            return Decision::Pass;
        }
        if event.trigger == Trigger::Mouse(MouseButton::Left) {
            return self.left_click(event, foreground);
        }
        let key = without_modifiers(event.trigger);
        if !event.down {
            return if self.held.remove(&key) { Decision::Swallow } else { Decision::Pass };
        }
        if self.held.contains(&key) {
            return Decision::Swallow;
        }
        let Some((_, action)) = self.bindings.iter().find(|(t, _)| *t == event.trigger) else {
            return Decision::Pass;
        };
        let action = action.clone();
        let usable = match action {
            // Demandée à tout moment. Hors du jeu, une touche seule ou un bouton de la souris garde son usage habituel.
            Action::Search => foreground != Foreground::Other || matches!(event.trigger, Trigger::Key { ctrl, alt, .. } if ctrl || alt),
            _ if self.only_search => false,
            Action::StopRepeat => self.repeat,
            _ => foreground != Foreground::Other,
        };
        if !usable {
            return Decision::Pass;
        }
        if action == Action::StopRepeat {
            self.set_repeat(false);
        }
        self.held.insert(key);
        Decision::Run(action)
    }

    fn left_click(&mut self, event: &InputEvent, foreground: Foreground) -> Decision {
        if event.down {
            self.press = match foreground {
                Foreground::Dofus(window) if self.repeat && event.under_cursor == Some(window) => {
                    Some(Press { window, x: event.x, y: event.y, time_ms: event.time_ms })
                }
                _ => None,
            };
            return Decision::Pass;
        }
        match self.press.take() {
            Some(p)
                if (event.x - p.x).abs() <= CLICK_DISTANCE
                    && (event.y - p.y).abs() <= CLICK_DISTANCE
                    && event.time_ms.wrapping_sub(p.time_ms) <= CLICK_TIME_MS =>
            {
                Decision::Repeat { source: p.window, x: p.x, y: p.y }
            }
            _ => Decision::Pass,
        }
    }
}

/// Une touche relâchée est reconnue même si Ctrl, Alt ou Maj ont été lâchés avant elle.
fn without_modifiers(trigger: Trigger) -> Trigger {
    match trigger {
        Trigger::Key { vk, .. } => Trigger::Key { vk, ctrl: false, alt: false, shift: false },
        mouse => mouse,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Foreground::*;

    const F8: Trigger = Trigger::Key { vk: 0x77, ctrl: false, alt: false, shift: false };
    const X2: Trigger = Trigger::Mouse(MouseButton::X2);
    const LEFT: Trigger = Trigger::Mouse(MouseButton::Left);

    fn router() -> Router {
        Router::new(vec![(X2, Action::Next), (F8, Action::StopRepeat)]).unwrap()
    }
    #[test]
    fn recherche_a_tout_moment() {
        let key = |down| ev(Trigger::Key { vk: 0x46, ctrl: true, alt: false, shift: true }, down);
        let mut r = Router::new(vec![(key(true).trigger, Action::Search), (X2, Action::Next)]).unwrap();
        for front in [Other, ModuloFus, Dofus(1)] {
            assert_eq!(r.route(&key(true), front), Decision::Run(Action::Search));
            assert_eq!(r.route(&key(false), front), Decision::Swallow);
        }
        // Un bouton ou une touche seule garde son usage dans les autres programmes.
        for alone in [Trigger::Mouse(MouseButton::Middle), Trigger::Key { vk: 0x72, ctrl: false, alt: false, shift: false }] {
            let mut r = Router::new(vec![(alone, Action::Search)]).unwrap();
            assert_eq!(r.route(&ev(alone, true), Other), Decision::Pass);
            assert_eq!(r.route(&ev(alone, true), Dofus(1)), Decision::Run(Action::Search));
        }
        // Fenêtres & souris coupé : les autres raccourcis se taisent.
        r.set_only_search(true);
        assert_eq!(r.route(&ev(X2, true), Dofus(1)), Decision::Pass);
        assert_eq!(r.route(&key(true), Other), Decision::Run(Action::Search));
    }
    fn active() -> Router {
        let mut r = router();
        r.set_repeat(true);
        r
    }
    fn ev(trigger: Trigger, down: bool) -> InputEvent {
        InputEvent { trigger, down, x: 100, y: 100, time_ms: 1000, injected: false, under_cursor: Some(1) }
    }
    /// Appui en (100, 100) à 1000 ms puis relâchement modifié par `f`.
    fn click(r: &mut Router, f: impl Fn(&mut InputEvent)) -> (Decision, Decision) {
        let down = r.route(&ev(LEFT, true), Dofus(1));
        let mut up = ev(LEFT, false);
        up.time_ms = 1090;
        f(&mut up);
        (down, r.route(&up, Dofus(1)))
    }

    #[test]
    fn x2_suivante_puis_relache_avale() {
        let mut r = router();
        assert_eq!(r.route(&ev(X2, true), Dofus(1)), Decision::Run(Action::Next));
        // La fenêtre active a changé entre-temps : le relâchement reste avalé.
        assert_eq!(r.route(&ev(X2, false), Other), Decision::Swallow);
    }
    #[test]
    fn x2_marche_depuis_modulofus() {
        assert_eq!(router().route(&ev(X2, true), ModuloFus), Decision::Run(Action::Next));
    }
    #[test]
    fn touche_maintenue_une_seule_action() {
        let mut r = Router::new(vec![(F8, Action::Next)]).unwrap();
        assert_eq!(r.route(&ev(F8, true), Dofus(1)), Decision::Run(Action::Next));
        assert_eq!(r.route(&ev(F8, true), Dofus(1)), Decision::Swallow);
    }
    #[test]
    fn x2_hors_jeu() {
        let mut r = router();
        assert_eq!(r.route(&ev(X2, true), Other), Decision::Pass);
        assert_eq!(r.route(&ev(X2, false), Other), Decision::Pass);
    }
    #[test]
    fn clic_repete_au_point_d_appui() {
        let got = click(&mut active(), |e| e.x = 103);
        assert_eq!(got, (Decision::Pass, Decision::Repeat { source: 1, x: 100, y: 100 }));
    }
    #[test]
    fn glisser() {
        assert_eq!(click(&mut active(), |e| e.x = 109).1, Decision::Pass);
    }
    #[test]
    fn clic_long() {
        assert_eq!(click(&mut active(), |e| e.time_ms = 1501).1, Decision::Pass);
        assert_ne!(click(&mut active(), |e| e.time_ms = 1500).1, Decision::Pass);
    }
    #[test]
    fn clic_simule() {
        let mut r = active();
        let mut e = ev(LEFT, true);
        e.injected = true;
        r.route(&e, Dofus(1));
        e.down = false;
        assert_eq!(r.route(&e, Dofus(1)), Decision::Pass);
    }
    #[test]
    fn clic_sur_modulofus() {
        let mut r = active();
        let mut e = ev(LEFT, true);
        e.under_cursor = Some(50);
        r.route(&e, Dofus(1));
        e.down = false;
        assert_eq!(r.route(&e, Dofus(1)), Decision::Pass);
    }
    #[test]
    fn premier_clic_sur_dofus_en_arriere_plan() {
        // Le clic qui met Dofus devant n'est pas un clic de jeu.
        let mut r = active();
        r.route(&ev(LEFT, true), Other);
        assert_eq!(r.route(&ev(LEFT, false), Dofus(1)), Decision::Pass);
    }
    #[test]
    fn inactif_au_depart() {
        assert!(!router().repeat());
        assert_eq!(click(&mut router(), |_| {}).1, Decision::Pass);
    }
    #[test]
    fn f8_coupe_partout() {
        let mut r = active();
        assert_eq!(r.route(&ev(F8, true), Other), Decision::Run(Action::StopRepeat));
        assert!(!r.repeat());
    }
    #[test]
    fn f8_libre_si_inactif() {
        assert_eq!(router().route(&ev(F8, true), Dofus(1)), Decision::Pass);
    }
    #[test]
    fn doublon() {
        let got = Router::new(vec![(X2, Action::Next), (X2, Action::Previous)]);
        assert_eq!(got.err(), Some(BindingError::Duplicate(X2)));
    }
    #[test]
    fn clic_gauche_et_droit_reserves() {
        for b in [MouseButton::Left, MouseButton::Right] {
            let t = Trigger::Mouse(b);
            assert_eq!(Router::new(vec![(t, Action::Next)]).err(), Some(BindingError::Reserved(t)));
        }
    }
}
