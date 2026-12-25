//! Serveur de ModuloFus : mises à jour, téléchargement vérifié et moment de l'installer, et prix partagés.

pub mod share;

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::Duration;

/// Seule origine acceptée pour un installeur.
pub const SERVER: &str = "https://partage.modulofus.workers.dev";
const MAX_SIZE: u64 = 100 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub url: String,
    pub sha256: String,
}

#[derive(Deserialize)]
struct RawRelease {
    version: String,
    #[serde(default)]
    notes: String,
    sha256: String,
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = version.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// Lit l'annonce du serveur. L'adresse de l'installeur n'en vient pas : elle est toujours celle du serveur.
pub fn parse(json: &str) -> Result<Release, String> {
    let raw: RawRelease = serde_json::from_str(json).map_err(|_| "Réponse du serveur illisible.")?;
    // Réécrit d'après les nombres lus : rien d'autre ne peut se glisser dans l'adresse.
    let version = numbers(&raw.version).ok_or("Numéro de version illisible.")?.map(|n| n.to_string()).join(".");
    if raw.sha256.len() != 64 || !raw.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("L'installeur ne peut pas être vérifié.".into());
    }
    Ok(Release { url: format!("{SERVER}/dl/{version}"), version, notes: raw.notes.replace('\r', ""), sha256: raw.sha256 })
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    matches!((numbers(candidate), numbers(current)), (Some(a), Some(b)) if a > b)
}

pub fn matches(content: &[u8], sha256: &str) -> bool {
    let hex: String = Sha256::digest(content).iter().map(|b| format!("{b:02x}")).collect();
    hex.eq_ignore_ascii_case(sha256)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// Tout de suite, puis redémarrer.
    Now,
    /// À la fermeture de l'appli, ou si le joueur le demande avant.
    OnQuit,
    /// Seulement si le joueur le demande.
    OnRequest,
}

/// `starting` : le joueur n'a pas encore choisi ses fenêtres. `attempted` : dernière version dont l'installation a
/// été lancée ; si on la propose encore, c'est qu'elle a échoué.
pub fn when(version: &str, auto: bool, starting: bool, attempted: Option<&str>) -> When {
    match (auto && attempted != Some(version), starting) {
        (false, _) => When::OnRequest,
        (true, true) => When::Now,
        (true, false) => When::OnQuit,
    }
}

/// Partie du CHANGELOG consacrée à une version.
pub fn changes(log: &str, version: &str) -> Option<String> {
    let lines = log.lines().skip_while(|l| l.trim() != format!("## {version}")).skip(1);
    let text = lines.take_while(|l| !l.starts_with("## ")).collect::<Vec<_>>().join("\n").trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .user_agent("ModuloFus")
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into()
}

/// Dernière version publiée. `None` si aucune ne l'est encore.
pub fn latest() -> Result<Option<Release>, String> {
    match agent().get(format!("{SERVER}/v1/version")).call() {
        Ok(mut r) => parse(&r.body_mut().read_to_string().map_err(|e| e.to_string())?).map(Some),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(ureq::Error::StatusCode(429)) => Err("Le serveur est très demandé, réessaie dans une heure.".into()),
        Err(e) => Err(format!("Le serveur de mises à jour est injoignable ({e}).")),
    }
}

/// Télécharge l'installeur et vérifie son empreinte.
pub fn download(release: &Release) -> Result<Vec<u8>, String> {
    fetch(&release.url, &release.sha256)
}

/// Installeur de Npcap, pris sur son site officiel : sa licence interdit de le fournir nous-mêmes. Relevé le 25/12/2026,
/// signé « Nmap Software LLC ». Tout autre fichier est refusé.
const NPCAP: (&str, &str) = ("https://npcap.com/dist/npcap-1.90.exe", "682b57e1c05ef375931975c9d6ded40888f4bfdf9f4b11571e654f962f1199b6");
pub fn npcap() -> Result<Vec<u8>, String> {
    fetch(NPCAP.0, NPCAP.1)
}

fn fetch(url: &str, sha256: &str) -> Result<Vec<u8>, String> {
    let mut response = agent().get(url).call().map_err(|e| format!("Téléchargement impossible ({e})."))?;
    let content = response.body_mut().with_config().limit(MAX_SIZE).read_to_vec();
    let content = content.map_err(|e| format!("Téléchargement interrompu ({e})."))?;
    if !matches(&content, sha256) {
        return Err("Le fichier téléchargé est abîmé, il n'a pas été installé.".into());
    }
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn lit_une_version_publiee() {
        let r = parse(&format!(r#"{{"version":"0.2.0","sha256":"{HASH}","size":12,"notes":"- Un truc\r\n- Deux","at":1}}"#)).unwrap();
        assert_eq!((r.version.as_str(), r.sha256.as_str(), r.notes.as_str()), ("0.2.0", HASH, "- Un truc\n- Deux"));
        assert_eq!(r.url, format!("{SERVER}/dl/0.2.0"));
    }
    #[test]
    fn refuse_une_annonce_douteuse() {
        for (version, sha256) in [("derniere", HASH), ("0.2", HASH), ("0.2.0/../../x", HASH), ("0.2.0", "abc"), ("0.2.0", &"z".repeat(64))] {
            assert!(parse(&format!(r#"{{"version":"{version}","sha256":"{sha256}"}}"#)).is_err(), "{version} {sha256}");
        }
        assert!(parse("{}").is_err() && parse("oups").is_err());
        assert_eq!(parse(&format!(r#"{{"version":"+0.02.0","sha256":"{HASH}"}}"#)).unwrap().version, "0.2.0", "jamais recopié tel quel");
    }
    #[test]
    fn annonce_coupee_ou_abimee() {
        let good = format!(r#"{{"version":"0.2.0","sha256":"{HASH}","notes":"- Été","at":1}}"#);
        for (cut, _) in good.char_indices() {
            assert!(parse(&good[..cut]).is_err(), "{cut}");
        }
        // Un signe remplacé, à chaque endroit : refusé, ou toujours une version, une empreinte et une adresse correctes.
        for (at, old) in good.char_indices() {
            for new in ['"', '9', '/', '.', '-', 'é', '\0', '}'] {
                let bad = format!("{}{new}{}", &good[..at], &good[at + old.len_utf8()..]);
                if let Ok(r) = parse(&bad) {
                    assert!(numbers(&r.version).is_some() && r.url == format!("{SERVER}/dl/{}", r.version), "{bad}");
                    assert!(r.sha256.len() == 64 && !matches(b"autre chose", &r.sha256), "{bad}");
                }
            }
        }
        assert!(parse(&format!(r#"{{"version":"99999999999.0.0","sha256":"{HASH}"}}"#)).is_err());
    }
    #[test]
    fn compare_les_versions() {
        for (new, old) in [("0.1.10", "0.1.9"), ("0.2.0", "0.1.99"), ("1.0.0", "0.9.9")] {
            assert!(is_newer(new, old) && !is_newer(old, new), "{new} {old}");
        }
        assert!(!is_newer("0.1.3", "0.1.3") && !is_newer("oups", "0.1.0") && !is_newer("0.2", "0.1.0"));
    }
    #[test]
    fn verifie_l_empreinte() {
        assert!(matches(b"abc", HASH) && matches(b"abc", &HASH.to_uppercase()));
        assert!(!matches(b"abd", HASH));
    }
    #[test]
    fn n_interrompt_jamais_une_partie() {
        let at = |auto, starting, attempted: Option<&str>| when("0.2.0", auto, starting, attempted);
        assert_eq!(at(true, true, None), When::Now);
        assert_eq!(at(true, false, None), When::OnQuit);
        assert_eq!(at(false, true, None), When::OnRequest);
        // Déjà essayée sans succès : pas de redémarrage en boucle.
        assert_eq!(at(true, true, Some("0.2.0")), When::OnRequest);
        assert_eq!(at(true, true, Some("0.1.9")), When::Now);
    }
    #[test]
    fn nouveautes_de_la_version() {
        let log = "# Versions\n\n## 0.2.0\n- A\n- B\n\n## 0.1.0\n- C\n";
        assert_eq!(changes(log, "0.2.0"), Some("- A\n- B".into()));
        assert_eq!(changes(log, "0.1.0"), Some("- C".into()));
        assert_eq!(changes(log, "0.1"), None);
    }
    #[test]
    fn la_version_publiee_a_ses_nouveautes() {
        let package: serde_json::Value = serde_json::from_str(include_str!("../../../package.json")).unwrap();
        let version = package["version"].as_str().unwrap();
        assert!(changes(include_str!("../../../CHANGELOG.md"), version).is_some(), "ajoute {version} dans CHANGELOG.md");
        let config = include_str!("../../../src-tauri/tauri.conf.json");
        assert!(config.contains("\"version\": \"../package.json\""), "une seule source pour le numéro de version");
    }
}
