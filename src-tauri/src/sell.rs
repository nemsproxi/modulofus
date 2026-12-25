//! Module Prix de vente : déroule dans le jeu les gestes choisis par `modulofus_core::sell`, à la demande du joueur.

use crate::net::Net;
use modulofus_core::accounts::WindowId;
use modulofus_core::catalog::Catalog;
use modulofus_core::sell::{self, agree, End, Gesture, Job, Key, Note, Robot, Verdict, View};
use modulofus_core::settings::ModuleId;
use modulofus_win::{act, engine::App, game, reader};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

/// Temps laissé au jeu pour réagir à un geste.
const SETTLE: Duration = Duration::from_millis(450);
const LOOK: Duration = Duration::from_millis(200);
/// Personne ne laisse tourner ça plus longtemps sans regarder.
const LONGEST: Duration = Duration::from_secs(15 * 60);
/// Au-delà, le marché a pu trop changer depuis la vérification.
const VALID: Duration = Duration::from_secs(10 * 60);
/// La souris n'est plus où elle a été laissée : le joueur la reprend.
const TAKEN: i32 = 25;

const STOPPED: &str = "Arrêté par toi.";
const OTHER_WINDOW: &str = "Arrêté : une autre fenêtre est passée devant.";

#[derive(Clone, Default, serde::Serialize)]
pub struct Status {
    running: bool,
    /// Une vérification, qui ne change rien.
    checking: bool,
    account: String,
    changes: usize,
    notes: Vec<Named>,
    /// Pourquoi ça s'est arrêté. `None` pendant le travail, ou avant.
    end: Option<&'static str>,
    finished: bool,
    /// Les changements peuvent être appliqués.
    can_apply: bool,
}

#[derive(Clone, serde::Serialize)]
struct Named {
    name: String,
    #[serde(flatten)]
    note: Note,
}

/// La liste de l'HDV a des cases à cocher. Tant qu'on ne sait pas si elles s'accumulent, un seul « Modifier » pourrait
/// changer plusieurs ventes : rien n'est appliqué.
const APPLY: bool = false;

/// Ce que la dernière vérification a proposé, et pour qui.
struct Proposal {
    account: String,
    at: Instant,
    floor: u64,
    targets: HashMap<Key, u64>,
}

#[derive(Default)]
pub struct Selling {
    status: Mutex<Status>,
    proposal: Mutex<Option<Proposal>>,
    stop: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[tauri::command]
pub async fn sell_status(selling: State<'_, Selling>) -> Result<Status, String> {
    Ok(Status { can_apply: APPLY, ..lock(&selling.status).clone() })
}
#[tauri::command]
pub async fn sell_stop(selling: State<'_, Selling>) -> Result<(), String> {
    selling.stop.store(true, Ordering::Relaxed);
    Ok(())
}
/// Lit les ventes sans rien changer. `floor` : jamais sous cette part du prix moyen.
#[tauri::command]
pub async fn sell_check(handle: AppHandle, floor: u64) -> Result<(), String> {
    if !(30..=100).contains(&floor) {
        return Err("Minimum impossible.".into());
    }
    if !handle.state::<Arc<App>>().settings().panels[&ModuleId::Network].enabled {
        return Err("Active d'abord l'Écoute réseau : c'est elle qui donne tes ventes et les offres exactes.".into());
    }
    launch(&handle, None, floor, usize::MAX, Job::Check)
}
/// Applique ce que le joueur a coché dans la dernière vérification.
#[tauri::command]
pub async fn sell_apply(handle: AppHandle, selling: State<'_, Selling>, keys: Vec<Key>, most: usize) -> Result<(), String> {
    if !APPLY {
        return Err("Pas encore possible : ModuloFus montre seulement les prix à mettre.".into());
    }
    if !(1..=100).contains(&most) {
        return Err("Nombre impossible.".into());
    }
    // Prise : une proposition ne sert qu'une fois.
    let proposal = lock(&selling.proposal).take().filter(|p| p.at.elapsed() < VALID).ok_or("Vérifie de nouveau tes prix : la liste a trop vieilli.")?;
    let targets: HashMap<Key, u64> = keys.iter().filter_map(|k| Some((*k, *proposal.targets.get(k)?))).collect();
    if targets.is_empty() {
        return Err("Aucun prix choisi.".into());
    }
    launch(&handle, Some(proposal.account), proposal.floor, most, Job::Apply(targets))
}

/// `account` : le personnage de la vérification, le seul à qui elle s'applique.
fn launch(handle: &AppHandle, account: Option<String>, floor: u64, most: usize, job: Job) -> Result<(), String> {
    let selling = handle.state::<Selling>();
    let checking = matches!(job, Job::Check);
    {
        let mut status = lock(&selling.status);
        if status.running {
            return Err("Un passage est déjà en cours.".into());
        }
        *status = Status { running: true, checking, ..Status::default() };
    }
    if checking {
        *lock(&selling.proposal) = None;
    }
    selling.stop.store(false, Ordering::Relaxed);
    let _ = handle.emit("workshop", ());
    let handle = handle.clone();
    thread::spawn(move || {
        let mut robot = Robot::new(job, floor, most);
        let (name, (why, finished)) = run(&handle, account, &mut robot);
        let selling = handle.state::<Selling>();
        if checking && finished {
            let targets = robot.notes().iter().filter_map(|n| if let Verdict::Change(to) = n.verdict { Some((n.key, to)) } else { None }).collect();
            *lock(&selling.proposal) = Some(Proposal { account: name, at: Instant::now(), floor, targets });
        }
        {
            let mut status = lock(&selling.status);
            (status.running, status.end, status.finished) = (false, Some(why), finished);
        }
        let _ = handle.emit("workshop", ());
    });
    Ok(())
}

fn explain(end: End) -> (&'static str, bool) {
    match end {
        End::Finished => ("Toute la liste a été vue.", true),
        End::Enough => ("Nombre maximum de changements atteint.", true),
        End::NoSales => ("Tes ventes ne sont pas connues. Quitte l'HDV, rouvre-le sur l'onglet Vente, puis recommence.", false),
        End::NoTab => ("L'onglet Vente n'est plus lisible. Ouvre-le en entier, sans rien par-dessus.", false),
        End::NotTyped => ("Le champ du prix ne montrait pas ce qu'il fallait : rien n'a été validé.", false),
        End::Several => ("Le jeu a changé plusieurs ventes d'un coup. Vérifie-les tout de suite.", false),
        End::NotConfirmed => ("Le jeu n'a pas confirmé le dernier changement. Vérifie-le avant de recommencer.", false),
    }
}

/// Rend le personnage concerné, la raison de l'arrêt, et si le passage est complet.
fn run(handle: &AppHandle, expected: Option<String>, robot: &mut Robot) -> (String, (&'static str, bool)) {
    let stop = |name: &str, why| (name.to_string(), (why, false));
    let app = handle.state::<Arc<App>>().inner().clone();
    let Ok(reader) = reader::Reader::new() else { return stop("", "La lecture d'écran ne marche pas sur ce PC.") };
    // Le bouton du module a pris la main : elle revient au jeu.
    app.back_to_game();
    thread::sleep(Duration::from_millis(600));
    let Some((id, name)) = app.front_account().filter(|(_, name)| !name.is_empty()) else { return stop("", "Aucun personnage Dofus devant.") };
    if expected.is_some_and(|e| e != name) {
        return stop(&name, "Ce n'est pas le personnage vérifié. Rien n'a été changé.");
    }
    lock(&handle.state::<Selling>().status).account = name.clone();
    let catalog = Catalog::embedded();
    let mut hands = Hands { handle: handle.clone(), app, id, reader, area: None, left: None };
    let (start, mut clicked) = (Instant::now(), Instant::now());
    // Une ancienne pression sur Échap ne compte pas.
    act::escape();
    loop {
        if start.elapsed() > LONGEST {
            return stop(&name, "Arrêté : un quart d'heure est passé.");
        }
        if let Some(why) = hands.interrupted() {
            return stop(&name, why);
        }
        let Some((tab, corner)) = hands.look(&catalog) else { return stop(&name, OTHER_WINDOW) };
        let net = handle.state::<Net>();
        let own = net.sales(&name);
        let gesture = robot.next(View { tab, own: &own, sheet: &|item| net.sheet_since(&name, item, clicked) });
        publish(handle, &catalog, robot);
        if let Gesture::Stop(end) = gesture {
            return (name, explain(end));
        }
        // La lecture a pris du temps : le joueur a pu reprendre la main entre-temps.
        if let Some(why) = hands.interrupted() {
            return stop(&name, why);
        }
        let place = |(x, y): (i32, i32)| (corner.0 + x, corner.1 + y);
        let done = match gesture {
            Gesture::Look => {
                thread::sleep(LOOK);
                continue;
            }
            Gesture::Click(at) => {
                clicked = Instant::now();
                hands.over(place(at)) && {
                    let (x, y) = place(at);
                    act::click(x, y);
                    hands.left = Some((x, y));
                    true
                }
            }
            Gesture::Clear => act::clear(|| hands.interrupted().is_none()),
            Gesture::Type(price) => act::write(price, || hands.interrupted().is_none()),
            Gesture::Up(at) | Gesture::Down(at) => hands.over(place(at)) && {
                let (x, y) = place(at);
                act::point(x, y);
                hands.left = Some((x, y));
                act::scroll(if matches!(gesture, Gesture::Up(_)) { -5 } else { 3 });
                true
            },
            Gesture::Stop(_) => true,
        };
        if !done {
            return stop(&name, hands.interrupted().unwrap_or("Arrêté : une fenêtre recouvre l'HDV."));
        }
        thread::sleep(SETTLE);
    }
}

struct Hands {
    handle: AppHandle,
    app: Arc<App>,
    id: WindowId,
    reader: reader::Reader,
    area: Option<(f32, f32, f32, f32)>,
    /// Où la souris a été laissée.
    left: Option<(i32, i32)>,
}

impl Hands {
    fn interrupted(&self) -> Option<&'static str> {
        let moved = || self.left.zip(reader::cursor()).is_some_and(|(a, b)| (a.0 - b.0).abs() > TAKEN || (a.1 - b.1).abs() > TAKEN);
        if self.handle.state::<Selling>().stop.load(Ordering::Relaxed) || act::escape() {
            // Échap n'est signalé qu'une fois : l'arrêt est retenu.
            self.handle.state::<Selling>().stop.store(true, Ordering::Relaxed);
            return Some(STOPPED);
        }
        if moved() {
            return Some("Arrêté : tu as repris la souris.");
        }
        self.app.front_account().is_none_or(|(id, _)| id != self.id).then_some(OTHER_WINDOW)
    }

    /// La fenêtre du jeu est bien celle qui recevra le geste.
    fn over(&self, (x, y): (i32, i32)) -> bool {
        game::at(x, y) == Some(self.id)
    }

    /// Lit l'onglet Vente à deux échelles, et rend le coin de l'image à l'écran. `None` : la fenêtre n'est plus là.
    fn look(&mut self, catalog: &Catalog) -> Option<(Option<sell::Tab>, (i32, i32))> {
        let shot = reader::capture(self.id, None)?;
        let corner = (shot.x, shot.y);
        if self.area.is_none() {
            let scale = if shot.image.h < 1200 { 1.5 } else { 1.0 };
            self.area = sell::area(&self.reader.read(&shot.image, (0.0, 0.0, shot.image.w as f32, shot.image.h as f32), scale));
        }
        let Some(area) = self.area else { return Some((None, corner)) };
        let [first, second] = [2.0, 2.7].map(|scale| sell::read(&self.reader.read(&shot.image, area, scale), catalog));
        let tab = first.zip(second).map(|(a, b)| agree(a, &b));
        if tab.is_none() {
            // La fenêtre de l'HDV a pu bouger.
            self.area = None;
        }
        Some((tab, corner))
    }
}

fn publish(handle: &AppHandle, catalog: &Catalog, robot: &Robot) {
    let changed = {
        let selling = handle.state::<Selling>();
        let mut status = lock(&selling.status);
        let known = status.notes.len();
        let changed = robot.notes().len() != known || status.changes != robot.changes();
        let name = |n: &Note| catalog.item(n.key.item).map_or_else(|| "Objet".into(), |i| i.name.clone());
        status.notes.extend(robot.notes().iter().skip(known).map(|n| Named { name: name(n), note: n.clone() }));
        status.changes = robot.changes();
        changed
    };
    if changed {
        let _ = handle.emit("workshop", ());
    }
}
