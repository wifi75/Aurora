//! QSL Manager (pagina «QSL» del menu Log, solo sul PC): ricerca dei QSO per stato di un servizio di conferma e cambio a gruppi.
//! Le conferme vivono nel log interno: come per lo scarico da LoTW il file `aurora_log.adi` non si riscrive; dopo un cambio della
//! ricevuta si ricalcolano le etichette «nuovo» (gancio `log_changed`).

use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use logbook::qsl_manager::{QslFilter, QslMark, QslSide};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AppState,
    routes::{country_of_call_cached, from_home_network, log_entry_json, ApiError, Authed, Peer},
};

/// QSO mandati al piu' con una ricerca (i numeri di tutti i trovati arrivano sempre, per «Seleziona tutti i trovati»).
const SEARCH_ROWS: usize = 2000;

/// Quanti QSO si cambiano al piu' con una richiesta.
const MARK_MAX: usize = 100_000;

#[derive(Deserialize)]
pub(crate) struct SearchParams {
    service: String,
    #[serde(default)]
    sent: String,
    #[serde(default)]
    rcvd: String,
    #[serde(default)]
    from: String,
    #[serde(default)]
    to: String,
    #[serde(default)]
    band: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    call: String,
}

fn local(peer: Option<std::net::SocketAddr>, headers: &HeaderMap) -> Result<(), ApiError> {
    if from_home_network(peer, headers) { Ok(()) } else { Err(ApiError::new(StatusCode::FORBIDDEN, "local_only")) }
}

/// `GET /api/v1/log/qsl`: i QSO per stato di un servizio. Risponde `{total, ids, qsos}` (`qsos` al piu' 2000, dal piu' recente,
/// come in `GET /api/v1/log/qsos`).
#[utoipa::path(get, path = "/api/v1/log/qsl", responses((status = 200, description = "{total, ids, qsos}"), (status = 400, description = "Servizio, stato o data non validi (bad_filter)"), (status = 403, description = "Solo dalla rete di casa (local_only)")))]
pub(crate) async fn qsl_search(State(state): State<AppState>, _: Authed, Peer(peer): Peer, headers: HeaderMap, Query(p): Query<SearchParams>) -> Result<Json<Value>, ApiError> {
    local(peer, &headers)?;
    let filter = QslFilter { service: p.service, sent: p.sent, rcvd: p.rcvd, from: p.from, to: p.to, band: p.band, mode: p.mode, call: p.call };
    let book = state.logbook.clone();
    let st = state.clone();
    tokio::task::spawn_blocking(move || {
        let found = book.qsl_search(&filter, SEARCH_ROWS).map_err(|e| ApiError::new(StatusCode::BAD_REQUEST, "bad_filter").with_message(e.to_string()))?;
        let mut countries = std::collections::HashMap::new();
        let rows: Vec<Value> = found.entries.iter().map(|e| log_entry_json(e, &country_of_call_cached(&st, &mut countries, &e.call))).collect();
        Ok(Json(json!({ "total": found.total, "ids": found.ids, "qsos": rows })))
    })
    .await
    .map_err(|_| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "log_task"))?
}

#[derive(Deserialize)]
pub(crate) struct MarkBody {
    service: String,
    /// `sent` o `rcvd`.
    side: String,
    /// `Y`, `N`, `R`, `Q` (solo `sent`), `I` o vuoto (non indicato).
    #[serde(default)]
    flag: String,
    /// `AAAAMMGG` o `AAAA-MM-GG`; vuota = resta com'era.
    #[serde(default)]
    date: String,
    /// `B`, `D`, `E`, `M` (solo QSL di carta); vuota = resta com'era.
    #[serde(default)]
    via: String,
    ids: Vec<i64>,
}

/// `POST /api/v1/log/qsl/mark`: cambia a gruppi (una transazione) inviata o ricevuta di un servizio. Risponde `{changed}`.
#[utoipa::path(post, path = "/api/v1/log/qsl/mark", responses((status = 200, description = "{changed}"), (status = 400, description = "Richiesta non valida (bad_mark)"), (status = 403, description = "Solo dalla rete di casa (local_only)")))]
pub(crate) async fn qsl_mark(State(state): State<AppState>, _: Authed, Peer(peer): Peer, headers: HeaderMap, Json(body): Json<MarkBody>) -> Result<Json<Value>, ApiError> {
    local(peer, &headers)?;
    let bad = |m: String| ApiError::new(StatusCode::BAD_REQUEST, "bad_mark").with_message(m);
    let side = match body.side.as_str() {
        "sent" => QslSide::Sent,
        "rcvd" => QslSide::Rcvd,
        other => return Err(bad(format!("lato sconosciuto: {other}"))),
    };
    if body.ids.len() > MARK_MAX {
        return Err(bad(format!("troppi QSO: {}", body.ids.len())));
    }
    let mark = QslMark { service: body.service, side, flag: body.flag, date: body.date, via: body.via };
    let book = state.logbook.clone();
    let ids = body.ids;
    let changed = tokio::task::spawn_blocking(move || book.qsl_mark(&mark, &ids))
        .await
        .map_err(|_| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "log_task"))?
        .map_err(|e| bad(e.to_string()))?;
    if changed > 0 {
        tracing::info!("log: conferme cambiate a gruppi su {changed} QSO");
        if side == QslSide::Rcvd {
            if let Some(hook) = state.log_changed.clone() {
                let _ = tokio::task::spawn_blocking(move || hook()).await;
            }
        }
    }
    Ok(Json(json!({ "changed": changed })))
}
