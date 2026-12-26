//! Onglet Vente de l'HDV : à chaque objet affiché, le bon prix est déjà dans le presse-papiers. Rien n'est cliqué ni tapé.
//!
//! L'écran dit quel objet est choisi et dans quelle quantité : sans cette certitude, rien n'est copié. Coller le prix d'un seul
//! objet sur un lot de 100 coûterait trop cher. Les offres viennent du jeu par l'écoute réseau, sinon du tableau affiché.

use crate::crush::{Mill, Stands};
use crate::net::Net;
use crate::screen::OVERLAY;
use crate::share::Sharing;
use crate::trades::Book;
use modulofus_core::accounts::WindowId;
use modulofus_core::attempts::{Attempts, Cause, Glimpse, Path, Stop};
use modulofus_core::catalog::{Catalog, ItemId};
use modulofus_core::demand::{Demand, Demands};
use modulofus_core::fair::{self, Board, Fair};
use modulofus_core::figures::Figures;
use modulofus_core::mishap::{attempt, forever};
use modulofus_core::paste::{Follow, Step, Tables, GIVE_UP};
use modulofus_core::round::Price;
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
/// Après un clic, l'écran se redessine.
/// Le jeu peut envoyer les offres juste avant que le clic ne soit vu.
const JUST_BEFORE: Duration = Duration::from_millis(300);
const SETTLE: Duration = Duration::from_millis(80);
/// Entre deux regards : tant qu'un prix est attendu, puis pour surveiller.
const SOON: Duration = Duration::from_millis(80);
const LOOK: Duration = Duration::from_millis(250);
/// Passé ce délai, les offres ne viendront plus du réseau : le tableau affiché les remplace.
const LATE: Duration = Duration::from_millis(600);
/// Un nom qui ne se lit toujours pas après ce délai est annoncé.
const STRANGE: Duration = Duration::from_millis(1200);
/// Une image qui bouge encore après ce délai est animée : elle est lue quand même.
const MOVING: Duration = Duration::from_millis(1200);
/// Chercher l'onglet dans toute la fenêtre prend du temps : de moins en moins souvent quand il n'y est pas.
const SEARCH: Duration = Duration::from_millis(500);
/// Temps pendant lequel l'onglet est cherché après des offres, ou après un clic quand le jeu n'est pas écouté.
const WANTED: Duration = Duration::from_secs(5);
const WANTED_CLICK: Duration = Duration::from_secs(3);
/// Le prix moyen donné par le jeu ne sert plus à vérifier l'écran.
const USUAL: i64 = 2 * 24 * 3600;
/// Il ne sert plus non plus à juger un prix, ni à en estimer un.
const FRESH: i64 = 7 * 24 * 3600;
const HINT: Duration = Duration::from_secs(4);
/// Au-delà, le marché a pu changer.
const LONGEST: Duration = Duration::from_secs(180);
/// La liste du jeu dit tout de ses ventes, mais peut annoncer la dernière après les offres.
const JUST: Duration = Duration::from_secs(15);
/// Un prix donné il y a moins longtemps est sans doute celui d'un lot du joueur.
const OWN: Duration = Duration::from_secs(10 * 60);
const SHOWN: Duration = Duration::from_millis(1800);
const KEPT: usize = 12;

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Copied {
    name: String,
    item: ItemId,
    /// Ses jets valent peut-être plus que le moins cher.
    equipment: bool,
    lot: Option<u32>,
    /// Moins cher de cette taille de lot.
    lowest: Option<u64>,
    /// L'objet n'est pas reconnu : `name` est ce qui a été lu.
    unknown: bool,
    /// `None` : la quantité n'est pas certaine.
    advice: Option<Advice>,
    /// Le même lot est déjà en vente : ce qu'un changement de prix coûterait.
    standing: Option<Standing>,
    /// Comment part ce lot d'habitude.
    demand: Option<Demand>,
    /// Prix des jets égaux aux siens, s'il est nettement au-dessus du prix copié.
    fair: Option<Fair>,
    at: i64,
}

#[derive(Default)]
pub struct Copying {
    /// Dernières offres reçues par chaque personnage.
    heard: Mutex<HashMap<String, (ItemId, Instant)>>,
    /// Place de l'onglet Vente, vue par la lecture automatique.
    hint: Mutex<Option<(WindowId, Area, Instant)>>,
    recent: Mutex<VecDeque<Copied>>,
    /// Numéro du dernier prix annoncé près de la souris.
    told: AtomicUsize,
    /// L'annonce est à l'écran.
    telling: AtomicBool,
    /// Ce qui s'est passé à chaque clic, pour le diagnostic.
    attempts: Mutex<Attempts>,
    /// Ce que le prix fait du presse-papiers. Gardé pendant chaque écriture : le prix et le nom d'une tournée ne s'effacent pas
    /// l'un l'autre.
    pub price: Mutex<Price>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Copying {
    /// Des offres viennent d'arriver pour ce personnage : il a choisi un objet, ou en a mis un en vente.
    pub fn offers(&self, account: &str, item: ItemId) {
        lock(&self.heard).insert(account.into(), (item, Instant::now()));
    }
    pub fn seen(&self, id: WindowId, area: Option<Area>) {
        *lock(&self.hint) = area.map(|a| (id, a, Instant::now()));
    }
    /// Résumé des derniers essais, puis leur détail.
    pub fn report(&self) -> (String, String) {
        let attempts = lock(&self.attempts);
        (attempts.summary(), attempts.lines())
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
pub async fn copy_journal(handle: AppHandle, copying: State<'_, Copying>) -> Result<String, String> {
    let (summary, lines) = copying.report();
    Ok(format!("ModuloFus {}\n{summary}\n{lines}", handle.package_info().version))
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
            handle, app, reader, catalog: Catalog::shared(), account: String::new(), follow: Follow::default(), view: None, blind: 0, corner: (0, 0),
            held: None, wipe: None, quiet: false, heard: now, pressed: false, next: now, searched: None, place: None, arrived: false, wanted: None, empty: 0, tables: Tables::default(), table: None, still: false, steady: false, typed: false, based: None, figures: Figures::default(), stirred: now, names: HashMap::new(), stranger: None, named: false, field: None, given: Vec::new(),
        };
        forever(|| {
            let wait = attempt(|| desk.turn()).unwrap_or_else(|| {
                // Le prix de l'objet d'avant ne doit pas rester à coller.
                attempt(|| desk.leave());
                Duration::from_secs(1)
            });
            let shown = desk.view.as_ref().and_then(|v| v.seen).map(|c| c.item);
            lock(&desk.handle.state::<Copying>().price).shown = shown;
            thread::sleep(wait);
        });
    });
}

/// Dernière lecture. Toutes les places sont comptées depuis le coin de la fenêtre du jeu.
struct View {
    window: WindowId,
    /// Partie lue.
    area: Area,
    /// Le panneau seul : photographier toute la fenêtre plusieurs fois par seconde coûterait quatre fois plus.
    image: Image,
    /// Place de l'image dans la fenêtre.
    at: (f32, f32),
    seen: Option<Chosen>,
}

fn back(at: (f32, f32)) -> (f32, f32) {
    (-at.0, -at.1)
}

struct Desk {
    handle: AppHandle,
    app: Arc<App>,
    reader: reader::Reader,
    catalog: Arc<Catalog>,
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
    /// Le presse-papiers était occupé : le prix reste à retirer, depuis ce moment.
    wipe: Option<Instant>,
    /// Le prochain prix ne fait que remplacer le même, trop vieux : inutile de l'annoncer.
    quiet: bool,
    /// Dernières offres déjà prises en compte.
    heard: Instant,
    pressed: bool,
    next: Instant,
    searched: Option<Instant>,
    /// Dernière place de l'onglet et de son champ du prix, et taille de la fenêtre : il s'y rouvre presque toujours.
    place: Option<(Area, Area, (i32, i32))>,
    /// Ce personnage vient de passer devant.
    arrived: bool,
    /// L'onglet est cherché jusque-là.
    wanted: Option<Instant>,
    /// Recherches de suite sans le trouver.
    empty: u32,
    tables: Tables,
    /// Place du tableau « Actuellement en vente », et ce qu'il dit. Relu quand son image change.
    table: Option<(Area, Option<Shown>)>,
    /// Son image n'a pas bougé depuis le regard précédent, sauf peut-être dans le champ du prix, où le curseur clignote.
    still: bool,
    /// Le champ du prix n'a pas bougé non plus.
    steady: bool,
    /// Le champ a bougé depuis que le tableau a été lu : le prix de la vente choisie est à relire, pas les offres.
    typed: bool,
    /// Tableau dont vient le prix donné, et pour quel lot.
    based: Option<(Shown, u32)>,
    /// Dessins des chiffres du jeu, appris des nombres bien lus. Gardés d'un personnage à l'autre.
    figures: Figures,
    /// Dernier clic, ou dernières offres.
    stirred: Instant,
    /// Noms rattrapés grâce au jeu : ils se liront pareil la prochaine fois.
    names: HashMap<String, ItemId>,
    /// Nom affiché que rien ne reconnaît.
    stranger: Option<String>,
    /// Il a déjà été annoncé.
    named: bool,
    /// Champ du prix, dans la fenêtre du jeu.
    field: Option<Area>,
    /// Prix déjà donnés à ce personnage. Le deuxième lot de 10 ne doit pas passer sous le premier, même si rien n'annonce encore sa mise en vente.
    given: Vec<(String, Key, Instant)>,
}

impl Desk {
    fn log(&self, note: impl FnOnce(&mut Attempts)) {
        note(&mut lock(&self.handle.state::<Copying>().attempts));
    }

    /// Un pas. Rend l'attente avant le suivant.
    fn turn(&mut self) -> Duration {
        let s = self.app.settings();
        if !s.copy_price || !s.panels[&ModuleId::Sell].enabled {
            self.leave();
            return Duration::from_millis(500);
        }
        if self.wipe.is_some() {
            self.clear();
        }
        if self.held.as_ref().is_some_and(|(_, at)| at.elapsed() > LONGEST) {
            self.clear();
            self.follow.renew(Instant::now());
            self.quiet = true;
        }
        let Some((id, account)) = self.app.front_account().filter(|(_, name)| !name.is_empty()) else {
            self.log(|a| a.away(Instant::now()));
            // Le joueur est ailleurs que dans le jeu : le prix l'attend.
            return Duration::from_millis(100);
        };
        if account != self.account {
            self.leave();
            self.account = account;
            self.arrived = true;
        }
        let now = Instant::now();
        let handle = self.handle.clone();
        let copying = handle.state::<Copying>();
        let offers = lock(&copying.heard).get(&self.account).copied().filter(|(_, at)| *at > self.heard);
        let clicked = self.clicked(id);
        if let Some((item, at)) = offers {
            self.heard = at;
            self.log(|a| a.begin(Cause::Offers, at));
            if self.follow.offers(item, now) {
                self.clear();
            }
            (self.stirred, self.named) = (now, false);
            (self.wanted, self.empty, self.quiet, self.next) = (Some(now + WANTED), 0, false, now + SETTLE);
        }
        if clicked {
            self.clear();
            self.log(|a| a.begin(Cause::Click, now));
            self.follow.click(now);
            (self.quiet, self.next) = (false, now + SETTLE);
            (self.stirred, self.named) = (now, false);
            // Écouté, le jeu annonce lui-même les offres. Sinon, seul un clic peut avoir ouvert l'onglet.
            if !handle.state::<Net>().hears() {
                self.wanted = self.wanted.max(Some(now + WANTED_CLICK));
            }
        }
        if self.view.is_none() {
            let hint = lock(&copying.hint).filter(|(window, _, at)| *window == id && at.elapsed() < HINT).map(|(_, area, _)| area);
            self.wanted = self.wanted.filter(|until| *until > now);
            let due = now >= self.next && self.searched.is_none_or(|at| at.elapsed() > SEARCH * (1 + self.empty.min(3)));
            let area = match hint {
                Some(area) => Some(area),
                // Son onglet Vente est peut-être déjà ouvert, au même endroit que celui d'avant.
                None if std::mem::take(&mut self.arrived) => self.again(id),
                None if self.wanted.is_some() && due => {
                    let found = self.again(id).or_else(|| self.search(id));
                    self.searched = Some(Instant::now());
                    if found.is_none() {
                        self.log(|a| a.reach(Stop::NoTab));
                    }
                    self.empty = if found.is_some() { 0 } else { self.empty + 1 };
                    found
                }
                None => None,
            };
            let Some(area) = area else {
                if self.wanted.is_none() {
                    self.log(|a| a.lost(now));
                }
                return TICK;
            };
            (self.wanted, self.empty) = (None, 0);
            self.view = Some(View { window: id, area, image: Image::default(), at: (0.0, 0.0), seen: None });
        }
        if now >= self.next {
            self.regard(id);
            // Un onglet illisible est regardé de moins en moins souvent.
            let wait = if self.follow.busy(now) { SOON } else { LOOK * (1 + self.blind.min(3) as u32) };
            self.next = Instant::now() + wait;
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

    fn regard(&mut self, id: WindowId) {
        let sight = self.read(id);
        let now = Instant::now();
        self.log(|a| a.sight(sight.as_ref()));
        if sight.is_some() {
            self.stranger = None;
        } else if !self.named && now.duration_since(self.stirred) > STRANGE {
            // Mieux vaut le dire que se taire.
            if let Some(name) = self.stranger.take() {
                self.named = true;
                self.tell(&Copied { name, item: 0, equipment: false, unknown: true, lot: None, lowest: None, advice: None, standing: None, demand: None, fair: None, at: crate::workshop::now() });
            }
        }
        match self.follow.see(sight, now) {
            Step::Wait => self.check(id, now),
            Step::Look | Step::Drop => {
                self.clear();
                if let Some(seen) = sight {
                    self.log(|a| a.begin(Cause::Screen, now));
                    self.tables.enter(seen.item);
                }
            }
            Step::End => {
                self.clear();
                self.log(|a| a.close(now));
                (self.view, self.blind) = (None, 0);
            }
            Step::Unsure(item) => {
                self.clear();
                self.give(item, None, &Sheet::default(), None, &[]);
            }
            Step::Give { item, lot, since } => self.price(id, item, lot, since, now),
        }
    }

    /// Le prix donné venait du tableau affiché : si le tableau change, il ne vaut plus.
    fn check(&mut self, id: WindowId, now: Instant) {
        if !self.follow.done() || self.based.is_none() {
            return;
        }
        let Some(shown) = self.table(id, false, false) else { return };
        if self.based.as_ref().is_some_and(|(based, lot)| !based.holds(&shown, *lot)) {
            self.clear();
            self.based = None;
            self.log(|a| a.begin(Cause::Screen, now));
            self.follow.renew(now);
        }
    }

    /// Cherche les offres de cet objet et donne son prix. Sinon, le prochain regard réessaie.
    fn price(&mut self, id: WindowId, item: ItemId, lot: u32, since: Instant, now: Instant) {
        let handle = self.handle.clone();
        let net = handle.state::<Net>();
        // Seulement s'il sert : une fenêtre peut être en train de se servir de l'atelier.
        let shop = handle.state::<crate::workshop::Shop>();
        let usual = |most: i64| shop.lock().average(item).filter(|a| crate::workshop::now() - a.at < most).map(|a| a.price);
        let (sheet, shown, seen) = match net.sheet_now(&self.account, item, since) {
            Some(sheet) => (sheet, None, None),
            None => {
                let age = now.duration_since(since);
                self.log(|a| a.reach(if net.hears() && age < LATE { Stop::NoOffers } else { Stop::Table }));
                // Les offres sont en route.
                if net.hears() && age < LATE / 2 {
                    return;
                }
                let Some(shown) = self.table(id, true, age > MOVING) else { return };
                self.tables.see(item, &shown);
                self.log(|a| a.table((shown.offers.len(), shown.rows, self.figures.ready())));
                let sure = self.tables.sure(age, usual(USUAL));
                // Le temps de se remplir ou d'être mieux lu, puis on fait avec.
                let ready = Tables::answers(&shown, lot, age);
                if net.hears() && age < LATE || (!sure || !ready) && age < GIVE_UP {
                    return;
                }
                let seen = shown.clone();
                let shown = if sure { shown } else { Shown::default() };
                (Sheet { offers: shown.offers.iter().map(|o| (o.0, Some(o.1))).collect(), average: shown.average }, Some(shown), Some(seen))
            }
        };
        // Le prix moyen de la dernière liste du jeu dépanne s'il ne se lit pas.
        let sheet = Sheet { average: sheet.average.or_else(|| usual(FRESH)), ..sheet };
        let sales = |name: &str| net.known_sales(name).unwrap_or_else(|| self.handle.state::<Book>().lock().open_lots(name));
        let mut own = sales(&self.account);
        // Le prix de la vente choisie est écrit à l'écran : c'est la sienne, même si rien d'autre ne le dit.
        if let Some(price) = shown.as_ref().and_then(|s| s.price) {
            let key = Key { item, lot, price };
            if !own.iter().any(|m| m.key == key) {
                own.push(Mine { uid: 0, key, since: crate::workshop::now() });
            }
        }
        // Son prix sélectionné est écrit en bleu sur bleu : illisible. La liste de ses ventes, à droite, le dit aussi.
        let lowest = sheet.offers.get(&lot).copied().flatten();
        let unknown = shown.as_ref().is_some_and(|s| s.listed && s.price.is_none()) && lowest.is_some_and(|p| !own.iter().any(|m| m.key == Key { item, lot, price: p }));
        if let Some(price) = lowest.filter(|p| unknown && self.lists(id, item, lot, *p)) {
            own.push(Mine { uid: 0, key: Key { item, lot, price }, since: crate::workshop::now() });
        }
        if self.give(item, Some(lot), &sheet, shown.as_ref(), &own) {
            self.based = seen.map(|s| (s, lot));
            self.follow.given(Instant::now());
        }
    }

    /// Ce lot à ce prix est dans la liste de ses ventes, à droite de l'onglet.
    fn lists(&self, id: WindowId, item: ItemId, lot: u32, price: u64) -> bool {
        let Some((x, y, w, h)) = self.view.as_ref().filter(|v| v.window == id).map(|v| v.area) else { return false };
        let Some(shot) = reader::part(id, (x, y, 2.9 * w, 3.0 * h)).map(|s| s.image) else { return false };
        let lines = self.reader.read(&shot, (0.0, 0.0, shot.w as f32, shot.h as f32), 1.5);
        let rows = sell::read(&lines, &self.catalog).map(|t| t.rows).unwrap_or_default();
        rows.iter().any(|r| (r.item, r.price) == (item, price) && r.lot.is_none_or(|l| l == lot))
    }

    /// Le tableau affiché, sans les lignes dont un chiffre a pu échapper à la lecture. `None` tant que son image bouge, sauf si
    /// `force`. `field` : le champ du prix compte aussi.
    fn table(&mut self, id: WindowId, field: bool, force: bool) -> Option<Shown> {
        let view = self.view.as_ref().filter(|v| v.window == id)?;
        let still = self.still && (self.steady || !field);
        let (area, known) = self.table.as_mut().filter(|_| still || force)?;
        if known.is_none() || field && self.typed {
            let area = sell::moved(*area, back(view.at));
            *known = Some(sell::table(&view.image, &mut self.figures, |scale| self.reader.read(&view.image, area, scale)));
            self.typed = false;
        }
        known.clone()
    }

    /// L'onglet est-il encore où il était ? Bien plus rapide que de lire toute la fenêtre. Seulement quand le jeu vient d'annoncer
    /// des offres : sinon il est rarement ouvert.
    fn again(&self, id: WindowId) -> Option<Area> {
        let (area, field, size) = self.place.filter(|_| self.handle.state::<Net>().hears())?;
        let shot = reader::part(id, area).filter(|s| (s.window.2, s.window.3) == size)?;
        let lines = self.reader.read(&shot.image, (0.0, 0.0, shot.image.w as f32, shot.image.h as f32), 2.0);
        sell::still_there(&lines, sell::moved(field, back(shot.at()))).then_some(area)
    }

    /// Place de l'onglet Vente dans toute la fenêtre.
    fn search(&self, id: WindowId) -> Option<Area> {
        let shot = reader::capture(id, None)?.image;
        self.log(|a| a.look(Glimpse { window: (shot.w, shot.h), ..Glimpse::default() }));
        let scale = if shot.h < 1200 { 1.5 } else { 1.0 };
        sell::chosen_area(&self.reader.read(&shot, (0.0, 0.0, shot.w as f32, shot.h as f32), scale))
    }

    /// Objet et quantité affichés, lus pareil à deux échelles.
    fn read(&mut self, id: WindowId) -> Option<Chosen> {
        let mut area = self.view.as_ref()?.area;
        // Après deux échecs, l'HDV a pu bouger : il est cherché dans toute la fenêtre.
        if self.blind >= 2 && self.searched.is_none_or(|at| at.elapsed() > SEARCH * 4) {
            self.searched = Some(Instant::now());
            area = self.search(id).unwrap_or(area);
            if let Some(view) = &mut self.view {
                view.area = area;
            }
        }
        let Some(shot) = reader::part(id, sell::frame(area)) else {
            // Fenêtre réduite, ou devenue trop petite pour montrer cet endroit.
            self.blind += 1;
            return None;
        };
        let at = shot.at();
        self.corner = (shot.window.0, shot.window.1);
        let window = (shot.window.2 as usize, shot.window.3 as usize);
        let shot = shot.image;
        let View { image: before, at: was, seen, .. } = self.view.take()?;
        let here = |area: Area| sell::moved(area, back(at));
        // Une image qui bouge encore n'est pas lue : un tableau à moitié rempli mélangerait deux objets.
        let field = self.field.map_or((0.0, 0.0, 0.0, 0.0), here);
        self.still = was == at && self.table.as_ref().is_some_and(|(table, _)| shot.same_around(&before, here(*table), field));
        self.steady = self.still && shot.same(&before, field);
        self.typed |= !self.steady;
        if !self.still {
            if let Some((_, known)) = &mut self.table {
                *known = None;
            }
        }
        // Le curseur clignote dans le champ du prix : il ne compte pas.
        let (x, y, w, h) = here(area);
        let (top, bottom) = self.field.map(here).map_or((h, 0.0), |(_, fy, _, fh)| ((fy - y).min(h).max(0.0), (y + h - fy - fh).min(h).max(0.0)));
        let same = was == at && shot.same(&before, (x, y, w, top)) && shot.same(&before, (x, y + h - bottom, w, bottom));
        if seen.is_some() && same {
            self.view = Some(View { window: id, area, image: shot, at, seen });
            return seen;
        }
        // Un nombre dont la fin n'est pas lue laisse de l'encre à sa droite : la quantité n'est alors pas certaine.
        let (mut field, mut table, mut sure, mut drawn) = (None, None, false, None);
        let asked = lock(&self.handle.state::<Copying>().heard).get(&self.account).filter(|(_, at)| *at + JUST_BEFORE > self.stirred).map(|(item, _)| *item);
        let mut reads: Vec<Chosen> = Vec::new();
        // Un nom très court échappe souvent à une lecture sur deux.
        let mut exact = None;
        let mut glimpse = Glimpse { window, ..Glimpse::default() };
        for scale in [2.0, 2.7, 3.4, 1.5] {
            let lines = self.reader.read(&shot, here(area), scale);
            field = field.or_else(|| sell::price_field(&lines));
            table = table.or_else(|| sell::shown_area(&lines));
            let cut = sell::after_quantity(&lines).is_none_or(|right| sell::ink(&shot, right) > sell::TRACE);
            let name = sell::chosen_name(&lines);
            glimpse.letter = glimpse.letter.or_else(|| sell::letter(&lines));
            let known = name.as_ref().and_then(|n| self.names.get(n).copied());
            // Certains objets, surtout d'apparat, manquent au catalogue : le jeu donne quand même leur numéro et leurs offres.
            let foreign = asked.or(known).filter(|id| self.catalog.item(*id).is_none());
            let found = sell::chosen_near(&lines, &self.catalog, asked.or(known));
            let found = found.or_else(|| name.as_ref().and(foreign).map(|item| Chosen { item, lot: sell::lot_read(&lines) }));
            let Some(c) = found else {
                if !glimpse.known {
                    glimpse.name = name.clone().unwrap_or(glimpse.name);
                }
                self.stranger = name.or(self.stranger.take());
                continue;
            };
            if let Some(name) = name.filter(|_| asked == Some(c.item) && self.names.len() < 5000) {
                self.names.insert(name, c.item);
            }
            drawn = sell::drawn_lot(&shot, &lines);
            glimpse = Glimpse { name: self.catalog.item(c.item).map(|i| i.name.clone()).unwrap_or_default(), known: true, lot: c.lot, cut: c.lot.is_some() && cut, drawn, ..glimpse };
            let read = Chosen { lot: sell::sure_lot(c.lot.filter(|_| !cut), drawn), ..c };
            // Deux lectures doivent dire pareil. Une seule suffit pour l'objet dont le jeu vient d'envoyer les offres.
            if let Some(same) = reads.iter().find(|r| r.item == read.item) {
                let lot = if same.lot == read.lot { read.lot } else { None };
                reads = vec![Chosen { lot, ..read }];
                sure = true;
                break;
            }
            if exact.is_none() && sell::exactly(&lines, &self.catalog, read.item) {
                exact = Some(read.item);
            }
            reads.push(read);
        }
        self.log(|a| a.look(glimpse));
        self.field = field.map(|f| sell::moved(f, at)).or(self.field);
        // La lecture le place à un point près : il ne bouge que si l'onglet a bougé.
        if let Some(table) = table.map(|t| sell::moved(t, at)).filter(|t| self.table.as_ref().is_none_or(|(old, _)| (old.0 - t.0).abs() + (old.1 - t.1).abs() > 8.0)) {
            self.table = Some((table, None));
        }
        let gear = |item| self.catalog.item(item).is_some_and(|i| i.equipment);
        let seen = reads.into_iter().find(|r| sure || asked == Some(r.item) || exact == Some(r.item)).map(|r| Chosen {
            // Un équipement se vend à la pièce, sauf si l'écran dit clairement autre chose.
            lot: r.lot.filter(|l| sure || drawn == Some(*l)).or(gear(r.item).then_some(1)),
            ..r
        });
        self.blind = if seen.is_some() { 0 } else { self.blind + 1 };
        if let Some(field) = self.field.filter(|_| seen.is_some()) {
            self.place = Some((area, field, (window.0 as i32, window.1 as i32)));
        }
        self.view = Some(View { window: id, area, image: shot, at, seen });
        seen
    }

    fn leave(&mut self) {
        self.clear();
        self.log(|a| a.away(Instant::now()));
        (self.follow, self.view, self.tables, self.table, self.based) = (Follow::default(), None, Tables::default(), None, None);
        (self.field, self.searched, self.wanted, self.empty) = (None, None, None, 0);
    }

    /// Retire le prix du presse-papiers, sauf si le joueur a copié autre chose depuis.
    fn clear(&mut self) {
        let Some((text, _)) = &self.held else { return self.wipe = None };
        let copying = self.handle.state::<Copying>();
        let mut price = lock(&copying.price);
        let gone = match clipboard::read() {
            Some(now) if now == *text => clipboard::copy("").is_ok(),
            Some(_) => true,
            None => false,
        };
        // Occupé, ou autre chose que du texte : encore quelques essais.
        let since = *self.wipe.get_or_insert_with(Instant::now);
        if gone || since.elapsed() > Duration::from_secs(2) {
            (self.held, self.wipe) = (None, None);
            price.held = None;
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

    /// Ce que valent les jets de l'équipement affiché, d'après les annonces que le jeu vient d'envoyer. `lowest` : la moins chère
    /// de celles qui ont donné le prix copié.
    fn fair(&self, item: ItemId, lot: Option<u32>, lowest: Option<u64>, own: &[Mine]) -> Option<Fair> {
        let lowest = lowest.filter(|_| lot == Some(1) && self.catalog.item(item).is_some_and(|i| i.equipment))?;
        let net = self.handle.state::<Net>();
        let held = net.holds(&self.account, item)?;
        net.known_sales(&self.account)?;
        let now = crate::workshop::now();
        let world = self.handle.state::<Sharing>().home(&self.account);
        // Le même prix sur un autre serveur est celui d'un inconnu.
        let near = self.handle.state::<Sharing>().near(world);
        let others = self.handle.state::<Book>().lock().open_by();
        let others = others.into_iter().filter(|(name, m)| *name != self.account && m.key.item == item && near(name)).map(|(_, m)| m.key.price);
        let average = {
            let shop = self.handle.state::<crate::workshop::Shop>();
            let shop = shop.lock();
            if shop.market() != world {
                return None;
            }
            fair::usual(&shop, item, now)
        };
        let sales: Vec<u64> = own.iter().filter(|m| m.key.item == item).map(|m| m.key.price).collect();
        let mill = self.handle.state::<Mill>();
        let mill = mill.lock();
        let stands = self.handle.state::<Stands>();
        let stands = stands.lock();
        let (stalls, at) = stands.stalls(world, item, fair::LIVE, now)?;
        // D'autres annonces que celles du prix copié.
        if stalls.iter().map(|s| s.price).min() != Some(lowest) {
            return None;
        }
        let board = Board::new(&mill, item, stalls, sales.iter().copied().chain(others), average, at);
        fair::shown(&mill, item, &self.account, held, &sales, stalls, &board)
    }

    /// Copie le prix, ou dit pourquoi il ne l'est pas. `lot` absent : la quantité n'est pas certaine. Faux : à refaire.
    fn give(&mut self, item: ItemId, lot: Option<u32>, sheet: &Sheet, shown: Option<&Shown>, own: &[Mine]) -> bool {
        let floor = self.app.settings().price_floor;
        let lowest = lot.and_then(|l| sheet.offers.get(&l).copied().flatten());
        let mine: Vec<Key> = own.iter().map(|m| m.key).collect();
        let family = self.family();
        self.given.retain(|(.., at)| at.elapsed() < OWN);
        let last = if self.handle.state::<Net>().known_sales(&self.account).is_some() { JUST } else { OWN };
        let guesses = self.given.iter().filter(|(name, _, at)| *name == self.account && at.elapsed() < last);
        let keys: Vec<Key> = mine.iter().chain(&family).copied().chain(guesses.map(|(_, key, _)| *key)).collect();
        let advice = lot.map(|lot| match shown {
            // Absente du tableau lu : pas en vente, ou pas lue. Rien ne permet de trancher.
            Some(s) if lowest.is_none() && !s.lacks(lot) => Advice::Unread,
            _ => sell::advise(item, lot, sheet, &keys, floor),
        });
        let advice = if fair::COPIED { advice.map(|a| fair::chosen(a, self.fair(item, lot, lowest, own).as_ref())) } else { advice };
        // Le moins cher est à un autre de ses personnages : pas de taxe à payer pour se dépasser soi-même.
        let cheapest = lot.zip(lowest).map(|(lot, price)| Key { item, lot, price });
        let relative = cheapest.is_some_and(|k| family.contains(&k) && !mine.contains(&k));
        if let Some(price) = advice.and_then(|a| a.price()) {
            // La fenêtre a pu changer pendant la lecture.
            if self.app.front_account().is_none_or(|(_, name)| name != self.account) {
                self.log(|a| a.reach(Stop::Window));
                return false;
            }
            let text = price.to_string();
            let copying = self.handle.state::<Copying>();
            let mut shared = lock(&copying.price);
            if let Err(e) = clipboard::copy(&text) {
                self.app.warn(e);
                self.log(|a| a.reach(Stop::Clipboard));
                return false;
            }
            (shared.held, shared.given) = (Some(item), shared.given + 1);
            drop(shared);
            (self.held, self.wipe) = (Some((text, Instant::now())), None);
            if let Some(lot) = lot {
                self.given.push((self.account.clone(), Key { item, lot, price }, Instant::now()));
            }
        } else {
            self.clear();
        }
        let path = lot.map(|_| if shown.is_some() { Path::Table } else { Path::Net });
        self.log(|a| a.end(Stop::of(advice.as_ref()), path, Instant::now()));
        // Après la copie, qui n'attend ni ces calculs, ni une fenêtre qui se sert de l'atelier.
        let now = crate::workshop::now();
        let (tax, market) = {
            let shop = self.handle.state::<crate::workshop::Shop>();
            let shop = shop.lock();
            (shop.prefs().tax, shop.market())
        };
        let copies = lowest.is_some() && advice.is_some_and(|a| a.price().is_some()) && !relative;
        let standing = lot.zip(lowest).filter(|_| copies).and_then(|(lot, lowest)| sell::standing(item, lot, lowest, own, tax, now));
        let trades = self.handle.state::<Book>().here(market, &self.handle.state::<Sharing>());
        let demand = lot.and_then(|lot| Demands::read(&trades, now).near(item, u64::from(lot)));
        let price = advice.and_then(|a| a.price());
        let fair = price.and_then(|price| self.fair(item, lot, lowest, own).filter(|f| f.above(price)));
        let learnt = || self.names.iter().find(|(_, id)| **id == item).map_or_else(|| "Objet".into(), |(name, _)| name.clone());
        let name = self.catalog.item(item).map_or_else(learnt, |i| i.name.clone());
        let equipment = self.catalog.item(item).is_some_and(|i| i.equipment);
        let copied = Copied { name, item, equipment, unknown: false, lot, lowest, advice, standing, demand, fair, at: now };
        if !std::mem::take(&mut self.quiet) {
            self.tell(&copied);
        }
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

    fn tell(&self, copied: &Copied) {
        tell(&self.handle, copied);
    }
}

/// Montre une annonce un instant près de la souris.
pub fn tell<T: serde::Serialize + Clone + Send + 'static>(handle: &AppHandle, what: &T) {
    let Some(overlay) = handle.get_webview_window(OVERLAY).and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize) else { return };
    let Some((x, y)) = reader::cursor() else { return };
    crate::screen::ready(handle);
    let what = what.clone();
    let copying = handle.state::<Copying>();
    copying.telling.store(true, Ordering::Relaxed);
    let turn = copying.told.fetch_add(1, Ordering::Relaxed) + 1;
    let handle = handle.clone();
    thread::spawn(move || {
        let _ = handle.emit_to(OVERLAY, "copied", Some(&what));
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
