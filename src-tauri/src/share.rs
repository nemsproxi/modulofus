//! Module Prix partagés : envoie ses relevés d'HDV et reçoit ceux des autres joueurs. Le tri est dans `modulofus_core::shared`.

use crate::workshop::{now, Shop};
use modulofus_core::mishap::forever;
use modulofus_core::prices::Reading;
use modulofus_core::settings::ModuleId;
use modulofus_core::shared::{Shared, Summary, FRESH};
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
    /// Serveur de jeu d'un personnage, zéro s'il n'est pas choisi.
    pub fn home(&self, account: &str) -> u16 {
        lock(&self.shared).home(account)
    }
    pub fn homes(&self) -> std::collections::BTreeMap<String, u16> {
        lock(&self.shared).homes().clone()
    }
    /// Personnages dont les objets et les ventes comptent avec les prix de ce marché.
    pub fn near(&self, market: u16) -> impl Fn(&str) -> bool {
        lock(&self.shared).near(market)
    }
    /// Le second résultat est un avertissement à afficher.
    pub fn new(folder: &std::path::Path) -> (Self, Option<String>) {
        let mut shared = Shared::open(folder);
        let warning = shared.warning.take();
        (Self { shared: Mutex::new(shared), error: Mutex::new(None), ask: Mutex::new(None) }, warning)
    }
}

#[derive(serde::Serialize)]
pub struct Status {
    #[serde(flatten)]
    summary: Summary,
    /// Marché sur lequel portent les calculs.
    market: u16,
    error: Option<String>,
}

#[tauri::command]
pub async fn share_status(sharing: State<'_, Sharing>, shop: State<'_, Shop>) -> Result<Status, String> {
    let market = shop.lock().market();
    let summary = lock(&sharing.shared).summary();
    Ok(Status { summary, market, error: lock(&sharing.error).clone() })
}
#[tauri::command]
pub async fn share_set(handle: AppHandle, sharing: State<'_, Sharing>, on: bool) -> Result<(), String> {
    lock(&sharing.shared).set_on(on, now())?;
    changed(&handle, &sharing);
    Ok(())
}
#[tauri::command]
pub async fn share_home(handle: AppHandle, sharing: State<'_, Sharing>, account: String, world: u16) -> Result<(), String> {
    lock(&sharing.shared).set_home(&account, world, now())?;
    changed(&handle, &sharing);
    Ok(())
}

fn changed(handle: &AppHandle, sharing: &Sharing) {
    refresh(handle);
    if let Some(ask) = lock(&sharing.ask).as_ref() {
        let _ = ask.send(());
    }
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
        forever(|| {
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
        });
    });
}

/// Vrai si le partage est actif. Aucun verrou n'est gardé pendant les échanges.
fn exchange(handle: &AppHandle) -> Result<bool, String> {
    let sharing = handle.state::<Sharing>();
    let rooms = lock(&sharing.shared).active();
    if rooms.is_empty() {
        return Ok(false);
    }
    let readings = handle.state::<Shop>().lock().readings_since(now() - FRESH);
    // Un envoi refusé n'empêche pas de recevoir.
    let mut failed = None;
    for (world, mut since) in rooms {
        if let Err(e) = post(&sharing, world, &readings) {
            failed = Some(e);
        }
        for _ in 0..TURNS {
            let page = share::read(world, since)?;
            since = page.next;
            lock(&sharing.shared).receive(world, page.next, page.prices, now())?;
            if !page.more {
                break;
            }
        }
    }
    failed.map_or(Ok(true), Err)
}

fn post(sharing: &Sharing, world: u16, readings: &[Reading]) -> Result<(), String> {
    let list = lock(&sharing.shared).to_send(world, readings, now());
    let mut parts = list.chunks(share::MOST).take(TURNS).peekable();
    while let Some(part) = parts.next() {
        // Coupé entre-temps, ou plus personne sur ce serveur : rien d'autre ne part.
        if !lock(&sharing.shared).active().iter().any(|(w, _)| *w == world) {
            break;
        }
        let who = share::send(world, part)?;
        // La seconde du dernier prix peut continuer dans l'envoi suivant.
        let until = part[part.len() - 1].3 - i64::from(parts.peek().is_some());
        lock(&sharing.shared).sent(world, until, &who)?;
    }
    Ok(())
}
