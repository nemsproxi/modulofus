//! Onglet Vente de l'HDV : à chaque objet affiché, le bon prix est déjà dans le presse-papiers. Rien n'est cliqué ni tapé.
//!
//! L'écran dit quel objet est choisi et dans quelle quantité : sans cette certitude, rien n'est copié. Coller le prix d'un seul
//! objet sur un lot de 100 coûterait trop cher. Les offres viennent du jeu par l'écoute réseau, sinon du tableau affiché.

use crate::net::Net;
use crate::screen::OVERLAY;
use crate::share::Sharing;
use crate::trades::Book;
use modulofus_core::accounts::WindowId;
use modulofus_core::catalog::{Catalog, ItemId};
use modulofus_core::demand::{Demand, Demands};
use modulofus_core::paste::{Follow, Step};
use modulofus_core::screen::Image;
use modulofus_core::sell::{self, Advice, Area, Chosen, Key, Mine, Sheet, Shown, Standing};
use modulofus_core::settings::ModuleId;
use modulofus_win::{act, clipboard, engine::App, game, reader};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

/// Un clic doit être vu tout de suite : le prix de l'objet d'avant est retiré avant que le joueur ne colle.
const TICK: Duration = Duration::from_millis(30);
/// Après un clic, l'écran se redessine et les offres arrivent.
const SETTLE: Duration = Duration::from_millis(120);
const LOOK: Duration = Duration::from_millis(250);
/// Un premier affichage peut suivre de peu l'arrivée des offres.
const EARLY: Duration = Duration::from_millis(1500);
/// Passé ce délai, les offres ne viendront plus du réseau : le tableau affiché les remplace.
const LATE: Duration = Duration::from_millis(700);
/// Le tableau n'a pas la ligne attendue.
const GIVE_UP: Duration = Duration::from_millis(2500);
/// Chercher l'onglet dans toute la fenêtre prend du temps : pas plus souvent.
const SEARCH: Duration = Duration::from_secs(2);
const HINT: Duration = Duration::from_secs(4);
/// Au-delà, le marché a pu changer.
const LONGEST: Duration = Duration::from_secs(180);
/// Un prix donné il y a moins longtemps est sans doute celui d'un lot du joueur.
const OWN: Duration = Duration::from_secs(20 * 60);
const SHOWN: Duration = Duration::from_millis(1800);
const KEPT: usize = 12;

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
    /// Comment part ce lot d'habitude.
    demand: Option<Demand>,
    at: i64,
}

#[derive(Default)]
pub struct Copying {
    /// Dernières offres reçues par chaque personnage.
    heard: Mutex<HashMap<String, Instant>>,
    /// Place de l'onglet Vente, vue par la lecture automatique.
    hint: Mutex<Option<(WindowId, Area, Instant)>>,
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
    /// Des offres viennent d'arriver pour ce personnage : il a choisi un objet, ou en a mis un en vente.
    pub fn offers(&self, account: &str) {
        lock(&self.heard).insert(account.into(), Instant::now());
    }
    pub fn seen(&self, id: WindowId, area: Option<Area>) {
        *lock(&self.hint) = area.map(|a| (id, a, Instant::now()));
    }
    /// La petite fenêtre annonce un prix copié : le survol d'un objet n'y touche pas.
    pub fn telling(&self) -> bool {
        self.telling.load(Ordering::Relaxed)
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
    thread::spawn(move || {
        // Sans lecture d'écran sur ce PC, son module le dit déjà.
        let Ok(reader) = reader::Reader::new() else { return };
        let app = handle.state::<Arc<App>>().inner().clone();
        let now = Instant::now();
        let mut desk = Desk {
            handle, app, reader, catalog: Catalog::embedded(), account: String::new(), follow: Follow::default(), view: None, blind: 0, corner: (0, 0),
            held: None, heard: now, pressed: false, next: now, searched: None, table: None, used: None, field: None, given: Vec::new(),
        };
        loop {
            thread::sleep(desk.turn());
        }
    });
}

/// Dernière lecture : la fenêtre, la partie lue, son image et ce qu'elle montrait.
type View = (WindowId, Area, Image, Option<Chosen>);

struct Desk {
    handle: AppHandle,
    app: Arc<App>,
    reader: reader::Reader,
    catalog: Catalog,
    /// Personnage suivi en ce moment.
    account: String,
    follow: Follow,
    view: Option<View>,
    /// Lectures ratées de suite.
    blind: usize,
    /// Coin de la fenêtre du jeu à l'écran.
    corner: (i32, i32),
    /// Prix mis dans le presse-papiers, et quand.
    held: Option<(String, Instant)>,
    /// Dernières offres déjà prises en compte.
    heard: Instant,
    pressed: bool,
    next: Instant,
    searched: Option<Instant>,
    /// Tableau lu au regard précédent : il doit l'être deux fois pareil, le jeu le remplit après avoir changé d'objet.
    table: Option<(ItemId, Shown)>,
    /// Dernier tableau dont un prix a été tiré.
    used: Option<(ItemId, Shown)>,
    /// Champ du prix, dans la fenêtre du jeu.
    field: Option<Area>,
    /// Prix déjà donnés. Le deuxième lot de 10 ne doit pas passer sous le premier, même si rien n'annonce encore sa mise en vente.
    given: Vec<(Key, Instant)>,
}

impl Desk {
    /// Un pas. Rend l'attente avant le suivant.
    fn turn(&mut self) -> Duration {
        let s = self.app.settings();
        if !s.copy_price || !s.panels[&ModuleId::Sell].enabled {
            self.leave();
            return Duration::from_millis(500);
        }
        if self.held.as_ref().is_some_and(|(_, at)| at.elapsed() > LONGEST) {
            self.clear();
        }
        let Some((id, account)) = self.app.front_account().filter(|(_, name)| !name.is_empty()) else {
            // Le joueur est ailleurs que dans le jeu : le prix l'attend.
            return Duration::from_millis(100);
        };
        if account != self.account {
            self.leave();
            self.account = account;
        }
        let now = Instant::now();
        let handle = self.handle.clone();
        let copying = handle.state::<Copying>();
        let offers = lock(&copying.heard).get(&self.account).copied().filter(|at| *at > self.heard);
        let clicked = self.clicked(id);
        if let Some(at) = offers {
            self.heard = at;
        }
        if offers.is_some() || clicked {
            self.clear();
            self.follow.stir(now);
            self.table = None;
            self.next = now + SETTLE;
        }
        if self.view.is_none() {
            let hint = lock(&copying.hint).filter(|(window, _, at)| *window == id && at.elapsed() < HINT).map(|(_, area, _)| area);
            let alone = !self.app.settings().panels[&ModuleId::Screen].enabled;
            // La lecture automatique cherche déjà l'onglet. Sans elle, un clic ou des offres disent quand regarder.
            let wanted = offers.is_some() || clicked && alone;
            let due = self.searched.is_none_or(|at| at.elapsed() > SEARCH);
            let area = match hint {
                Some(area) => Some(area),
                None if wanted && due => {
                    self.searched = Some(now);
                    thread::sleep(SETTLE);
                    self.search(id)
                }
                None => None,
            };
            let Some(area) = area else { return Duration::from_millis(60) };
            self.view = Some((id, area, Image::default(), None));
        }
        if now >= self.next {
            // Un onglet illisible est regardé de moins en moins souvent.
            self.next = now + LOOK * (1 + self.blind.min(3) as u32);
            self.regard(id, now);
        }
        TICK
    }

    /// Le joueur vient d'appuyer dans le jeu, ailleurs que sur le champ du prix, où il va coller.
    fn clicked(&mut self, id: WindowId) -> bool {
        let down = act::left_down();
        if !down || std::mem::replace(&mut self.pressed, down) {
            self.pressed = down;
            return false;
        }
        let Some((x, y)) = reader::cursor().filter(|(x, y)| game::at(*x, *y) == Some(id)) else { return false };
        let field = self.field.as_ref().is_some_and(|area| {
            let (left, top, w, h) = *area;
            let (x, y) = ((x - self.corner.0) as f32, (y - self.corner.1) as f32);
            (left..left + w).contains(&x) && (top..top + h).contains(&y)
        });
        !field
    }

    fn regard(&mut self, id: WindowId, now: Instant) {
        let sight = self.read(id);
        match self.follow.see(sight, now) {
            Step::Wait => {}
            Step::Drop => self.clear(),
            Step::End => {
                self.clear();
                self.view = None;
            }
            Step::Unsure(item) => {
                self.clear();
                self.give(item, None, &Sheet::default(), None, &[]);
                self.follow.given();
            }
            Step::Give { item, lot, since } => {
                self.clear();
                self.price(id, item, lot, since, now);
            }
        }
    }

    /// Cherche les offres de cet objet et donne son prix. Sinon, le prochain regard réessaie.
    fn price(&mut self, id: WindowId, item: ItemId, lot: u32, since: Instant, now: Instant) {
        let net = self.handle.state::<Net>();
        let from = since.checked_sub(EARLY).unwrap_or(since);
        let (sheet, shown) = match net.sheet_since(&self.account, item, from) {
            Some(sheet) => (sheet, None),
            // Les offres sont peut-être en route, et le tableau montre peut-être encore l'objet d'avant.
            None if now.duration_since(since) < if net.hears() { LATE } else { LATE / 2 } => return,
            None => {
                let shown = self.table(id).unwrap_or_default();
                let twice = self.table.replace((item, shown.clone())).is_some_and(|(i, before)| i == item && before.same(&shown));
                let stale = self.used.as_ref().is_some_and(|(i, before)| *i != item && !shown.offers.is_empty() && before.prices() == shown.prices());
                let vague = !shown.offers.iter().any(|o| o.0 == lot);
                // Le temps de se remplir ou d'être mieux lu, puis on fait avec.
                if !twice || (stale || vague) && now.duration_since(since) < GIVE_UP {
                    return;
                }
                if stale {
                    return self.unread(item, lot);
                }
                self.used = Some((item, shown.clone()));
                (Sheet { offers: shown.offers.iter().map(|o| (o.0, Some(o.1))).collect(), average: shown.average }, Some(shown))
            }
        };
        // Le prix moyen de la dernière liste du jeu dépanne s'il ne se lit pas.
        let sheet = Sheet { average: sheet.average.or_else(|| self.handle.state::<crate::workshop::Shop>().lock().average(item).map(|a| a.price)), ..sheet };
        let sales = |name: &str| net.known_sales(name).unwrap_or_else(|| self.handle.state::<Book>().lock().open_lots(name));
        let mut own = sales(&self.account);
        // Le prix de la vente choisie est écrit à l'écran : c'est la sienne, même si rien d'autre ne le dit.
        if let Some(price) = shown.as_ref().and_then(|s| s.price) {
            let key = Key { item, lot, price };
            if !own.iter().any(|m| m.key == key) {
                own.push(Mine { uid: 0, key, since: crate::workshop::now() });
            }
        }
        self.give(item, Some(lot), &sheet, shown.as_ref(), &own);
        self.follow.given();
    }

    /// Le tableau montre encore celui de l'objet d'avant : rien n'est copié.
    fn unread(&mut self, item: ItemId, lot: u32) {
        self.give(item, Some(lot), &Sheet::default(), Some(&Shown::default()), &[]);
        self.follow.given();
    }

    /// Le tableau affiché, sans les lignes dont un chiffre a pu échapper à la lecture.
    fn table(&self, id: WindowId) -> Option<Shown> {
        let (_, area, shot, _) = self.view.as_ref().filter(|(window, ..)| *window == id)?;
        let near = self.reader.read(shot, *area, 2.0);
        let area = sell::shown_area(&near)?;
        let reads: Vec<Shown> = [2.0, 2.7, 3.4].iter().filter_map(|scale| sell::shown(&self.reader.read(shot, area, *scale))).collect();
        let mut all = sell::agreed(&reads);
        all.offers.retain(|(_, _, gap)| sell::ink(shot, *gap) <= sell::TRACE);
        Some(all)
    }

    /// Place de l'onglet Vente dans toute la fenêtre.
    fn search(&self, id: WindowId) -> Option<Area> {
        let shot = reader::capture(id, None)?.image;
        let scale = if shot.h < 1200 { 1.5 } else { 1.0 };
        sell::chosen_area(&self.reader.read(&shot, (0.0, 0.0, shot.w as f32, shot.h as f32), scale))
    }

    /// Objet et quantité affichés, lus pareil à deux échelles.
    fn read(&mut self, id: WindowId) -> Option<Chosen> {
        let shot = reader::capture(id, None)?;
        self.corner = (shot.x, shot.y);
        let shot = shot.image;
        let (_, mut area, before, seen) = self.view.take()?;
        if seen.is_some() && shot.same(&before, area) {
            self.view = Some((id, area, shot, seen));
            return seen;
        }
        // Après deux échecs, l'HDV a pu bouger : il est cherché dans toute la fenêtre.
        if self.blind >= 2 && self.searched.is_none_or(|at| at.elapsed() > SEARCH) {
            self.searched = Some(Instant::now());
            area = self.search(id).unwrap_or(area);
        }
        // Un nombre dont la fin n'est pas lue laisse de l'encre à sa droite : la quantité n'est alors pas certaine.
        let mut field = None;
        let [a, b] = [2.0, 2.7].map(|scale| {
            let lines = self.reader.read(&shot, area, scale);
            field = field.or_else(|| sell::price_field(&lines));
            let cut = sell::after_quantity(&lines).is_none_or(|right| sell::ink(&shot, right) > sell::TRACE);
            sell::chosen(&lines, &self.catalog).map(|c| Chosen { lot: c.lot.filter(|_| !cut), ..c })
        });
        self.field = field.or(self.field);
        let gear = |item| self.catalog.item(item).is_some_and(|i| i.equipment);
        let seen = a.zip(b).filter(|(a, b)| a.item == b.item).map(|(a, b)| Chosen {
            // Un équipement se vend à la pièce, sauf si l'écran dit clairement autre chose.
            lot: a.lot.filter(|_| a.lot == b.lot).or(gear(a.item).then_some(1)),
            ..a
        });
        self.blind = if seen.is_some() { 0 } else { self.blind + 1 };
        self.view = Some((id, area, shot, seen));
        seen
    }

    fn leave(&mut self) {
        self.clear();
        (self.follow, self.view, self.table, self.used, self.field) = (Follow::default(), None, None, None, None);
    }

    /// Retire le prix du presse-papiers, sauf si le joueur a copié autre chose depuis.
    fn clear(&mut self) {
        if let Some((text, _)) = self.held.take() {
            if clipboard::read() == Some(text) {
                let _ = clipboard::copy("");
            }
        }
    }

    /// Ventes de ses autres personnages. Un serveur de jeu qu'on sait différent ne compte pas.
    fn family(&self) -> Vec<Key> {
        let net = self.handle.state::<Net>();
        let homes = self.handle.state::<Sharing>().homes();
        let home = |name: &str| homes.get(name).copied().filter(|h| *h > 0);
        let here = home(&self.account);
        let near = |name: &str| name != self.account && (here.is_none() || home(name).is_none() || home(name) == here);
        // Le journal couvre tous les HDV ; la liste du jeu, seulement le dernier ouvert.
        let mut keys: Vec<Key> = self.handle.state::<Book>().lock().open_by().into_iter().filter(|(name, _)| near(name)).map(|(_, m)| m.key).collect();
        keys.extend(homes.keys().filter(|name| near(name)).filter_map(|name| net.known_sales(name)).flatten().map(|m| m.key));
        keys
    }

    /// Copie le prix, ou dit pourquoi il ne l'est pas. `lot` absent : la quantité n'est pas certaine.
    fn give(&mut self, item: ItemId, lot: Option<u32>, sheet: &Sheet, shown: Option<&Shown>, own: &[Mine]) {
        let floor = self.app.settings().price_floor;
        let lowest = lot.and_then(|l| sheet.offers.get(&l).copied().flatten());
        let mine: Vec<Key> = own.iter().map(|m| m.key).collect();
        let family = self.family();
        self.given.retain(|(_, at)| at.elapsed() < OWN);
        let keys: Vec<Key> = mine.iter().chain(&family).copied().chain(self.given.iter().map(|(key, _)| *key)).collect();
        let advice = lot.map(|lot| match shown {
            // Absente du tableau lu : pas en vente, ou pas lue. Rien ne permet de trancher.
            Some(_) if lowest.is_none() => Advice::Unread,
            _ => sell::advise(item, lot, sheet, &keys, floor),
        });
        let now = crate::workshop::now();
        let (tax, market) = {
            let shop = self.handle.state::<crate::workshop::Shop>();
            let shop = shop.lock();
            (shop.prefs().tax, shop.market())
        };
        // Le moins cher est à un autre de ses personnages : pas de taxe à payer pour se dépasser soi-même.
        let cheapest = lot.zip(lowest).map(|(lot, price)| Key { item, lot, price });
        let relative = cheapest.is_some_and(|k| family.contains(&k) && !mine.contains(&k));
        let copies = matches!(advice, Some(Advice::Put(_))) && !relative;
        let standing = lot.zip(lowest).filter(|_| copies).and_then(|(lot, lowest)| sell::standing(item, lot, lowest, own, tax, now));
        if let Some(Advice::Put(price)) = advice {
            // La fenêtre a pu changer pendant la lecture.
            if self.app.front_account().is_none_or(|(_, name)| name != self.account) {
                return;
            }
            let text = price.to_string();
            if let Err(e) = clipboard::copy(&text) {
                return self.app.warn(e);
            }
            self.held = Some((text, Instant::now()));
            if let Some(lot) = lot {
                self.given.push((Key { item, lot, price }, Instant::now()));
            }
        }
        // Après la copie, qui n'attend pas ce calcul.
        let trades = self.handle.state::<Book>().here(market, &self.handle.state::<Sharing>());
        let demand = lot.and_then(|lot| Demands::read(&trades, now).near(item, u64::from(lot)));
        let name = self.catalog.item(item).map_or_else(|| "Objet".into(), |i| i.name.clone());
        let copied = Copied { name, item, lot, lowest, advice, standing, demand, at: now };
        self.tell(&copied);
        let copying = self.handle.state::<Copying>();
        {
            let mut recent = lock(&copying.recent);
            recent.retain(|r| (r.item, r.lot) != (copied.item, copied.lot));
            recent.push_front(copied);
            recent.truncate(KEPT);
        }
        let _ = self.handle.emit("workshop", ());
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
