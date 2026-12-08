//! Gli spot pubblici degli attivatori POTA (`api.pota.app/spot/activator`): per ogni nominativo il parco (riferimento e nome), la
//! frequenza e il modo. Serve all'etichetta dei CQ speciali («CQ POTA ...», richiesta #115). Si legge soltanto: Aurora non manda niente
//! (ne' spot ne' nominativo), e la richiesta parte solo se l'utente accende «Cerca il parco negli spot POTA». L'invio dello spot
//! dell'attivatore e' a parte (`pota_spot`), opzionale e spento di fabbrica.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

pub const URL: &str = "https://api.pota.app/spot/activator";
/// Quanti spot si tengono al massimo (la lista pubblica ne ha di solito qualche centinaio).
pub const MAX_SPOTS: usize = 2000;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PotaSpot {
    pub activator: String,
    pub reference: String,
    pub name: String,
    /// In kHz, come negli spot POTA (0 = sconosciuta).
    pub freq_khz: f64,
    pub mode: String,
}

fn text(item: &Value, keys: &[&str]) -> String {
    keys.iter().filter_map(|k| item.get(*k)).find_map(|v| v.as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())).unwrap_or_default()
}

/// La frequenza arriva come testo («14074.0») o come numero.
fn khz(item: &Value) -> f64 {
    match item.get("frequency") {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// Gli spot della risposta, per nominativo (maiuscolo); se un nominativo ha piu' spot vince il primo, cioe' il piu' recente della lista.
/// Una risposta che non e' una lista JSON e' un errore; le voci senza nominativo o senza riferimento si saltano.
pub fn parse(body: &str) -> Result<BTreeMap<String, PotaSpot>, String> {
    let value: Value = serde_json::from_str(body).map_err(|e| format!("risposta non riconosciuta da POTA: {e}"))?;
    let items = value.as_array().ok_or_else(|| "risposta non riconosciuta da POTA: manca la lista degli spot".to_string())?;
    let mut out = BTreeMap::new();
    for item in items.iter().take(MAX_SPOTS) {
        let activator = text(item, &["activator"]).to_ascii_uppercase();
        let reference = text(item, &["reference"]).to_ascii_uppercase();
        if activator.is_empty() || reference.is_empty() || activator.len() > 20 || reference.len() > 20 {
            continue;
        }
        let spot = PotaSpot { activator: activator.clone(), reference, name: text(item, &["name", "parkName"]), freq_khz: khz(item), mode: text(item, &["mode"]).to_ascii_uppercase() };
        out.entry(activator).or_insert(spot);
    }
    Ok(out)
}

/// Il nominativo senza prefissi e suffissi di barra (`IU3ABC/P` -> `IU3ABC`): la parte piu' lunga.
fn base_call(call: &str) -> String {
    call.trim().split('/').max_by_key(|p| p.len()).unwrap_or_default().to_ascii_uppercase()
}

/// Il parco dello spot di `call`: prima il nominativo intero, poi quello senza barre (come `spotFor` dell'interfaccia). `None` se non c'e' spot.
pub fn park_of(spots: &BTreeMap<String, PotaSpot>, call: &str) -> Option<String> {
    let full = call.trim().to_ascii_uppercase();
    if full.is_empty() {
        return None;
    }
    let spot = spots.get(&full).or_else(|| {
        let base = base_call(&full);
        spots.get(&base).or_else(|| spots.iter().find(|(k, _)| base_call(k) == base).map(|(_, s)| s))
    })?;
    let park = spot.reference.trim().to_ascii_uppercase();
    (!park.is_empty()).then_some(park)
}

/// Vero se il messaggio e' un «CQ POTA ...».
pub fn is_pota_cq(text: &str) -> bool {
    let mut tokens = text.split_whitespace();
    tokens.next().is_some_and(|t| t.eq_ignore_ascii_case("CQ")) && tokens.next().is_some_and(|t| t.eq_ignore_ascii_case("POTA"))
}

/// Doppioni POTA per chi caccia i parchi (opzione spenta di fabbrica): POTA accetta di nuovo la stessa stazione in un altro giorno UTC, su
/// un'altra banda o in un altro modo. Un «CQ POTA» con l'etichetta «gia' lavorata» la perde (torna un semplice CQ) se `logged_today`
/// (nominativo, banda e modo gia' a log oggi, giorno UTC) dice di no; tutto il resto resta com'e'. Il cambio di parco non si riconosce:
/// ne' il CQ ne' il log dicono il parco.
pub fn worked_tag_for_hunter(on: bool, text: &str, tag: Option<aurora_core::DecodeTag>, logged_today: impl FnOnce() -> bool) -> Option<aurora_core::DecodeTag> {
    if on && tag == Some(aurora_core::DecodeTag::WorkedCall) && is_pota_cq(text) && !logged_today() { Some(aurora_core::DecodeTag::Cq) } else { tag }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"[
      {"spotId": 1, "activator": "iu3abc/p", "frequency": "14074.0", "mode": "FT8", "reference": "IT-0001", "name": "Parco di prova", "spotTime": "2026-11-28T10:00:00"},
      {"spotId": 2, "activator": "IU3ABC/P", "frequency": "7074", "mode": "FT8", "reference": "IT-0002", "name": "Altro parco"},
      {"spotId": 3, "activator": "IU3ABD", "frequency": 10136.5, "mode": "ft4", "reference": "IT-0003", "parkName": "Parco col nome vecchio"},
      {"spotId": 4, "activator": "", "frequency": "14074", "reference": "IT-0004"},
      {"spotId": 5, "activator": "IU3ABE", "frequency": "x"}
    ]"#;

    #[test]
    fn reads_the_spots_by_callsign() {
        let spots = parse(SAMPLE).expect("lista valida");
        assert_eq!(spots.len(), 2);
        let a = &spots["IU3ABC/P"];
        assert_eq!((a.reference.as_str(), a.name.as_str(), a.mode.as_str()), ("IT-0001", "Parco di prova", "FT8"));
        assert!((a.freq_khz - 14074.0).abs() < 1e-9);
        let b = &spots["IU3ABD"];
        assert_eq!((b.name.as_str(), b.mode.as_str()), ("Parco col nome vecchio", "FT4"));
        assert!((b.freq_khz - 10136.5).abs() < 1e-9);
    }

    #[test]
    fn finds_the_park_by_full_or_base_callsign() {
        let spots = parse(SAMPLE).expect("lista valida");
        assert_eq!(park_of(&spots, "IU3ABC/P").as_deref(), Some("IT-0001"), "lo spot che il parser tiene (il primo della lista)");
        assert_eq!(park_of(&spots, "iu3abc").as_deref(), Some("IT-0001"), "senza barre");
        assert_eq!(park_of(&spots, "IU3ABD").as_deref(), Some("IT-0003"));
        assert_eq!(park_of(&spots, "IU3XYZ"), None);
        assert_eq!(park_of(&spots, ""), None);
    }

    #[test]
    fn rejects_what_is_not_a_list() {
        assert!(parse("<html>errore</html>").is_err());
        assert!(parse(r#"{"error": "busy"}"#).is_err());
        assert_eq!(parse("[]").map(|m| m.len()), Ok(0));
    }

    #[test]
    fn pota_dupes_only_touch_worked_pota_cqs() {
        use aurora_core::DecodeTag::{Cq, NewCall, WorkedCall};
        let w = Some(WorkedCall);
        // spenta: niente cambia
        assert_eq!(worked_tag_for_hunter(false, "CQ POTA IU3ABC IO91", w, || false), w);
        // accesa, non a log oggi su banda e modo: torna un CQ
        assert_eq!(worked_tag_for_hunter(true, "CQ POTA IU3ABC IO91", w, || false), Some(Cq));
        assert_eq!(worked_tag_for_hunter(true, "cq pota IU3ABC IO91", w, || false), Some(Cq));
        // gia' a log oggi su questa banda in questo modo: resta «gia' lavorata»
        assert_eq!(worked_tag_for_hunter(true, "CQ POTA IU3ABC IO91", w, || true), w);
        // altri CQ e altre etichette non cambiano, e il log non si interroga
        assert_eq!(worked_tag_for_hunter(true, "CQ SOTA IU3ABC IO91", w, || panic!("non serve")), w);
        assert_eq!(worked_tag_for_hunter(true, "CQ IU3ABC IO91", w, || panic!("non serve")), w);
        assert_eq!(worked_tag_for_hunter(true, "CQ POTA IU3ABC IO91", Some(NewCall), || panic!("non serve")), Some(NewCall));
    }
}
