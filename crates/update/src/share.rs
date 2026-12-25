//! Échanges avec le serveur de prix partagés.

use crate::{agent, SERVER};
use serde::{Deserialize, Serialize};

/// Prix par envoi au plus.
pub const MOST: usize = 100;

#[derive(Serialize)]
struct Sent<'a> {
    world: u16,
    prices: &'a [(u32, u32, u64, i64)],
}

#[derive(Debug, Deserialize, PartialEq)]
pub struct Page {
    pub next: i64,
    /// D'autres prix attendent.
    pub more: bool,
    /// Objet, lot, prix, heure, joueur.
    pub prices: Vec<(u32, u32, u64, i64, String)>,
}

fn explain(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(429) => "Le serveur demande d'attendre un peu.".into(),
        ureq::Error::StatusCode(code) => format!("Le serveur de prix a refusé ({code})."),
        e => format!("Le serveur de prix est injoignable ({e})."),
    }
}

#[derive(Deserialize)]
struct Receipt {
    who: String,
}

/// `prices` : objet, lot, prix, heure. Rend l'empreinte donnée à cet envoi.
pub fn send(world: u16, prices: &[(u32, u32, u64, i64)]) -> Result<String, String> {
    let body = serde_json::to_string(&Sent { world, prices }).map_err(|e| e.to_string())?;
    let mut response = agent().post(format!("{SERVER}/v1/prices")).content_type("application/json").send(body).map_err(explain)?;
    let text = response.body_mut().read_to_string().map_err(|e| e.to_string())?;
    serde_json::from_str::<Receipt>(&text).map(|r| r.who).map_err(|_| "Réponse du serveur de prix illisible.".into())
}

pub fn read(world: u16, since: i64) -> Result<Page, String> {
    let mut response = agent().get(format!("{SERVER}/v1/prices?world={world}&since={since}")).call().map_err(explain)?;
    let text = response.body_mut().read_to_string().map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|_| "Réponse du serveur de prix illisible.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memes_formes_que_le_serveur() {
        let sent = serde_json::to_string(&Sent { world: 291, prices: &[(312, 100, 3454, 5)] }).unwrap();
        assert_eq!(sent, r#"{"world":291,"prices":[[312,100,3454,5]]}"#);
        let page: Page = serde_json::from_str(r#"{"next":9,"more":false,"prices":[[312,100,3454,5,"a1"]]}"#).unwrap();
        assert_eq!(page, Page { next: 9, more: false, prices: vec![(312, 100, 3454, 5, "a1".into())] });
    }
    #[test]
    fn reponse_coupee_ou_de_travers() {
        let good = r#"{"next":9,"more":false,"prices":[[312,100,3454,5,"a1"]]}"#;
        let read = |t: &str| serde_json::from_str::<Page>(t).is_ok();
        assert!((0..good.len()).all(|cut| !read(&good[..cut])));
        // Un nombre négatif, trop grand ou à virgule ne devient pas un autre prix.
        for price in ["-1", "1.5", "99999999999999999999999", "null", "\"5\""] {
            assert!(!read(&good.replace("3454", price)), "{price}");
        }
    }
}
