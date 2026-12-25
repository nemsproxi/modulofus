//! Onglet Vente de l'HDV : à chaque objet choisi, le bon prix est déjà dans le presse-papiers. Rien n'est cliqué ni tapé.
//!
//! Le prix vient du jeu, par l'écoute réseau. L'écran confirme l'objet affiché et la taille du lot : sans cette certitude,
//! rien n'est copié. Coller le prix d'un seul objet sur un lot de 100 coûterait trop cher.

use crate::net::Net;
use crate::screen::OVERLAY;
use modulofus_core::accounts::WindowId;
use modulofus_core::catalog::{Catalog, ItemId};
use modulofus_core::sell::{self, Advice, Chosen};
use modulofus_core::settings::ModuleId;
use modulofus_win::{clipboard, engine::App, reader};
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

/// Le prix moyen suit les offres de près, et l'écran se redessine.
const SETTLE: Duration = Duration::from_millis(140);
const LOOK: Duration = Duration::from_millis(220);
const TRIES: usize = 7;
/// Ensuite, la quantité est surveillée : elle change le prix sans que le jeu n'envoie rien.
const WATCH: Duration = Duration::from_millis(450);
const LONGEST: Duration = Duration::from_secs(120);
const SHOWN: Duration = Duration::from_millis(1800);
const KEPT: usize = 12;

/// Objet choisi par un personnage, signalé par l'écoute réseau.
struct Click {
    account: String,
    item: ItemId,
    at: Instant,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Copied {
    name: String,
    item: ItemId,
    lot: Option<u32>,
    /// Moins cher de cette taille de lot.
    lowest: Option<u64>,
    /// `None` : la quantité n'est pas certaine.
    advice: Option<Advice>,
    at: i64,
}

#[derive(Default)]
pub struct Copying {
    clicks: Mutex<Option<Sender<Click>>>,
    recent: Mutex<VecDeque<Copied>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Copying {
    /// Les offres de cet objet viennent d'arriver pour ce personnage.
    pub fn offers(&self, account: &str, item: ItemId) {
        if let Some(clicks) = lock(&self.clicks).as_ref() {
            let _ = clicks.send(Click { account: account.into(), item, at: Instant::now() });
        }
    }
}

#[tauri::command]
pub async fn copy_status(copying: State<'_, Copying>) -> Result<Vec<Copied>, String> {
    Ok(lock(&copying.recent).iter().cloned().collect())
}
#[tauri::command]
pub async fn set_copy_price(app: State<'_, Arc<App>>, on: bool) -> Result<(), String> {
    app.change(|s| s.copy_price = on);
    Ok(())
}
#[tauri::command]
pub async fn set_price_floor(app: State<'_, Arc<App>>, percent: u64) -> Result<(), String> {
    if !(30..=100).contains(&percent) {
        return Err("Minimum impossible.".into());
    }
    app.change(|s| s.price_floor = percent);
    Ok(())
}

pub fn watch(handle: AppHandle) {
    let (sender, clicks) = std::sync::mpsc::channel();
    *lock(&handle.state::<Copying>().clicks) = Some(sender);
    thread::spawn(move || {
        // Sans lecture d'écran sur ce PC, son module le dit déjà.
        let Ok(reader) = reader::Reader::new() else { return };
        let app = handle.state::<Arc<App>>().inner().clone();
        let mut desk = Desk { handle, app, reader, catalog: Catalog::embedded(), area: None, last: None };
        let mut next = clicks.recv().ok();
        while let Some(click) = next {
            next = desk.serve(click, &clicks);
        }
    });
}

struct Desk {
    handle: AppHandle,
    app: Arc<App>,
    reader: reader::Reader,
    catalog: Catalog,
    area: Option<(WindowId, (f32, f32, f32, f32))>,
    /// Dernier texte mis dans le presse-papiers.
    last: Option<String>,
}

impl Desk {
    fn active(&self) -> bool {
        let s = self.app.settings();
        s.copy_price && s.panels[&ModuleId::Sell].enabled
    }
    /// La fenêtre de ce personnage, si elle est devant.
    fn front(&self, account: &str) -> Option<WindowId> {
        self.app.front_account().filter(|(_, name)| !name.is_empty() && name == account).map(|(id, _)| id)
    }

    /// S'occupe d'un objet jusqu'au suivant, qui est rendu. `None` : l'appli se ferme.
    fn serve(&mut self, mut click: Click, clicks: &Receiver<Click>) -> Option<Click> {
        thread::sleep(SETTLE);
        // Seul le dernier choix compte.
        while let Ok(newer) = clicks.try_recv() {
            click = newer;
        }
        let gear = self.catalog.item(click.item).is_some_and(|i| i.equipment);
        let start = Instant::now();
        let (mut done, mut tries) = (None, 0);
        loop {
            let window = if self.active() { self.front(&click.account) } else { None };
            let seen = window.and_then(|id| self.look(id)).filter(|c| c.item == click.item);
            // Un équipement ne se vend qu'à la pièce.
            let lot = if gear { Some(1) } else { seen.and_then(|c| c.lot) };
            // Une taille de lot nouvelle, ou enfin lue.
            let fresh = seen.is_some() && done != Some(lot) && (lot.is_some() || done.is_none() && tries >= TRIES);
            if fresh && self.advise(&click, lot) {
                done = Some(lot);
            }
            tries += 1;
            // Pas l'onglet Vente, ou une autre fenêtre : il n'y a rien à copier.
            let patience = if self.area.is_some() { TRIES } else { 2 };
            let over = window.is_none() || seen.is_none() && tries > patience || start.elapsed() > LONGEST;
            let wait = if over { None } else { Some(if done.is_some() { WATCH } else { LOOK }) };
            let next = match wait {
                None => return clicks.recv().ok(),
                Some(wait) => clicks.recv_timeout(wait),
            };
            match next {
                Ok(next) => return Some(next),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }

    /// Objet et quantité affichés, lus pareil à deux échelles.
    fn look(&mut self, id: WindowId) -> Option<Chosen> {
        let shot = reader::capture(id, None)?;
        let area = match self.area.filter(|(known, _)| *known == id) {
            Some((_, area)) => area,
            None => {
                let scale = if shot.image.h < 1200 { 1.5 } else { 1.0 };
                sell::chosen_area(&self.reader.read(&shot.image, (0.0, 0.0, shot.image.w as f32, shot.image.h as f32), scale))?
            }
        };
        let [a, b] = [2.0, 2.7].map(|scale| sell::chosen(&self.reader.read(&shot.image, area, scale), &self.catalog));
        let seen = a.zip(b).filter(|(a, b)| a.item == b.item).map(|(a, b)| Chosen { lot: a.lot.filter(|_| a.lot == b.lot), ..a });
        // L'HDV a pu bouger ou se fermer : il sera cherché de nouveau.
        self.area = seen.map(|_| (id, area));
        seen
    }

    /// Copie le prix, ou dit pourquoi il ne l'est pas. Faux si la fiche du jeu n'est pas encore complète.
    fn advise(&mut self, click: &Click, lot: Option<u32>) -> bool {
        let net = self.handle.state::<Net>();
        let since = click.at.checked_sub(Duration::from_secs(1)).unwrap_or(click.at);
        let Some(sheet) = net.sheet_since(&click.account, click.item, since) else { return false };
        let floor = self.app.settings().price_floor;
        let advice = lot.map(|lot| sell::advise(click.item, lot, &sheet, &net.sales(&click.account), floor));
        // La fenêtre a pu changer pendant la lecture.
        if self.front(&click.account).is_none() {
            return false;
        }
        match advice {
            Some(Advice::Put(price)) => {
                let text = price.to_string();
                if let Err(e) = clipboard::copy(&text) {
                    self.app.warn(e);
                    return true;
                }
                self.last = Some(text);
            }
            // Le prix de l'objet précédent ne doit pas être collé sur celui-ci. Rien d'autre n'est effacé.
            _ => {
                if self.last.is_some() && clipboard::read() == self.last {
                    let _ = clipboard::copy("");
                }
                self.last = None;
            }
        }
        let name = self.catalog.item(click.item).map_or_else(|| "Objet".into(), |i| i.name.clone());
        let lowest = lot.and_then(|l| sheet.offers.get(&l).copied().flatten());
        let copied = Copied { name, item: click.item, lot, lowest, advice, at: crate::workshop::now() };
        self.tell(&copied);
        let copying = self.handle.state::<Copying>();
        {
            let mut recent = lock(&copying.recent);
            recent.retain(|r| (r.item, r.lot) != (copied.item, copied.lot));
            recent.push_front(copied);
            recent.truncate(KEPT);
        }
        let _ = self.handle.emit("workshop", ());
        true
    }

    /// Le montre un instant près de la souris.
    fn tell(&self, copied: &Copied) {
        let Some(overlay) = self.handle.get_webview_window(OVERLAY).and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize) else { return };
        let Some((x, y)) = reader::cursor() else { return };
        let handle = self.handle.clone();
        let copied = copied.clone();
        thread::spawn(move || {
            let _ = handle.emit_to(OVERLAY, "copied", Some(&copied));
            reader::float(overlay, x + 22, y + 22);
            // Le temps que la fenêtre se dessine.
            thread::sleep(Duration::from_millis(30));
            reader::set_seen(overlay, true);
            thread::sleep(SHOWN);
            let shown = lock(&handle.state::<Copying>().recent).front().is_some_and(|r| r == &copied);
            if shown {
                reader::set_seen(overlay, false);
                let _ = handle.emit_to(OVERLAY, "copied", None::<Copied>);
            }
        });
    }
}
