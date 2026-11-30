//! La fonte di riserva dal web: se tutti i cluster telnet sono giu' gli spot si leggono da DX Summit e, se non risponde, da HamQTH.
//! Sono due elenchi pubblici, senza accesso e senza dati personali: si legge soltanto, mai si manda nulla.

use serde_json::Value;

use crate::spot::{self, Parsed};

/// Gli ultimi spot di DX Summit (JSON).
pub const DXSUMMIT_URL: &str = "https://www.dxsummit.fi/api/v1/spots?limit=60";
/// Gli ultimi spot di HamQTH (testo con i campi separati da `^`).
pub const HAMQTH_URL: &str = "https://www.hamqth.com/dxc_csv.php?limit=60";
const TIMEOUT_SECS: u64 = 10;
/// Il nome mostrato come sorgente dello spot e come riga di stato.
pub const DXSUMMIT_NAME: &str = "Web DX Summit";
pub const HAMQTH_NAME: &str = "Web HamQTH";

fn parsed(spotter: &str, freq_khz: f64, dx_call: &str, comment: &str, hhmm: &str) -> Option<Parsed> {
    let dx_call = dx_call.trim().to_uppercase();
    let spotter = spotter.trim().to_uppercase();
    if dx_call.is_empty() || spotter.is_empty() || !freq_khz.is_finite() || freq_khz <= 0.0 || hhmm.len() != 4 || !hhmm.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let comment = comment.trim().to_string();
    Some(Parsed { spotter, freq_khz, dx_call, band: spot::band_of_khz(freq_khz), mode: spot::guess_mode(&comment, freq_khz), comment, time_utc: hhmm.to_string(), grid: None })
}

/// Gli spot di DX Summit: `[{ "de_call", "dx_call", "frequency" (kHz), "info", "time": "2026-11-30T17:06:10" }, ...]`, dal piu' nuovo.
pub fn parse_dxsummit(json: &str) -> Vec<Parsed> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|v| {
            let time = v.get("time")?.as_str()?;
            // «2026-11-30T17:06:10»: l'ora UTC sono i caratteri dal 12 al 16
            let hhmm = format!("{}{}", time.get(11..13)?, time.get(14..16)?);
            parsed(v.get("de_call")?.as_str()?, v.get("frequency")?.as_f64()?, v.get("dx_call")?.as_str()?, v.get("info").and_then(Value::as_str).unwrap_or(""), &hhmm)
        })
        .collect()
}

/// Gli spot di HamQTH: una riga per spot, `spotter^kHz^dx^commento^HHMM aaaa-mm-gg^...`, dal piu' nuovo.
pub fn parse_hamqth(text: &str) -> Vec<Parsed> {
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split('^').collect();
            if f.len() < 5 {
                return None;
            }
            let freq: f64 = f[1].trim().parse().ok()?;
            parsed(f[0], freq, f[2], f[3], f[4].get(..4)?)
        })
        .collect()
}

fn get(url: &str) -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(TIMEOUT_SECS))).build().into();
    let mut response = agent.get(url).header("User-Agent", "Aurora-dx-cluster").call().map_err(|e| e.to_string())?;
    response.body_mut().read_to_string().map_err(|e| e.to_string())
}

/// Legge gli spot dal web: prima DX Summit, e se non risponde (o non ne da') HamQTH. Ritorna il nome della sorgente e gli spot, dal piu' nuovo.
pub fn fetch() -> Result<(&'static str, Vec<Parsed>), String> {
    let first = get(DXSUMMIT_URL).map(|t| parse_dxsummit(&t));
    if let Ok(list) = &first
        && !list.is_empty()
    {
        return Ok((DXSUMMIT_NAME, first.unwrap_or_default()));
    }
    let second = get(HAMQTH_URL).map(|t| parse_hamqth(&t));
    match second {
        Ok(list) if !list.is_empty() => Ok((HAMQTH_NAME, list)),
        Ok(_) => Err("nessuno spot dal web".into()),
        Err(e) => Err(first.err().map_or(e.clone(), |f| format!("{f}; {e}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dxsummit_json_diventa_spot_con_banda_e_ora() {
        let json = r#"[{"info":"TNX FR QSO FT8","dx_country":"Grenada","de_call":"VE3RNG-@","frequency":18140.0,"time":"2026-11-30T17:06:10","dx_call":"j38kp","id":1},
                       {"info":"","de_call":"N7EKD-@","frequency":7147.0,"time":"2026-11-30T17:05:50","dx_call":"ZS1RJQ","id":2},
                       {"de_call":"X","frequency":"non un numero","time":"2026-11-30T17:05:50","dx_call":"A1B"}]"#;
        let v = parse_dxsummit(json);
        assert_eq!(v.len(), 2, "lo spot rovinato si scarta");
        assert_eq!((v[0].dx_call.as_str(), v[0].time_utc.as_str(), v[0].band), ("J38KP", "1706", Some("17m")));
        assert_eq!(v[0].mode.as_deref(), Some("FT8"));
        assert_eq!((v[1].dx_call.as_str(), v[1].band), ("ZS1RJQ", Some("40m")));
    }

    #[test]
    fn hamqth_csv_diventa_spot() {
        let text = "EA2DBP^7143.0^EA9KB^CQ CQ EA9 KB FROM CEUTA^1709 2026-11-30^^^AF^40M^Ceuta & Melilla^32\nAA1BD^18140.0^J38KP^CCC J3*^1708 2026-11-30^^^NA^17M^Grenada^77\nrotta\n";
        let v = parse_hamqth(text);
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].spotter.as_str(), v[0].dx_call.as_str(), v[0].time_utc.as_str(), v[0].band), ("EA2DBP", "EA9KB", "1709", Some("40m")));
        assert_eq!(v[1].band, Some("17m"));
    }

    #[test]
    fn testo_senza_spot_non_da_niente() {
        assert!(parse_dxsummit("non json").is_empty());
        assert!(parse_dxsummit("{}").is_empty());
        assert!(parse_hamqth("").is_empty());
    }
}
