//! Lecture automatique : regarde Dofus, enregistre les prix vus et montre la petite fenêtre au survol.

use crate::copy::Copying;
use crate::net::Net;
use crate::round;
use crate::share::Sharing;
use crate::trades::Book;
use crate::workshop::{now, Shop};
use modulofus_core::accounts::WindowId;
use modulofus_core::catalog::Catalog;
use modulofus_core::mishap::attempt;
use modulofus_core::round::just_bought;
use modulofus_core::screen::{self, agree, chat_areas, confirmed, list_area, market_area, pointed, read_chat, sentence, ChatTrade, Image, Kind, Line, Pinned, Seen};
use modulofus_core::sell;
use modulofus_core::settings::ModuleId;
use modulofus_core::workshop::Glance;
use modulofus_win::{engine::App, reader};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

pub const OVERLAY: &str = "overlay";
const WIDTH: f64 = 236.0;
const HEIGHT: f64 = 58.0;
/// Souris immobile depuis ce temps : le joueur regarde quelque chose.
const STILL: Duration = Duration::from_millis(140);
const TICK: Duration = Duration::from_millis(70);
/// Juste après un changement de compte, l'écran montre encore l'ancien.
const SETTLED: Duration = Duration::from_millis(350);

/// Ce que le module montre de son travail.
#[derive(Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// Raison pour laquelle rien ne peut être lu.
    pub error: Option<String>,
    /// Derniers objets reconnus, le plus récent d'abord.
    pub recent: VecDeque<Recent>,
    /// Achats et ventes notés depuis le lancement.
    pub trades: usize,
    /// Dernier texte lu autour de la souris, pour comprendre un objet non reconnu.
    #[serde(skip)]
    pub text: String,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recent {
    pub id: u32,
    pub name: String,
    pub average: Option<u64>,
    pub offers: Vec<(u32, Option<u64>)>,
    pub market: bool,
    pub at: i64,
}

#[derive(Default)]
pub struct Watch(pub Mutex<Status>);

impl Watch {
    pub fn lock(&self) -> MutexGuard<'_, Status> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[tauri::command]
pub async fn screen_status(watch: State<'_, Watch>) -> Result<Status, String> {
    Ok(watch.lock().clone())
}
#[tauri::command]
pub async fn screen_text(watch: State<'_, Watch>) -> Result<String, String> {
    Ok(watch.lock().text.clone())
}
#[tauri::command]
pub async fn set_glance(app: State<'_, Arc<App>>, on: bool) -> Result<(), String> {
    app.change(|s| s.glance = on);
    Ok(())
}

/// Prépare la petite fenêtre : jamais active, traversée par la souris, absente des captures.
pub fn create(handle: &AppHandle) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(handle, OVERLAY, WebviewUrl::default())
        .title("ModuloFus")
        .inner_size(WIDTH, HEIGHT)
        .position(0.0, 0.0)
        .visible(false)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .focusable(false)
        .build()?;
    window.set_ignore_cursor_events(true)?;
    let id = window.hwnd()?.0 as isize;
    reader::hide_from_captures(id);
    // Affichée une fois pour toutes, mais entièrement transparente tant qu'il n'y a rien à dire.
    reader::set_seen(id, false);
    window.show()?;
    reader::set_seen(id, false);
    Ok(())
}

/// La petite fenêtre va servir.
pub fn ready(handle: &AppHandle) {
    if let Some(window) = handle.get_webview_window(OVERLAY) {
        crate::panels::wake(&window);
    }
}

/// Lance les deux lectures : l'une suit la souris, l'autre regarde toute la fenêtre.
pub fn watch(handle: AppHandle) {
    let Some(overlay) = handle.get_webview_window(OVERLAY).and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize) else { return };
    let other = handle.clone();
    thread::spawn(move || {
        if let Some(watcher) = Watcher::new(handle, true) {
            Hover { watcher, overlay, pinned: Pinned::default(), shown: None, blank: None, title: None }.run();
        }
    });
    thread::spawn(move || {
        reader::give_way();
        if let Some(watcher) = Watcher::new(other, false) {
            Scan { watcher, trades: HashMap::new(), chat: HashMap::new(), market: None, last_market: None }.run();
        }
    });
}

struct Watcher {
    handle: AppHandle,
    app: Arc<App>,
    reader: reader::Reader,
    /// À part de l'atelier : reconnaître un nom ne fait attendre personne.
    catalog: Arc<Catalog>,
    /// Compte devant, et depuis quand.
    front: Option<(WindowId, Instant)>,
}

impl Watcher {
    fn new(handle: AppHandle, report: bool) -> Option<Self> {
        let app = handle.state::<Arc<App>>().inner().clone();
        match reader::Reader::new() {
            Ok(reader) => Some(Self { handle, app, reader, catalog: Catalog::shared(), front: None }),
            Err(e) => {
                if report {
                    handle.state::<Watch>().lock().error = Some(e.clone());
                    app.warn(e);
                }
                None
            }
        }
    }

    fn enabled(&self) -> bool {
        self.app.settings().panels[&ModuleId::Screen].enabled
    }

    /// Compte devant depuis assez longtemps. Seule une fenêtre choisie par le joueur est regardée.
    fn account(&mut self) -> Option<(WindowId, String)> {
        let Some((id, name)) = self.app.front_account() else {
            self.front = None;
            return None;
        };
        let since = match self.front {
            Some((known, since)) if known == id => since,
            _ => self.front.insert((id, Instant::now())).1,
        };
        (since.elapsed() >= SETTLED).then_some((id, name))
    }

    /// Photographie, sauf si le joueur a changé de fenêtre entre-temps.
    fn capture(&self, id: WindowId, around: Option<(i32, i32, i32, i32)>) -> Option<reader::Shot> {
        let shot = reader::capture(id, around)?;
        self.app.front_account().is_some_and(|(now, _)| now == id).then_some(shot)
    }

    fn read(&self, shot: &reader::Shot, area: (f32, f32, f32, f32), scale: f32) -> Vec<Seen> {
        let lines = self.reader.read(&shot.image, area, scale);
        screen::read(&lines, &self.catalog)
    }

    /// Enregistre des prix sûrs et prévient les fenêtres s'il y a du nouveau.
    /// `account` : le personnage dont la fenêtre a été photographiée, pas celui qui est devant maintenant.
    fn keep(&self, account: &str, list: &[Seen]) {
        let shop = self.handle.state::<Shop>();
        let world = self.handle.state::<Sharing>().home(account);
        let (mut new, mut recent) = (false, Vec::new());
        let result = {
            let mut shop = shop.lock();
            let mut result = Ok(());
            for seen in list {
                let changed = shop.from(world, true).observe(seen, now()).unwrap_or_else(|e| {
                    result = Err(e);
                    false
                });
                new |= changed;
                // Une ligne de la liste déjà connue n'a pas à repasser en tête.
                if changed || seen.kind != Kind::List {
                    let name = shop.catalog.item(seen.item).map(|i| i.name.clone()).unwrap_or_default();
                    let offers = seen.offers.iter().map(|(l, p)| (*l, *p)).collect();
                    recent.push(Recent { id: seen.item, name, average: seen.average, offers, market: seen.kind == Kind::Market, at: now() });
                }
            }
            // Le stock lu dans une fiche fait partie des réglages de l'atelier.
            result.and(shop.save())
        };
        if let Err(e) = result {
            self.app.warn(e);
        }
        {
            let watch = self.handle.state::<Watch>();
            let mut status = watch.lock();
            for r in recent {
                status.recent.retain(|old| old.id != r.id || old.market != r.market);
                status.recent.push_front(r);
            }
            status.recent.truncate(12);
        }
        if new {
            let _ = self.handle.emit("workshop", ());
        }
    }
}

struct Hover {
    watcher: Watcher,
    overlay: isize,
    pinned: Pinned,
    /// Point où la petite fenêtre a été montrée.
    shown: Option<(i32, i32)>,
    /// Image où rien n'a été reconnu : la même n'est pas relue.
    blank: Option<Image>,
    /// Nom de l'infobulle montrée : sa place dans la fenêtre, et son image. Tant qu'il est là, elle l'est aussi.
    title: Option<(sell::Area, Image)>,
}

impl Hover {
    fn run(mut self) {
        let mut anchor = ((0, 0), 0);
        let (mut since, mut tries) = (Instant::now(), 0u32);
        loop {
            thread::sleep(TICK);
            if !self.watcher.enabled() {
                self.hide();
                thread::sleep(Duration::from_millis(500));
                continue;
            }
            let (Some((id, name)), Some(at)) = (self.watcher.account(), reader::cursor()) else {
                // Au retour du personnage, même le même, la petite fenêtre se prépare.
                anchor.1 = 0;
                self.hide();
                continue;
            };
            let far = |a: (i32, i32), limit: i32| (a.0 - at.0).abs() > limit || (a.1 - at.1).abs() > limit;
            if anchor.1 != id || far(anchor.0, 3) {
                if anchor.1 != id || self.shown.is_some_and(|s| far(s, 18)) {
                    self.hide();
                }
                // Un personnage revient devant : la petite fenêtre est prête bien avant le premier prix.
                if anchor.1 != id {
                    ready(&self.watcher.handle);
                }
                (anchor, since, tries, self.blank) = ((at, id), Instant::now(), 0, None);
            } else if tries < 4 {
                // L'infobulle peut mettre un moment à apparaître : quelques essais, puis plus rien tant que rien ne bouge.
                if since.elapsed() > STILL * (1 + 3 * tries) {
                    // Une erreur ne se retente pas sur la même image.
                    let sure = attempt(|| self.look((id, &name), at, true)).unwrap_or(true);
                    tries = if sure { 4 } else { tries + 1 };
                }
            } else if self.shown.is_some() && since.elapsed() > Duration::from_millis(1500) {
                // Souris immobile : l'infobulle est peut-être refermée.
                since = Instant::now();
                if !self.stays(id) {
                    attempt(|| self.look((id, &name), at, false));
                }
            }
        }
    }

    /// L'infobulle montrée est encore là, d'après l'image de son nom : bien plus léger que de tout relire.
    fn stays(&self, id: WindowId) -> bool {
        self.title.as_ref().is_some_and(|(area, title)| reader::part(id, *area).is_some_and(|now| now.image == *title))
    }

    /// Lit l'infobulle sous la souris. Vrai quand son prix est sûr. `first` : pas une simple vérification.
    fn look(&mut self, (id, account): (WindowId, &str), at: (i32, i32), first: bool) -> bool {
        let Some(shot) = self.watcher.capture(id, Some((at.0, at.1, 620, 560))) else { return false };
        if self.blank.as_ref() == Some(&shot.image) {
            return false;
        }
        let lines = self.watcher.reader.read(&shot.image, (0.0, 0.0, shot.image.w as f32, shot.image.h as f32), 2.0);
        let text = lines.iter().map(|l: &Line| sentence(std::slice::from_ref(l))).collect::<Vec<_>>().join("\n");
        self.watcher.handle.state::<Watch>().lock().text = text;
        let (left, top) = (shot.x as f32, shot.y as f32);
        let mut seen = screen::read(&lines, &self.watcher.catalog);
        seen.retain(|s| s.kind == Kind::Tip);
        // En place à l'écran, pour reconnaître une infobulle épinglée d'un survol à l'autre.
        seen.iter_mut().for_each(|s| (s.x, s.y) = (s.x + left, s.y + top));
        let mouse = (at.0 as f32, at.1 as f32);
        let found = pointed(&self.pinned.moving(seen, mouse), mouse.0, mouse.1).cloned();
        let Some(found) = found.map(|f| Seen { x: f.x - left, y: f.y - top, ..f }) else {
            self.hide();
            self.blank = Some(shot.image);
            return false;
        };
        self.blank = None;
        let (x, y, w, h) = (found.x.max(0.0).floor(), found.y.max(0.0).floor(), (16.0 * found.h).floor(), (4.0 * found.h).floor());
        self.title = Some((sell::moved((x, y, w, h), shot.at()), shot.image.enlarge(x, y, w, h, 1.0).0));
        if !first {
            return true;
        }
        // Une seconde lecture, à une autre taille, doit donner le même prix.
        let area = (found.x - 6.0 * found.h, found.y - 2.0 * found.h, 46.0 * found.h, 60.0 * found.h);
        let sure = agree(std::slice::from_ref(&found), &self.watcher.read(&shot, area, 2.6));
        if let Some(sure) = sure.first() {
            self.watcher.keep(account, std::slice::from_ref(sure));
            let _ = self.watcher.handle.emit("seen", sure.item);
        }
        if self.watcher.app.settings().glance {
            let view = self.watcher.handle.state::<Shop>().lock().glance(found.item, now());
            if let Some(view) = view {
                self.show(&view, shot.x + found.x as i32, shot.y + found.y as i32, found.h as i32, at);
            }
        }
        sure.first().is_some_and(|s| s.average.is_some())
    }

    fn show(&mut self, view: &Glance, x: i32, y: i32, h: i32, cursor: (i32, i32)) {
        if self.watcher.handle.state::<Copying>().telling() {
            return;
        }
        let _ = self.watcher.handle.emit_to(OVERLAY, "glance", Some(view));
        let (top, scale) = reader::screen_at(cursor.0, cursor.1);
        // Posée sur le bord haut de l'infobulle, qui commence un peu avant l'icône ; sous la souris s'il n'y a pas la place.
        let above = y - 2 * h - (HEIGHT * scale) as i32;
        reader::float(self.overlay, x - 9 * h, if above >= top { above } else { cursor.1 + 28 });
        // Le temps que la fenêtre dessine le nouvel objet, sinon l'ancien se verrait un instant.
        thread::sleep(Duration::from_millis(25));
        reader::set_seen(self.overlay, true);
        self.shown = Some(cursor);
    }

    fn hide(&mut self) {
        self.title = None;
        if self.shown.take().is_some() {
            if !self.watcher.handle.state::<Copying>().telling() {
                reader::set_seen(self.overlay, false);
            }
            let _ = self.watcher.handle.emit_to(OVERLAY, "glance", None::<Glance>);
        }
    }
}

struct Scan {
    watcher: Watcher,
    /// Achats et ventes de l'image précédente de chaque compte.
    trades: HashMap<WindowId, Vec<ChatTrade>>,
    /// Lignes du chat visibles, déjà relues de près.
    chat: HashMap<String, Option<ChatTrade>>,
    /// Fiche HDV de l'image précédente.
    market: Option<(WindowId, Seen)>,
    last_market: Option<u32>,
}

impl Scan {
    fn run(mut self) {
        loop {
            thread::sleep(Duration::from_millis(200));
            if !self.watcher.enabled() {
                thread::sleep(Duration::from_millis(500));
                continue;
            }
            let Some((id, name)) = self.watcher.account() else { continue };
            let start = Instant::now();
            let pending = attempt(|| self.look(id, &name)).unwrap_or(false);
            // Jamais plus d'un quart du temps d'un cœur du processeur, un peu plus quand un prix attend sa confirmation. Écouté,
            // le jeu donne lui-même les prix et les achats : l'écran ne fait que compléter, deux fois moins souvent.
            let (times, least) = if self.watcher.handle.state::<Net>().hears() { (7, 1500) } else { (3, 700) };
            let rest = if pending { start.elapsed().max(Duration::from_millis(150)) } else { (start.elapsed() * times).max(Duration::from_millis(least)) };
            thread::sleep(rest);
        }
    }

    /// Lit toute la fenêtre : fiche de l'HDV et chat. Vrai si une image de plus est nécessaire pour être sûr.
    fn look(&mut self, id: WindowId, account: &str) -> bool {
        let Some(shot) = self.watcher.capture(id, None) else { return false };
        // En dessous de 1200 pixels de haut, le texte du jeu est trop petit pour être lu tel quel.
        let scale = if shot.image.h < 1200 { 1.5 } else { 1.0 };
        let lines = self.watcher.reader.read(&shot.image, (0.0, 0.0, shot.image.w as f32, shot.image.h as f32), scale);
        self.watcher.handle.state::<Copying>().seen(id, sell::chosen_area(&lines));
        let market = self.market(id, account, &shot, &lines);
        self.list(account, &shot, &lines);
        self.chat(id, account, &shot, &lines) || market
    }

    /// Liste de l'HDV : le prix moyen de chaque ligne visible.
    fn list(&self, account: &str, shot: &reader::Shot, lines: &[Line]) {
        let Some(area) = list_area(lines) else { return };
        let [first, second] = [1.8, 2.5].map(|scale| self.watcher.read(shot, area, scale));
        let mut sure = agree(&first, &second);
        sure.retain(|s| s.kind == Kind::List && s.average.is_some());
        if !sure.is_empty() {
            self.watcher.keep(account, &sure);
        }
    }

    fn market(&mut self, id: WindowId, account: &str, shot: &reader::Shot, lines: &[Line]) -> bool {
        let read = market_area(lines).and_then(|area| {
            let [first, second] = [2.0, 2.7].map(|scale| self.watcher.read(shot, area, scale));
            agree(&first, &second).into_iter().find(|s| s.kind == Kind::Market)
        });
        let Some(seen) = read else {
            self.market = None;
            return false;
        };
        // Deux images de suite : en changeant d'objet, le nom peut s'afficher avant ses offres.
        let before = self.market.replace((id, seen.clone())).filter(|(window, s)| *window == id && s.item == seen.item);
        let Some((_, before)) = before else { return true };
        if let Some(sure) = agree(std::slice::from_ref(&seen), std::slice::from_ref(&before)).first() {
            // Les prix reçus par le réseau sont exacts : ils ne sont pas relus à l'écran.
            let net = self.watcher.handle.state::<Net>();
            if !net.knows(sure.item) {
                // Sans aucune offre, le jeu n'envoie rien que l'écoute puisse reconnaître.
                if sure.offers.values().any(Option::is_some) && net.missed(sure.item) {
                    self.watcher.handle.state::<crate::purse::Purses>().lock().pause();
                    let _ = self.watcher.handle.emit("workshop", ());
                }
                let owned = sure.owned.filter(|_| !net.has_stock());
                self.watcher.keep(account, &[Seen { owned, ..sure.clone() }]);
            }
            round::looked(&self.watcher.handle, account, sure.item);
            if self.last_market.replace(sure.item) != Some(sure.item) {
                let _ = self.watcher.handle.emit("seen", sure.item);
            }
        }
        before.offers != seen.offers
    }

    fn chat(&mut self, id: WindowId, account: &str, shot: &reader::Shot, lines: &[Line]) -> bool {
        let mut chat = HashMap::new();
        let mut now_seen = Vec::new();
        for (text, area) in chat_areas(lines) {
            let known = self.chat.get(&text).or_else(|| chat.get(&text)).cloned();
            let trade = known.unwrap_or_else(|| {
                let [first, second] = [2.5, 3.2].map(|scale| {
                    let near = sentence(&self.watcher.reader.read(&shot.image, area, scale));
                    read_chat(&near, &self.watcher.catalog)
                });
                first.filter(|f| second.as_ref() == Some(f))
            });
            now_seen.extend(trade.clone());
            chat.insert(text, trade);
        }
        self.chat = chat;
        let before = self.trades.insert(id, now_seen.clone()).unwrap_or_default();
        let mut sure = confirmed(&before, &now_seen);
        let pending = sure.len() < now_seen.len();
        if self.watcher.handle.state::<Net>().follows_purchases(account) {
            sure.retain(|t| !t.bought);
        }
        if !sure.is_empty() {
            let tax = self.watcher.handle.state::<Shop>().lock().prefs().tax;
            let now = now();
            let local = reader::local_seconds(now);
            let book = self.watcher.handle.state::<Book>();
            let (noted, bought) = {
                let mut book = book.lock();
                let before = book.all().len();
                (book.follow_chat(&sure, account, tax, now, local), just_bought(&book.all()[before..], &sure, local))
            };
            if let Err(e) = round::bought(&self.watcher.handle, account, &bought) {
                self.watcher.app.warn(e);
            }
            match noted {
                Ok(0) => {}
                Ok(n) => {
                    self.watcher.handle.state::<Watch>().lock().trades += n;
                    let _ = self.watcher.handle.emit("workshop", ());
                }
                Err(e) => self.watcher.app.warn(e),
            }
        }
        pending
    }
}
