//! Fichiers de réglages : lecture prudente et écriture sans risque de fichier à moitié écrit.

use serde::{Deserialize, Deserializer, Serialize};
use std::{fs, io, path::{Path, PathBuf}, thread::sleep, time::Duration};

pub struct Loaded<T> {
    /// `None` : fichier absent, abîmé ou inaccessible.
    pub value: Option<T>,
    pub warning: Option<String>,
    /// Faux si le fichier existe mais n'a pas pu être lu : il ne faut pas l'écraser.
    pub writable: bool,
}

/// Au-delà, une heure lue dans un fichier abîmé ferait déborder chaque calcul d'âge.
const FAR: i64 = 1 << 40;

/// Pour chaque heure ou durée enregistrée, en secondes.
pub(crate) fn moment<'de, D: Deserializer<'de>>(from: D) -> Result<i64, D::Error> {
    i64::deserialize(from).map(|at| at.clamp(-FAR, FAR))
}
pub(crate) fn moment_or_none<'de, D: Deserializer<'de>>(from: D) -> Result<Option<i64>, D::Error> {
    Option::<i64>::deserialize(from).map(|at| at.map(|at| at.clamp(-FAR, FAR)))
}

/// Lit un fichier, avec un peu de patience : un antivirus ou une sauvegarde peut le bloquer un court instant.
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    for _ in 0..5 {
        match fs::read(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => sleep(Duration::from_millis(60)),
            result => return result,
        }
    }
    fs::read(path)
}

/// Où mettre de côté un fichier abîmé. Celui d'une fois précédente contient peut-être tout l'historique : il reste.
fn aside(path: &Path) -> PathBuf {
    let name = |n: u32| path.with_extension(if n == 1 { "abime.json".into() } else { format!("abime-{n}.json") });
    (1..20).map(name).find(|p| !p.exists()).unwrap_or_else(|| name(20))
}

/// Lit un fichier. S'il est abîmé, il est mis de côté sous le nom « ….abime.json ».
pub fn load<T>(path: &Path, parse: impl Fn(&str) -> Result<T, String>) -> Loaded<T> {
    let bytes = match read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Loaded { value: None, warning: None, writable: true },
        Err(e) => {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let warning = format!("{name} est inaccessible ({e}). Rien ne sera enregistré : relance ModuloFus.");
            return Loaded { value: None, warning: Some(warning), writable: false };
        }
    };
    let parsed = String::from_utf8(bytes).map_err(|_| "Ce fichier est illisible.".to_string()).and_then(|t| parse(&t));
    match parsed {
        Ok(value) => Loaded { value: Some(value), warning: None, writable: true },
        Err(reason) => {
            let backup = aside(path);
            let kept = fs::rename(path, &backup).is_ok();
            let end = if kept {
                format!(" L'ancien fichier est gardé : {}", backup.display())
            } else {
                " Rien ne sera enregistré pour ne pas l'effacer.".into()
            };
            let warning = format!("{reason} Les valeurs de départ sont utilisées.{end}");
            Loaded { value: None, warning: Some(warning), writable: kept }
        }
    }
}

/// Écrit à côté puis renomme.
pub fn save(path: &Path, value: &impl Serialize) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let draft = path.with_extension("tmp");
    let text = serde_json::to_string_pretty(value)?;
    let write = || fs::write(&draft, &text).and_then(|()| fs::rename(&draft, path));
    // Même patience qu'à la lecture : un achat ou une vente qui ne s'écrit pas serait perdu.
    for _ in 0..4 {
        if write().is_ok() {
            return Ok(());
        }
        sleep(Duration::from_millis(60));
    }
    write()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_fichier_bloque_un_instant_est_quand_meme_ecrit() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("ventes.json");
        // Un dossier à la place du brouillon, comme un fichier tenu par un antivirus.
        fs::create_dir(path.with_extension("tmp")).unwrap();
        assert!(save(&path, &1).is_err(), "bloqué pour de bon");
        let draft = path.with_extension("tmp");
        let release = std::thread::spawn(move || {
            sleep(Duration::from_millis(100));
            fs::remove_dir(draft).unwrap();
        });
        assert!(save(&path, &2).is_ok());
        release.join().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "2");
    }
}
