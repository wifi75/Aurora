//! Lorenzo, avvisi sul telefono anche a finestra chiusa: il programma legge le regole della finestra degli avvisi (preferenza `aurora-lorenzo`,
//! salvata dall'interfaccia sul server in `ui-settings.json`) e, per i tipi con «Telefono» acceso, manda la notifica ntfy all'indirizzo della
//! lista dei desiderati. Spento di fabbrica: serve Lorenzo acceso e la scelta «Telefono anche a finestra chiusa» (`phoneEngine`); con quella
//! scelta la finestra non manda piu' le sue notifiche (niente doppioni).
//!
//! I tipi che il programma sa dire da solo: le etichette del motore (DXCC, zona, ITU, griglia, prefisso, mai collegato, anche per banda), lo
//! stato USA/provincia canadese, POTA e SOTA dal CQ, i desiderati #2 e #3, le parole chiave e il CQ diretto al proprio continente. Restano
//! alla finestra «desiderato» #1 (lo manda gia' la lista dei desiderati) e «nuovo continente» (serve la scheda DXCC per continente).

use std::{
    collections::HashMap,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use aurora_core::{DecodeTag, DecodedMessage, Event, StateNovelty};
use remote_api::ui_settings::UiSettings;
use serde::Deserialize;
use tokio::sync::broadcast;
use wishlist::{send_notification, WishlistService};

/// Le chiavi delle preferenze, come le scrive l'interfaccia.
pub const LORENZO_KEY: &str = "aurora-lorenzo";
const PREFS_KEY: &str = "aurora-prefs";
/// Una stazione si notifica al piu' una volta ogni dieci minuti.
const QUIET_MS: u64 = 10 * 60_000;

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Rule {
    pub show: bool,
    pub phone: bool,
    pub only_cq: bool,
    pub only73: bool,
    pub min_snr: Option<i32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs {
    pub rules: HashMap<String, Rule>,
    pub ignored: Vec<String>,
    pub wanted2: Vec<String>,
    pub wanted3: Vec<String>,
    pub keywords: Vec<String>,
    pub phone_engine: bool,
}

/// Le regole di Lorenzo se le notifiche dal programma sono accese (Lorenzo acceso e «Telefono anche a finestra chiusa»).
pub fn active_prefs(entries: &remote_api::ui_settings::Entries) -> Option<Prefs> {
    let on = entries
        .get(PREFS_KEY)
        .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
        .and_then(|v| v.get("lorenzo").and_then(serde_json::Value::as_bool))
        .unwrap_or(false);
    if !on {
        return None;
    }
    let prefs: Prefs = entries.get(LORENZO_KEY).and_then(|t| serde_json::from_str(t).ok())?;
    prefs.phone_engine.then_some(prefs)
}

/// Il nominativo senza portatile (`F/K1ABC/P` -> `K1ABC`).
fn base_call(call: &str) -> String {
    let up = call.trim().to_uppercase();
    up.split('/').filter(|p| p.chars().any(|c| c.is_ascii_digit())).max_by_key(|p| p.len()).map_or_else(|| up.clone(), str::to_string)
}

fn in_list(list: &[String], call: &str) -> bool {
    let (c, b) = (call.to_uppercase(), base_call(call));
    list.iter().map(|x| x.trim().to_uppercase()).any(|x| !x.is_empty() && (x == c || x == b))
}

/// CQ DX da un altro continente, o CQ con il proprio continente (come `cqDirectedToMe` della finestra).
fn cq_directed(words: &[&str], mine: Option<&str>, theirs: Option<&str>) -> bool {
    let (Some(first), Some(second), Some(mine)) = (words.first(), words.get(1), mine) else { return false };
    if *first != "CQ" || words.len() < 3 {
        return false;
    }
    if *second == "DX" {
        return theirs.is_some_and(|t| !t.eq_ignore_ascii_case(mine));
    }
    ["EU", "NA", "SA", "AS", "AF", "OC", "AN"].contains(second) && second.eq_ignore_ascii_case(mine)
}

/// I tipi di Lorenzo di una decodifica che il programma sa dire, nell'ordine della finestra.
pub fn kinds_of(prefs: &Prefs, d: &DecodedMessage, sender: &str, own_continent: Option<&str>) -> Vec<&'static str> {
    let mut out = Vec::new();
    if in_list(&prefs.wanted2, sender) {
        out.push("wanted2");
    }
    if in_list(&prefs.wanted3, sender) {
        out.push("wanted3");
    }
    match d.tag {
        Some(DecodeTag::NewDxcc) => out.push("dxcc"),
        Some(DecodeTag::NewDxccBand) => out.push("dxccBand"),
        _ => {}
    }
    match d.state_novelty {
        Some(StateNovelty::NewState) => out.push("state"),
        Some(StateNovelty::NewStateBand) => out.push("stateBand"),
        None => {}
    }
    match d.tag {
        Some(DecodeTag::NewZone | DecodeTag::NewZoneBand) => out.push("zone"),
        Some(DecodeTag::NewItu | DecodeTag::NewItuBand) => out.push("itu"),
        Some(DecodeTag::NewGrid | DecodeTag::NewGridBand) => out.push("grid"),
        Some(DecodeTag::NewPx | DecodeTag::NewPxBand) => out.push("px"),
        _ => {}
    }
    let upper = d.text.trim().to_uppercase();
    let words: Vec<&str> = upper.split_whitespace().collect();
    if words.first() == Some(&"CQ") && words.get(1) == Some(&"POTA") && words.len() > 2 {
        out.push("pota");
    }
    if words.first() == Some(&"CQ") && words.get(1) == Some(&"SOTA") && words.len() > 2 {
        out.push("sota");
    }
    if cq_directed(&words, own_continent, d.continent.as_deref()) {
        out.push("cqDirected");
    }
    if prefs.keywords.iter().map(|k| k.trim().to_uppercase()).any(|k| !k.is_empty() && upper.contains(&k)) {
        out.push("keyword");
    }
    match d.tag {
        Some(DecodeTag::NewCall) => out.push("call"),
        Some(DecodeTag::NewCallBand) => out.push("callBand"),
        _ => {}
    }
    out
}

/// Il primo tipo che, secondo le sue regole, va sul telefono (`None` = niente notifica).
pub fn phone_kind(prefs: &Prefs, d: &DecodedMessage, own_continent: Option<&str>) -> Option<&'static str> {
    let (sender, _) = crate::wanted::sender_and_grid(&d.text)?;
    if in_list(&prefs.ignored, &sender) {
        return None;
    }
    let upper = d.text.trim().to_uppercase();
    let cq = upper.starts_with("CQ ");
    let closing = upper.ends_with(" 73") || upper.ends_with(" RR73");
    kinds_of(prefs, d, &sender, own_continent).into_iter().find(|k| {
        prefs.rules.get(*k).is_some_and(|r| r.show && r.phone && d.snr >= r.min_snr.unwrap_or(-30) && (!r.only_cq || cq) && (!r.only73 || closing))
    })
}

fn unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Avvia l'osservatore: a ogni decodifica rilegge le regole (cambiano dalla pagina) e notifica sul telefono.
pub fn spawn(ui: Arc<UiSettings>, wishlist: Arc<WishlistService>, events: broadcast::Sender<Event>) {
    let mut receiver = events.subscribe();
    tokio::spawn(async move {
        let mut own_continent: Option<String> = None;
        let mut last: HashMap<String, u64> = HashMap::new();
        let mut lag = aurora_core::lag::LagWatch::new("Lorenzo, telefono");
        loop {
            match receiver.recv().await {
                Ok(Event::Status(s)) => own_continent = s.own_continent.clone(),
                Ok(Event::Decode(d)) => {
                    let Some(prefs) = active_prefs(&ui.get("desktop")) else { continue };
                    let url = wishlist.config().notify_url;
                    if !url.starts_with("https://") {
                        continue;
                    }
                    let Some(kind) = phone_kind(&prefs, &d, own_continent.as_deref()) else { continue };
                    let Some((call, _)) = crate::wanted::sender_and_grid(&d.text) else { continue };
                    let now = unix_ms();
                    if last.get(&call).is_some_and(|t| now.saturating_sub(*t) < QUIET_MS) {
                        continue;
                    }
                    last.insert(call.clone(), now);
                    last.retain(|_, t| now.saturating_sub(*t) < QUIET_MS);
                    let body = format!("{call} · {} · {kind}{} · {} dB", d.country.as_deref().unwrap_or("?"), d.state.as_deref().map(|s| format!(" {s}")).unwrap_or_default(), d.snr);
                    std::thread::spawn(move || {
                        if let Err(e) = send_notification(&url, "Lorenzo", &body) {
                            tracing::warn!("avviso di Lorenzo al telefono non inviato: {e}");
                        }
                    });
                }
                Ok(_) => {}
                Err(broadcast::error::RecvError::Lagged(n)) => lag.lost(n),
                Err(broadcast::error::RecvError::Closed) => return,
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use remote_api::ui_settings::Entries;

    fn rules(json: &str) -> Prefs {
        serde_json::from_str(json).unwrap()
    }

    fn decode(text: &str, tag: Option<DecodeTag>) -> DecodedMessage {
        DecodedMessage { text: text.into(), tag, snr: -10, continent: Some("NA".into()), ..DecodedMessage::default() }
    }

    #[test]
    fn off_unless_lorenzo_and_phone_from_the_program_are_on() {
        let mut e = Entries::new();
        assert!(active_prefs(&e).is_none());
        e.insert(LORENZO_KEY.into(), r#"{"phoneEngine":true,"rules":{}}"#.into());
        assert!(active_prefs(&e).is_none(), "Lorenzo spento");
        e.insert(PREFS_KEY.into(), r#"{"lorenzo":true}"#.into());
        assert!(active_prefs(&e).is_some());
        e.insert(LORENZO_KEY.into(), r#"{"phoneEngine":false}"#.into());
        assert!(active_prefs(&e).is_none(), "scelta spenta");
        e.insert(LORENZO_KEY.into(), "rovinato".into());
        assert!(active_prefs(&e).is_none());
    }

    #[test]
    fn the_rules_of_each_kind_decide() {
        let p = rules(r#"{"rules":{"dxcc":{"show":true,"phone":true,"minSnr":-15},"zone":{"show":true,"phone":false},"state":{"show":true,"phone":true,"onlyCq":true}}}"#);
        assert_eq!(phone_kind(&p, &decode("CQ JA1XYZ PM95", Some(DecodeTag::NewDxcc)), None), Some("dxcc"));
        let weak = DecodedMessage { snr: -20, ..decode("CQ JA1XYZ PM95", Some(DecodeTag::NewDxcc)) };
        assert_eq!(phone_kind(&p, &weak, None), None, "sotto l'SNR minimo");
        assert_eq!(phone_kind(&p, &decode("CQ JA1XYZ PM95", Some(DecodeTag::NewZone)), None), None, "telefono spento");
        let st = DecodedMessage { state_novelty: Some(StateNovelty::NewState), state: Some("ON".into()), ..decode("CQ VE3XX FN03", None) };
        assert_eq!(phone_kind(&p, &st, None), Some("state"));
        let st_reply = DecodedMessage { text: "IU3ABC VE3XX -05".into(), ..st };
        assert_eq!(phone_kind(&p, &st_reply, None), None, "solo CQ");
    }

    #[test]
    fn lists_keywords_ignored_and_directed_cq() {
        let p = rules(
            r#"{"ignored":["JA1XYZ"],"wanted2":["k1abc"],"keywords":["dxped"],"rules":{"wanted2":{"show":true,"phone":true},"keyword":{"show":true,"phone":true},"cqDirected":{"show":true,"phone":true},"dxcc":{"show":true,"phone":true}}}"#,
        );
        assert_eq!(phone_kind(&p, &decode("CQ JA1XYZ PM95", Some(DecodeTag::NewDxcc)), None), None, "ignorato");
        assert_eq!(phone_kind(&p, &decode("CQ K1ABC/P FN42", None), None), Some("wanted2"));
        assert_eq!(phone_kind(&p, &decode("CQ DXPED VP8ABC GD18", None), None), Some("keyword"));
        assert_eq!(phone_kind(&p, &decode("CQ DX W9XYZ EN52", None), Some("EU")), Some("cqDirected"));
        assert_eq!(phone_kind(&p, &decode("CQ DX W9XYZ EN52", None), Some("NA")), None, "CQ DX dallo stesso continente");
        assert_eq!(phone_kind(&p, &decode("CQ EU W9XYZ EN52", None), Some("EU")), Some("cqDirected"));
        assert_eq!(phone_kind(&p, &decode("TNX 73", None), None), None);
    }

    #[test]
    fn pota_sota_and_tags_map_to_the_window_kinds() {
        let p = Prefs::default();
        let k = |t: &str, tag| kinds_of(&p, &decode(t, tag), "K1ABC", None);
        assert_eq!(k("CQ POTA K1ABC FN42", None), vec!["pota"]);
        assert_eq!(k("CQ SOTA K1ABC FN42", Some(DecodeTag::NewGridBand)), vec!["grid", "sota"]);
        assert_eq!(k("CQ K1ABC FN42", Some(DecodeTag::NewCallBand)), vec!["callBand"]);
        assert!(k("CQ K1ABC FN42", Some(DecodeTag::Cq)).is_empty());
    }
}
