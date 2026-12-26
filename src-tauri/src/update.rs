//! Vérifie, télécharge et installe les nouvelles versions, sans jamais interrompre une partie.

use modulofus_core::mishap::{attempt, forever};
use modulofus_update::{self as server, Release, When};
use modulofus_win::engine::{App, Update};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{mpsc, Arc, Mutex};
use std::{fs, thread, time::Duration};
use tauri::{AppHandle, Manager, State};

const LOG: &str = include_str!("../../CHANGELOG.md");
const EVERY: Duration = Duration::from_secs(6 * 3600);

pub struct Updater {
    ask: mpsc::Sender<()>,
    found: Mutex<Option<Release>>,
    /// Installeur vérifié, prêt à lancer.
    ready: Mutex<Option<(Release, PathBuf)>>,
}

impl Updater {
    fn found(&self) -> Option<Release> {
        self.found.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn ready(&self) -> Option<(Release, PathBuf)> {
        self.ready.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

pub fn start(handle: &AppHandle, app: &Arc<App>) {
    app.greet(server::changes(LOG, app.version()));
    let (ask, asked) = mpsc::channel();
    handle.manage(Updater { ask, found: Mutex::new(None), ready: Mutex::new(None) });
    let (handle, app) = (handle.clone(), app.clone());
    thread::spawn(move || forever(|| {
        // Une erreur ici ne doit pas retélécharger la mise à jour sans attendre.
        let checked = attempt(|| check(&handle, &app)).unwrap_or_else(|| Err("la recherche s'est arrêtée, nouvel essai plus tard".into()));
        if let Err(reason) = checked {
            app.set_update(Update::Failed { reason });
        }
        let _ = asked.recv_timeout(EVERY);
    }));
}

fn check(handle: &AppHandle, app: &Arc<App>) -> Result<(), String> {
    let updater = handle.state::<Updater>();
    app.set_update(Update::Checking);
    let Some(release) = server::latest()?.filter(|r| server::is_newer(&r.version, app.version())) else {
        app.set_update(Update::UpToDate);
        return Ok(());
    };
    *updater.found.lock().unwrap_or_else(|e| e.into_inner()) = Some(release.clone());
    if !app.settings().auto_update {
        app.set_update(Update::Available { version: release.version });
        return Ok(());
    }
    prepare(handle, app, &release)?;
    if timing(app, &release) == When::Now {
        install(handle, app)?;
    }
    Ok(())
}

fn timing(app: &App, release: &Release) -> When {
    let s = app.settings();
    server::when(&release.version, s.auto_update, app.starting(), s.update_attempt.as_deref())
}

/// Télécharge et vérifie l'installeur, si ce n'est pas déjà fait.
fn prepare(handle: &AppHandle, app: &App, release: &Release) -> Result<(), String> {
    let updater = handle.state::<Updater>();
    if updater.ready().is_none_or(|(r, _)| r != *release) {
        app.set_update(Update::Downloading { version: release.version.clone() });
        let content = server::download(release)?;
        let folder = handle.path().app_local_data_dir().map_err(|e| e.to_string())?.join("maj");
        // Le dossier ne garde que le dernier installeur.
        let _ = fs::remove_dir_all(&folder);
        let file = folder.join(format!("ModuloFus_{}-setup.exe", release.version));
        fs::create_dir_all(&folder).and_then(|_| fs::write(&file, content)).map_err(|e| {
            format!("La mise à jour n'a pas pu être enregistrée ({e}).")
        })?;
        *updater.ready.lock().unwrap_or_else(|e| e.into_inner()) = Some((release.clone(), file));
    }
    let failed_before = app.settings().update_attempt.as_deref() == Some(&release.version);
    app.set_update(Update::Ready { version: release.version.clone(), failed_before });
    Ok(())
}

/// Lance l'installeur. Le fichier est relu et vérifié juste avant : il a pu changer depuis le téléchargement.
fn run(app: &App, release: &Release, file: &Path, arguments: &[&str]) -> Result<(), String> {
    let content = fs::read(file).map_err(|e| format!("L'installeur est introuvable ({e})."))?;
    if !server::matches(&content, &release.sha256) {
        return Err("L'installeur a été modifié, il n'a pas été lancé.".into());
    }
    app.change(|s| s.update_attempt = Some(release.version.clone()));
    app.save();
    let started = Command::new(file).args(arguments).spawn();
    started.map(|_| ()).map_err(|e| format!("L'installeur n'a pas pu se lancer ({e})."))
}

/// Installe puis redémarre ModuloFus.
fn install(handle: &AppHandle, app: &App) -> Result<(), String> {
    let (release, file) = handle.state::<Updater>().ready().ok_or("Aucune mise à jour prête.")?;
    app.set_update(Update::Installing { version: release.version.clone() });
    // /P : simple barre de progression. /R : relance l'appli à la fin.
    run(app, &release, &file, &["/P", "/R", "/UPDATE"])?;
    handle.exit(0);
    Ok(())
}

/// À la fermeture : installe sans rien afficher ni redémarrer.
pub fn on_quit(handle: &AppHandle, app: &App) {
    let Some((release, file)) = handle.try_state::<Updater>().and_then(|u| u.ready()) else { return };
    let already = matches!(app.view().update, Update::Installing { .. });
    if !already && timing(app, &release) != When::OnRequest {
        let _ = run(app, &release, &file, &["/S", "/UPDATE"]);
    }
}

#[tauri::command]
pub async fn update_check(updater: State<'_, Updater>) -> Result<(), String> {
    updater.ask.send(()).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_install(handle: AppHandle) -> Result<(), String> {
    let work = move || {
        let app = handle.state::<Arc<App>>().inner().clone();
        let result = match handle.state::<Updater>().found() {
            Some(release) => prepare(&handle, &app, &release).and_then(|_| install(&handle, &app)),
            None => Err("Aucune mise à jour trouvée.".into()),
        };
        if let Err(reason) = result {
            app.set_update(Update::Failed { reason });
        }
    };
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_auto_update(app: State<'_, Arc<App>>, on: bool) -> Result<(), String> {
    app.change(|s| s.auto_update = on);
    Ok(())
}

#[tauri::command]
pub async fn dismiss_news(app: State<'_, Arc<App>>) -> Result<(), String> {
    app.dismiss_news();
    Ok(())
}
