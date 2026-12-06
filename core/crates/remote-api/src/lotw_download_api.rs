//! Scarico delle conferme da LoTW (pagina «LoTW» delle Impostazioni): stato, «Scarica ora», «Prova accesso» e lo scarico automatico.
//! Le conferme accendono solo il segno «confermato» dei QSO che il log ha gia' ([`logbook::Logbook::apply_confirmations`]); poi si
//! ricalcolano le etichette «nuovo» (gancio `log_changed`). Il file `aurora_log.adi` non si riscrive: la conferma vive nel log interno.

use std::{sync::Arc, time::Duration};

use axum::{Json, extract::State, http::{HeaderMap, StatusCode}};
use reporting::lotw_download::Downloader;
use serde_json::{Value, json};

use crate::{
    AppState,
    routes::{from_this_pc, ApiError, Authed, Peer},
};

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn local_only(peer: Option<std::net::SocketAddr>, headers: &HeaderMap) -> Result<(), ApiError> {
    if from_this_pc(peer, headers) { Ok(()) } else { Err(ApiError::new(StatusCode::FORBIDDEN, "local_only")) }
}

fn downloader(state: &AppState) -> Result<Arc<Downloader>, ApiError> {
    state.lotw_download.clone().ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "lotw_download_unavailable"))
}

/// Uno scarico (bloccante, in un thread a parte): abbina, e con conferme nuove ricalcola le etichette.
fn run_blocking(state: &AppState, d: &Downloader, user: &str, password: &str, manual: bool) -> Result<reporting::lotw_download::Status, String> {
    let book = Arc::clone(&state.logbook);
    let apply = move |q: &[aurora_core::adif::AdifQso]| {
        book.apply_confirmations(q, logbook::conferme::CONFIRM_TOLERANCE_MIN).map(|r| (r.received, r.newly_confirmed, r.unmatched)).map_err(|e| e.to_string())
    };
    let status = d.run(user, password, now_secs(), manual, &apply)?;
    if status.new_confirmed > 0 {
        if let Some(hook) = &state.log_changed {
            hook();
        }
    }
    Ok(status)
}

/// `GET /api/v1/lotw-download`: l'ultimo scarico, se utente e password ci sono e quanto manca prima di poter scaricare a mano.
pub(crate) async fn lotw_download_status(State(state): State<AppState>, _: Authed) -> Result<Json<Value>, ApiError> {
    let d = downloader(&state)?;
    let configured = state.engine_settings.as_ref().and_then(|s| s.lotw_download_settings());
    let mut v = serde_json::to_value(d.status()).unwrap_or_else(|_| json!({}));
    v["configured"] = json!(configured.is_some());
    v["auto"] = json!(configured.as_ref().is_some_and(|c| c.2));
    v["manualWaitSecs"] = json!(d.manual_wait_secs(now_secs()));
    v["intervalMin"] = json!(reporting::lotw_download::SYNC_INTERVAL_MIN);
    // il prossimo scarico automatico (secondi Unix), solo se acceso
    v["nextAuto"] = if v["auto"] == json!(true) { json!(d.next_auto_at(d.started())) } else { Value::Null };
    Ok(Json(v))
}

/// `POST /api/v1/lotw-download/run`: «Scarica ora» (al piu' uno ogni 5 minuti). Solo dal PC.
pub(crate) async fn lotw_download_run(State(state): State<AppState>, _: Authed, Peer(peer): Peer, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    local_only(peer, &headers)?;
    let d = downloader(&state)?;
    let (user, password, _) = state.engine_settings.as_ref().and_then(|s| s.lotw_download_settings()).ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, "lotw_download_failed").with_message("servono utente e password di LoTW salvati"))?;
    let wait = d.manual_wait_secs(now_secs());
    if wait > 0 {
        return Err(ApiError::new(StatusCode::TOO_MANY_REQUESTS, "lotw_too_soon").with_message(format!("troppo presto: riprova fra {} minuti", wait.div_ceil(60))));
    }
    let st = state.clone();
    match tokio::task::spawn_blocking(move || run_blocking(&st, &d, &user, &password, true)).await {
        Ok(Ok(status)) => Ok(Json(json!({ "ok": true, "message": status.message, "status": status }))),
        Ok(Err(message)) => Err(ApiError::new(StatusCode::BAD_GATEWAY, "lotw_download_failed").with_message(message)),
        Err(_) => Err(ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "lotw_download_task")),
    }
}

/// `POST /api/v1/lotw-download/test`: «Prova accesso» (solo l'intestazione, nessun QSO). Solo dal PC.
pub(crate) async fn lotw_download_test(State(state): State<AppState>, _: Authed, Peer(peer): Peer, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    local_only(peer, &headers)?;
    let d = downloader(&state)?;
    let (user, password, _) = state.engine_settings.as_ref().and_then(|s| s.lotw_download_settings()).ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, "lotw_download_failed").with_message("servono utente e password di LoTW salvati"))?;
    match tokio::task::spawn_blocking(move || d.test(&user, &password, now_secs())).await {
        Ok(Ok(message)) => Ok(Json(json!({ "ok": true, "message": message }))),
        Ok(Err(message)) => Err(ApiError::new(StatusCode::BAD_GATEWAY, "lotw_download_failed").with_message(message)),
        Err(_) => Err(ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "lotw_download_task")),
    }
}

/// Lo scarico automatico: ogni minuto guarda se e' acceso e se e' ora. Spento di fabbrica; acceso, il primo scarico parte 30 minuti
/// dopo l'avvio e poi uno ogni 30 minuti dall'ultimo tentativo (pausa crescente dopo un errore).
pub fn spawn_auto(state: AppState) {
    let Ok(handle) = tokio::runtime::Handle::try_current() else { return };
    handle.spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let (Some(d), Some(settings)) = (state.lotw_download.clone(), state.engine_settings.clone()) else { return };
            let Some((user, password, true)) = settings.lotw_download_settings() else { continue };
            if !d.auto_due(now_secs(), d.started()) {
                continue;
            }
            let st = state.clone();
            let _ = tokio::task::spawn_blocking(move || run_blocking(&st, &d, &user, &password, false)).await;
        }
    });
}
