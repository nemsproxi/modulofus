//! Écoute passive du trafic de Dofus avec Npcap, le pilote qu'utilise aussi Wireshark. Rien n'est jamais envoyé.
//! Npcap s'installe à part : sans lui, l'écoute est simplement indisponible.

use modulofus_core::mishap::attempt;
use modulofus_core::wire::{self, Segment};
use std::collections::HashSet;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::{ptr, thread, time::Duration};
use windows::core::{s, w, PCSTR};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6TABLE_OWNER_PID, MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH};

/// Carte réseau, telle que Npcap la décrit.
#[repr(C)]
struct Device {
    next: *mut Device,
    name: *const c_char,
    description: *const c_char,
    addresses: *const c_void,
    flags: c_uint,
}
const LOOPBACK: c_uint = 1;
const STATUS: c_uint = 0x30;
const DISCONNECTED: c_uint = 0x20;

#[repr(C)]
struct Header {
    seconds: i32,
    micros: i32,
    kept: c_uint,
    length: c_uint,
}
#[repr(C)]
struct Program {
    length: c_uint,
    code: *mut c_void,
}

type Handle = *mut c_void;

/// Fonctions de Npcap, cherchées au moment de s'en servir.
struct Npcap {
    library: HMODULE,
    list: unsafe extern "C" fn(*mut *mut Device, *mut c_char) -> c_int,
    free: unsafe extern "C" fn(*mut Device),
    open: unsafe extern "C" fn(*const c_char, c_int, c_int, c_int, *mut c_char) -> Handle,
    compile: unsafe extern "C" fn(Handle, *mut Program, *const c_char, c_int, c_uint) -> c_int,
    filter: unsafe extern "C" fn(Handle, *mut Program) -> c_int,
    free_code: unsafe extern "C" fn(*mut Program),
    next: unsafe extern "C" fn(Handle, *mut *const Header, *mut *const u8) -> c_int,
    /// Propre à Windows : combien d'octets attendre avant de les donner.
    least: unsafe extern "C" fn(Handle, c_int) -> c_int,
    link: unsafe extern "C" fn(Handle) -> c_int,
    close: unsafe extern "C" fn(Handle),
}
// Des adresses de fonctions, utilisables depuis n'importe quel fil. Chaque fil a sa propre écoute.
unsafe impl Send for Npcap {}
unsafe impl Sync for Npcap {}

impl Drop for Npcap {
    fn drop(&mut self) {
        unsafe {
            let _ = FreeLibrary(self.library);
        }
    }
}

impl Npcap {
    // Les types visés sont ceux des champs, écrits juste au-dessus.
    #[allow(clippy::missing_transmute_annotations)]
    fn load() -> Option<Self> {
        unsafe {
            // Chemin complet : aucune autre bibliothèque du même nom ne peut être chargée à sa place.
            let library = LoadLibraryExW(w!("C:\\Windows\\System32\\Npcap\\wpcap.dll"), None, LOAD_WITH_ALTERED_SEARCH_PATH).ok()?;
            let find = |name: PCSTR| GetProcAddress(library, name);
            // Le type de chaque fonction est celui de la documentation de libpcap.
            macro_rules! function {
                ($name:literal) => {
                    match find(s!($name)) {
                        Some(f) => std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(f),
                        None => {
                            let _ = FreeLibrary(library);
                            return None;
                        }
                    }
                };
            }
            Some(Self {
                library,
                list: function!("pcap_findalldevs"),
                free: function!("pcap_freealldevs"),
                open: function!("pcap_open_live"),
                compile: function!("pcap_compile"),
                filter: function!("pcap_setfilter"),
                free_code: function!("pcap_freecode"),
                next: function!("pcap_next_ex"),
                least: function!("pcap_setmintocopy"),
                link: function!("pcap_datalink"),
                close: function!("pcap_close"),
            })
        }
    }

    /// Cartes réseau branchées.
    fn devices(&self) -> Result<Vec<CString>, String> {
        let mut first: *mut Device = ptr::null_mut();
        let mut error = [0 as c_char; 256];
        let mut out = Vec::new();
        unsafe {
            if (self.list)(&mut first, error.as_mut_ptr()) != 0 {
                return Err(CStr::from_ptr(error.as_ptr()).to_string_lossy().into_owned());
            }
            let mut at = first;
            while let Some(device) = at.as_ref() {
                let plugged = device.flags & LOOPBACK == 0 && device.flags & STATUS != DISCONNECTED;
                if plugged && !device.addresses.is_null() && !device.name.is_null() {
                    out.push(CStr::from_ptr(device.name).to_owned());
                }
                at = device.next;
            }
            (self.free)(first);
        }
        Ok(out)
    }

    /// Écoute une carte jusqu'à l'arrêt ou une erreur, dont la raison est rendue.
    fn listen(&self, name: &CStr, stop: &AtomicBool, out: &mpsc::Sender<Segment>, started: impl FnOnce()) -> Result<(), String> {
        let mut error = [0 as c_char; 256];
        unsafe {
            // Sans « promiscuous » : seulement le trafic de ce PC.
            let handle = (self.open)(name.as_ptr(), 262_144, 0, 250, error.as_mut_ptr());
            if handle.is_null() {
                return Err(CStr::from_ptr(error.as_ptr()).to_string_lossy().into_owned());
            }
            // Sinon Npcap garde chaque message jusqu'à un quart de seconde : le prix de l'objet cliqué arriverait plus tard.
            (self.least)(handle, 0);
            let link = (self.link)(handle);
            // Un VPN peut donner de l'IP sans enveloppe Ethernet : parler de VLAN y serait refusé.
            let port = wire::PORT;
            let filter = if link == 1 { format!("tcp port {port} or (vlan and tcp port {port})") } else { format!("tcp port {port}") };
            let filter = CString::new(filter).unwrap_or_default();
            let mut program = Program { length: 0, code: ptr::null_mut() };
            let ready = (self.compile)(handle, &mut program, filter.as_ptr(), 1, u32::MAX) == 0 && {
                let set = (self.filter)(handle, &mut program) == 0;
                (self.free_code)(&mut program);
                set
            };
            if !ready {
                (self.close)(handle);
                return Err("filtre refusé".into());
            }
            started();
            while !stop.load(Ordering::Relaxed) {
                let (mut header, mut data) = (ptr::null(), ptr::null());
                match (self.next)(handle, &mut header, &mut data) {
                    1 => {
                        let packet = std::slice::from_raw_parts(data, (*header).kept as usize);
                        // Un paquet impossible ne doit pas rendre cette carte sourde.
                        if let Some(segment) = attempt(|| wire::segment(link, packet)).flatten() {
                            if out.send(segment).is_err() {
                                break;
                            }
                        }
                    }
                    0 => {} // rien pendant ce quart de seconde
                    _ => break,
                }
            }
            (self.close)(handle);
        }
        Ok(())
    }
}

/// Npcap est-il installé ?
pub fn installed() -> bool {
    std::path::Path::new("C:\\Windows\\System32\\Npcap\\wpcap.dll").exists()
}

/// Écoute en cours sur toutes les cartes réseau. S'arrête quand on la lâche.
pub struct Ear {
    stop: Arc<AtomicBool>,
    /// Cartes écoutées en ce moment, et dernière erreur.
    active: Arc<AtomicUsize>,
    error: Arc<Mutex<Option<String>>>,
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Ear {
    /// Raison pour laquelle aucune carte réseau n'est écoutée.
    pub fn deaf(&self) -> Option<String> {
        if self.active.load(Ordering::Relaxed) > 0 {
            return None;
        }
        let error = self.error.lock().unwrap_or_else(|e| e.into_inner()).clone();
        Some(error.map_or("Npcap ne voit aucune carte réseau.".into(), |e| format!("Npcap n'arrive pas à écouter le réseau : {e}")))
    }

    pub fn open() -> Result<(Self, mpsc::Receiver<Segment>), String> {
        let npcap = Arc::new(Npcap::load().ok_or("Npcap n'a pas pu être chargé. Réinstalle-le depuis npcap.com.")?);
        npcap.devices().map_err(|e| format!("Npcap ne donne pas accès au réseau : {e}"))?;
        let stop = Arc::new(AtomicBool::new(false));
        let (out, segments) = mpsc::channel();
        let (active, error) = (Arc::new(AtomicUsize::new(0)), Arc::new(Mutex::new(None)));
        let ear = Self { stop: stop.clone(), active: active.clone(), error: error.clone() };
        let ended = stop;
        thread::spawn(move || {
            let open: Arc<Mutex<HashSet<CString>>> = Arc::default();
            // Le Wi-Fi, un câble ou un VPN peuvent apparaître en cours de partie.
            while !ended.load(Ordering::Relaxed) {
                for name in npcap.devices().unwrap_or_default() {
                    if !open.lock().unwrap_or_else(|e| e.into_inner()).insert(name.clone()) {
                        continue;
                    }
                    let (npcap, ended, out, open) = (npcap.clone(), ended.clone(), out.clone(), open.clone());
                    let (active, error) = (active.clone(), error.clone());
                    thread::spawn(move || {
                        let mut listening = false;
                        let result = npcap.listen(&name, &ended, &out, || {
                            listening = true;
                            active.fetch_add(1, Ordering::Relaxed);
                        });
                        if listening {
                            active.fetch_sub(1, Ordering::Relaxed);
                        }
                        if let Err(e) = result {
                            *error.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
                        }
                        open.lock().unwrap_or_else(|e| e.into_inner()).remove(&name);
                    });
                }
                for _ in 0..40 {
                    if ended.load(Ordering::Relaxed) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(250));
                }
            }
        });
        Ok((ear, segments))
    }
}

/// Programme qui tient une connexion vers Dofus, d'après son port sur ce PC.
pub fn owner(local: u16) -> Option<u32> {
    let table = |family: u32| -> Option<Vec<u64>> {
        let mut size = 0;
        unsafe {
            GetExtendedTcpTable(None, &mut size, false, family, TCP_TABLE_OWNER_PID_ALL, 0);
            // De quoi absorber quelques connexions de plus. En mots de 8 octets, pour l'alignement.
            size += 4096;
            let mut data = vec![0u64; size as usize / 8 + 1];
            (GetExtendedTcpTable(Some(data.as_mut_ptr().cast()), &mut size, false, family, TCP_TABLE_OWNER_PID_ALL, 0) == 0).then_some(data)
        }
    };
    // Les ports sont écrits à l'envers dans les deux premiers octets.
    let port = |raw: u32| u16::from_be(raw as u16);
    let is = |mine: u32, theirs: u32| port(mine) == local && port(theirs) == wire::PORT;
    unsafe {
        if let Some(data) = table(u32::from(AF_INET.0)) {
            let t = data.as_ptr().cast::<MIB_TCPTABLE_OWNER_PID>();
            let rows = std::slice::from_raw_parts((*t).table.as_ptr(), (*t).dwNumEntries as usize);
            if let Some(row) = rows.iter().find(|r| is(r.dwLocalPort, r.dwRemotePort)) {
                // Zéro : connexion qui se ferme, sans propriétaire.
                return Some(row.dwOwningPid).filter(|p| *p != 0);
            }
        }
        let data = table(u32::from(AF_INET6.0))?;
        let t = data.as_ptr().cast::<MIB_TCP6TABLE_OWNER_PID>();
        let rows = std::slice::from_raw_parts((*t).table.as_ptr(), (*t).dwNumEntries as usize);
        rows.iter().find(|r| is(r.dwLocalPort, r.dwRemotePort)).map(|r| r.dwOwningPid).filter(|p| *p != 0)
    }
}
