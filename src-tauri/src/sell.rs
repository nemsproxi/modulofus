//! Module Prix de vente : déroule dans le jeu les gestes choisis par `modulofus_core::sell`, à la demande du joueur.

use crate::net::Net;
use crate::trades::Book;
use crate::workshop::{now, Shop};
use modulofus_core::accounts::WindowId;
use modulofus_core::sell::{self, agree, End, Gesture, Key, Note, Robot, Rules};
use modulofus_win::{act, engine::App, reader};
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
/// La souris n'est plus où elle a été laissée : le joueur la reprend.
const TAKEN: i32 = 25;

#[derive(Clone, Default, serde::Serialize)]
pub struct Status {
    running: bool,
    simulate: bool,
    changes: usize,
    notes: Vec<Named>,
    /// Pourquoi ça s'est arrêté. `None` pendant le travail, ou avant.
    end: Option<&'static str>,
    finished: bool,
}

#[derive(Clone, serde::Serialize)]
struct Named {
    name: String,
    #[serde(flatten)]
    note: Note,
}

#[derive(Default)]
pub struct Selling {
    status: Mutex<Status>,
    stop: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[tauri::command]
pub async fn sell_status(selling: State<'_, Selling>) -> Result<Status, String> {
    Ok(lock(&selling.status).clone())
}
#[tauri::command]
pub async fn sell_stop(selling: State<'_, Selling>) -> Result<(), String> {
    selling.stop.store(true, Ordering::Relaxed);
    Ok(())
}
/// `floor` : jamais sous cette part du prix moyen. `most` : changements au plus.
#[tauri::command]
pub async fn sell_start(handle: AppHandle, selling: State<'_, Selling>, floor: u64, most: usize, simulate: bool) -> Result<(), String> {
    if !(30..=100).contains(&floor) || !(1..=100).contains(&most) {
        return Err("Réglages impossibles.".into());
    }
    {
        let mut status = lock(&selling.status);
        if status.running {
            return Err("Un passage est déjà en cours.".into());
        }
        *status = Status { running: true, simulate, ..Status::default() };
    }
    selling.stop.store(false, Ordering::Relaxed);
    let _ = handle.emit("workshop", ());
    thread::spawn(move || {
        let end = run(&handle, Rules { floor, most, simulate });
        let selling = handle.state::<Selling>();
        {
            let mut status = lock(&selling.status);
            (status.running, status.end, status.finished) = (false, Some(end.0), end.1);
        }
        let _ = handle.emit("workshop", ());
    });
    Ok(())
}

fn explain(end: End) -> (&'static str, bool) {
    match end {
        End::Finished => ("Toute la liste a été vue.", true),
        End::Enough => ("Nombre maximum de changements atteint.", true),
        End::NoTab => ("L'onglet Vente n'est plus lisible. Ouvre-le en entier, sans rien par-dessus.", false),
        End::NotTyped => ("Le prix ne s'est pas écrit comme prévu : il n'a pas été validé.", false),
        End::NotConfirmed => ("Le jeu n'a pas confirmé le dernier changement. Vérifie-le avant de recommencer.", false),
    }
}

fn run(handle: &AppHandle, rules: Rules) -> (&'static str, bool) {
    let app = handle.state::<Arc<App>>().inner().clone();
    let reader = match reader::Reader::new() {
        Ok(r) => r,
        Err(_) => return ("La lecture d'écran ne marche pas sur ce PC.", false),
    };
    // Le bouton du module a pris la main : elle revient au jeu.
    app.back_to_game();
    thread::sleep(Duration::from_millis(600));
    let Some((id, _)) = app.front_account() else { return ("Aucune fenêtre Dofus devant.", false) };
    let own: Vec<Key> = handle.state::<Book>().lock().open_lots().into_iter()
        .filter_map(|(item, quantity, price)| Some(Key { item, lot: u32::try_from(quantity).ok()?, price })).collect();
    let mut hands = Hands { app, id, reader, lots: sell::lots(own.iter().copied()), area: None, left: None };
    let mut robot = Robot::new(rules, own);
    let (start, mut clicked) = (Instant::now(), now());
    // Une ancienne pression sur Échap ne compte pas.
    act::escape();
    loop {
        if start.elapsed() > LONGEST {
            return ("Arrêté : un quart d'heure est passé.", false);
        }
        if let Some(why) = hands.interrupted(handle) {
            return (why, false);
        }
        let Some((tab, corner)) = hands.look(handle) else { return ("Arrêté : une autre fenêtre est passée devant.", false) };
        let exact = |item, lot| {
            let heard = handle.state::<Net>().heard_since(item, clicked);
            heard.then(|| handle.state::<Shop>().lock().received(item, lot)).flatten()
        };
        let gesture = robot.next(tab, exact);
        publish(handle, &robot);
        // La lecture a pris du temps : le joueur a pu reprendre la main entre-temps.
        if gesture != Gesture::Look && !matches!(gesture, Gesture::Stop(_)) {
            if let Some(why) = hands.interrupted(handle) {
                return (why, false);
            }
        }
        let place = |(x, y): (i32, i32)| (corner.0 + x, corner.1 + y);
        match gesture {
            Gesture::Look => thread::sleep(LOOK),
            Gesture::Click(at) => {
                clicked = now();
                hands.click(place(at));
                thread::sleep(SETTLE);
            }
            Gesture::Type(price) => {
                act::replace_with(price);
                thread::sleep(SETTLE);
            }
            Gesture::Scroll(at) => {
                let (x, y) = place(at);
                act::point(x, y);
                hands.left = Some((x, y));
                act::scroll_down(3);
                thread::sleep(SETTLE);
            }
            Gesture::Stop(end) => return explain(end),
        }
    }
}

struct Hands {
    app: Arc<App>,
    id: WindowId,
    reader: reader::Reader,
    lots: sell::Lots,
    area: Option<(f32, f32, f32, f32)>,
    /// Où la souris a été laissée.
    left: Option<(i32, i32)>,
}

impl Hands {
    fn interrupted(&self, handle: &AppHandle) -> Option<&'static str> {
        let moved = || self.left.zip(reader::cursor()).is_some_and(|(a, b)| (a.0 - b.0).abs() > TAKEN || (a.1 - b.1).abs() > TAKEN);
        if handle.state::<Selling>().stop.load(Ordering::Relaxed) || act::escape() {
            return Some("Arrêté par toi.");
        }
        if moved() {
            return Some("Arrêté : tu as repris la souris.");
        }
        self.app.front_account().is_none_or(|(id, _)| id != self.id).then_some("Arrêté : une autre fenêtre est passée devant.")
    }

    fn click(&mut self, (x, y): (i32, i32)) {
        act::click(x, y);
        self.left = Some((x, y));
    }

    /// Lit l'onglet Vente à deux échelles, et rend le coin de l'image à l'écran. `None` : la fenêtre n'est plus là.
    fn look(&mut self, handle: &AppHandle) -> Option<(Option<sell::Tab>, (i32, i32))> {
        let shot = reader::capture(self.id, None)?;
        let corner = (shot.x, shot.y);
        if self.area.is_none() {
            let scale = if shot.image.h < 1200 { 1.5 } else { 1.0 };
            self.area = sell::area(&self.reader.read(&shot.image, (0.0, 0.0, shot.image.w as f32, shot.image.h as f32), scale));
        }
        let Some(area) = self.area else { return Some((None, corner)) };
        let [first, second] = [2.0, 2.7].map(|scale| self.reader.read(&shot.image, area, scale));
        let shop = handle.state::<Shop>();
        let catalog = &shop.lock().catalog;
        let read = |lines: &[_]| sell::read(lines, catalog, &self.lots);
        let tab = read(&first).zip(read(&second)).map(|(a, b)| agree(a, &b));
        if tab.is_none() {
            // La fenêtre de l'HDV a pu bouger.
            self.area = None;
        }
        Some((tab, corner))
    }
}

fn publish(handle: &AppHandle, robot: &Robot) {
    let shop = handle.state::<Shop>();
    let selling = handle.state::<Selling>();
    let changed = {
        let known = lock(&selling.status).notes.len();
        let names: Vec<Named> = {
            let shop = shop.lock();
            let name = |n: &Note| shop.catalog.item(n.item).map(|i| i.name.clone()).unwrap_or_default();
            robot.notes[known.min(robot.notes.len())..].iter().map(|n| Named { name: name(n), note: n.clone() }).collect()
        };
        let mut status = lock(&selling.status);
        let changed = !names.is_empty() || status.changes != robot.changes();
        status.notes.extend(names);
        status.changes = robot.changes();
        changed
    };
    if changed {
        let _ = handle.emit("workshop", ());
    }
}
