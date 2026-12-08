//! L'autospot POTA dell'attivatore (richiesta #176): Aurora manda a `api.pota.app/spot` uno spot con il proprio nominativo, il parco, la
//! frequenza e il modo. Opzionale e spento di fabbrica; non serve registrazione ne' chiave. Non esiste documentazione ufficiale: corpo e
//! campi seguono i programmi che lo fanno gia' (POST JSON, `activator` = `spotter`, frequenza in kHz come testo, successo = HTTP 2xx).
//!
//! Regole prudenti (tutte qui, nel core): niente invio se l'opzione e' spenta; il reinvio automatico (cambio di frequenza o di modo) solo con
//! la sua opzione accesa e solo dopo uno spot manuale riuscito in questa sessione (niente all'avvio); lo stesso parco sulla stessa frequenza
//! non si rimanda prima di 60 s, e un reinvio automatico non parte prima di 60 s da qualunque spot precedente.

use serde::Serialize;

pub const URL: &str = "https://api.pota.app/spot";
/// Lo stesso parco sulla stessa frequenza non si rimanda prima di questo tempo; un reinvio automatico aspetta altrettanto da ogni spot.
pub const MIN_GAP_MS: u64 = 60_000;
/// Lunghezza massima del commento accettata da POTA.
pub const MAX_COMMENT: usize = 120;
/// Quanto del corpo di una risposta d'errore si mostra all'operatore.
pub const MAX_ERROR_BODY: usize = 200;

/// Vero se il riferimento del parco e' nella forma di POTA (`^[A-Z0-9]{1,4}-[0-9]{4,5}$`, es. IT-0001).
pub fn valid_reference(reference: &str) -> bool {
    let Some((prefix, number)) = reference.split_once('-') else { return false };
    (1..=4).contains(&prefix.len())
        && prefix.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        && (4..=5).contains(&number.len())
        && number.bytes().all(|b| b.is_ascii_digit())
}

/// La frequenza in kHz come testo, arrotondata ai 100 Hz (cosi' qualche hertz di CAT non fa sembrare nuova la frequenza): 14074000 -> «14074»,
/// 14074550 -> «14074.6». `None` per 0 (frequenza sconosciuta).
pub fn khz_text(hz: u64) -> Option<String> {
    if hz == 0 {
        return None;
    }
    let tenths = (hz + 50) / 100; // decimi di kHz
    let (whole, frac) = (tenths / 10, tenths % 10);
    Some(if frac == 0 { whole.to_string() } else { format!("{whole}.{frac}") })
}

/// Il modo come lo vuole POTA, oppure `None` se POTA non lo conosce (FT2, FST4W, WSPR, JT9, JT4, SSTV...): allora lo spot non si manda.
pub fn pota_mode(mode: &str) -> Option<&'static str> {
    let m = mode.trim().to_ascii_uppercase();
    if m.starts_with("FST4W") {
        return None;
    }
    if m.starts_with("FST4") {
        return Some("FST4");
    }
    if m.starts_with("Q65") {
        return Some("Q65");
    }
    if m.starts_with("JT65") {
        return Some("JT65");
    }
    Some(match m.as_str() {
        "FT8" => "FT8",
        "FT4" => "FT4",
        "MSK144" => "MSK144",
        "JS8" => "JS8",
        "SSB" | "USB" | "LSB" => "SSB",
        "CW" | "CW-R" | "CWR" => "CW",
        "RTTY" | "RTTY-R" | "RTTYR" => "RTTY",
        "AM" => "AM",
        "FM" | "NFM" => "FM",
        "PSK31" | "BPSK31" => "PSK31",
        "QPSK31" => "QPSK31",
        _ => return None,
    })
}

/// Perche' uno spot non e' partito o non e' riuscito: `code` stabile (l'interfaccia lo traduce), `detail` il dato da mostrare (modo, stato
/// HTTP e corpo troncato, errore di rete), `message` lo stesso in italiano per il registro, `retry_ms` quanto aspettare se e' solo presto.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpotError {
    pub code: &'static str,
    pub detail: String,
    pub message: String,
    pub retry_ms: u64,
}

impl SpotError {
    pub fn new(code: &'static str, detail: impl Into<String>, message: impl Into<String>) -> SpotError {
        SpotError { code, detail: detail.into(), message: message.into(), retry_ms: 0 }
    }
}

impl std::fmt::Display for SpotError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// Il corpo JSON dello spot.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpotBody {
    pub activator: String,
    pub spotter: String,
    pub frequency: String,
    pub reference: String,
    pub mode: String,
    pub source: String,
    pub comments: String,
}

/// Prepara lo spot dai dati della stazione; ogni dato mancante o non valido e' un errore leggibile (e nessuna richiesta parte).
pub fn build_body(callsign: &str, reference: &str, dial_hz: u64, mode: &str) -> Result<SpotBody, SpotError> {
    let call = callsign.trim().to_ascii_uppercase();
    if call.is_empty() || call.len() > 20 || !call.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'/') {
        return Err(SpotError::new("no_call", call, "nominativo della stazione mancante o non valido"));
    }
    let reference = reference.trim().to_ascii_uppercase();
    if !valid_reference(&reference) {
        return Err(SpotError::new("park_invalid", reference.clone(), format!("codice del parco non valido: «{reference}» (es. IT-0001)")));
    }
    let frequency = khz_text(dial_hz).ok_or_else(|| SpotError::new("no_freq", "", "frequenza della radio sconosciuta"))?;
    let shown = mode.trim().to_string();
    let pota = pota_mode(mode).ok_or_else(|| SpotError::new("mode_unsupported", shown.clone(), format!("il modo {shown} non e' tra quelli di POTA: spot non inviato")))?;
    let comments: String = format!("Aurora {pota}").chars().take(MAX_COMMENT).collect();
    Ok(SpotBody { activator: call.clone(), spotter: call, frequency, reference, mode: pota.to_string(), source: "Aurora".to_string(), comments })
}

/// L'esito di una risposta HTTP: 2xx e' riuscito; 401/403 un rifiuto chiaro; il resto lo stato con il corpo troncato.
pub fn check_response(status: u16, body: &str) -> Result<(), SpotError> {
    if (200..300).contains(&status) {
        return Ok(());
    }
    let short: String = body.trim().chars().take(MAX_ERROR_BODY).collect();
    let tail = if short.is_empty() { String::new() } else { format!(": {short}") };
    let detail = format!("HTTP {status}{tail}");
    if status == 401 || status == 403 {
        Err(SpotError::new("rejected", detail.clone(), format!("POTA ha rifiutato lo spot ({detail})")))
    } else {
        Err(SpotError::new("http", detail.clone(), format!("POTA ha risposto {detail}")))
    }
}

/// L'ultimo spot tentato, per l'interfaccia.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SpotStatus {
    /// Quando (millisecondi Unix, 0 = mai in questa sessione).
    pub sent_ms: u64,
    pub ok: bool,
    pub auto: bool,
    pub reference: String,
    pub frequency: String,
    pub mode: String,
    /// Il motivo dell'errore in italiano (`None` se riuscito) e il suo codice stabile, che l'interfaccia traduce.
    pub error: Option<String>,
    pub code: Option<&'static str>,
    pub detail: String,
}

/// Memoria dei limiti, solo in questa sessione (all'avvio e' vuota: niente si ripristina).
#[derive(Debug, Clone, Default)]
pub struct Limiter {
    /// Parco, frequenza e modo dell'ultimo spot riuscito, e quando.
    last: Option<(String, String, String, u64)>,
    /// Quando e' partito l'ultimo spot (riuscito o no).
    last_any_ms: u64,
    /// Vero dopo il primo spot manuale riuscito.
    manual_done: bool,
}

impl Limiter {
    /// Se si puo' mandare adesso; altrimenti il motivo.
    pub fn check(&self, body: &SpotBody, auto: bool, now_ms: u64) -> Result<(), SpotError> {
        if auto && !self.manual_done {
            return Err(SpotError::new("auto_needs_manual", "", "il reinvio automatico parte solo dopo uno spot manuale riuscito («Spotta ora»)"));
        }
        if auto && self.last_any_ms != 0 && now_ms.saturating_sub(self.last_any_ms) < MIN_GAP_MS {
            let wait = MIN_GAP_MS - now_ms.saturating_sub(self.last_any_ms);
            return Err(SpotError { retry_ms: wait, ..SpotError::new("too_soon", "", "reinvio automatico rimandato: meno di 60 secondi dall'ultimo spot") });
        }
        if let Some((reference, frequency, _, at)) = &self.last
            && *reference == body.reference
            && *frequency == body.frequency
            && now_ms.saturating_sub(*at) < MIN_GAP_MS
        {
            let wait = MIN_GAP_MS - now_ms.saturating_sub(*at);
            return Err(SpotError { retry_ms: wait, ..SpotError::new("too_soon", "", "stesso parco e stessa frequenza: si rimanda dopo 60 secondi") });
        }
        Ok(())
    }

    pub fn attempted(&mut self, now_ms: u64) {
        self.last_any_ms = now_ms;
    }

    pub fn succeeded(&mut self, body: &SpotBody, auto: bool, now_ms: u64) {
        self.last = Some((body.reference.clone(), body.frequency.clone(), body.mode.clone(), now_ms));
        if !auto {
            self.manual_done = true;
        }
    }

    /// Vero se l'ultimo spot riuscito era gia' su questo parco, questa frequenza e questo modo (per non rimandare quando non cambia niente).
    pub fn same_as_last(&self, body: &SpotBody) -> bool {
        self.last.as_ref().is_some_and(|(r, f, m, _)| *r == body.reference && *f == body.frequency && *m == body.mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn park_references() {
        for ok in ["IT-0001", "K-12345", "VE-1234", "A1B2-0001", "9A-0123"] {
            assert!(valid_reference(ok), "{ok}");
        }
        for bad in ["", "IT0001", "it-0001", "IT-001", "IT-123456", "ABCDE-0001", "-0001", "IT-00A1", "IT-0001 ", "IT--0001"] {
            assert!(!valid_reference(bad), "{bad}");
        }
    }

    #[test]
    fn hz_to_khz() {
        assert_eq!(khz_text(14_074_000).as_deref(), Some("14074"));
        assert_eq!(khz_text(14_074_550).as_deref(), Some("14074.6"));
        assert_eq!(khz_text(14_074_003).as_deref(), Some("14074"));
        assert_eq!(khz_text(7_074_049).as_deref(), Some("7074"));
        assert_eq!(khz_text(50_313_000).as_deref(), Some("50313"));
        assert_eq!(khz_text(144_174_100).as_deref(), Some("144174.1"));
        assert_eq!(khz_text(0), None);
    }

    #[test]
    fn modes() {
        for (aurora, pota) in [("FT8", "FT8"), ("ft4", "FT4"), ("FST4-60", "FST4"), ("Q65-30A", "Q65"), ("JT65", "JT65"), ("JT65B", "JT65"), ("MSK144", "MSK144"), ("USB", "SSB"), ("LSB", "SSB"), ("SSB", "SSB"), ("CW", "CW"), ("RTTY", "RTTY"), ("BPSK31", "PSK31"), ("PSK31", "PSK31"), ("QPSK31", "QPSK31"), ("AM", "AM"), ("FM", "FM"), ("JS8", "JS8")] {
            assert_eq!(pota_mode(aurora), Some(pota), "{aurora}");
        }
        for none in ["FT2", "FST4W-120", "WSPR", "JT9", "JT4A", "SSTV", "PSK63", ""] {
            assert_eq!(pota_mode(none), None, "{none}");
        }
    }

    #[test]
    fn body() {
        let b = build_body(" iu3abc/p ", "it-0001", 14_074_000, "FT8").expect("valido");
        assert_eq!(b, SpotBody { activator: "IU3ABC/P".into(), spotter: "IU3ABC/P".into(), frequency: "14074".into(), reference: "IT-0001".into(), mode: "FT8".into(), source: "Aurora".into(), comments: "Aurora FT8".into() });
        let json = serde_json::to_value(&b).expect("json");
        for k in ["activator", "spotter", "frequency", "reference", "mode", "source", "comments"] {
            assert!(json.get(k).is_some_and(|v| v.is_string()), "{k}");
        }
        assert!(build_body("", "IT-0001", 14_074_000, "FT8").is_err());
        assert!(build_body("IU3ABC", "IT-01", 14_074_000, "FT8").is_err());
        assert!(build_body("IU3ABC", "IT-0001", 0, "FT8").is_err());
        let e = build_body("IU3ABC", "IT-0001", 14_074_000, "FT2").expect_err("FT2 non e' di POTA");
        assert_eq!((e.code, e.detail.as_str()), ("mode_unsupported", "FT2"));
        assert!(e.message.contains("FT2"), "{e}");
    }

    #[test]
    fn responses() {
        assert!(check_response(200, "").is_ok());
        assert!(check_response(201, "x").is_ok());
        let e = check_response(403, "forbidden").expect_err("rifiuto");
        assert_eq!(e.code, "rejected");
        assert!(e.detail.contains("403") && e.detail.contains("forbidden") && e.message.contains("rifiutato"), "{e}");
        let long = "è".repeat(500);
        let e = check_response(500, &long).expect_err("errore");
        assert_eq!(e.code, "http");
        assert!(e.detail.chars().count() < MAX_ERROR_BODY + 20, "troncato senza spezzare i caratteri");
    }

    #[test]
    fn limits() {
        let b = build_body("IU3ABC", "IT-0001", 14_074_000, "FT8").expect("valido");
        let other = build_body("IU3ABC", "IT-0001", 7_074_000, "FT8").expect("valido");
        let mut l = Limiter::default();
        // all'avvio niente reinvio automatico
        assert!(l.check(&b, true, 1_000_000).is_err());
        assert!(l.check(&b, false, 1_000_000).is_ok());
        l.attempted(1_000_000);
        l.succeeded(&b, false, 1_000_000);
        assert!(l.same_as_last(&b) && !l.same_as_last(&other));
        // stesso parco e frequenza: non prima di 60 s, anche a mano
        assert!(l.check(&b, false, 1_059_999).is_err());
        assert!(l.check(&b, false, 1_060_000).is_ok());
        // altra frequenza a mano subito si', in automatico solo dopo 60 s
        assert!(l.check(&other, false, 1_010_000).is_ok());
        let e = l.check(&other, true, 1_010_000).expect_err("troppo presto");
        assert_eq!((e.code, e.retry_ms), ("too_soon", 50_000));
        assert!(l.check(&other, true, 1_060_000).is_ok());
        // solo il modo cambia: non e' «lo stesso spot»
        let ft4 = build_body("IU3ABC", "IT-0001", 14_074_000, "FT4").expect("valido");
        assert!(!l.same_as_last(&ft4));
    }
}
