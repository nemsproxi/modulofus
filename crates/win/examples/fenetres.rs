//! Liste les fenêtres de ModuloFus et leur place, pour le lancement de contrôle avant chaque publication.
//! Une fenêtre s'ouvre avec 200 points de haut, puis prend la hauteur de son contenu, toujours plus grande : c'est la
//! preuve que sa page s'est affichée.
//! `cargo run -p modulofus-win --example fenetres -- 13` échoue s'il y en a moins de 13.
//!
//! Ensuite, en moins d'une minute, pèse l'appli et ses pages : tout ouvert, puis sans la chasse au trésor, puis tout masqué,
//! et enfin une fenêtre rouverte. Les lignes commencent par « [poids] ». Rien de cette partie ne peut faire échouer le contrôle.

#[cfg(windows)]
fn main() {
    use modulofus_win::{game, snap};
    let least: Option<usize> = std::env::args().nth(1).and_then(|n| n.parse().ok());
    let screens = game::screens();
    println!("écrans {screens:?}");
    let windows = game::list(|p| p.eq_ignore_ascii_case(poids::APP));
    let (mut seen, mut shut, mut bar) = (0, poids::Shut::default(), None);
    for w in &windows {
        let Some(r) = snap::rect(w.id) else { continue };
        let below = screens.first().is_some_and(|s| r.y + r.h > s.y + s.h);
        println!("{} {}x{} en {},{}{}", w.title, r.w, r.h, r.x, r.y, if below { " dépasse en bas" } else { "" });
        // La barre principale est étroite ; la petite fenêtre de prix, entre les deux, ne compte pas.
        let shown = (r.w > 250 || r.w < 100) && r.h >= 230;
        seen += usize::from(shown);
        match shown {
            true if r.w < 100 => bar = Some(w.id),
            // La seule page qui n'est pas de nous.
            true if w.title.starts_with("Chasse") => shut.hunt.push(w.id),
            true => shut.modules.push(w.id),
            false => {}
        }
    }
    println!("{seen} fenêtres");
    if seen < least.unwrap_or(1) {
        std::process::exit(1);
    }
    // Seulement pour le contrôle : lancé à la main, l'exemple ne ferme pas les fenêtres du joueur.
    if least.is_some() {
        poids::weigh(&shut, bar);
    }
}

#[cfg(windows)]
mod poids {
    use modulofus_win::{game, reader};
    use std::collections::{BTreeMap, BTreeSet};
    use std::mem::{size_of, size_of_val};
    use std::process::{Command, Stdio};
    use std::thread::sleep;
    use std::time::{Duration, Instant};
    use windows::core::{Owned, PWSTR};
    use windows::Wdk::System::Threading::{NtQueryInformationProcess, PROCESSINFOCLASS};
    use windows::Win32::Foundation::{FILETIME, HANDLE, HWND, LPARAM, UNICODE_STRING, WPARAM};
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX, PROCESS_MEMORY_COUNTERS_EX2};
    use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

    pub const APP: &str = "modulofus.exe";

    /// Fenêtres à fermer pendant la pesée.
    #[derive(Default)]
    pub struct Shut {
        pub hunt: Vec<isize>,
        pub modules: Vec<isize>,
    }

    /// Un programme. Mémoire en octets, temps de processeur en dixièmes de microseconde.
    struct Weight {
        pid: u32,
        /// Son nom, et pour une partie de WebView2 son rôle.
        name: String,
        /// Présente en mémoire vive, parts communes comprises.
        working: usize,
        /// La même sans ces parts. Zéro : ce Windows ne le dit pas.
        own: usize,
        /// Réservée, en mémoire vive ou sur le disque.
        private: usize,
        cpu: u64,
    }

    /// L'appli et tout ce qu'elle a lancé : numéro et nom.
    fn family() -> Vec<(u32, String)> {
        let mut all: Vec<(u32, u32, String)> = Vec::new();
        unsafe {
            let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return Vec::new() };
            let list = Owned::new(list);
            let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(*list, &mut entry).is_ok();
            while more {
                let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
                all.push((entry.th32ProcessID, entry.th32ParentProcessID, String::from_utf16_lossy(&entry.szExeFile[..end])));
                more = Process32NextW(*list, &mut entry).is_ok();
            }
        }
        let mut kept: Vec<(u32, String)> = all.iter().filter(|p| p.2.eq_ignore_ascii_case(APP)).map(|p| (p.0, p.2.clone())).collect();
        let mut at = 0;
        while at < kept.len() {
            let parent = kept[at].0;
            let new: Vec<_> = all.iter().filter(|p| p.1 == parent && !kept.iter().any(|k| k.0 == p.0)).map(|p| (p.0, p.2.clone())).collect();
            kept.extend(new);
            at += 1;
        }
        kept
    }

    /// Ligne de commande d'un programme (`ProcessCommandLineInformation`, depuis Windows 8.1).
    unsafe fn command(process: HANDLE) -> Option<String> {
        const COMMAND_LINE: PROCESSINFOCLASS = PROCESSINFOCLASS(60);
        // En mots de 8 octets, pour l'alignement. Le texte suit sa description.
        let mut buffer = vec![0u64; 8192];
        let mut used = 0;
        let size = size_of_val(&buffer[..]) as u32;
        NtQueryInformationProcess(process, COMMAND_LINE, buffer.as_mut_ptr().cast(), size, &mut used).is_ok().then(|| {
            let text = &*buffer.as_ptr().cast::<UNICODE_STRING>();
            if text.Buffer.is_null() {
                return String::new();
            }
            String::from_utf16_lossy(std::slice::from_raw_parts(text.Buffer.0, usize::from(text.Length) / 2))
        })
    }

    /// « page », « dessin »… d'après la ligne de commande de WebView2.
    fn role(command: &str) -> String {
        let option = |name: &str| command.split(name).nth(1).map(|rest| rest.split([' ', '"']).next().unwrap_or_default());
        match option("--type=") {
            None => "navigateur".into(),
            Some("renderer") => "page".into(),
            Some("gpu-process") => "dessin".into(),
            Some("utility") => format!("outil {}", option("--utility-sub-type=").and_then(|s| s.rsplit('.').next()).unwrap_or("?")),
            Some(other) => other.into(),
        }
    }

    fn look(pid: u32, name: String) -> Option<Weight> {
        unsafe {
            let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
            let name = if name.eq_ignore_ascii_case(APP) { name } else { command(*process).map_or(name, |c| format!("WebView2 {}", role(&c))) };
            let mut memory = PROCESS_MEMORY_COUNTERS_EX2::default();
            // Un Windows plus ancien ne connaît que le début de cette fiche.
            let known = [size_of_val(&memory), size_of::<PROCESS_MEMORY_COUNTERS_EX>()].into_iter().any(|size| {
                memory.cb = size as u32;
                K32GetProcessMemoryInfo(*process, (&raw mut memory).cast(), size as u32).as_bool()
            });
            if !known {
                return None;
            }
            let [mut created, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
            GetProcessTimes(*process, &mut created, &mut exit, &mut kernel, &mut user).ok()?;
            let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
            Some(Weight { pid, name, working: memory.WorkingSetSize, own: memory.PrivateWorkingSetSize, private: memory.PrivateUsage.max(memory.PagefileUsage), cpu: ticks(kernel) + ticks(user) })
        }
    }

    fn all() -> Vec<Weight> {
        family().into_iter().filter_map(|(pid, name)| look(pid, name)).collect()
    }

    /// Mémoire maintenant, et temps de processeur pendant `time`.
    fn over(what: &str, time: Duration) {
        let (start, before) = (Instant::now(), all());
        sleep(time);
        let (after, spent) = (all(), start.elapsed().as_secs_f64());
        let mb = |of: fn(&Weight) -> usize, list: &[&Weight]| list.iter().map(|w| of(w)).sum::<usize>() as f64 / 1e6;
        let used = |w: &Weight| w.cpu.saturating_sub(before.iter().find(|b| b.pid == w.pid).map_or(0, |b| b.cpu));
        let cpu = |list: &[&Weight]| list.iter().map(|w| used(w)).sum::<u64>() as f64 / 1e7;
        let mut groups: BTreeMap<&str, Vec<&Weight>> = BTreeMap::new();
        after.iter().for_each(|w| groups.entry(&w.name).or_default().push(w));
        for (name, list) in groups.into_iter().chain([("total", after.iter().collect())]) {
            println!(
                "[poids] {what} | {name} x{} | vive {:.0} Mo, dont à soi {:.0} | réservée {:.0} Mo | processeur {:.2} s sur {spent:.0} s, {:.1} % d'un cœur",
                list.len(), mb(|w| w.working, &list), mb(|w| w.own, &list), mb(|w| w.private, &list), cpu(&list), 100.0 * cpu(&list) / spent
            );
        }
        // Une seule page occupée ne se verrait pas dans la somme.
        let mut top: Vec<&Weight> = after.iter().collect();
        top.sort_by_key(|w| std::cmp::Reverse(used(w)));
        let busiest: Vec<String> = top.iter().take(4).map(|w| format!("{} n° {} {:.0} ms", w.name, w.pid, used(w) as f64 / 1e4)).collect();
        println!("[poids] {what} | les plus occupés : {}", busiest.join(", "));
    }

    /// Comme un clic sur la croix.
    fn close(windows: &[isize]) {
        for id in windows {
            let _ = unsafe { PostMessageW(Some(HWND(*id as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
    }

    /// Quelque chose est dessiné dans cette fenêtre : une page vide n'a qu'une couleur ou deux.
    fn drawn(id: isize) -> bool {
        let Some(shot) = reader::capture(id, None) else { return false };
        shot.image.pixels.as_chunks::<4>().0.iter().step_by(7).collect::<BTreeSet<_>>().len() > 8
    }

    fn wait(most: Duration, ok: impl Fn() -> bool) -> Option<u128> {
        let start = Instant::now();
        while start.elapsed() < most {
            if ok() {
                return Some(start.elapsed().as_millis());
            }
            sleep(Duration::from_millis(2));
        }
        None
    }

    /// Relancer l'appli montre la barre, masquée depuis longtemps : combien de temps reste-t-elle vide ?
    /// `all` : les fenêtres masquées. Au premier lancement, la barre s'ouvre avec l'accueil : sa largeur ne la désigne pas.
    fn reopen(all: &[isize]) {
        // Une appli tombée entre-temps ne doit pas être relancée : le contrôle qui suit doit le voir.
        let Some((pid, _)) = family().into_iter().next().filter(|_| all.iter().any(|w| game::exists(*w))) else {
            return println!("[poids] réouverture | pas mesurée : l'appli n'est plus là");
        };
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let known = unsafe {
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map(|p| Owned::new(p)).and_then(|p| QueryFullProcessImageNameW(*p, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len))
        };
        if let Err(e) = known {
            return println!("[poids] réouverture | pas mesurée : {e}");
        }
        let quiet = Command::new(String::from_utf16_lossy(&path[..len as usize])).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        let shown = quiet.ok().and_then(|_| wait(Duration::from_secs(3), || all.iter().any(|w| game::visible(*w))));
        let bar = all.iter().find(|w| game::visible(**w));
        let full = shown.zip(bar).and_then(|(_, bar)| wait(Duration::from_secs(3), || drawn(*bar)));
        println!("[poids] réouverture | barre visible après {shown:?} ms, dessinée {full:?} ms plus tard");
    }

    pub fn weigh(shut: &Shut, bar: Option<isize>) {
        let seconds = Duration::from_secs;
        let folder = std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_default().join("fr.modulofus.app");
        match std::fs::read_to_string(folder.join("demarrage.txt")) {
            Ok(text) => text.lines().for_each(|line| println!("[poids] lancement | {line}")),
            Err(e) => println!("[poids] lancement | pas de mesure : {e}"),
        }
        over("tout ouvert", seconds(6));
        close(&shut.hunt);
        // Le temps que ce site se mette au repos : ce qui travaille encore ensuite vient de nos pages.
        sleep(seconds(10));
        over("chasse au trésor au repos", seconds(5));
        // Au bout de huit secondes, et d'un tour de surveillance, une page masquée se met au repos. Le faire coûte un moment :
        // la seconde pesée dit si ça dure.
        close(&shut.modules);
        close(bar.as_slice());
        sleep(seconds(8));
        over("tout masqué, mise au repos", seconds(5));
        sleep(seconds(9));
        over("tout masqué, au repos depuis longtemps", seconds(5));
        let all: Vec<isize> = shut.modules.iter().copied().chain(bar).collect();
        reopen(&all);
    }
}

#[cfg(not(windows))]
fn main() {}
