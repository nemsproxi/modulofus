use crate::catalog::{fold, Catalog};
use crate::screen::{distance, skeleton};
use serde::{Deserialize, Serialize};

pub type WindowId = isize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameWindow {
    pub id: WindowId,
    pub title: String,
    pub program: Program,
    pub minimized: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: WindowId,
    /// `None` sur l'écran de connexion.
    pub name: Option<String>,
    pub minimized: bool,
}

/// Dofus 3 seulement, d'après le nom du programme.
pub fn is_dofus(process: &str) -> bool {
    let name = process.to_lowercase();
    name.starts_with("dofus") && !name.contains("retro") && !name.contains("touch")
}

/// À qui est une fenêtre. Le titre seul ne suffit pas : celui d'une page web peut citer un personnage et la version du jeu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    Dofus,
    Other,
    /// Windows refuse de le dire, par exemple pour un jeu lancé en administrateur : seul le joueur le sait.
    Hidden,
}

impl Program {
    /// `process` : nom de son fichier, vide s'il n'a pas pu être lu.
    pub fn of(process: &str) -> Self {
        match process {
            "" => Self::Hidden,
            name if is_dofus(name) => Self::Dofus,
            _ => Self::Other,
        }
    }
}

/// Nouvel ordre des comptes connectés, suivi des personnages absents pour ne pas les oublier.
pub fn merge_order(old: &[String], names: Vec<String>) -> Vec<String> {
    let absent: Vec<String> = old.iter().filter(|n| !names.contains(n)).cloned().collect();
    names.into_iter().chain(absent).collect()
}

/// Place du numéro de version de Dofus 3 (« 3.8.4.9 ») dans un titre.
fn version_at(title: &str) -> Option<usize> {
    title.match_indices("3.").map(|(at, _)| at).find(|&at| {
        let alone = !title[..at].ends_with(|c: char| c.is_ascii_digit() || c == '.');
        alone && title[at + 2..].starts_with(|c: char| c.is_ascii_digit())
    })
}

/// Version du jeu écrite dans le titre.
pub fn game_version(title: &str) -> Option<String> {
    let rest = &title[version_at(title)?..];
    let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len());
    Some(rest[..end].trim_end_matches('.').to_string())
}

/// Le jeu est plus récent que les données de ModuloFus.
pub fn newer_game(game: &str, data: &str) -> bool {
    let parts = |v: &str| v.split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    let (game, data) = (parts(game), parts(data));
    // Seuls les nombres présents des deux côtés comptent.
    game.iter().zip(&data).find(|(g, d)| g != d).is_some_and(|(g, d)| g > d)
}

/// Le titre contient une version « 3.x » : c'est peut-être une fenêtre Dofus, au joueur de le dire.
pub fn has_game_version(title: &str) -> bool {
    version_at(title).is_some()
}

/// Nom du personnage : ce qui précède le premier « - », ou à défaut la version. `None` avant la connexion.
pub fn character_name(title: &str) -> Option<String> {
    let before = title.split_once(" - ").map(|(name, _)| name);
    let name = before.or_else(|| version_at(title).map(|at| &title[..at])).unwrap_or(title);
    let name = name.trim_matches(|c: char| c.is_whitespace() || "()[]|-:".contains(c));
    let login = name == "Dofus"
        || name.strip_prefix("Dofus ").is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    (!name.is_empty() && !login).then(|| name.to_string())
}

/// Ce qu'un titre permet de reconnaître, sans le citer : il porte le nom du personnage.
pub fn title_told(title: &str) -> String {
    let who = if character_name(title).is_some() { "personnage" } else { "écran de connexion" };
    game_version(title).map_or_else(|| "sans version".into(), |v| format!("{v}, {who}"))
}

/// Retire les noms tels quels, quels que soient leurs signes et leur casse. Le plus long d'abord : « Kiwi » ne doit pas laisser
/// « -Bleu » derrière lui.
fn without_exact(text: &str, names: &[String]) -> String {
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let mut names: Vec<Vec<char>> = names.iter().map(|n| n.trim().chars().collect()).filter(|n: &Vec<char>| n.len() > 2).collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let text: Vec<char> = text.chars().collect();
    let (mut out, mut at) = (String::with_capacity(text.len()), 0);
    while let Some(c) = text.get(at) {
        let rest = &text[at..];
        // Un mot ne se coupe pas en deux.
        let whole = |a: Option<&char>, b: Option<&char>| !(a.is_some_and(|c| c.is_alphanumeric()) && b.is_some_and(|c| c.is_alphanumeric()));
        let fits = |n: &&Vec<char>| {
            rest.len() >= n.len() && rest.iter().zip(n.iter()).all(|(a, b)| same(*a, *b))
                && whole(at.checked_sub(1).and_then(|i| text.get(i)), n.first()) && whole(n.last(), rest.get(n.len()))
        };
        if let Some(name) = names.iter().find(fits) {
            out.push('…');
            at += name.len();
        } else {
            out.push(*c);
            at += 1;
        }
    }
    out
}

/// Texte à confier à quelqu'un d'autre : les noms donnés n'y sont plus, même écrits sans accents, tirets ni espaces. Entre « »,
/// où est cité ce qui a été lu à l'écran, une ou deux lettres peuvent différer. Seulement des mots entiers : « Mina » ne doit rien
/// retirer à « minable ». Un nom d'une ou deux lettres est laissé, il effacerait n'importe quoi.
pub fn without_names(text: &str, names: &[String]) -> String {
    let text = &without_exact(text, names);
    let letters = |t: &str| fold(t).replace(' ', "");
    let names: Vec<String> = names.iter().map(|n| letters(n)).filter(|n| n.chars().count() > 2).collect();
    let longest = names.iter().map(|n| n.chars().count()).max().unwrap_or(0) + 2;
    // Chaque mot : son début, sa fin, ses lettres, et s'il est cité.
    let mut words: Vec<(usize, usize, String, bool)> = Vec::new();
    let (mut start, mut cited) = (None, false);
    for (at, c) in text.char_indices().chain([(text.len(), '\n')]) {
        if c.is_alphanumeric() {
            start = start.or(Some(at));
            continue;
        }
        if let Some(from) = start.take() {
            words.push((from, at, letters(&text[from..at]), cited));
        }
        cited = match c {
            '«' => true,
            '»' | '\n' => false,
            _ => cited,
        };
    }
    let mut out = String::with_capacity(text.len());
    let (mut done, mut first) = (0, 0);
    while first < words.len() {
        let (from, _, _, cited) = words[first];
        let (mut read, mut found) = (String::new(), None);
        for (last, (begin, end, word, _)) in words.iter().enumerate().skip(first) {
            // Les morceaux d'un même nom ne sont séparés que par un tiret, une espace ou une apostrophe.
            if last > first && !text[words[last - 1].1..*begin].chars().all(|c| c.is_whitespace() && c != '\n' || "-‐‑‒–—_'’.".contains(c)) {
                break;
            }
            read += word;
            if last > first && read.chars().count() > longest {
                break;
            }
            // À l'écran, deux mots se lisent parfois d'un seul tenant.
            let glued = |n: &String| last == first && n.chars().count() >= 5 && read.contains(n.as_str());
            if names.contains(&read) || cited && names.iter().any(|n| glued(n) || misread(&read, n)) {
                found = Some((last, *end));
            }
        }
        if let Some((last, end)) = found {
            out += &text[done..from];
            out.push('…');
            (done, first) = (end, last);
        }
        first += 1;
    }
    out + &text[done..]
}

/// Ce nom, à une lettre près, ou deux s'il est long. Un mot d'un objet du jeu n'est pas un nom mal lu.
fn misread(read: &str, name: &str) -> bool {
    let plain = |t: &str| {
        let mut out = Vec::new();
        skeleton(t, &mut out);
        out.into_iter().collect::<String>()
    };
    let most = (name.chars().count() / 5).min(2);
    let item = || Catalog::shared().items().any(|i| i.folded.split(' ').any(|word| word == read));
    most > 0 && distance(&plain(read), &plain(name)) <= most && !item()
}

/// Fenêtres cochées par le joueur depuis le lancement de ModuloFus.
#[derive(Clone, Debug, Default)]
pub struct Choice {
    pub chosen: Vec<WindowId>,
    /// Toutes celles qui étaient proposées. Celles ouvertes depuis n'y sont pas.
    pub seen: Vec<WindowId>,
}

impl Choice {
    /// Une fenêtre ouverte depuis le choix est suivie si son personnage avait déjà été choisi.
    pub fn follows(&self, window: &GameWindow, remembered: &[String]) -> bool {
        if self.seen.contains(&window.id) {
            return self.chosen.contains(&window.id);
        }
        window.program == Program::Dofus && character_name(&window.title).is_some_and(|n| remembered.contains(&n))
    }

    /// Ouverte depuis le choix, et pas suivie : à signaler au joueur.
    pub fn is_new(&self, window: &GameWindow, remembered: &[String]) -> bool {
        !self.seen.contains(&window.id) && !self.follows(window, remembered)
    }

    /// Windows peut redonner le numéro d'une fenêtre fermée à une autre.
    pub fn forget_closed(&mut self, open: &[GameWindow]) {
        let still_open = |id: &WindowId| open.iter().any(|w| w.id == *id);
        self.chosen.retain(still_open);
        self.seen.retain(still_open);
    }
}

/// Personnages à cocher d'avance la prochaine fois : les choisis, et ceux d'avant qui ne sont pas ouverts.
pub fn remember_choice(old: &[String], open: &[GameWindow], chosen: &[WindowId]) -> Vec<String> {
    let named = |w: &GameWindow| character_name(&w.title);
    // Décocher une page web n'oublie pas le personnage qu'elle cite.
    let shown: Vec<String> = open.iter().filter(|w| w.program != Program::Other).filter_map(named).collect();
    let picked = open.iter().filter(|w| chosen.contains(&w.id)).filter_map(named);
    let mut names: Vec<String> = old.iter().filter(|n| !shown.contains(n)).cloned().chain(picked).collect();
    let mut seen = std::collections::HashSet::new();
    names.retain(|n| seen.insert(n.clone()));
    names
}

/// Personnages à ne plus proposer : montrés au joueur, qui ne les a pas cochés. En cocher un l'oublie d'ici.
pub fn refuse_choice(old: &[String], games: &[GameWindow], chosen: &[WindowId]) -> Vec<String> {
    let named = |picked: bool| games.iter().filter(move |w| chosen.contains(&w.id) == picked).filter_map(|w| character_name(&w.title));
    let (kept, left): (Vec<String>, Vec<String>) = (named(true).collect(), named(false).collect());
    let old = old.iter().filter(|n| !left.contains(n)).cloned();
    old.chain(left.iter().cloned()).filter(|n| !kept.contains(n)).collect()
}

/// Personnage que le joueur n'a encore ni accepté ni refusé. L'écran de connexion n'en montre aucun : rien à demander.
pub fn to_ask(window: &GameWindow, remembered: &[String], refused: &[String]) -> bool {
    let sure = match window.program {
        Program::Dofus => remembered,
        Program::Hidden => &[],
        Program::Other => return false,
    };
    character_name(&window.title).is_some_and(|n| !sure.contains(&n) && !refused.contains(&n))
}

/// Range les fenêtres selon `order` ; les personnages inconnus suivent, par identifiant.
pub fn sort_accounts(open: Vec<GameWindow>, order: &[String]) -> Vec<Account> {
    let mut accounts: Vec<Account> = open
        .into_iter()
        .map(|w| Account { id: w.id, name: character_name(&w.title), minimized: w.minimized })
        .collect();
    let rank = |a: &Account| order.iter().position(|n| Some(n) == a.name.as_ref()).unwrap_or(usize::MAX);
    accounts.sort_by_key(|a| (rank(a), a.id));
    accounts
}

/// Compte suivant ou précédent, à partir de la fenêtre active ou du dernier compte affiché.
pub fn step(accounts: &[Account], active: Option<WindowId>, last: Option<WindowId>, forward: bool) -> Option<WindowId> {
    let find = |id: Option<WindowId>| id.and_then(|id| accounts.iter().position(|a| a.id == id));
    let count = accounts.len();
    let index = match find(active).or_else(|| find(last)) {
        Some(i) if forward => (i + 1) % count,
        Some(i) => (i + count - 1) % count,
        None if forward => 0,
        None => count.checked_sub(1)?,
    };
    accounts.get(index).map(|a| a.id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(id: WindowId, title: &str) -> GameWindow {
        of(id, title, Program::Dofus)
    }
    fn of(id: WindowId, title: &str, program: Program) -> GameWindow {
        GameWindow { id, title: title.into(), program, minimized: false }
    }
    fn ids(accounts: &[Account]) -> Vec<WindowId> {
        accounts.iter().map(|a| a.id).collect()
    }
    fn trois() -> Vec<Account> {
        sort_accounts(vec![w(1, "A - Iop - 3"), w(2, "B - Cra - 3"), w(3, "C - Eni - 3")], &[])
    }

    #[test]
    fn lit_le_nom() {
        assert_eq!(character_name("Kiwi-Bleu - Iop - 3.8.4.9 - Release"), Some("Kiwi-Bleu".into()));
    }
    #[test]
    fn un_personnage_peut_commencer_par_dofus() {
        assert_eq!(character_name("Dofusien - Iop - 3"), Some("Dofusien".into()));
    }
    #[test]
    fn connexion_sans_nom() {
        for title in ["Dofus", "Dofus - 3.8.4.9 - Release", "", "Dofus 3.8.4", "Dofus 3 - Release"] {
            assert_eq!(character_name(title), None, "{title}");
        }
    }
    #[test]
    fn suit_l_ordre_choisi() {
        let open = vec![w(1, "A - Iop - 3"), w(2, "B - Cra - 3"), w(3, "C - Eni - 3")];
        assert_eq!(ids(&sort_accounts(open, &["C".into(), "A".into()])), [3, 1, 2]);
    }
    #[test]
    fn boucle() {
        assert_eq!(step(&trois(), Some(3), None, true), Some(1));
        assert_eq!(step(&trois(), Some(1), None, false), Some(3));
    }
    #[test]
    fn repart_du_dernier_compte_vu() {
        assert_eq!(step(&trois(), None, Some(2), true), Some(3));
    }
    #[test]
    fn dernier_compte_ferme() {
        assert_eq!(step(&trois(), None, Some(99), true), Some(1));
        assert_eq!(step(&trois(), None, Some(99), false), Some(3));
    }
    #[test]
    fn deux_ecrans_de_connexion() {
        let a = sort_accounts(vec![w(8, "Dofus"), w(5, "Dofus")], &[]);
        assert_eq!(ids(&a), [5, 8]);
        assert_eq!(step(&a, Some(5), None, true), Some(8));
    }
    #[test]
    fn reconnait_le_programme() {
        assert!(is_dofus("Dofus.exe") && is_dofus("dofus-beta.exe"));
        for other in ["Dofus Retro.exe", "DofusTouch.exe", "Ankama Launcher.exe", "modulofus.exe"] {
            assert!(!is_dofus(other), "{other}");
        }
    }
    #[test]
    fn reconnait_la_version_dans_le_titre() {
        for title in ["Kiwi - Iop - 3.8.4.9 - Release", "Dofus 3.8", "3.10"] {
            assert!(has_game_version(title), "{title}");
        }
        for title in ["Kiwi - Iop - 3", "Rapport 13.2", "Version 3. finale", "2.3.4", "v1.29", ""] {
            assert!(!has_game_version(title), "{title}");
        }
    }
    #[test]
    fn version_du_jeu_plus_recente_que_les_donnees() {
        assert_eq!(game_version("Kiwi - Iop - 3.8.4.9 - Release").as_deref(), Some("3.8.4.9"));
        assert_eq!(game_version("Dofus 3.10"), Some("3.10".into()));
        assert_eq!(game_version("Kiwi"), None);
        for (game, data, newer) in [("3.8.5.1", "3.8.4.9", true), ("3.10.0.1", "3.9.9.9", true), ("3.8.4.9", "3.8.4.9", false), ("3.8", "3.8.4.9", false), ("3.7.1.1", "3.8.4.9", false)] {
            assert_eq!(newer_game(game, data), newer, "{game} {data}");
        }
    }
    #[test]
    fn retient_les_personnages_choisis() {
        let open = [w(1, "Kiwi - Iop - 3.8"), w(2, "Prune - Cra - 3.8"), w(3, "Dofus 3.8")];
        let old = ["Prune".to_string(), "Absent".into()];
        // Prune était choisie et ne l'est plus ; Absent n'est pas ouvert et reste retenu.
        assert_eq!(remember_choice(&old, &open, &[1, 3]), ["Absent", "Kiwi"]);
        assert_eq!(remember_choice(&old, &open, &[1, 2]), ["Absent", "Kiwi", "Prune"]);
    }
    #[test]
    fn un_texte_a_confier_ne_nomme_personne() {
        let names = ["Kiwi".to_string(), "Kiwi-Bleu".into(), "Prune".into(), "Élodie".into(), "Al".into(), " ".into()];
        assert_eq!(without_names("lu « kiwi-bleu : Sable Fin », PRUNE, C:\\Users\\élodie\\x", &names), "lu « … : Sable Fin », …, C:\\Users\\…\\x");
        assert_eq!(without_names("Alliage 3.8", &names), "Alliage 3.8", "trop court pour être sûr");
        // Sans accents, sans tiret, ou mal lus à l'écran.
        let names = ["Kiwi-Bleu".to_string(), "Prune".into(), "Mangue".into(), "Élodie".into(), "Mina".into()];
        for (told, expected) in [
            ("kiwi bleu, KiwiBleu, Kiwi‑Bleu et kiwi - bleu", "…, …, … et …"),
            ("C:\\Users\\Elodie\\x, chat|Kiwi_Bleu|3", "C:\\Users\\…\\x, chat|…|3"),
            ("lu « K1wl-Bieu : Sable Fin »", "lu « … : Sable Fin »"),
            ("lu « Mangve et Prvne »", "lu « … et … »"),
            ("lu « SableMangue Fin »", "lu « … Fin »"),
            // Les mots ordinaires restent.
            ("Npcap manque, bleu, kiwis, minable, minage", "Npcap manque, bleu, kiwis, minable, minage"),
            ("lu « Bleu de Prusse »\nmanque", "lu « Bleu de Prusse »\nmanque"),
            ("copie : 3 réussies sur 4, 120 ms en moyenne, 1 nom pas reconnu", "copie : 3 réussies sur 4, 120 ms en moyenne, 1 nom pas reconnu"),
            ("", ""),
        ] {
            assert_eq!(without_names(told, &names), expected);
        }
        // Un mot d'un objet du jeu n'est pas un nom mal lu, sauf si c'est exactement un nom.
        assert_eq!(without_names("lu « Sable Fin »", &["Sables".into(), "Fine".into()]), "lu « Sable Fin »");
        assert_eq!(without_names("lu « Sable Fin »", &["Sable".into()]), "lu « … Fin »");
        // Un nom de session Windows peut porter d'autres signes.
        for name in ["Prune (PC)", "prune&kiwi", "Prune #2", "Prune$"] {
            let told = format!("C:\\Users\\{}\\x, {name}", name.to_uppercase());
            assert_eq!(without_names(&told, &[name.into()]), "C:\\Users\\…\\x, …");
        }
        assert_eq!(without_names("prune&kiwis", &["prune&kiwi".into()]), "prune&kiwis", "mots entiers");
        assert_eq!(title_told("Kiwi-Bleu - Iop - 3.8.4.9 - Release"), "3.8.4.9, personnage");
        assert_eq!(title_told("Dofus 3.8.4.9"), "3.8.4.9, écran de connexion");
        assert_eq!(title_told("Dofus"), "sans version");
    }
    #[test]
    fn seul_un_personnage_jamais_vu_est_a_demander() {
        let open = [w(1, "Kiwi - Iop - 3.8"), w(2, "Prune - Cra - 3.8"), w(3, "Dofus 3.8")];
        let refused = refuse_choice(&["Mangue".into(), "Kiwi".into()], &open, &[1]);
        assert_eq!(refused, ["Mangue", "Prune"], "Kiwi vient d'être coché");
        assert_eq!(refuse_choice(&refused, &open, &[1]), ["Mangue", "Prune"], "une seule fois chacun");
        let known = ["Kiwi".to_string()];
        let ask = |title| to_ask(&w(9, title), &known, &refused);
        assert!(!ask("Kiwi - Iop - 3.8") && !ask("Prune - Cra - 3.8"));
        assert!(!ask("Dofus 3.8"), "pas encore connecté");
        assert!(ask("Fraise - Sram - 3.8"));
    }
    #[test]
    fn fenetres_suivies() {
        let open = [w(1, "Kiwi - Iop - 3.8"), w(2, "Prune - Cra - 3.8"), w(3, "Notes Python 3.12"), w(4, "Mangue - Eni - 3.8")];
        // 1 choisie ; 2 vue et refusée, même si son personnage est retenu ; 4 ouverte depuis, personnage retenu.
        let choice = Choice { chosen: vec![1], seen: vec![1, 2, 3] };
        let known = ["Kiwi".to_string(), "Prune".into(), "Mangue".into()];
        assert_eq!([1, 2, 3, 4].map(|i| choice.follows(&open[i - 1], &known)), [true, false, false, true]);
        // Ouverte depuis et inconnue : à proposer.
        let new = w(5, "Fraise - Sram - 3.8");
        assert!(!choice.follows(&new, &known) && choice.is_new(&new, &known));
        assert!(!choice.is_new(&open[3], &known) && !choice.is_new(&open[1], &known));
    }
    #[test]
    fn une_page_web_n_est_pas_un_personnage() {
        let (known, refused) = (["Kiwi-Bleu".to_string()], ["Prune".to_string()]);
        let ask = |title, process| to_ask(&of(1, title, Program::of(process)), &known, &refused);
        let follows = |title, process| Choice::default().follows(&of(1, title, Program::of(process)), &known);
        let (page, game) = ("Kiwi-Bleu - Guide 3.8 - Navigateur", "Kiwi-Bleu - Iop - 3.8.4.9 - Release");
        assert!(!follows(page, "navigateur.exe") && !ask(page, "navigateur.exe"), "ni suivie, ni demandée");
        assert!(follows(game, "Dofus.exe") && !ask(game, "Dofus.exe"));
        // Programme caché : jamais suivi d'office, jamais passé sous silence, sauf s'il a déjà été refusé.
        assert!(!follows(game, "") && ask(game, "") && ask("Mangue - Eni - 3.8.4.9", ""));
        assert!(!ask("Prune - Cra - 3.8.4.9", "") && !ask("Dofus 3.8.4.9", ""));
        // Une fois cochée par le joueur, elle est suivie, quel que soit son programme.
        let choice = Choice { chosen: vec![1], seen: vec![1] };
        assert!(choice.follows(&of(1, game, Program::Hidden), &known));
        // Décocher la page ne retire pas le personnage de la mémoire.
        assert_eq!(remember_choice(&known, &[of(1, page, Program::Other)], &[]), known);
        assert!(remember_choice(&known, &[of(1, game, Program::Hidden)], &[]).is_empty());
    }
    #[test]
    fn l_ordre_garde_les_absents() {
        let old = ["A".to_string(), "B".into(), "C".into()];
        assert_eq!(merge_order(&old, vec!["C".into(), "A".into()]), ["C", "A", "B"]);
    }
    #[test]
    fn aucun_compte() {
        assert_eq!(step(&[], None, None, true), None);
    }
}
