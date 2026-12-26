//! Liste les fenêtres de ModuloFus et leur place, pour le lancement de contrôle avant chaque publication.
//! Une fenêtre s'ouvre avec 200 points de haut, puis prend la hauteur de son contenu, toujours plus grande : c'est la
//! preuve que sa page s'est affichée.
//! `cargo run -p modulofus-win --example fenetres -- 13` échoue s'il y en a moins de 13.
//!
//! Ensuite, en une demi-minute, pèse l'appli et ses pages : tout ouvert, puis les modules fermés d'un clic sur leur croix. Les
//! lignes commencent par « [poids] ». Rien de cette partie ne peut faire échouer le contrôle.

#[cfg(windows)]
fn main() {
    use modulofus_win::{game, snap};
    let least: Option<usize> = std::env::args().nth(1).and_then(|n| n.parse().ok());
    let screens = game::screens();
    println!("écrans {screens:?}");
    let windows = game::list(|p| p.eq_ignore_ascii_case(poids::APP));
    let (mut seen, mut modules) = (0, Vec::new());
    for w in &windows {
        let Some(r) = snap::rect(w.id) else { continue };
        let below = screens.first().is_some_and(|s| r.y + r.h > s.y + s.h);
        println!("{} {}x{} en {},{}{}", w.title, r.w, r.h, r.x, r.y, if below { " dépasse en bas" } else { "" });
        // La barre principale est étroite ; la petite fenêtre de prix, entre les deux, ne compte pas.
        let shown = (r.w > 250 || r.w < 100) && r.h >= 230;
        seen += usize::from(shown);
        modules.extend((shown && r.w > 250).then_some(w.id));
    }
    println!("{seen} fenêtres");
    if seen < least.unwrap_or(1) {
        std::process::exit(1);
    }
    // Seulement pour le contrôle : lancé à la main, l'exemple ne ferme pas les fenêtres du joueur.
    if least.is_some() {
        poids::weigh(&modules);
    }
}

#[cfg(windows)]
mod poids {
    use std::collections::BTreeMap;
    use std::mem::{size_of, size_of_val};
    use std::thread::sleep;
    use std::time::{Duration, Instant};
    use windows::core::Owned;
    use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, WPARAM};
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX, PROCESS_MEMORY_COUNTERS_EX2};
    use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

    pub const APP: &str = "modulofus.exe";

    /// Un programme. Mémoire en octets, temps de processeur en dixièmes de microseconde.
    struct Weight {
        pid: u32,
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

    fn look(pid: u32, name: String) -> Option<Weight> {
        unsafe {
            let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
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
        let cpu = |list: &[&Weight]| {
            let used: u64 = list.iter().map(|w| w.cpu.saturating_sub(before.iter().find(|b| b.pid == w.pid).map_or(0, |b| b.cpu))).sum();
            used as f64 / 1e7
        };
        let mut groups: BTreeMap<&str, Vec<&Weight>> = BTreeMap::new();
        after.iter().for_each(|w| groups.entry(&w.name).or_default().push(w));
        for (name, list) in groups.into_iter().chain([("total", after.iter().collect())]) {
            println!(
                "[poids] {what} | {name} x{} | vive {:.0} Mo, dont à soi {:.0} | réservée {:.0} Mo | processeur {:.2} s sur {spent:.0} s, {:.1} % d'un cœur",
                list.len(), mb(|w| w.working, &list), mb(|w| w.own, &list), mb(|w| w.private, &list), cpu(&list), 100.0 * cpu(&list) / spent
            );
        }
    }

    pub fn weigh(modules: &[isize]) {
        let folder = std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_default().join("fr.modulofus.app");
        match std::fs::read_to_string(folder.join("demarrage.txt")) {
            Ok(text) => text.lines().for_each(|line| println!("[poids] lancement | {line}")),
            Err(e) => println!("[poids] lancement | pas de mesure : {e}"),
        }
        over("tout ouvert", Duration::from_secs(10));
        for id in modules {
            let _ = unsafe { PostMessageW(Some(HWND(*id as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        sleep(Duration::from_secs(1));
        over("modules masqués à l'instant", Duration::from_secs(2));
        // Au bout de huit secondes, et d'un tour de surveillance, leurs pages rendent leur mémoire.
        sleep(Duration::from_secs(11));
        over("modules masqués, mémoire rendue", Duration::from_secs(5));
    }
}

#[cfg(not(windows))]
fn main() {}
