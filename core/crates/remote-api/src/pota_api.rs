//! Attivatore POTA (richiesta #115, opzione spenta di fabbrica): alla chiusura di un'attivazione si scrive il file ADIF con i QSO del periodo,
//! `MY_SIG` = `POTA` e `MY_SIG_INFO` = il parco, nella cartella degli ADIF scelta dall'utente (o, senza, in quella dei dati del log).
//! L'invio dello spot non c'e': il servizio esterno non e' ancora verificato.

use std::path::{Path, PathBuf};

use axum::{Json, extract::State, http::HeaderMap, http::StatusCode};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::routes::{ApiError, Authed, Peer, from_this_pc};

/// Il riferimento di un parco POTA (`IT-0001`, `K-12345`): prefisso di 1-3 lettere o cifre, trattino, 3-5 cifre.
pub(crate) fn valid_park(park: &str) -> bool {
    let Some((prefix, number)) = park.split_once('-') else { return false };
    (1..=3).contains(&prefix.len())
        && prefix.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        && (3..=5).contains(&number.len())
        && number.chars().all(|c| c.is_ascii_digit())
}

/// Il nome del file: `AAAAMMGG-NOMINATIVO-PARCO.adi` (data UTC dell'inizio). Nel nominativo `/` e gli altri segni non ammessi da Windows
/// diventano `-` (`IU3ABC/P` -> `IU3ABC-P`); senza nominativo resta solo la data e il parco.
pub(crate) fn file_name(start_ms: u64, call: &str, park: &str) -> String {
    let date = logbook::adif::utc_date(start_ms / 1000);
    let call: String = call.trim().to_uppercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    if call.is_empty() { format!("{date}-{park}.adi") } else { format!("{date}-{call}-{park}.adi") }
}

/// Un percorso libero nella cartella: se il file c'e' gia' si aggiunge `-2`, `-3`... (un file gia' scritto non si sovrascrive mai).
pub(crate) fn free_path(folder: &Path, name: &str) -> PathBuf {
    let first = folder.join(name);
    if !first.exists() {
        return first;
    }
    let stem = name.strip_suffix(".adi").unwrap_or(name);
    (2..1000).map(|n| folder.join(format!("{stem}-{n}.adi"))).find(|p| !p.exists()).unwrap_or(first)
}

#[derive(Deserialize)]
pub(crate) struct ActivationBody {
    park: String,
    /// Inizio dell'attivazione, ms Unix.
    start_ms: u64,
    /// Fine (ms Unix); senza, adesso.
    #[serde(default)]
    end_ms: Option<u64>,
}

/// `POST /api/v1/pota/activation/export` `{park, start_ms, end_ms?}`: scrive il log dell'attivazione e risponde `{ok, path, count}`.
/// Solo dal PC. Errori: `local_only` (403), `bad_park`/`bad_range` (400), `no_folder` (404, nessuna cartella), `write_failed` (500).
pub(crate) async fn activation_export(State(state): State<AppState>, _: Authed, Peer(peer): Peer, headers: HeaderMap, Json(body): Json<ActivationBody>) -> Result<Json<Value>, ApiError> {
    if !from_this_pc(peer, &headers) {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "local_only"));
    }
    let park = body.park.trim().to_uppercase();
    if !valid_park(&park) {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "bad_park"));
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let end = body.end_ms.unwrap_or(now);
    if body.start_ms == 0 || end < body.start_ms {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "bad_range"));
    }
    let chosen = state.engine_settings.as_ref().map(|s| s.reports().adif_folder).filter(|f| !f.is_empty()).map(PathBuf::from);
    let folder = chosen.or_else(|| state.logbook.path().and_then(Path::parent).map(Path::to_path_buf)).ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "no_folder"))?;
    let station = state.log_station.as_ref().map(|s| s()).unwrap_or_default();
    let book = state.logbook.clone();
    let start = body.start_ms;
    let written = tokio::task::spawn_blocking(move || -> Result<(PathBuf, usize), String> {
        let (text, count) = book.export_pota_activation(&station, &park, start, end).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let path = free_path(&folder, &file_name(start, &station.call, &park));
        std::fs::write(&path, text.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok((path, count))
    })
    .await
    .map_err(|_| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "log_task"))?
    .map_err(|e| {
        tracing::warn!("log dell'attivazione POTA non salvato: {e}");
        ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "write_failed").with_message(e)
    })?;
    tracing::info!("attivazione POTA: {} QSO in {}", written.1, written.0.display());
    Ok(Json(json!({ "ok": true, "path": written.0.display().to_string(), "count": written.1 })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn park_references() {
        for ok in ["IT-0001", "K-12345", "VE-123", "9A-0042"] {
            assert!(valid_park(ok), "{ok}");
        }
        for bad in ["", "IT0001", "IT-01", "IT-123456", "ITAL-0001", "it-0001", "IT-00A1"] {
            assert!(!valid_park(bad), "{bad}");
        }
    }

    #[test]
    fn file_names() {
        // 2026-11-28 10:00 UTC
        assert_eq!(file_name(1_795_860_000_000, "iu3abc/p", "IT-0001"), "20261128-IU3ABC-P-IT-0001.adi");
        assert_eq!(file_name(1_795_860_000_000, "", "IT-0001"), "20261128-IT-0001.adi");
    }

    #[test]
    fn an_existing_file_is_never_overwritten() {
        let dir = std::env::temp_dir().join(format!("aurora-pota-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let name = "20261128-IU3ABC-IT-0001.adi";
        assert_eq!(free_path(&dir, name), dir.join(name));
        std::fs::write(dir.join(name), "x").unwrap();
        assert_eq!(free_path(&dir, name), dir.join("20261128-IU3ABC-IT-0001-2.adi"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
