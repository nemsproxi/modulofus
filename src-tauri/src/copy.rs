//! Onglet Vente de l'HDV : à chaque objet choisi, le bon prix est déjà dans le presse-papiers. Rien n'est cliqué ni tapé.
//!
//! Le prix vient du jeu, par l'écoute réseau. L'écran confirme l'objet affiché et la taille du lot : sans cette certitude,
//! rien n'est copié. Coller le prix d'un seul objet sur un lot de 100 coûterait trop cher.

use crate::net::Net;
use crate::screen::OVERLAY;
use crate::share::Sharing;
use crate::trades::Book;
use modulofus_core::accounts::WindowId;
use modulofus_core::catalog::{Catalog, ItemId};
use modulofus_core::paste::{Choice, Choices, Sight, Step};
use modulofus_core::screen::Image;
use modulofus_core::sell::{self, Advice, Chosen, Key, Standing};
use modulofus_core::settings::ModuleId;
use modulofus_win::{clipboard, engine::App, reader};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

/// Le prix moyen suit les offres de près, et l'écran se redessine.
const SETTLE: Duration = Duration::from_millis(140);
const LOOK: Duration = Duration::from_millis(220);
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
    /// Le même lot est déjà en vente : ce qu'un changement de prix coûterait.
    standing: Option<Standing>,
    at: i64,
}

#[derive(Default)]
pub struct Copying {
    clicks: Mutex<Option<Sender<Click>>>,
    recent: Mutex<VecDeque<Copied>>,
    /// Numéro du dernier prix annoncé près de la souris.
    told: AtomicUsize,
    /// L'annonce est à l'écran.
    telling: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Copying {
    /// La petite fenêtre annonce un prix copié : le survol d'un objet n'y touche pas.
    pub fn telling(&self) -> bool {
        self.telling.load(Ordering::Relaxed)
    }
    /// Les offres de cet objet viennent d'arriver pour ce personnage.
    pub fn offers(&self, account: &str, item: ItemId) {
        if account.is_empty() {
            return;
        }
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
        Desk { handle, app, reader, catalog: Catalog::embedded(), choices: Choices::default(), view: None, blind: 0, held: None }.run(&clicks);
    });
}

/// Dernière lecture : la fenêtre, la partie lue, son image et ce qu'elle montrait.
type View = (WindowId, (f32, f32, f32, f32), Image, Option<Chosen>);

struct Desk {
    handle: AppHandle,
    app: Arc<App>,
    reader: reader::Reader,
    catalog: Catalog,
    choices: Choices,
    view: Option<View>,
    /// Lectures ratées de suite.
    blind: usize,
    /// Prix mis dans le presse-papiers, et pour quel personnage.
    held: Option<(String, String)>,
}

impl Desk {
    fn run(mut self, clicks: &Receiver<Click>) {
        let mut wait = None;
        loop {
            let next = match wait {
                None => clicks.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(wait) => clicks.recv_timeout(wait),
            };
            match next {
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
                Ok(click) => {
                    self.take(&click);
                    thread::sleep(SETTLE);
                    while let Ok(newer) = clicks.try_recv() {
                        self.take(&newer);
                    }
                }
            }
            wait = self.turn();
            if wait.is_none() {
                self.view = None;
            }
        }
    }

    /// Le prix de l'objet précédent ne doit pas être collé sur celui-ci, même par un joueur plus rapide que la lecture.
    fn take(&mut self, click: &Click) {
        let held = self.held.as_ref().is_some_and(|(_, account)| *account == click.account);
        if held || self.front(&click.account).is_some() {
            self.clear();
        }
        self.choices.pick(&click.account, click.item, click.at);
    }

    fn active(&self) -> bool {
        let s = self.app.settings();
        s.copy_price && s.panels[&ModuleId::Sell].enabled
    }
    /// La fenêtre de ce personnage, si elle est devant.
    fn front(&self, account: &str) -> Option<WindowId> {
        self.app.front_account().filter(|(_, name)| !name.is_empty() && name == account).map(|(id, _)| id)
    }

    /// Un regard sur l'écran. Rend l'attente avant le suivant, `None` s'il n'y a plus rien à surveiller.
    fn turn(&mut self) -> Option<Duration> {
        self.choices.expire(Instant::now(), LONGEST);
        if !self.active() {
            self.choices.clear();
        }
        if self.held.as_ref().is_some_and(|(_, account)| !self.choices.has(account)) {
            self.clear();
        }
        if self.choices.is_empty() {
            return None;
        }
        // Le joueur est ailleurs que dans le jeu : le prix l'attend.
        let Some((id, account)) = self.app.front_account() else { return Some(WATCH) };
        if self.held.as_ref().is_some_and(|(_, other)| *other != account) {
            self.clear();
        }
        let Some(item) = self.choices.front(&account).map(|c| c.item) else { return Some(WATCH) };
        let sight = self.look(id, item);
        let step = self.choices.front(&account)?.see(sight);
        match step {
            Step::Wait => {}
            Step::Drop => self.clear(),
            Step::End => {
                self.clear();
                self.choices.end(&account);
                return (!self.choices.is_empty()).then_some(WATCH);
            }
            Step::Copy(lot) => {
                let choice = self.choices.front(&account)?.clone();
                if self.advise(&account, &choice, lot) {
                    self.choices.front(&account)?.told(lot);
                } else {
                    self.clear();
                }
            }
        }
        Some(if self.choices.front(&account)?.steady() { WATCH } else { LOOK })
    }

    fn look(&mut self, id: WindowId, item: ItemId) -> Sight {
        match self.read(id) {
            None => Sight::Nothing,
            Some(seen) if seen.item != item => Sight::Other,
            // Un équipement se vend à la pièce, sauf si l'écran dit clairement autre chose.
            Some(seen) if self.catalog.item(item).is_some_and(|i| i.equipment) => Sight::Lot(seen.lot.or(Some(1))),
            Some(seen) => Sight::Lot(seen.lot),
        }
    }

    /// Objet et quantité affichés, lus pareil à deux échelles.
    fn read(&mut self, id: WindowId) -> Option<Chosen> {
        let shot = reader::capture(id, None)?.image;
        let known = self.view.take().filter(|(window, ..)| *window == id);
        if let Some((_, area, _, seen)) = known.as_ref().filter(|(_, area, image, seen)| seen.is_some() && shot.same(image, *area)) {
            let seen = *seen;
            self.view = Some((id, *area, shot, seen));
            return seen;
        }
        // Après deux échecs, l'HDV a pu bouger : il est cherché dans toute la fenêtre.
        let area = match known.filter(|_| self.blind < 2) {
            Some((_, area, ..)) => area,
            None => {
                let scale = if shot.h < 1200 { 1.5 } else { 1.0 };
                sell::chosen_area(&self.reader.read(&shot, (0.0, 0.0, shot.w as f32, shot.h as f32), scale))?
            }
        };
        // Un nombre dont la fin n'est pas lue laisse de l'encre à sa droite : la quantité n'est alors pas certaine.
        let [a, b] = [2.0, 2.7].map(|scale| {
            let lines = self.reader.read(&shot, area, scale);
            let cut = sell::after_quantity(&lines).is_none_or(|right| sell::ink(&shot, right) > sell::TRACE);
            sell::chosen(&lines, &self.catalog).map(|c| Chosen { lot: c.lot.filter(|_| !cut), ..c })
        });
        let seen = a.zip(b).filter(|(a, b)| a.item == b.item).map(|(a, b)| Chosen { lot: a.lot.filter(|_| a.lot == b.lot), ..a });
        self.blind = if seen.is_some() { 0 } else { self.blind + 1 };
        self.view = Some((id, area, shot, seen));
        seen
    }

    /// Retire le prix du presse-papiers, sauf si le joueur a copié autre chose depuis.
    fn clear(&mut self) {
        if let Some((text, _)) = self.held.take() {
            if clipboard::read() == Some(text) {
                let _ = clipboard::copy("");
            }
        }
    }

    /// Copie le prix, ou dit pourquoi il ne l'est pas. Faux si la fiche du jeu n'est pas encore complète.
    fn advise(&mut self, account: &str, choice: &Choice, lot: Option<u32>) -> bool {
        let net = self.handle.state::<Net>();
        let since = choice.at.checked_sub(Duration::from_secs(1)).unwrap_or(choice.at);
        let Some(sheet) = net.sheet_since(account, choice.item, since) else { return false };
        let floor = self.app.settings().price_floor;
        // Sans la liste du jeu, le journal évite de passer sous ses propres ventes.
        let sales = |name: &str| net.known_sales(name).unwrap_or_else(|| self.handle.state::<Book>().lock().open_lots(name));
        let own = sales(account);
        // Celles de ses autres personnages du même serveur de jeu comptent aussi comme les siennes.
        let homes = self.handle.state::<Sharing>().homes();
        let home = homes.get(account).copied().filter(|h| *h > 0);
        let friends = homes.iter().filter(|(name, h)| home == Some(**h) && *name != account).flat_map(|(name, _)| sales(name));
        let keys: Vec<Key> = own.iter().copied().chain(friends).map(|m| m.key).collect();
        let advice = lot.map(|lot| sell::advise(choice.item, lot, &sheet, &keys, floor));
        let lowest = lot.and_then(|l| sheet.offers.get(&l).copied().flatten());
        let now = crate::workshop::now();
        let tax = self.handle.state::<crate::workshop::Shop>().lock().prefs().tax;
        // Le moins cher est à un autre de ses personnages : pas de taxe à payer pour se dépasser soi-même.
        let family = lot.zip(lowest).is_some_and(|(lot, price)| keys.contains(&Key { item: choice.item, lot, price }) && !own.iter().any(|m| m.key == Key { item: choice.item, lot, price }));
        let copies = matches!(advice, Some(Advice::Put(_))) && !family;
        let standing = lot.zip(lowest).filter(|_| copies).and_then(|(lot, lowest)| sell::standing(choice.item, lot, lowest, &own, tax, now));
        // La fenêtre a pu changer pendant la lecture.
        if self.front(account).is_none() {
            return false;
        }
        // Un refus du presse-papiers ne doit pas laisser l'ancien prix.
        self.clear();
        if let Some(Advice::Put(price)) = advice {
            let text = price.to_string();
            if let Err(e) = clipboard::copy(&text) {
                self.app.warn(e);
                return true;
            }
            self.held = Some((text, account.into()));
        }
        let name = self.catalog.item(choice.item).map_or_else(|| "Objet".into(), |i| i.name.clone());
        let copied = Copied { name, item: choice.item, lot, lowest, advice, standing, at: now };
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
        let copying = self.handle.state::<Copying>();
        copying.telling.store(true, Ordering::Relaxed);
        let turn = copying.told.fetch_add(1, Ordering::Relaxed) + 1;
        thread::spawn(move || {
            let _ = handle.emit_to(OVERLAY, "copied", Some(&copied));
            reader::float(overlay, x + 22, y + 22);
            // Le temps que la fenêtre se dessine.
            thread::sleep(Duration::from_millis(30));
            reader::set_seen(overlay, true);
            thread::sleep(SHOWN);
            let copying = handle.state::<Copying>();
            if copying.told.load(Ordering::Relaxed) == turn {
                copying.telling.store(false, Ordering::Relaxed);
                reader::set_seen(overlay, false);
                let _ = handle.emit_to(OVERLAY, "copied", None::<Copied>);
            }
        });
    }
}
