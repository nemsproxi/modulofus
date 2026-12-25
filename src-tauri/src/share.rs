//! Module Prix partagés : envoie ses relevés d'HDV et reçoit ceux des autres joueurs. Le tri est dans `modulofus_core::shared`.

use crate::workshop::{now, Shop};
use modulofus_core::settings::ModuleId;
use modulofus_core::shared::{Shared, Summary};
use modulofus_update::share;
use modulofus_win::engine::App;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

const EVERY: Duration = Duration::from_secs(300);
/// Envois et lectures par passage : le serveur accepte vingt envois par minute.
const TURNS: usize = 10;

pub struct Sharing {
    shared: Mutex<Shared>,
    error: Mutex<Option<String>>,
    /// Demande un passage tout de suite.
    ask: Mutex<Option<Sender<()>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Sharing {
    pub fn new(folder: &std::path::Path) -> Self {
        Self { shared: Mutex::new(Shared::open(folder)), error: Mutex::new(None), ask: Mutex::new(None) }
    }
}

#[derive(serde::Serialize)]
pub struct Status {
    #[serde(flatten)]
    summary: Summary,
    error: Option<String>,
}

#[tauri::command]
pub async fn share_status(sharing: State<'_, Sharing>) -> Result<Status, String> {
    let summary = lock(&sharing.shared).summary();
    Ok(Status { summary, error: lock(&sharing.error).clone() })
}
#[tauri::command]
pub async fn share_set(handle: AppHandle, sharing: State<'_, Sharing>, on: bool, world: u16) -> Result<(), String> {
    lock(&sharing.shared).set(on, world, now())?;
    refresh(&handle);
    if let Some(ask) = lock(&sharing.ask).as_ref() {
        let _ = ask.send(());
    }
    Ok(())
}

/// Donne à l'atelier les prix retenus, ou aucun si le module est coupé.
fn refresh(handle: &AppHandle) {
    let enabled = handle.state::<Arc<App>>().settings().panels[&ModuleId::Share].enabled;
    let offers = if enabled { lock(&handle.state::<Sharing>().shared).offers(now()) } else { Default::default() };
    handle.state::<Shop>().lock().set_shared(offers);
    let _ = handle.emit("workshop", ());
}

pub fn watch(handle: AppHandle) {
    let (ask, asked) = channel();
    *lock(&handle.state::<Sharing>().ask) = Some(ask);
    std::thread::spawn(move || {
        let mut was = false;
        loop {
            let enabled = handle.state::<Arc<App>>().settings().panels[&ModuleId::Share].enabled;
            let result = if enabled { exchange(&handle) } else { Ok(false) };
            let changed = {
                let sharing = handle.state::<Sharing>();
                let mut error = lock(&sharing.error);
                let next = result.as_ref().err().cloned();
                let changed = *error != next;
                *error = next;
                changed
            };
            if changed || was != enabled || result == Ok(true) {
                refresh(&handle);
            }
            // Le module vient d'être allumé ou éteint : on n'attend pas le prochain passage.
            let mut waited = Duration::ZERO;
            was = enabled;
            while waited < EVERY && asked.recv_timeout(Duration::from_secs(2)).is_err() {
                waited += Duration::from_secs(2);
                if handle.state::<Arc<App>>().settings().panels[&ModuleId::Share].enabled != was {
                    break;
                }
            }
        }
    });
}

/// Vrai si le partage est actif. Aucun verrou n'est gardé pendant les échanges.
fn exchange(handle: &AppHandle) -> Result<bool, String> {
    let sharing = handle.state::<Sharing>();
    let Some((world, sender, mut since)) = lock(&sharing.shared).active() else { return Ok(false) };
    let readings = handle.state::<Shop>().lock().readings();
    let list = lock(&sharing.shared).to_send(&readings, now());
    let mut parts = list.chunks(share::MOST).take(TURNS).peekable();
    while let Some(part) = parts.next() {
        share::send(world, &sender, part)?;
        // La seconde du dernier prix peut continuer dans l'envoi suivant.
        let until = part[part.len() - 1].3 - i64::from(parts.peek().is_some());
        let mut shared = lock(&sharing.shared);
        if shared.active().is_none_or(|(w, ..)| w != world) {
            return Ok(true);
        }
        shared.sent(until)?;
    }
    for _ in 0..TURNS {
        let page = share::read(world, since)?;
        since = page.next;
        lock(&sharing.shared).receive(world, page.next, page.prices, now())?;
        if !page.more {
            break;
        }
    }
    Ok(true)
}
