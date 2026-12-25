//! Mises à jour de ModuloFus : dernière version publiée sur GitHub, téléchargement vérifié, et moment de l'installer.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::Duration;

pub const LATEST: &str = "https://api.github.com/repos/Nemsproxi/modulofus/releases/latest";
/// Seule origine acceptée pour un installeur.
const DOWNLOADS: &str = "https://github.com/nemsproxi/modulofus/releases/download/";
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
    tag_name: String,
    body: Option<String>,
    assets: Vec<RawAsset>,
}

#[derive(Deserialize)]
struct RawAsset {
    name: String,
    browser_download_url: String,
    /// « sha256:… », calculée par GitHub à l'envoi du fichier.
    digest: Option<String>,
}

fn numbers(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = version.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// Lit la réponse de GitHub. Tout ce qui ne vient pas clairement du dépôt est refusé.
pub fn parse(json: &str) -> Result<Release, String> {
    let raw: RawRelease = serde_json::from_str(json).map_err(|_| "Réponse de GitHub illisible.")?;
    let version = raw.tag_name.trim_start_matches('v').to_string();
    numbers(&version).ok_or("Numéro de version illisible.")?;
    let asset = raw.assets.into_iter().find(|a| a.name.ends_with("-setup.exe"));
    let asset = asset.ok_or("Cette version n'a pas encore d'installeur.")?;
    let path = asset.browser_download_url.to_lowercase();
    if !path.starts_with(DOWNLOADS) || path.contains("..") {
        return Err("L'installeur ne vient pas du dépôt de ModuloFus.".into());
    }
    let sha256 = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).unwrap_or_default().to_string();
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("L'installeur ne peut pas être vérifié.".into());
    }
    let notes = raw.body.unwrap_or_default().replace('\r', "");
    Ok(Release { version, notes, url: asset.browser_download_url, sha256 })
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
    let response = agent().get(LATEST).header("Accept", "application/vnd.github+json").call();
    match response {
        Ok(mut r) => parse(&r.body_mut().read_to_string().map_err(|e| e.to_string())?).map(Some),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(ureq::Error::StatusCode(403 | 429)) => Err("GitHub limite les demandes, réessaie dans une heure.".into()),
        Err(e) => Err(format!("GitHub est injoignable ({e}).")),
    }
}

/// Télécharge l'installeur et vérifie son empreinte.
pub fn download(release: &Release) -> Result<Vec<u8>, String> {
    let mut response = agent().get(&release.url).call().map_err(|e| format!("Téléchargement impossible ({e})."))?;
    let content = response.body_mut().with_config().limit(MAX_SIZE).read_to_vec();
    let content = content.map_err(|e| format!("Téléchargement interrompu ({e})."))?;
    if !matches(&content, &release.sha256) {
        return Err("Le fichier téléchargé est abîmé, il n'a pas été installé.".into());
    }
    Ok(content)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(tag: &str, url: &str, digest: &str) -> String {
        format!(
            r###"{{"tag_name":"{tag}","body":"## Nouveautés\r\n- Un truc","assets":[
                {{"name":"notes.txt","browser_download_url":"x","digest":null,"size":1}},
                {{"name":"ModuloFus_0.2.0_x64-setup.exe","browser_download_url":"{url}","digest":{digest},"size":2000}}]}}"###
        )
    }
    const URL: &str = "https://github.com/Nemsproxi/modulofus/releases/download/v0.2.0/ModuloFus_0.2.0_x64-setup.exe";
    const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn lit_une_version_publiee() {
        let r = parse(&json("v0.2.0", URL, &format!("\"sha256:{HASH}\""))).unwrap();
        assert_eq!((r.version.as_str(), r.url.as_str(), r.sha256.as_str()), ("0.2.0", URL, HASH));
        assert!(r.notes.contains("Un truc"));
    }
    #[test]
    fn refuse_une_origine_ou_une_empreinte_douteuse() {
        let ok = format!("\"sha256:{HASH}\"");
        for (tag, url, digest) in [
            ("v0.2.0", "https://exemple.com/ModuloFus_0.2.0_x64-setup.exe", ok.as_str()),
            ("v0.2.0", "http://github.com/Nemsproxi/modulofus/releases/download/v0.2.0/a-setup.exe", &ok),
            ("v0.2.0", "https://github.com/Nemsproxi/modulofus/releases/download/../../../autre/x-setup.exe", &ok),
            ("v0.2.0", URL, "null"),
            ("v0.2.0", URL, "\"sha256:abc\""),
            ("derniere", URL, &ok),
        ] {
            assert!(parse(&json(tag, url, digest)).is_err(), "{tag} {url} {digest}");
        }
        assert!(parse("{}").is_err() && parse("oups").is_err());
        assert!(parse(r#"{"tag_name":"v0.2.0","body":"","assets":[]}"#).is_err(), "sans installeur");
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
