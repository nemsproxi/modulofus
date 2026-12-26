//! Tableau « Actuellement en vente » : chiffres dessinés point par point, et lus de travers comme le fait Windows.
//! Les dessins viennent d'une police libre, aux mêmes places que sur l'écran relevé.

use modulofus_core::figures::Figures;
use modulofus_core::paste::Tables;
use modulofus_core::screen::{Image, Line, Word};
use modulofus_core::sell::{self, Shown};
use std::time::Duration;

const LOTS: [u32; 4] = [1, 10, 100, 1000];
/// Hauteur d'un chiffre dans le dessin d'origine, largeur qu'il occupe, et largeur d'une espace.
const TALL: f32 = 22.0;
const STEP: f32 = 19.1;
const SPACE: f32 = 9.5;

/// Suite de nombres toujours la même.
struct Dice(u64);
impl Dice {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }
}

struct Font(Vec<Vec<Vec<bool>>>);
impl Font {
    fn new() -> Self {
        let text = std::fs::read_to_string(format!("{}/tests/ecrans/chiffres.txt", env!("CARGO_MANIFEST_DIR"))).unwrap();
        Self(text.trim_end().split("\n\n").map(|d| d.lines().map(|l| l.chars().map(|c| c == '#').collect()).collect()).collect())
    }
}

#[derive(Clone, Debug)]
struct Table {
    average: u64,
    offers: Vec<(u32, u64)>,
    /// Points par unité de l'écran relevé, et place du panneau entre deux points.
    scale: f32,
    at: (f32, f32),
    listed: bool,
}

struct Pen<'a> {
    font: &'a Font,
    image: Image,
    table: &'a Table,
    words: Vec<Line>,
}

impl Pen<'_> {
    fn place(&self, x: f32, y: f32) -> (f32, f32) {
        (self.table.at.0 + x * self.table.scale, self.table.at.1 + y * self.table.scale)
    }
    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, gray: u8) {
        let ((left, top), (right, bottom)) = (self.place(x, y), self.place(x + w, y + h));
        for line in top.round() as usize..(bottom.round() as usize).min(self.image.h) {
            self.image.pixels[(line * self.image.w + left.round() as usize) * 4..(line * self.image.w + right.round() as usize) * 4].fill(gray);
        }
    }
    /// Nombre par groupes de trois, lissé. `x` : son début, ou sa fin si `end`.
    fn number(&mut self, n: u64, x: f32, y: f32, end: bool) {
        let text = n.to_string();
        let gaps = (text.len() - 1) / 3;
        let small = 10.8 / TALL;
        let mut pen = if end { x - (text.len() as f32 * STEP + gaps as f32 * SPACE) * small } else { x };
        let mut line: Line = Vec::new();
        for (i, digit) in text.bytes().map(|b| usize::from(b - b'0')).enumerate() {
            if i > 0 && (text.len() - i).is_multiple_of(3) {
                pen += SPACE * small;
            }
            let shape = &self.font.0[digit];
            let wide = shape[0].len() as f32;
            let left = pen + (STEP - wide) / 2.0 * small;
            let ((px, py), step) = (self.place(left, y), small * self.table.scale);
            for sy in py as usize..(py + TALL * step) as usize + 1 {
                for sx in px as usize..(px + wide * step) as usize + 1 {
                    // Part du point couverte par le dessin.
                    let hit = |i: usize| {
                        let (x, y) = ((sx as f32 + (i % 6) as f32 / 6.0 + 0.08 - px) / step, (sy as f32 + (i / 6) as f32 / 6.0 + 0.08 - py) / step);
                        x >= 0.0 && y >= 0.0 && shape.get(y as usize).and_then(|r| r.get(x as usize)).is_some_and(|b| *b)
                    };
                    let cover = (0..36).filter(|i| hit(*i)).count() as f32 / 36.0;
                    for v in &mut self.image.pixels[(sy * self.image.w + sx) * 4..][..3] {
                        *v = (f32::from(*v) * (1.0 - cover) + 232.0 * cover) as u8;
                    }
                }
            }
            if i == 0 || (text.len() - i).is_multiple_of(3) {
                line.push(Word { text: String::new(), x: px, y: py, w: 0.0, h: 10.8 * self.table.scale });
            }
            let word = line.last_mut().unwrap();
            word.text.push(char::from(b'0' + digit as u8));
            word.w = px + wide * step - word.x;
            pen += STEP * small;
        }
        self.words.push(line);
    }
    fn kama(&mut self, x: f32, y: f32) {
        self.fill(x, y + 5.0, 14.0, 2.0, 0xB4);
        self.fill(x + 3.0, y, 2.0, 12.0, 0xB4);
        self.fill(x + 9.0, y, 2.0, 12.0, 0xB4);
    }
    fn word(&mut self, text: &str, x: f32, y: f32, w: f32, h: f32) {
        let ((x, y), scale) = (self.place(x, y), self.table.scale);
        self.words.push(vec![Word { text: text.into(), x, y, w: w * scale, h: h * scale }]);
    }
}

/// Le panneau dessiné, et ce qu'une lecture parfaite rendrait.
fn draw(font: &Font, table: &Table) -> (Image, Vec<Line>) {
    let (w, h) = ((280.0 * table.scale) as usize, (680.0 * table.scale) as usize);
    let mut p = Pen { font, image: Image { w, h, pixels: vec![0x1A; w * h * 4] }, table, words: Vec::new() };
    p.fill(12.0, 45.0, 238.0, 600.0, 0x2C);
    for (text, x, w) in [("Prix", 30.0, 28.0), ("du", 64.0, 18.0), ("lot", 89.0, 18.0)] {
        p.word(text, x, 134.0, w, 12.2);
    }
    p.word("MOYEN", 69.0, 314.0, 49.0, 10.0);
    p.number(table.average, 29.0, 340.0, false);
    let last = p.words.last().unwrap().last().unwrap();
    let end = (last.x + last.w - table.at.0) / table.scale;
    p.kama(end + 8.0, 340.0);
    if table.listed {
        p.word("RETIRER", 51.0, 375.0, 63.0, 9.0);
    }
    p.word("ACTUELLEMENT", 29.0, 422.0, 110.0, 10.0);
    p.word("Lot", 93.0, 449.0, 23.0, 11.0);
    p.word("Prix", 200.0, 448.0, 27.0, 12.0);
    for (i, (lot, cost)) in table.offers.iter().enumerate() {
        let y = 490.5 + 39.2 * i as f32;
        p.fill(24.0, y - 12.0, 226.0, 36.0, if i % 2 == 0 { 0x36 } else { 0x2C });
        p.fill(31.0, y - 1.0, 14.0, 14.0, 0x90);
        p.number((*lot).into(), 74.5, y, false);
        p.number(*cost, 223.0, y, true);
        p.kama(230.0, y);
    }
    (p.image, p.words)
}

fn table(d: &mut Dice, scale: f32) -> Table {
    let unit = [5, 40, 400, 6_000, 80_000][d.below(5) as usize];
    let average = unit + d.below(unit * 8);
    let mut offers: Vec<(u32, u64)> = Vec::new();
    for lot in LOTS {
        if d.below(5) > 0 {
            offers.push((lot, (average * u64::from(lot) * (70 + d.below(60)) / 100).max(1)));
        }
    }
    Table { average, offers, scale, at: (d.below(8) as f32 / 8.0, d.below(8) as f32 / 8.0), listed: false }
}

/// Une lecture de Windows : le début d'un nombre, un nombre entier, ou un chiffre se perdent. Souvent la même faute à toutes les
/// échelles.
fn misread(words: &[Line], d: &mut Dice, always: &[u64]) -> Vec<Line> {
    let mut out = words.to_vec();
    for (line, fault) in out.iter_mut().zip(always) {
        if !line.iter().all(|w| w.text.bytes().all(|b| b.is_ascii_digit())) {
            continue;
        }
        let fault = if d.below(4) == 0 { d.below(20) } else { *fault };
        match fault {
            0..=4 if line.len() > 1 && line[0].text.len() < 3 => drop(line.remove(0)),
            5 | 6 => line.clear(),
            7 => {
                let last = line.last_mut().unwrap();
                let end = last.text.pop().unwrap();
                last.text.push(char::from(b"8675493210"[usize::from(end as u8 - b'0')]));
            }
            _ => {}
        }
    }
    out.retain(|l| !l.is_empty());
    out
}

fn read(image: &Image, figures: &mut Figures, words: &[Line]) -> Shown {
    sell::table(image, figures, |_| words.to_vec())
}

/// Appris de quelques objets bien lus.
fn learnt(font: &Font, scale: f32) -> Figures {
    let mut figures = Figures::default();
    for (i, average) in [1_234, 5_678, 9_012].into_iter().enumerate() {
        let table = Table { average, offers: vec![(1, average + 7), (10, average * 9 + 3)], scale, at: (0.3 * i as f32, 0.2 * i as f32), listed: false };
        let (image, words) = draw(font, &table);
        assert_eq!(read(&image, &mut figures, &words).prices(), table.offers);
    }
    assert!(figures.ready());
    figures
}

/// Sans ces mots, sur les lignes du tableau.
fn without(words: &[Line], lost: &[&str]) -> Vec<Line> {
    words.iter().map(|l| l.iter().filter(|w| !lost.contains(&w.text.as_str())).cloned().collect()).collect()
}

#[test]
fn un_chiffre_isole_que_la_lecture_perd_est_retrouve_a_son_dessin() {
    let font = Font::new();
    let table = Table { average: 7_674, offers: vec![(1, 7_905), (10, 78_275), (100, 775_075)], scale: 0.803, at: (0.4, 0.7), listed: false };
    let (image, words) = draw(&font, &table);
    // Relevé sur un vrai Windows : « 7 905 » est lu « 905 », à toutes les échelles.
    let cut: Vec<Line> = words.iter().map(|l| if l.len() == 2 && l[1].text == "905" { vec![l[1].clone()] } else { l.clone() }).collect();
    let none = read(&image, &mut Figures::default(), &cut);
    assert_eq!((none.prices(), none.rows, none.whole), (table.offers[1..].to_vec(), Some(3), false), "les dix chiffres ne sont pas tous connus");
    let mut figures = learnt(&font, table.scale);
    let all = read(&image, &mut figures, &cut);
    assert_eq!((all.prices(), all.average, all.whole), (table.offers.clone(), Some(7_674), true));
    // Rien de lu sur la ligne, ni le prix moyen.
    let all = read(&image, &mut figures, &without(&words, &["7", "905", "674"]));
    assert_eq!((all.prices(), all.average, all.whole), (table.offers.clone(), Some(7_674), true));
    // Une taille de lot lue de travers ne passe pas pour une autre.
    let ten: Vec<Line> = cut.iter().map(|l| l.iter().map(|w| Word { text: if w.text == "100" { "10".into() } else { w.text.clone() }, ..w.clone() }).collect()).collect();
    assert_eq!(read(&image, &mut figures, &ten).prices(), table.offers[..2]);
    // Une autre taille de fenêtre : les mêmes dessins servent encore.
    let bigger = Table { scale: 1.0, ..table };
    let (image, words) = draw(&font, &bigger);
    assert_eq!(read(&image, &mut figures, &without(&words, &["7"])).prices(), bigger.offers);
}

#[test]
fn un_tableau_dont_rien_n_est_lu_n_est_pas_vide() {
    let font = Font::new();
    let table = Table { average: 80, offers: vec![(1, 82), (10, 806)], scale: 0.9, at: (0.0, 0.0), listed: false };
    let (image, words) = draw(&font, &table);
    let none = without(&words, &["1", "82", "10", "806"]);
    assert!(sell::shown(&none).unwrap().empty);
    let all = read(&image, &mut Figures::default(), &none);
    assert_eq!((all.empty, all.rows, all.lacks(1)), (false, Some(2), false));
    let (image, words) = draw(&font, &Table { offers: vec![], ..table });
    assert!(read(&image, &mut Figures::default(), &words).lacks(1), "celui-ci l'est vraiment");
}

#[test]
fn le_dessin_ne_remplace_jamais_une_lecture_claire() {
    let font = Font::new();
    let table = Table { average: 527_534, offers: vec![(1, 509_998), (10, 4_999_996)], scale: 0.9, at: (0.1, 0.6), listed: false };
    let (image, words) = draw(&font, &table);
    let wrong: Vec<Line> = words.iter().cloned().map(|mut l| {
        l.iter_mut().filter(|w| w.text == "509" || w.text == "527").for_each(|w| w.text = w.text.replace('5', "9"));
        l
    }).collect();
    let mut figures = learnt(&font, table.scale);
    let all = read(&image, &mut figures, &wrong);
    assert_eq!((all.prices(), all.average, all.whole), (vec![(10, 4_999_996)], None, false), "lu deux fois pareil, mais le dessin dit autre chose");
    assert_eq!(read(&image, &mut figures, &words).prices(), table.offers, "la fois d'après, rien n'est resté de cette erreur");
    // Une lecture sur quatre dit autre chose : la majorité l'emporte. Deux contre deux : rien.
    let mut turn = 0;
    let mut one = |every: u32| sell::table(&image, &mut Figures::default(), |_| {
        turn += 1;
        if turn % every == 0 { wrong.clone() } else { words.clone() }
    });
    assert_eq!((one(4).prices(), one(2).prices().contains(&(1, 909_998))), (table.offers.clone(), false));
    // Lu une seule fois : le dessin confirme.
    let mut turn = 0;
    let once = sell::table(&image, &mut learnt(&font, table.scale), |_| {
        turn += 1;
        if turn == 1 { words.clone() } else { without(&words, &["509", "998"]) }
    });
    assert_eq!(once.prices(), table.offers);
}

#[test]
fn personne_ne_vend_cette_taille_de_lot() {
    let font = Font::new();
    let ms = Duration::from_millis;
    let table = Table { average: 80, offers: vec![(1, 82), (10, 806), (1000, 79_001)], scale: 0.9, at: (0.0, 0.0), listed: false };
    let (image, words) = draw(&font, &table);
    let all = read(&image, &mut Figures::default(), &words);
    assert!(all.whole && all.lacks(100) && !all.lacks(10));
    assert!(!Tables::answers(&all, 100, ms(600)) && Tables::answers(&all, 100, ms(1500)) && Tables::answers(&all, 10, ms(0)), "le tableau se remplit peut-être encore");
    // Une ligne dessinée n'est pas lue : ce peut être celle-là.
    let part = read(&image, &mut Figures::default(), &without(&words, &["806"]));
    assert!(!part.whole && !part.lacks(100) && !part.lacks(10));
    // L'objet choisi est déjà en vente : son lot devrait y être.
    let (image, words) = draw(&font, &Table { listed: true, ..table.clone() });
    let mine = read(&image, &mut Figures::default(), &words);
    assert!(mine.whole && !mine.lacks(100));
    // Le bas du tableau n'est pas dans l'image : la suite ne se voit pas.
    let (mut image, words) = draw(&font, &table);
    image.h = 560;
    image.pixels.truncate(image.w * image.h * 4);
    let low = read(&image, &mut Figures::default(), &words);
    assert_eq!((low.prices().len(), low.whole, low.lacks(100)), (3, false, false));
    // Une ligne mieux lue n'est pas un changement ; un prix différent, ou le lot attendu qui apparaît, si.
    assert!(part.holds(&all, 1) && !part.holds(&all, 10) && !all.holds(&part, 1));
    assert!(!part.holds(&all, 100), "on sait maintenant que personne n'en vend");
}

/// Une fenêtre unie posée sur ces lignes, comptées depuis l'en-tête.
fn cover(image: &mut Image, table: &Table, rows: std::ops::Range<usize>, gray: u8) {
    let y = |row: usize| ((490.5 + 39.2 * row as f32 - 15.0) * table.scale + table.at.1) as usize;
    for at in y(rows.start) * image.w..y(rows.end) * image.w {
        image.pixels[at * 4..][..3].fill(gray);
    }
}

#[test]
fn une_ligne_cachee_ne_veut_pas_dire_que_personne_ne_vend() {
    let font = Font::new();
    let table = Table { average: 12_345, offers: vec![(1, 12_990), (10, 118_275), (100, 990_075), (1000, 7_905_120)], scale: 0.9, at: (0.0, 0.0), listed: false };
    for gray in [0x05, 0x1A, 0x2C, 0x40, 0x80, 0xE0] {
        for rows in [0..1, 1..2, 2..3, 0..4, 2..4, 3..4] {
            let (mut image, words) = draw(&font, &table);
            cover(&mut image, &table, rows.clone(), gray);
            let top = |row: usize| (490.5 + 39.2 * row as f32 - 15.0) * table.scale;
            let hidden = |l: &Line| l.iter().any(|w| (top(rows.start)..top(rows.end)).contains(&w.y));
            let seen: Vec<Line> = words.iter().filter(|l| !hidden(l)).cloned().collect();
            let all = read(&image, &mut learnt(&font, table.scale), &seen);
            // De la couleur exacte du panneau, et jusqu'en bas, rien ne distingue une fenêtre d'un tableau plus court.
            let same = gray == 0x2C && rows.end == 4;
            for i in rows.clone().filter(|_| !same) {
                assert!(!all.lacks(table.offers[i].0), "{gray:x} sur {rows:?} : {:?}", all.prices());
            }
        }
    }
}

#[test]
fn un_premier_chiffre_sans_rapport_avec_les_autres_prix_n_est_pas_complete() {
    let font = Font::new();
    let table = Table { average: 1_234, offers: vec![(1, 7_146), (10, 12_005)], scale: 0.9, at: (0.0, 0.0), listed: false };
    let (image, words) = draw(&font, &table);
    let all = read(&image, &mut learnt(&font, table.scale), &without(&words, &["7"]));
    assert_eq!((all.prices(), all.whole), (vec![(10, 12_005)], false), "un 1 appris comme un 7 donnerait ce prix-là");
}

#[test]
fn un_prix_trop_large_ne_prive_pas_les_autres_du_dessin() {
    let font = Font::new();
    let table = Table { average: 1_234_567, offers: vec![(1, 1_290_905), (10, 12_005_674), (100, 1_234_567_890)], scale: 0.9, at: (0.0, 0.0), listed: false };
    let (image, words) = draw(&font, &table);
    let wrong: Vec<Line> = words.iter().cloned().map(|mut l| {
        l.iter_mut().filter(|w| w.text == "674").for_each(|w| w.text = "874".into());
        l
    }).collect();
    let all = read(&image, &mut learnt(&font, table.scale), &wrong);
    assert_eq!(all.prices().iter().find(|o| o.0 == 10), None, "le dessin dément toujours les autres lignes");
    assert!(!all.whole && all.prices().contains(&(1, 1_290_905)));
}

#[test]
fn des_centaines_de_tableaux_mal_lus_sans_un_seul_prix_faux() {
    // Pour chercher plus longtemps, comme dans `hasard` : HASARD=20.
    let more: u64 = std::env::var("HASARD").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    let (font, mut d) = (Font::new(), Dice(0x5EED * more));
    let (mut rows, mut lost, mut whole, mut count, mut early) = (0, 0, 0, 0, 0);
    // Une soirée : les chiffres s'apprennent en route, avec des lectures fausses dès le premier objet.
    for _ in 0..12 * more {
        let mut figures = Figures::default();
        let scales = [0.765, 0.8, 0.9, 1.05, 1.21];
        let mut scale = 0.0;
        for turn in 0..40 {
            // La fenêtre change de taille en cours de route.
            if turn % 20 == 0 {
                scale = scales[d.below(5) as usize];
            }
            let table = table(&mut d, scale);
            let (image, words) = draw(&font, &table);
            let always: Vec<u64> = words.iter().map(|_| d.below(20)).collect();
            let known = figures.ready();
            let all = sell::table(&image, &mut figures, |_| misread(&words, &mut d, &always));
            let wrong = all.prices().iter().filter(|row| !table.offers.contains(row)).count() + usize::from(all.average.is_some_and(|a| a != table.average));
            // Lu de travers à toutes les échelles avant que ses chiffres ne soient connus : rien ne peut le dire.
            assert!(wrong == 0 || !known, "{:?} {:?} pour {table:?}", all.prices(), all.average);
            early += wrong;
            if turn > 8 {
                rows += table.offers.len();
                lost += table.offers.len() - all.offers.len();
                whole += usize::from(all.prices() == table.offers);
                count += 1;
            }
        }
    }
    assert!(lost * 100 <= 8 * rows && whole * 100 >= 80 * count, "{lost} lignes perdues sur {rows}, {whole} tableaux entiers sur {count}");
    // Sans le dessin, ce serait un tableau sur dix.
    assert!(early as u64 <= 3 * more, "{early} prix faux sur les tout premiers objets");
}
