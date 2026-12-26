//! Moteur de ModuloFus : réglages, comptes ouverts, raccourcis et file des actions.
//! Il ignore tout de l'interface, qui est prévenue par le trait `Ui`.

use crate::{click, companion, game, hook::Hooks, snap};
use modulofus_core::accounts::{
    character_name, game_version, has_game_version, is_dofus, newer_game, merge_order, refuse_choice, remember_choice, title_told, to_ask, Choice, Program, sort_accounts, step, Account, GameWindow, WindowId};
use modulofus_core::catalog::GAME_VERSION;
use modulofus_core::geometry::{self, bring_back, Layout, Rect};
use modulofus_core::input::{Action, BindingError, Decision, Foreground, InputEvent, MouseButton, Router, Trigger};
use modulofus_core::mishap::{attempt, forever};
use modulofus_core::repeat::{same_shape, targets, Client};
use modulofus_core::settings::{self, ClickMethod, ModuleId, Settings};
use serde::Serialize;
use std::path::PathBuf;
use windows::Win32::UI::WindowsAndMessaging::WINDOWPLACEMENT;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

/// Ce que le moteur annonce à l'interface.
pub trait Ui: Send + Sync + 'static {
    fn state(&self, state: AppState);
    fn repeat(&self, on: bool);
    /// Le joueur demande la barre de recherche.
    fn search(&self);
}

const ESCAPE: u16 = 0x1B;
/// Un clic resté trop longtemps en attente n'est plus répété.
const TOO_LATE: Duration = Duration::from_millis(700);

/// Repris sans question, ses personnages ne disent plus que le joueur est encore en train de lancer l'appli.
const LAUNCH: Duration = Duration::from_secs(30);

const LEFT: Trigger = Trigger::Mouse(MouseButton::Left);

struct Inner {
    settings: Settings,
    dirty: bool,
    /// Le dernier enregistrement a échoué, et le joueur le sait.
    unsaved: bool,
    router: Router,
    /// Fenêtres dont le titre contient une version « 3.x ».
    windows: Vec<game::Window>,
    choice: Choice,
    /// Une question attend le joueur : quelles fenêtres sont ses personnages.
    choosing: bool,
    /// Aucun choix n'a encore été fait depuis le lancement, ni par le joueur, ni d'après la dernière fois.
    first_choice: bool,
    /// Le joueur n'a rien décidé depuis le lancement : ses personnages connus sont repris, et seul un inconnu est demandé.
    alone: bool,
    launched: Instant,
    /// Il a déjà fait un geste dans ModuloFus, ou s'est servi d'un raccourci.
    acted: bool,
    update: Update,
    whats_new: Option<String>,
    accounts: Vec<Account>,
    active: Option<WindowId>,
    /// Dernier compte affiché, point de départ quand Dofus n'est pas devant.
    last: Option<WindowId>,
    /// Compte affiché avant `last`.
    previous: Option<WindowId>,
    /// Fenêtres qui clignotent, la plus ancienne d'abord.
    alerts: Vec<WindowId>,
    /// Places d'avant le dernier rangement.
    before_arrange: Vec<(WindowId, WINDOWPLACEMENT)>,
    warning: Option<String>,
    /// Minuteurs terminés, à montrer dans toutes les fenêtres.
    alarms: Vec<String>,
    /// Le compte actif a changé sans que l'interface soit prévenue.
    stale: bool,
    /// Fenêtre de Ganymède, si elle est ouverte et que son module est actif.
    guest: Option<WindowId>,
    /// Le joueur a ouvert Ganymède depuis ModuloFus : sa fenêtre est suivie jusqu'à la fermeture.
    called: bool,
    capture: Option<mpsc::Sender<Option<Trigger>>>,
    /// Bouton choisi pendant la saisie d'un raccourci : son relâchement est avalé.
    captured: Option<Trigger>,
}

enum Job {
    Run(Action),
    Repeat { source: WindowId, x: i32, y: i32, since: Instant },
}

pub struct App {
    ui: Box<dyn Ui>,
    version: String,
    path: PathBuf,
    self_elevated: bool,
    /// Seulement pour les tests, dont les fausses fenêtres Dofus appartiennent au même programme.
    own_windows: bool,
    inner: Mutex<Inner>,
    hooks: Mutex<Option<Hooks>>,
    jobs: mpsc::Sender<Job>,
    /// Les autres fenêtres passent devant une à une : les clics du joueur ne sont pas répétés pendant ce temps.
    busy: AtomicBool,
    /// Faux si le fichier de réglages n'a pas pu être lu : on ne l'écrase pas.
    writable: bool,
    /// Vrai quand la répétition est coupée : arrête aussi celle en cours.
    stop: AtomicBool,
}

/// Où en est la mise à jour.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase", tag = "status")]
pub enum Update {
    /// Pas encore vérifié.
    #[default]
    Unknown,
    Checking,
    UpToDate,
    Available { version: String },
    Downloading { version: String },
    /// Téléchargée et vérifiée.
    Ready { version: String, failed_before: bool },
    Installing { version: String },
    Failed { reason: String },
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub id: WindowId,
    pub name: Option<String>,
    pub minimized: bool,
    pub active: bool,
    pub checked: bool,
    pub same_shape: bool,
    /// Rang dans la file d'alertes, à partir de 1.
    pub alert: Option<usize>,
}

/// Fenêtre proposée au joueur.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CandidateView {
    pub id: WindowId,
    pub title: String,
    pub name: Option<String>,
    pub process: String,
    /// À cocher d'avance.
    pub suggested: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub settings: Settings,
    pub accounts: Vec<AccountView>,
    pub repeat: bool,
    pub needs_admin: bool,
    pub warning: Option<String>,
    pub companion_open: bool,
    pub choosing: bool,
    /// Vide si aucun choix n'est en cours.
    pub candidates: Vec<CandidateView>,
    /// Fenêtres ouvertes depuis le choix, ni suivies ni refusées.
    pub new_windows: usize,
    pub version: String,
    pub update: Update,
    /// Nouveautés à montrer une fois, après une mise à jour.
    pub whats_new: Option<String>,
    pub alarms: Vec<String>,
    /// Version du jeu, si elle est plus récente que les données fournies.
    pub newer_game: Option<String>,
    pub can_undo_arrange: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl App {
    pub fn start(ui: impl Ui, path: PathBuf, version: &str) -> Arc<Self> {
        let loaded = settings::open(&path);
        let (settings, warning) = (loaded.value.unwrap_or_default(), loaded.warning);
        let choosing = settings.remembered.is_empty();
        let router = Router::new(settings.bindings.clone()).expect("raccourcis vérifiés au chargement");
        let (jobs, todo) = mpsc::channel();
        let app = Arc::new(Self {
            ui: Box::new(ui),
            version: version.to_string(),
            path,
            self_elevated: game::self_elevated(),
            own_windows: std::env::current_exe().is_ok_and(|p| p.file_name().is_some_and(|n| is_dofus(&n.to_string_lossy()))),
            inner: Mutex::new(Inner {
                settings,
                dirty: false,
                unsaved: false,
                router,
                windows: Vec::new(),
                choice: Choice::default(),
                choosing,
                first_choice: true,
                alone: true,
                launched: Instant::now(),
                acted: false,
                update: Update::default(),
                whats_new: None,
                accounts: Vec::new(),
                active: None,
                last: None,
                previous: None,
                alerts: Vec::new(),
                before_arrange: Vec::new(),
                warning,
                alarms: Vec::new(),
                stale: false,
                guest: None,
                called: false,
                capture: None,
                captured: None,
            }),
            hooks: Mutex::new(None),
            jobs,
            busy: AtomicBool::new(false),
            writable: loaded.writable,
            stop: AtomicBool::new(true),
        });
        let worker = app.clone();
        thread::spawn(move || {
            for job in todo {
                if attempt(|| worker.work(job)).is_none() {
                    // Arrêté en pleine répétition : sinon plus aucun clic du joueur ne serait suivi.
                    worker.busy.store(false, Ordering::Relaxed);
                }
            }
        });
        let watcher = app.clone();
        thread::spawn(move || forever(|| {
            // D'abord : une erreur dans la suite ne doit pas faire perdre les réglages.
            watcher.save();
            watcher.refresh();
            watcher.refresh_companion();
            thread::sleep(Duration::from_millis(500));
        }));
        app.update_hooks();
        app
    }

    pub fn settings(&self) -> Settings {
        lock(&self.inner).settings.clone()
    }

    pub fn view(&self) -> AppState {
        let inner = lock(&self.inner);
        let client = |id| inner.windows.iter().find(|w| w.id == id).map(|w| Client { id, w: w.w, h: w.h });
        let reference = inner.active.or(inner.last).and_then(client);
        let accounts = inner.accounts.iter().map(|a| AccountView {
            id: a.id,
            name: a.name.clone(),
            minimized: a.minimized,
            active: inner.active == Some(a.id),
            checked: a.name.as_ref().is_none_or(|n| !inner.settings.repeat_unchecked.contains(n)),
            alert: inner.alerts.iter().position(|id| *id == a.id).map(|i| i + 1),
            same_shape: a.minimized || reference.zip(client(a.id)).is_none_or(|(r, c)| same_shape(&r, &c)),
        });
        AppState {
            accounts: accounts.collect(),
            settings: inner.settings.clone(),
            repeat: inner.router.repeat(),
            needs_admin: !self.self_elevated
                && inner.windows.iter().any(|w| w.elevated == Some(true) && inner.accounts.iter().any(|a| a.id == w.id)),
            warning: inner.warning.clone(),
            companion_open: inner.guest.is_some(),
            choosing: inner.choosing,
            candidates: if inner.choosing { candidates(&inner) } else { Vec::new() },
            version: self.version.clone(),
            update: inner.update.clone(),
            whats_new: inner.whats_new.clone(),
            newer_game: newer(&inner),
            can_undo_arrange: inner.before_arrange.iter().any(|(id, _)| inner.accounts.iter().any(|a| a.id == *id)),
            new_windows: if inner.choosing { 0 } else { new_windows(&inner) },
            alarms: inner.alarms.clone(),
        }
    }

    pub fn emit(&self) {
        self.ui.state(self.view());
    }

    /// Change les réglages, les enregistre sous peu et prévient les fenêtres.
    pub fn change<T>(&self, f: impl FnOnce(&mut Settings) -> T) -> T {
        let result = {
            let mut inner = lock(&self.inner);
            inner.dirty = true;
            f(&mut inner.settings)
        };
        self.emit();
        result
    }

    /// Comme `change`, sans prévenir les fenêtres : sert pendant un déplacement.
    pub fn remember(&self, f: impl FnOnce(&mut Settings)) {
        let mut inner = lock(&self.inner);
        inner.dirty = true;
        f(&mut inner.settings);
    }

    pub fn save(&self) {
        let settings = {
            let mut inner = lock(&self.inner);
            if !std::mem::take(&mut inner.dirty) || !self.writable {
                return;
            }
            inner.settings.clone()
        };
        let saved = settings::save(&self.path, &settings);
        let told = {
            let mut inner = lock(&self.inner);
            // Un antivirus peut bloquer le fichier un instant : un nouvel essai suit.
            inner.dirty |= saved.is_err();
            std::mem::replace(&mut inner.unsaved, saved.is_err())
        };
        if let Some(e) = saved.err().filter(|_| !told) {
            self.warn(format!("Les réglages n'ont pas pu être enregistrés : {e}"));
        }
    }

    pub fn warn(&self, text: String) {
        {
            let warning = &mut lock(&self.inner).warning;
            *warning = match warning.take() {
                Some(old) if old.contains(&text) => Some(old),
                Some(old) => Some(format!("{old} {text}")),
                None => Some(text),
            };
        }
        self.emit();
    }

    /// Annonce des minuteurs terminés, sans prendre la main sur le jeu.
    pub fn alarm(&self, names: Vec<String>) {
        lock(&self.inner).alarms.extend(names);
        self.emit();
        // Trois fois : un seul son se perd dans ceux du jeu.
        thread::spawn(|| {
            for _ in 0..3 {
                game::beep();
                thread::sleep(Duration::from_millis(700));
            }
        });
    }

    pub fn forget_alarm(&self, name: &str) {
        lock(&self.inner).alarms.retain(|n| n != name);
        self.emit();
    }

    pub fn dismiss_alarms(&self) {
        lock(&self.inner).alarms.clear();
        self.emit();
    }

    pub fn dismiss_warning(&self) {
        lock(&self.inner).warning = None;
        self.emit();
    }

    fn refresh(&self) {
        let mut windows = game::titled(has_game_version);
        windows.retain(|w| !game::is_own(w.id) || self.own_windows);
        let changed = {
            let mut inner = lock(&self.inner);
            // Lue sous le verrou : une valeur plus ancienne effacerait un changement de compte en cours.
            let front = game::foreground();
            let titles = |list: &[game::Window]| list.iter().map(|w| (w.id, w.title.clone())).collect::<Vec<_>>();
            let listed = titles(&windows) != titles(&inner.windows);
            let mut open = to_core(&windows);
            inner.choice.forget_closed(&open);
            let asked = inner.choosing;
            if inner.alone && !inner.settings.remembered.is_empty() {
                let Settings { remembered, refused, .. } = &inner.settings;
                let new = open.iter().any(|w| to_ask(w, remembered, refused));
                (inner.first_choice, inner.choosing) = (false, new);
            }
            // Tant que le joueur n'a pas choisi, rien n'est suivi.
            let (choice, known) = (&inner.choice, &inner.settings.remembered);
            open.retain(|w| choice.follows(w, known) && !inner.first_choice);
            let accounts = sort_accounts(open, &inner.settings.order);
            let front = if self.busy.load(Ordering::Relaxed) { inner.active } else { front.or(inner.active) };
            let active = front.filter(|id| accounts.iter().any(|a| a.id == *id));
            let sizes = |list: &[game::Window]| list.iter().map(|w| (w.id, w.w, w.h)).collect::<Vec<_>>();
            let mut changed = std::mem::take(&mut inner.stale)
                || listed || asked != inner.choosing
                || accounts != inner.accounts || active != inner.active || sizes(&windows) != sizes(&inner.windows);
            inner.accounts = accounts;
            changed |= seen(&mut inner, active);
            inner.active = active;
            inner.windows = windows;
            changed
        };
        if changed {
            self.emit();
        }
    }

    // --- Ganymède ---

    /// Suit la fenêtre de Ganymède : la replace à son ouverture, puis retient où elle se trouve.
    fn refresh_companion(&self) {
        let settings = self.settings();
        let path = settings.companion.path.as_deref();
        let asked = settings.companion.auto == Some(true) || lock(&self.inner).called;
        let known = lock(&self.inner).guest;
        let look = || known.filter(|id| companion::still(*id, path)).or_else(|| companion::find(path));
        let guest = (asked && settings.panels[&ModuleId::Ganymede].enabled).then(look).flatten();
        let before = std::mem::replace(&mut lock(&self.inner).guest, guest);
        if guest != before {
            snap::follow(guest);
            if let Some(old) = before {
                companion::set_topmost(old, false);
            }
            if let Some(id) = guest {
                companion::set_topmost(id, settings.companion.pinned);
                if let Some(r) = settings.companion.rect {
                    let r = bring_back(r, &game::screens());
                    companion::move_to(id, r.x, r.y);
                }
            }
            self.emit();
        } else if let Some(id) = guest.filter(|id| !game::minimized(*id)) {
            let rect = snap::rect(id);
            if rect.is_some() && rect != settings.companion.rect {
                self.remember(|s| s.companion.rect = rect);
            }
        }
    }

    pub fn companion_open(&self) -> Result<(), String> {
        lock(&self.inner).called = true;
        let chosen = self.settings().companion.path.filter(|p| p.is_file());
        if let Some(id) = companion::find(chosen.as_deref()) {
            game::activate(id);
            return Ok(());
        }
        let path = chosen.or_else(companion::default_path);
        companion::launch(&path.ok_or("Ganymède n'est pas installé à l'endroit habituel. Choisis son programme.")?)
    }

    /// Rend sa fenêtre normale à Ganymède quand ModuloFus se ferme.
    pub fn release_companion(&self) {
        if let Some(id) = lock(&self.inner).guest.take() {
            companion::set_topmost(id, false);
        }
    }

    pub fn companion_choose(&self, path: PathBuf) -> Result<(), String> {
        self.change(|s| s.companion.path = Some(path));
        self.companion_open()
    }

    pub fn companion_auto(&self, on: bool) {
        lock(&self.inner).called = false;
        self.change(|s| s.companion.auto = Some(on));
    }

    pub fn companion_pin(&self, on: bool) {
        self.change(|s| s.companion.pinned = on);
        if let Some(id) = lock(&self.inner).guest {
            companion::set_topmost(id, on);
        }
    }

    pub fn companion_beside(&self, window: WindowId) {
        if let Some(id) = lock(&self.inner).guest {
            companion::place_beside(id, window);
        }
    }

    // --- Souris et clavier ---

    /// Les crochets n'existent que s'ils servent : le module, ou le raccourci de la recherche. Celui de la souris, que chaque
    /// mouvement traverse, à part.
    pub fn update_hooks(self: &Arc<Self>) {
        let (active, wanted, mouse) = {
            let mut inner = lock(&self.inner);
            let active = inner.settings.panels[&ModuleId::Windows].enabled;
            inner.router.set_only_search(!active);
            let all = active || inner.capture.is_some();
            let mut search = inner.settings.bindings.iter().filter(|(_, a)| *a == Action::Search).map(|(t, _)| t).peekable();
            (active, all || search.peek().is_some(), all || search.any(|t| matches!(t, Trigger::Mouse(_))))
        };
        if !active {
            self.set_repeat(false);
        }
        let mut hooks = lock(&self.hooks);
        if hooks.as_ref().is_some_and(|h| h.mouse != mouse) {
            *hooks = None;
        }
        if wanted && hooks.is_none() {
            let app = self.clone();
            match Hooks::start(mouse, move |event| app.on_input(event)) {
                Ok(h) => *hooks = Some(h),
                Err(e) => lock(&self.inner).warning = Some(e),
            }
        } else if !wanted {
            *hooks = None;
        }
    }

    /// Ce qui est écouté : rien, le clavier seul (faux), ou la souris aussi (vrai).
    pub fn listens(&self) -> Option<bool> {
        lock(&self.hooks).as_ref().map(|h| h.mouse)
    }

    /// Appelé par Windows à chaque clic ou touche : doit répondre tout de suite.
    pub fn on_input(&self, event: &InputEvent) -> bool {
        let mut inner = lock(&self.inner);
        // Lue sous le verrou, comme dans `refresh`, et retenue : le joueur vient peut-être de changer de fenêtre.
        let front = game::foreground();
        if let Some(id) = front.filter(|id| inner.accounts.iter().any(|a| a.id == *id)) {
            if !self.busy.load(Ordering::Relaxed) {
                inner.stale |= inner.active != Some(id);
                inner.stale |= seen(&mut inner, Some(id));
                inner.active = Some(id);
            }
        }
        if let Some(swallowed) = capture(&mut inner, event) {
            return swallowed;
        }
        // Pendant un changement de fenêtre, Windows n'en annonce aucune : on garde le dernier compte connu.
        let foreground = match front.or(inner.active) {
            Some(id) if inner.accounts.iter().any(|a| a.id == id) => Foreground::Dofus(id),
            Some(id) if game::is_own(id) => Foreground::ModuloFus,
            _ => Foreground::Other,
        };
        // Une fenêtre passée devant pour une répétition n'est pas un choix du joueur.
        let foreground = match foreground {
            Foreground::Dofus(_) if self.busy.load(Ordering::Relaxed) && event.trigger == LEFT => Foreground::Other,
            other => other,
        };
        let decision = inner.router.route(event, foreground);
        inner.acted |= decision != Decision::Pass;
        drop(inner);
        match decision {
            Decision::Pass => false,
            Decision::Swallow => true,
            Decision::Run(action) => {
                if action == Action::StopRepeat {
                    self.stop.store(true, Ordering::Relaxed);
                }
                let _ = self.jobs.send(Job::Run(action));
                true
            }
            Decision::Repeat { source, x, y } => {
                let _ = self.jobs.send(Job::Repeat { source, x, y, since: Instant::now() });
                false
            }
        }
    }

    fn work(&self, job: Job) {
        match job {
            Job::Run(Action::StopRepeat) => self.repeat_changed(),
            Job::Run(Action::Search) => self.ui.search(),
            Job::Run(action) => {
                let target = {
                    let mut inner = lock(&self.inner);
                    inner.accounts.retain(|a| game::exists(a.id));
                    match &action {
                        Action::Account(name) => {
                            inner.accounts.iter().find(|a| a.name.as_ref() == Some(name)).map(|a| a.id)
                        }
                        Action::First => inner.accounts.first().map(|a| a.id),
                        Action::Back => inner.previous.filter(|id| inner.accounts.iter().any(|a| a.id == *id)),
                        Action::NextAlert => inner.alerts.first().copied(),
                        _ => step(&inner.accounts, inner.active, inner.last, action == Action::Next),
                    }
                };
                if let Some(id) = target {
                    self.activate(id);
                }
            }
            Job::Repeat { since, .. } if since.elapsed() > TOO_LATE => {}
            Job::Repeat { source, x, y, .. } => {
                let (method, list) = {
                    let inner = lock(&self.inner);
                    let s = &inner.settings;
                    (s.click_method, targets(source, &inner.accounts, &s.repeat_unchecked))
                };
                self.busy.store(method == ClickMethod::Foreground, Ordering::Relaxed);
                click::repeat(method, source, x, y, &list, &self.stop);
                self.busy.store(false, Ordering::Relaxed);
            }
        }
    }

    pub fn activate(&self, id: WindowId) {
        if game::activate(id) {
            let mut inner = lock(&self.inner);
            // Sans attendre le prochain relevé, pour que deux appuis rapides avancent de deux comptes.
            seen(&mut inner, Some(id));
            inner.active = Some(id);
        }
        self.emit();
    }

    pub fn set_repeat(&self, on: bool) {
        {
            let mut inner = lock(&self.inner);
            let on = on && inner.settings.panels[&ModuleId::Windows].enabled;
            inner.router.set_repeat(on);
            self.stop.store(!on, Ordering::Relaxed);
        }
        self.repeat_changed();
    }

    fn repeat_changed(&self) {
        let on = lock(&self.inner).router.repeat();
        self.ui.repeat(on);
        self.emit();
    }

    /// Attend le prochain bouton ou la prochaine touche. `None` si Échap ou après 10 secondes.
    pub fn capture_trigger(self: &Arc<Self>) -> Option<Trigger> {
        let (tx, rx) = mpsc::channel();
        lock(&self.inner).capture = Some(tx);
        self.update_hooks();
        let trigger = rx.recv_timeout(Duration::from_secs(10)).ok().flatten();
        lock(&self.inner).capture = None;
        self.update_hooks();
        trigger
    }

    pub fn set_binding(&self, action: Action, trigger: Option<Trigger>) -> Result<(), String> {
        {
            let mut inner = lock(&self.inner);
            let mut bindings = inner.settings.bindings.clone();
            bindings.retain(|(_, a)| *a != action);
            bindings.extend(trigger.map(|t| (t, action)));
            let mut router = Router::new(bindings.clone()).map_err(|e| {
                match e {
                    BindingError::Duplicate(_) => "Ce raccourci sert déjà à une autre action.",
                    BindingError::Reserved(_) => "Les clics gauche et droit ne peuvent pas servir de raccourci.",
                }
                .to_string()
            })?;
            router.set_repeat(inner.router.repeat());
            router.set_only_search(!inner.settings.panels[&ModuleId::Windows].enabled);
            inner.router = router;
            inner.settings.bindings = bindings;
            inner.dirty = true;
        }
        self.emit();
        Ok(())
    }

    // --- Alertes et rangement ---

    /// Une fenêtre clignote dans la barre des tâches.
    pub fn on_flash(&self, id: WindowId) {
        {
            let mut inner = lock(&self.inner);
            let known = inner.accounts.iter().any(|a| a.id == id);
            if !known || game::foreground() == Some(id) || inner.alerts.contains(&id) {
                return;
            }
            inner.alerts.push(id);
        }
        self.emit();
    }

    /// Range les fenêtres des comptes, dans leur ordre, sur l'écran du compte affiché.
    pub fn arrange(&self, layout: Layout) {
        let (ids, reference) = {
            let inner = lock(&self.inner);
            let ids: Vec<WindowId> = inner.accounts.iter().map(|a| a.id).collect();
            (ids, inner.active.or(inner.last))
        };
        let screens = game::screens();
        let center = reference.or(ids.first().copied()).and_then(snap::rect).map(|r| (r.x + r.w / 2, r.y + r.h / 2));
        let holds = |s: &&Rect| {
            center.is_some_and(|(x, y)| (s.x..s.x + s.w).contains(&x) && (s.y..s.y + s.h).contains(&y))
        };
        let Some(area) = screens.iter().find(holds).or(screens.first()) else { return };
        {
            let mut inner = lock(&self.inner);
            // Ranger deux fois de suite garde les places d'origine. Un compte relancé entre-temps est ajouté.
            inner.before_arrange.retain(|(id, _)| game::exists(*id));
            for id in &ids {
                if inner.before_arrange.iter().all(|(known, _)| known != id) {
                    inner.before_arrange.extend(game::placement(*id).map(|p| (*id, p)));
                }
            }
        }
        let places: Vec<_> = ids.iter().copied().zip(geometry::arrange(layout, ids.len(), *area)).collect();
        places.iter().for_each(|(id, r)| game::place(*id, *r));
        self.emit();
        // Une fenêtre qui change d'écran ou finit de se réduire peut bouger après coup : une seconde fois suffit.
        thread::sleep(Duration::from_millis(350));
        places.iter().for_each(|(id, r)| game::place(*id, *r));
    }

    pub fn undo_arrange(&self) {
        let before = std::mem::take(&mut lock(&self.inner).before_arrange);
        for (id, place) in before {
            game::restore(id, place);
        }
        self.emit();
    }

    /// Tous les personnages que les réglages connaissent, ouverts ou non.
    pub fn everyone(&self) -> Vec<String> {
        let inner = lock(&self.inner);
        let s = &inner.settings;
        let open = inner.accounts.iter().filter_map(|a| a.name.as_ref()).chain(&s.remembered).chain(&s.refused).chain(&s.order).chain(&s.repeat_unchecked);
        open.cloned().chain(inner.windows.iter().filter_map(|w| character_name(&w.title))).collect()
    }

    /// Personnage du compte suivi qui tourne dans ce programme.
    pub fn account_of(&self, process: u32) -> Option<String> {
        let inner = lock(&self.inner);
        inner.accounts.iter().find(|a| game::process(a.id) == process).map(|a| a.name.clone().unwrap_or_default())
    }

    /// Compte suivi actuellement devant, avec le nom de son personnage.
    pub fn front_account(&self) -> Option<(WindowId, String)> {
        let front = game::foreground()?;
        let inner = lock(&self.inner);
        let account = inner.accounts.iter().find(|a| a.id == front)?;
        Some((front, account.name.clone().unwrap_or_default()))
    }

    /// Personnage affiché, ou le dernier qui l'a été : une fenêtre de ModuloFus peut être devant.
    pub fn last_account(&self) -> Option<String> {
        let inner = lock(&self.inner);
        let last = inner.active.or(inner.last)?;
        inner.accounts.iter().find(|a| a.id == last)?.name.clone()
    }

    /// Rend la main au jeu après une recherche.
    pub fn back_to_game(&self) {
        let last = lock(&self.inner).last;
        if let Some(id) = last {
            self.activate(id);
        }
    }

    // --- Mises à jour ---

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn set_update(&self, update: Update) {
        lock(&self.inner).update = update;
        self.emit();
    }

    /// ModuloFus vient d'être lancé, et le joueur n'a encore rien choisi ni rien fait.
    pub fn starting(&self) -> bool {
        let inner = lock(&self.inner);
        !inner.acted && (inner.first_choice || inner.alone && inner.launched.elapsed() < LAUNCH)
    }

    /// Le joueur se sert de l'appli : elle ne redémarre plus d'elle-même.
    pub fn acted(&self) {
        lock(&self.inner).acted = true;
    }

    /// Montre les nouveautés si la version a changé depuis le dernier lancement.
    pub fn greet(&self, notes: Option<String>) {
        let mut inner = lock(&self.inner);
        let before = inner.settings.last_version.replace(self.version.clone());
        inner.dirty = true;
        if before.is_some_and(|v| v != self.version) {
            inner.whats_new = notes;
        }
    }

    pub fn dismiss_news(&self) {
        lock(&self.inner).whats_new = None;
        self.emit();
    }

    // --- Choix des fenêtres ---

    /// Le joueur a coché ses fenêtres.
    pub fn choose_windows(&self, ids: Vec<WindowId>) {
        {
            let mut inner = lock(&self.inner);
            let open = to_core(&inner.windows);
            inner.settings.remembered = remember_choice(&inner.settings.remembered, &open, &ids);
            let games: Vec<GameWindow> = open.iter().filter(|w| w.program != Program::Other).cloned().collect();
            inner.settings.refused = refuse_choice(&inner.settings.refused, &games, &ids);
            inner.dirty = true;
            inner.choice = Choice { chosen: ids, seen: open.iter().map(|w| w.id).collect() };
            (inner.first_choice, inner.choosing, inner.alone) = (false, false, false);
        }
        self.refresh();
        self.emit();
    }

    pub fn start_choice(&self) {
        let mut inner = lock(&self.inner);
        (inner.choosing, inner.alone) = (true, false);
        drop(inner);
        self.emit();
    }

    /// Sans choisir : au lancement, les personnages de la dernière fois sont repris.
    pub fn skip_choice(&self) {
        {
            let mut inner = lock(&self.inner);
            (inner.first_choice, inner.choosing, inner.alone) = (false, false, false);
        }
        self.refresh();
        self.emit();
    }

    // --- Comptes et réglages ---

    pub fn set_order(&self, names: Vec<String>) {
        self.change(|s| s.order = merge_order(&s.order, names));
        self.refresh();
    }

    pub fn set_checked(&self, name: String, on: bool) {
        self.change(|s| {
            s.repeat_unchecked.retain(|n| *n != name);
            if !on {
                s.repeat_unchecked.push(name);
            }
        });
    }

    pub fn set_click_method(&self, method: ClickMethod) {
        self.change(|s| s.click_method = method);
    }

    pub fn import(self: &Arc<Self>, new: Settings) {
        self.set_repeat(false);
        {
            let mut inner = lock(&self.inner);
            inner.router = Router::new(new.bindings.clone()).expect("raccourcis vérifiés à l'import");
            inner.settings = new;
            inner.dirty = true;
        }
        self.update_hooks();
        self.refresh();
        self.emit();
    }

    /// Texte à envoyer quand quelque chose ne marche pas. Ne sort pas du PC sans l'utilisateur, et ne cite aucun titre de fenêtre.
    pub fn diagnostic(&self) -> String {
        let inner = lock(&self.inner);
        let mut out = format!(
            "ModuloFus {}, administrateur : {}, clic : {:?}\nÉcrans : {:?}\nPersonnages suivis : {}, à confirmer : {}\nModules : {:?}\nCopie du prix : {}\n",
            self.version,
            self.self_elevated,
            inner.settings.click_method,
            game::screens(),
            inner.accounts.len(),
            inner.choosing,
            inner.settings.panels.iter().filter(|(id, p)| p.enabled && id.home().is_none_or(|h| h == **id)).map(|(id, _)| id).collect::<Vec<_>>(),
            inner.settings.copy_price,
        );
        let followed: Vec<WindowId> = inner.accounts.iter().map(|a| a.id).collect();
        drop(inner);
        let useful = |w: &game::Window| {
            let p = w.process.to_lowercase();
            p.contains("dofus") || p.contains("ganymede") || followed.contains(&w.id) || p.is_empty() && has_game_version(&w.title)
        };
        for w in game::list(|_| true).into_iter().filter(useful) {
            out += &format!(
                "{} | {} | {} | {}x{} | suivie : {} | réduite : {} | administrateur : {:?}\n",
                if w.process.is_empty() { "programme caché" } else { &w.process }, title_told(&w.title), w.class, w.w, w.h, followed.contains(&w.id), w.minimized, w.elevated
            );
        }
        out
    }
}

/// Retient le compte affiché. Rend vrai si une alerte est réglée.
fn seen(inner: &mut Inner, active: Option<WindowId>) -> bool {
    if active.is_some() && inner.last != active {
        inner.previous = inner.last;
        inner.last = active;
    }
    let before = inner.alerts.len();
    let accounts = &inner.accounts;
    inner.alerts.retain(|id| Some(*id) != active && accounts.iter().any(|a| a.id == *id));
    inner.alerts.len() != before
}

fn newer(inner: &Inner) -> Option<String> {
    let followed = |w: &&game::Window| inner.accounts.iter().any(|a| a.id == w.id);
    let mut versions = inner.windows.iter().filter(followed).filter_map(|w| game_version(&w.title));
    versions.find(|v| newer_game(v, GAME_VERSION))
}

fn to_core(windows: &[game::Window]) -> Vec<GameWindow> {
    windows.iter().map(|w| GameWindow { id: w.id, title: w.title.clone(), program: Program::of(&w.process), minimized: w.minimized }).collect()
}

fn candidates(inner: &Inner) -> Vec<CandidateView> {
    let view = |w: &game::Window| {
        let name = character_name(&w.title);
        let known = name.as_ref().is_some_and(|n| inner.settings.remembered.contains(n));
        let suggested = if inner.choice.seen.contains(&w.id) {
            inner.choice.chosen.contains(&w.id)
        } else {
            match Program::of(&w.process) {
                Program::Dofus => known || name.as_ref().is_none_or(|n| !inner.settings.refused.contains(n)),
                Program::Hidden => known,
                Program::Other => false,
            }
        };
        CandidateView { id: w.id, title: w.title.clone(), name, process: w.process.clone(), suggested }
    };
    let mut list: Vec<CandidateView> = inner.windows.iter().map(view).collect();
    list.sort_by_key(|c| (!c.suggested, c.title.to_lowercase(), c.id));
    list
}

/// Une page web dont le titre contient « 3.12 » n'est pas annoncée : il faut le programme d'une fenêtre déjà choisie.
fn new_windows(inner: &Inner) -> usize {
    let chosen = |w: &&game::Window| inner.choice.chosen.contains(&w.id);
    let games: Vec<&str> = inner.windows.iter().filter(chosen).map(|w| w.process.as_str()).collect();
    let open = to_core(&inner.windows);
    let new = |(w, core): &(&game::Window, &GameWindow)| {
        let game = core.program != Program::Other || games.contains(&w.process.as_str());
        let refused = character_name(&w.title).is_some_and(|n| inner.settings.refused.contains(&n));
        game && !refused && inner.choice.is_new(core, &inner.settings.remembered)
    };
    inner.windows.iter().zip(&open).filter(new).count()
}

/// Saisie d'un raccourci en cours. `None` : l'événement suit son chemin normal.
fn capture(inner: &mut Inner, event: &InputEvent) -> Option<bool> {
    if event.injected || matches!(event.trigger, Trigger::Mouse(MouseButton::Left | MouseButton::Right)) {
        return None;
    }
    if !event.down {
        let same = |t: &Trigger| match (t, &event.trigger) {
            (Trigger::Key { vk: a, .. }, Trigger::Key { vk: b, .. }) => a == b,
            (a, b) => a == b,
        };
        return inner.captured.take_if(|t| same(t)).map(|_| true);
    }
    let waiting = inner.capture.take()?;
    inner.captured = Some(event.trigger);
    let escape = matches!(event.trigger, Trigger::Key { vk: ESCAPE, .. });
    let _ = waiting.send((!escape).then_some(event.trigger));
    Some(true)
}
