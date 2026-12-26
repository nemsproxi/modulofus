//! L'onglet Vente dessiné comme dans le jeu, puis lu comme le fait l'appli : combien d'objets et de quantités sont reconnus.
//! Le résultat s'écrit dans le journal de fabrication, même quand tout va bien : chercher « [vente] ».
#![cfg(windows)]

mod common;

use common::*;
use modulofus_core::catalog::{Catalog, Item};
use modulofus_core::figures::Figures;
use modulofus_core::screen::{Image, Line, Word};
use modulofus_core::sell::{self, Area, Chosen, Shown};
use modulofus_win::game;
use modulofus_win::reader::{self, Reader};
use std::io::Write;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Un nom par ligne de l'onglet, puis deux, puis trois ou plus. Accents, apostrophes, chiffres, noms voisins.
const NAMES: [&str; 40] = [
    "Fer", "Orge", "Blé", "Gelano", "Krépite", "Ferrite", "Arc Hade", "Bague Houx", "Rune So", "Rune Pata So", "Anneau Tique", "Épée d'Alle", "Caleçon Brun", "Bave de Mol Usk",
    "Bon 1000 Kek", "Bon 2000 Kek", "Bras du YeCh'Ti", "Lotion l'Aérol", "Sève d'Ébène", "Pain d'Épices", "Bois de Frêne", "Lance à un 110",
    "Laine de Bouftou", "Cheveux de Tal Kasha", "Trèfle à 5 feuilles", "Fermeture éclair", "Corne de Rhinoféroce", "Anneau Ouroboulos", "Chouchou de Doublure", "Dentier du Chafer d'Élite",
    "Masque de Koutoulou", "Potion d'attitude Vaporeux", "Soupe Populaire d'Astrub", "Fragment de carte d'Aigripoil 1/5", "Graine de l'Abrakleur sombre", "Amulette de l'Œil Attentif",
    "Âme capturée : Farlon l'Enfant", "Petite Fée d'Artifice Rouge Tournoyante", "Grande Fée d'Artifice Rouge Tournoyante", "Pantoufles Crochues du Chef Crocodaille",
];
/// Seul nom du jeu porté par deux objets de niveaux différents.
const TWINS: (&str, [u16; 2]) = ("Dragodinde à plumes", [1, 60]);
const LOTS: [u32; 4] = [1, 10, 100, 1000];
/// Fenêtre, et grandeur de ce qu'elle montre par rapport à l'écran relevé.
const WINDOWS: [(i32, i32, f32); 3] = [(1280, 720, 0.85), (1600, 900, 1.0), (1920, 1080, 1.15)];
const INTERFACES: [f32; 2] = [0.9, 1.05];
/// Sur les vrais écrans relevés, tout est lu. En dessous de cette part, ce n'est plus une police un peu différente : la lecture
/// est cassée. Première mesure sur un vrai Windows : 98 %.
const FLOOR: usize = 90;
/// Par réglage : le tout tient en un peu plus d'une minute, même sur une machine lente.
const BUDGET: Duration = Duration::from_secs(12);

/// Écrit même si le test réussit : seuls `print!` et `eprint!` sont retenus par cargo.
macro_rules! say {
    ($($t:tt)*) => {{
        let _ = writeln!(std::io::stderr(), "[vente] {}", format!($($t)*));
    }};
}

struct Case<'a> {
    item: &'a Item,
    lot: u32,
    offers: Vec<(u32, u64)>,
    average: u64,
}

fn cases(catalog: &Catalog) -> Vec<Case<'_>> {
    let twin = |level| catalog.items().find(|i| i.name.eq_ignore_ascii_case(TWINS.0) && i.level == level).expect("les deux dragodindes");
    let items = NAMES.iter().map(|n| catalog.named(n).unwrap_or_else(|| panic!("{n} n'est plus dans le catalogue"))).chain(TWINS.1.map(twin));
    items.enumerate().map(|(i, item)| {
        // Des prix de toutes les longueurs, toujours pareils d'une fois à l'autre.
        let average = if item.equipment { [27_534, 527_534, 1_964_939][i % 3] } else { [7, 48, 386, 1_139, 7_655][i % 5] } + i as u64;
        // Un équipement se vend à la pièce ; une taille de lot manque souvent.
        let sizes = LOTS.into_iter().enumerate().filter(|(n, _)| if item.equipment { *n == 0 } else { (i + n) % 6 != 0 });
        let offers = sizes.map(|(n, lot)| (lot, average * u64::from(lot) * (103 - n as u64) / 100 + 1)).collect();
        Case { item, lot: if item.equipment { 1 } else { LOTS[i % 4] }, offers, average }
    }).collect()
}

const LIGHT: u32 = 0xE8_E8_E8;
const SOFT: u32 = 0xB4_B4_B4;
const GRAY: u32 = 0xA5_A5_A5;
const FIELD: u32 = 0x57_57_57;
const PANEL: u32 = 0x2A_2C_2E;

/// Dessine aux places relevées dans `crates/core/tests/ecrans/hdv-tableau.json`, agrandies.
struct Pen {
    dc: HDC,
    left: f32,
    top: f32,
    scale: f32,
    /// Ce qu'une lecture parfaite rendrait.
    words: Vec<Line>,
}

impl Pen {
    fn place(&self, x: f32, y: f32) -> (i32, i32) {
        ((self.left + x * self.scale).round() as i32, (self.top + y * self.scale).round() as i32)
    }
    fn fill(&self, x: f32, y: f32, w: f32, h: f32, color: u32) {
        let ((left, top), (right, bottom)) = (self.place(x, y), self.place(x + w, y + h));
        unsafe {
            let brush = CreateSolidBrush(COLORREF(color));
            FillRect(self.dc, &RECT { left, top, right, bottom }, brush);
            let _ = DeleteObject(brush.into());
        }
    }
    /// `y` et `tall` : haut et hauteur des capitales. Rend la largeur, sans agrandissement.
    fn text(&mut self, text: &str, x: f32, y: f32, tall: f32, color: u32, visible: bool) -> f32 {
        // Verdana a les mêmes proportions que la police du jeu : ses capitales font 0,727 de sa taille.
        let size = -(tall / 0.727 * self.scale).round() as i32;
        let mut line = Vec::new();
        let mut wide = SIZE::default();
        unsafe {
            // Le jeu lisse ses lettres en gris, sans les couleurs de ClearType.
            let font = CreateFontW(size, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Verdana"));
            let before = SelectObject(self.dc, font.into());
            let width = |t: &str| {
                let mut size = SIZE::default();
                let _ = GetTextExtentPoint32W(self.dc, &t.encode_utf16().collect::<Vec<_>>(), &mut size);
                size.cx as f32
            };
            wide.cx = width(text) as i32;
            if visible {
                SetTextColor(self.dc, COLORREF(color));
                let (px, py) = self.place(x, y + tall);
                let _ = TextOutW(self.dc, px, py, &text.encode_utf16().collect::<Vec<_>>());
                let mut from = 0;
                for part in text.split(' ') {
                    let left = px as f32 + width(&text[..from]);
                    line.push(Word { text: part.into(), x: left + 1.0, y: py as f32 - tall * self.scale, w: width(part) - 2.0, h: tall * self.scale });
                    from += part.len() + 1;
                }
            }
            SelectObject(self.dc, before);
            let _ = DeleteObject(font.into());
        }
        if visible {
            self.words.push(line);
        }
        wide.cx as f32 / self.scale
    }
    fn write(&mut self, text: &str, x: f32, y: f32, tall: f32, color: u32) {
        self.text(text, x, y, tall, color, true);
    }
    fn kama(&mut self, x: f32, y: f32) {
        self.fill(x, y + 5.0, 14.0, 2.0, SOFT);
        self.fill(x + 3.0, y, 2.0, 12.0, SOFT);
        self.fill(x + 9.0, y, 2.0, 12.0, SOFT);
    }

    fn sale(&mut self, case: &Case) {
        self.fill(12.0, 45.0, 238.0, 600.0, PANEL);
        // L'image de l'objet.
        self.fill(28.0, 58.0, 58.0, 58.0, 0x3A_4A_5A);
        self.fill(44.0, 70.0, 26.0, 34.0, 0x50_90_C0);
        let mut rows: Vec<String> = Vec::new();
        for part in case.item.name.split(' ').filter(|p| !p.is_empty()) {
            let longer = rows.last().map(|r| format!("{r} {part}"));
            match longer.filter(|t| self.text(t, 0.0, 0.0, 11.6, 0, false) <= 150.0) {
                Some(longer) => *rows.last_mut().unwrap() = longer,
                None => rows.push(part.into()),
            }
        }
        for (i, row) in rows.iter().enumerate() {
            self.write(row, 98.0, 61.5 + 20.0 * i as f32, 11.6, LIGHT);
        }
        // Un nom d'une ligne laisse plus de place dessous : « Prix du lot » ne remonte presque pas.
        let level = 86.0 + 20.0 * (rows.len() - 1) as f32;
        self.write(&format!("NIV. {}", case.item.level), 99.0, level, 9.2, SOFT);
        // Tout ce qui suit descend d'un bloc. Sur l'écran relevé, le nom prend deux lignes.
        let keep = self.top;
        self.top += self.scale * (level + if rows.len() == 1 { 43.5 } else { 28.0 } - 134.0);
        self.write("Prix du lot", 30.0, 134.3, 11.7, LIGHT);
        // Le jeu sélectionne lui-même le prix : bleu sur bleu.
        self.fill(28.5, 154.5, 164.0, 29.5, 0x8C_5A_28);
        self.write(&price(case.average * u64::from(case.lot)), 39.0, 163.5, 10.6, 0xD0_A0_60);
        self.kama(174.0, 163.0);
        self.write("Quantité", 30.0, 197.0, 11.7, LIGHT);
        self.fill(28.5, 217.5, 124.0, 30.0, FIELD);
        self.write(&price(case.lot.into()), 40.0, 227.0, 10.6, GRAY);
        self.fill(134.0, 229.0, 11.0, 2.0, GRAY);
        self.write("TEMPS RESTANT", 29.0, 259.0, 9.8, SOFT);
        self.write("22j", 30.0, 282.0, 10.6, LIGHT);
        self.write("PRIX MOYEN", 30.0, 314.0, 9.8, SOFT);
        self.write(&price(case.average), 29.0, 340.0, 10.8, LIGHT);
        let wide = self.text(&price(case.average), 0.0, 0.0, 10.8, 0, false);
        self.kama(29.0 + wide + 7.0, 340.0);
        // Déjà en vente, l'objet a forcément une ligne dans le tableau.
        if case.offers.iter().any(|o| o.0 == case.lot) {
            self.fill(28.0, 361.0, 104.0, 36.0, 0x30_30_90);
            self.write("RETIRER", 51.0, 375.0, 9.0, LIGHT);
        }
        self.fill(142.0, 361.0, 104.0, 36.0, 0x30_80_50);
        self.write("MODIFIER", 162.0, 375.0, 9.0, LIGHT);
        self.write("ACTUELLEMENT EN VENTE", 29.0, 422.0, 9.8, SOFT);
        self.write("Lot", 93.0, 449.0, 10.8, LIGHT);
        self.write("Prix", 200.0, 448.0, 10.8, LIGHT);
        for (i, (lot, cost)) in case.offers.iter().enumerate() {
            let y = 490.5 + 39.2 * i as f32;
            self.fill(24.0, y - 12.0, 226.0, 36.0, if i % 2 == 0 { 0x34_36_38 } else { PANEL });
            self.fill(31.0, y - 1.0, 14.0, 14.0, 0x50_90_C0);
            self.write(&price((*lot).into()), 74.5, y, 10.8, LIGHT);
            let wide = self.text(&price(*cost), 0.0, 0.0, 10.8, 0, false);
            self.write(&price(*cost), 223.0 - wide, y, 10.8, LIGHT);
            self.kama(230.0, y);
        }
        self.top = keep;
    }
}

/// Écrit comme le jeu : par groupes de trois chiffres.
fn price(n: u64) -> String {
    let text = n.to_string();
    let head = text.len() % 3;
    let groups = std::iter::once(&text[..head]).chain((head..text.len()).step_by(3).map(|i| &text[i..i + 3]));
    groups.filter(|g| !g.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Une fenêtre du jeu, à une certaine échelle.
struct Setup {
    size: (i32, i32),
    interface: f32,
    window: TestWindow,
    scale: f32,
}

impl Setup {
    fn all() -> impl Iterator<Item = Self> {
        WINDOWS.into_iter().flat_map(|w| INTERFACES.map(|i| (w, i))).map(|((w, h, grow), interface)| {
            // Une machine de fabrication a souvent un petit écran : la fenêtre est coupée à droite, l'onglet y tient quand même.
            let screen = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
            let window = TestWindow::new("Vente", 0, 0, w.min(screen.0), h.min(screen.1));
            // La barre des tâches ne doit pas la couvrir.
            unsafe { let _ = SetWindowPos(window.hwnd(), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW); }
            Setup { size: (w, h), interface, window, scale: grow * interface }
        })
    }

    /// Dessine cet objet et le photographie. `None` : la fenêtre n'est pas visible sur cette machine.
    fn show(&self, case: &Case, turn: usize) -> Option<(Image, Vec<Line>)> {
        // Une fenêtre tout juste ouverte peut perdre ce qui y est dessiné, ou passer derrière une autre.
        for _ in 0..5 {
            if let Some(seen) = self.draw(case, turn) {
                return Some(seen);
            }
            game::activate(self.window.0);
        }
        None
    }
    fn draw(&self, case: &Case, turn: usize) -> Option<(Image, Vec<Line>)> {
        let mark = 0x40_40_40 + 0x03_00_00 * (turn as u32 % 60);
        let words = unsafe {
            let dc = GetDC(Some(self.window.hwnd()));
            SetBkMode(dc, TRANSPARENT);
            SetTextAlign(dc, TA_BASELINE);
            let mut pen = Pen { dc, left: 0.0, top: 0.0, scale: 1.0, words: Vec::new() };
            pen.fill(0.0, 0.0, self.size.0 as f32, self.size.1 as f32, 0x18_1A_1C);
            // Le haut du panneau est au bord : tout tient sur un écran de 768 points de haut.
            (pen.left, pen.top, pen.scale) = (0.03 * self.size.0 as f32, 8.0 - 45.0 * self.scale, self.scale);
            pen.sale(case);
            // La liste de ses ventes, à droite.
            for (i, (name, cost)) in [("Bave de Mol Usk", "7 970"), ("Caleçon Brun", "10 440"), ("Chouchou de Doublure", "6 660")].into_iter().enumerate() {
                let y = 199.0 + 56.0 * i as f32;
                pen.write(name, 330.0, y, 11.6, LIGHT);
                pen.write(cost, 560.0, y, 10.8, LIGHT);
            }
            // Dessiné en dernier : quand ce coin se voit, tout le reste aussi.
            (pen.left, pen.top, pen.scale) = (0.0, 0.0, 1.0);
            pen.fill(0.0, 0.0, 6.0, 6.0, mark);
            let _ = GdiFlush();
            ReleaseDC(Some(self.window.hwnd()), dc);
            pen.words
        };
        let end = Instant::now() + Duration::from_millis(400);
        while Instant::now() < end {
            // Wine n'affiche ce qui est dessiné qu'à la lecture des messages.
            let _ = unsafe { PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE) };
            let shot = reader::capture(self.window.0, None)?.image;
            let at = (2 * shot.w + 2) * 4;
            if shot.pixels[at..at + 3] == mark.to_be_bytes()[1..] {
                return Some((shot, words));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }
}

/// Ce que l'appli retient d'une lecture, et ce qu'elle a vu en chemin.
#[derive(Default)]
struct Look {
    sight: Option<Chosen>,
    texts: Vec<String>,
    lot: Option<u32>,
    cut: bool,
    drawn: Option<u32>,
    table: Option<Area>,
    letter: Option<f32>,
}

/// Mêmes étapes, échelles et règles que `Desk::read` dans `src-tauri/src/copy.rs`. `asked` : l'objet annoncé par le jeu.
fn look(shot: &Image, catalog: &Catalog, asked: Option<u32>, mut lines: impl FnMut(f32) -> Vec<Line>) -> Look {
    let (mut out, mut reads, mut sure) = (Look::default(), Vec::<Chosen>::new(), false);
    let mut exact = None;
    for scale in [2.0, 2.7, 3.4, 1.5] {
        let lines = lines(scale);
        out.table = out.table.or_else(|| sell::shown_area(&lines));
        out.letter = out.letter.or_else(|| sell::letter(&lines));
        let cut = sell::after_quantity(&lines).is_none_or(|right| sell::ink(shot, right) > sell::TRACE);
        out.texts.extend(sell::chosen_name(&lines));
        let Some(c) = sell::chosen_near(&lines, catalog, asked) else { continue };
        (out.lot, out.cut, out.drawn) = (c.lot, cut, sell::drawn_lot(shot, &lines));
        let read = Chosen { lot: sell::sure_lot(c.lot.filter(|_| !cut), out.drawn), ..c };
        if let Some(same) = reads.iter().find(|r| r.item == read.item) {
            reads = vec![Chosen { lot: read.lot.filter(|l| same.lot == Some(*l)), ..read }];
            sure = true;
            break;
        }
        if exact.is_none() && sell::exactly(&lines, catalog, read.item) {
            exact = Some(read.item);
        }
        reads.push(read);
    }
    let gear = |item| catalog.item(item).is_some_and(|i| i.equipment);
    out.sight = reads.into_iter().find(|r| sure || asked == Some(r.item) || exact == Some(r.item)).map(|r| Chosen { lot: r.lot.filter(|l| sure || out.drawn == Some(*l)).or(gear(r.item).then_some(1)), ..r });
    out
}

/// Place de l'onglet dans toute la fenêtre, comme `Desk::search`.
fn search(reader: &Reader, shot: &Image) -> Option<Area> {
    let scale = if shot.h < 1200 { 1.5 } else { 1.0 };
    sell::chosen_area(&reader.read(shot, (0.0, 0.0, shot.w as f32, shot.h as f32), scale))
}

/// Tableau « Actuellement en vente », comme `Desk::table`. `figures` : gardés d'un objet à l'autre, comme dans l'appli.
fn table(reader: &Reader, shot: &Image, area: Area, figures: &mut Figures) -> Shown {
    sell::table(shot, figures, |scale| reader.read(shot, area, scale))
}

/// Nombres faux : une ligne ou un prix moyen qui ne sont pas à l'écran, ou « personne n'en vend » alors que si.
fn lies(shown: &Shown, case: &Case) -> usize {
    let rows = shown.prices().iter().filter(|row| !case.offers.contains(row)).count();
    let gone = LOTS.iter().filter(|lot| shown.lacks(**lot) && case.offers.iter().any(|o| o.0 == **lot)).count();
    rows + gone + usize::from(shown.average.is_some_and(|a| a != case.average))
}

/// Ce que Windows perd le plus souvent : le premier groupe d'un nombre, quand il n'a qu'un ou deux chiffres.
fn headless(words: &[Line]) -> Vec<Line> {
    let number = |l: &Line| l.len() > 1 && l.iter().all(|w| w.text.chars().all(|c| c.is_ascii_digit()));
    words.iter().map(|l| if number(l) && l[0].text.len() < 3 { l[1..].to_vec() } else { l.clone() }).collect()
}

fn seen(lot: Option<u32>) -> String {
    lot.map_or("?".into(), |l| l.to_string())
}

/// `part` est exactement ce que `whole` montre à cet endroit.
fn inside(whole: &Image, part: &Image, (x, y): (f32, f32)) -> bool {
    let (x, y) = (x as usize, y as usize);
    (0..part.h).all(|line| whole.pixels[((y + line) * whole.w + x) * 4..][..part.w * 4] == part.pixels[line * part.w * 4..][..part.w * 4])
}

/// Avec un texte lu parfaitement : ce qui rate ici vient des règles, pas de la lecture. Marche aussi sans reconnaissance de texte.
#[test]
fn reconnait_l_onglet_vente_dessine() {
    let _g = start();
    let catalog = Catalog::embedded();
    let cases = cases(&catalog);
    say!("texte parfait : fenêtre | interface | lettre | quantités mesurées au dessin | tableaux complétés au dessin sans le début des nombres");
    for setup in Setup::all() {
        let (mut good, mut wrong, mut letter, mut size) = ([0; LOTS.len()], 0, 0.0, (0, 0));
        let (mut figures, mut full) = (Figures::default(), 0);
        for (turn, case) in cases.iter().enumerate() {
            // Une fenêtre tout juste ouverte perd parfois son dessin entre les deux photos : tout est redessiné.
            let both = (0..6).find_map(|_| {
                let (shot, words) = setup.show(case, turn)?;
                let panel = reader::part(setup.window.0, sell::frame(sell::chosen_area(&words)?))?;
                inside(&shot, &panel.image, panel.at()).then_some((shot, words, panel))
            });
            let Some((shot, words, panel)) = both else { return say!("sauté : la fenêtre de test ne se voit pas") };
            let found = look(&shot, &catalog, None, |_| words.clone());
            assert_eq!(found.sight.map(|s| s.item), Some(case.item.id), "{}", case.item.name);
            letter = found.letter.unwrap_or(letter);
            good[LOTS.iter().position(|l| *l == case.lot).unwrap()] += usize::from(found.drawn == Some(case.lot));
            wrong += usize::from(found.drawn.is_some_and(|l| l != case.lot));
            // Le tableau entier est gardé ; un nombre dont la fin n'est pas lue ne l'est jamais.
            let read = |lines: &[Line]| sell::agreed(&[sell::shown(lines).unwrap(), sell::shown(lines).unwrap()]).complete(&shot);
            let whole = read(&words);
            // Le panneau photographié seul, comme dans l'appli, dit exactement la même chose.
            let ((dx, dy), (w, h)) = (panel.at(), (panel.image.w as f32, panel.image.h as f32));
            let near: Vec<Line> = words.iter().map(|l| l.iter().map(|w| Word { x: w.x - dx, y: w.y - dy, ..w.clone() }).filter(|p| p.x >= 0.0 && p.y >= 0.0 && p.x + p.w <= w && p.y + p.h <= h).collect()).collect();
            let alone = look(&panel.image, &catalog, None, |_| near.clone());
            assert_eq!((alone.sight, alone.lot, alone.cut, alone.drawn), (found.sight, found.lot, found.cut, found.drawn), "{}", case.item.name);
            let table = sell::agreed(&[sell::shown(&near).unwrap(), sell::shown(&near).unwrap()]).complete(&panel.image);
            assert_eq!((table.prices(), table.average, table.price), (whole.prices(), whole.average, whole.price), "{}", case.item.name);
            size = (size.0 + panel.image.pixels.len(), size.1 + shot.pixels.len());
            assert_eq!((whole.prices(), whole.average), (case.offers.clone(), Some(case.average)), "{}", case.item.name);
            let mut cut = words.clone();
            for line in &mut cut {
                let last = line.iter().filter(|w| w.text.len() == 3 && w.text.chars().all(|c| c.is_ascii_digit())).map(|w| w.x).fold(f32::MIN, f32::max);
                if line.iter().filter(|w| w.text.chars().all(|c| c.is_ascii_digit())).count() > 1 {
                    line.retain(|w| w.x != last);
                }
            }
            // Le début des nombres se perd toujours, puis tout se lit une fois : les chiffres s'apprennent d'objet en objet.
            for (n, words) in [headless(&words), words.clone()].into_iter().enumerate() {
                let all = sell::table(&shot, &mut figures, |_| words.clone());
                assert_eq!(lies(&all, case), 0, "{} : {:?} moyen {:?} pour {:?} moyen {}", case.item.name, all.prices(), all.average, case.offers, case.average);
                full += usize::from(n == 0 && (all.prices(), all.average) == (case.offers.clone(), Some(case.average)));
            }
            let part = read(&cut);
            assert!(part.prices().iter().all(|row| case.offers.contains(row)), "{} : {:?} pour {:?}", case.item.name, part.prices(), case.offers);
            assert!(part.average.is_none_or(|a| a == case.average), "{} : moyen {:?} pour {}", case.item.name, part.average, case.average);
        }
        let parts: Vec<String> = LOTS.iter().zip(good).map(|(lot, n)| format!("×{lot} {n} sur {}", cases.iter().filter(|c| c.lot == *lot).count())).collect();
        say!("{}x{} | {:.0} % | {letter:.1} | {}, {wrong} fausses | {} sur {} | {} % de la fenêtre photographiés", setup.size.0, setup.size.1, 100.0 * setup.interface, parts.join(", "), full, cases.len(), size.0 * 100 / size.1);
    }
}

/// Toute la chaîne sur un vrai Windows. Sauté si cette machine n'a pas la lecture de texte.
#[test]
fn lit_l_onglet_vente() {
    let _g = start();
    let reader = match Reader::new() {
        Ok(reader) => reader,
        Err(e) => return say!("sauté : {e}"),
    };
    let catalog = Catalog::embedded();
    let cases = cases(&catalog);
    let mut misses = Vec::new();
    // Essais, noms, quantités, quantités fausses.
    let mut total = [0; 4];
    let mut false_prices = 0;
    // Pour le lot choisi : prix trouvé, attendu, « personne n'en vend » affirmé, attendu.
    let mut asked = [0; 4];
    say!("fenêtre | interface | lettre | noms | quantités | noms avec les offres du jeu | tableaux, un objet sur trois comme avant | tous les tableaux | prix du lot choisi | personne n'en vend | temps par objet | temps par tableau");
    for (n, setup) in Setup::all().enumerate() {
        let started = Instant::now();
        let (mut area, mut letter, mut spent) = (None, 0.0, Duration::ZERO);
        let ([mut done, mut names, mut lots, mut wrong, mut told], mut tables, mut every, mut want) = ([0; 5], [0; 2], [0; 2], [0; 4]);
        let (mut figures, mut slow) = (Figures::default(), Duration::ZERO);
        // Chaque réglage commence par d'autres objets : une machine lente ne laisse pas toujours les mêmes de côté.
        for turn in (0..cases.len()).take_while(|_| started.elapsed() < BUDGET) {
            let case = &cases[(turn + 7 * n) % cases.len()];
            let Some((shot, _)) = setup.show(case, turn) else {
                say!("{}x{} : la fenêtre de test ne se voit plus, la suite est sautée", setup.size.0, setup.size.1);
                break;
            };
            let clock = Instant::now();
            // La place trouvée une fois sert pour les objets suivants. L'onglet n'est cherché de nouveau qu'après un échec.
            let mut found = Look::default();
            for retry in [false, true] {
                if retry || area.is_none() {
                    area = search(&reader, &shot).or(area);
                }
                let Some(area) = area else { continue };
                let mut known: Vec<(f32, Vec<Line>)> = Vec::new();
                let mut lines = |scale: f32| {
                    if let Some((_, lines)) = known.iter().find(|(s, _)| *s == scale) {
                        return lines.clone();
                    }
                    let lines = reader.read(&shot, area, scale);
                    known.push((scale, lines.clone()));
                    lines
                };
                found = look(&shot, &catalog, None, &mut lines);
                let helped = found.sight.is_some() || look(&shot, &catalog, Some(case.item.id), &mut lines).sight.is_some_and(|s| s.item == case.item.id);
                if found.sight.is_some() || retry {
                    told += usize::from(helped);
                    break;
                }
            }
            spent += clock.elapsed();
            letter = found.letter.unwrap_or(letter);
            let name = found.sight.is_some_and(|s| s.item == case.item.id);
            let lot = found.sight.and_then(|s| s.lot);
            done += 1;
            names += usize::from(name);
            lots += usize::from(lot == Some(case.lot));
            wrong += usize::from(lot.is_some_and(|l| l != case.lot));
            if !name || lot != Some(case.lot) {
                let item = found.sight.and_then(|s| catalog.item(s.item)).map_or("aucun".into(), |i| format!("{} niv. {}", i.name, i.level));
                misses.push(format!("{} niv. {} ×{} | {}x{} à {:.0} % | objet : {item} | lu : {:?} | quantité : {}, lue {}{}, dessinée {}", case.item.name, case.item.level, case.lot, setup.size.0, setup.size.1, 100.0 * setup.interface, found.texts, seen(lot), seen(found.lot), if found.cut { " coupée" } else { "" }, seen(found.drawn)));
            }
            if let Some(place) = found.table {
                let clock = Instant::now();
                let read = table(&reader, &shot, place, &mut figures);
                slow += clock.elapsed();
                let right = (read.prices(), read.average) == (case.offers.clone(), Some(case.average));
                false_prices += lies(&read, case);
                every = [every[0] + 1, every[1] + usize::from(right)];
                if turn % 3 == 0 {
                    tables = [tables[0] + 1, tables[1] + usize::from(right)];
                }
                let row = case.offers.iter().find(|o| o.0 == case.lot);
                let hits = [row.is_some_and(|r| read.prices().contains(r)), row.is_some(), row.is_none() && read.lacks(case.lot), row.is_none()];
                want.iter_mut().zip(hits).for_each(|(n, hit)| *n += usize::from(hit));
                if !right {
                    // Ces lectures ne servent qu'à savoir si en faire d'autres vaudrait la peine.
                    let more: Vec<_> = [2.2, 3.7, 1.8].into_iter().filter_map(|scale| sell::shown(&reader.read(&shot, place, scale))).flat_map(|s| s.hints).map(|h| (h.1, h.2)).collect();
                    let hints: Vec<_> = read.hints.iter().map(|h| (h.1, h.2)).collect();
                    misses.push(format!("tableau de {} | {}x{} à {:.0} % | attendu {:?} moyen {} | lu {:?} moyen {:?} | {} lignes dessinées, chiffres {} | aperçu {hints:?} | trois lectures de plus {more:?}", case.item.name, setup.size.0, setup.size.1, 100.0 * setup.interface, case.offers, case.average, read.prices(), read.average, read.rows.map_or("?".into(), |n| n.to_string()), if figures.ready() { "connus" } else { "à apprendre" }));
                }
            }
        }
        asked.iter_mut().zip(want).for_each(|(sum, n)| *sum += n);
        say!("{}x{} | {:.0} % | {letter:.1} | {names} sur {done} | {lots} sur {done}, {wrong} fausses | {told} sur {done} | {} sur {} | {} sur {} | {} sur {} | {} sur {} | {} ms | {} ms", setup.size.0, setup.size.1, 100.0 * setup.interface, tables[1], tables[0], every[1], every[0], want[0], want[1], want[2], want[3], spent.as_millis() / done.max(1) as u128, slow.as_millis() / every[0].max(1) as u128);
        for (sum, n) in total.iter_mut().zip([done, names, lots, wrong]) {
            *sum += n;
        }
    }
    for miss in &misses {
        say!("raté : {miss}");
    }
    let [done, names, lots, wrong] = total;
    say!("TOTAL : {names} noms et {lots} quantités sur {done}, {wrong} quantités fausses, {false_prices} prix faux, prix du lot choisi {} sur {}, personne n'en vend {} sur {}", asked[0], asked[1], asked[2], asked[3]);
    // Un prix raté se voit, un prix faux se paie.
    assert!(wrong == 0 && false_prices <= 1, "{wrong} quantités fausses, {false_prices} prix faux");
    assert!(names * 100 >= FLOOR * done && lots * 100 >= FLOOR * done, "moins de {FLOOR} % : {names} noms et {lots} quantités sur {done}");
}
