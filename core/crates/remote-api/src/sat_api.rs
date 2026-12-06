//! Le rotte dei satelliti (crate `mode-sat`): stato e impostazioni, passaggi, traccia a terra, posizioni, dati delle orbite e mappe del mondo.
//! L'interfaccia le legge una volta al secondo: il tracking vero (Doppler sulla radio, rotore) lo fa il servizio, non la pagina.

use std::sync::Arc;

use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use mode_sat::{SatService, SatSettings};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AppState,
    routes::{ApiError, Authed, Peer, is_proxied},
};

fn service(state: &AppState) -> Result<Arc<SatService>, ApiError> {
    state.sat.clone().ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "sat_unavailable"))
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work).await.map_err(|_| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "sat_task"))
}

/// Tutto quello che serve alla pagina: osservatore, dati delle orbite, elenco e catalogo, impostazioni, stato di adesso, Sole e Luna, mappe.
#[utoipa::path(get, path = "/api/v1/sat", responses((status = 200, description = "`{observer, tle, listing, catalog, settings, now, sky, details, maps}`; `?page=1` dalla pagina aperta"), (status = 404, description = "Non disponibile (sat_unavailable)")))]
pub(crate) async fn sat_get(State(state): State<AppState>, a: Authed, Query(q): Query<SatGetQuery>) -> Result<Json<Value>, ApiError> {
    sat_snapshot(&state, a, q.page)
}

/// `?page=1`: la lettura viene dalla pagina dei satelliti aperta davanti all'operatore (non dagli avvisi dei passaggi di fondo): solo cosi'
/// il Doppler in secondo piano puo' partire (#165).
#[derive(Deserialize, Default)]
pub(crate) struct SatGetQuery {
    #[serde(default)]
    page: Option<u8>,
}

fn sat_snapshot(state: &AppState, _: Authed, page: Option<u8>) -> Result<Json<Value>, ApiError> {
    let svc = service(state)?;
    // la pagina legge una volta al secondo: ogni lettura tiene acceso il calcolo dei satelliti (senza letture, a pagina chiusa, dorme)
    svc.touch();
    if page == Some(1) {
        svc.mark_opened();
    }
    let s = svc.settings();
    let (count, age) = svc.tle_status();
    let listing: Vec<Value> = svc.listing().into_iter().map(|(norad, name, has_tle)| json!({ "norad": norad, "name": name, "has_tle": has_tle })).collect();
    Ok(Json(json!({
        "observer": svc.observer().map(|o| json!({ "lat_deg": o.lat_deg, "lon_deg": o.lon_deg })),
        "tle": { "count": count, "age_s": age, "presets": mode_sat::tle::PRESETS.iter().map(|(name, url)| json!({ "name": name, "url": url })).collect::<Vec<_>>() },
        "listing": listing,
        "catalog": svc.catalog(),
        "settings": s,
        "now": svc.now(),
        "sky": svc.sky(),
        "details": s.selected.and_then(|n| svc.sat_details(n)),
        "maps": svc.maps(),
    })))
}

/// Lo stato del Doppler per le altre pagine (spia «DOPPLER» in alto, #165): non conta come lettura della pagina dei satelliti, cosi' non la
/// tiene «aperta» da sola. `background`: l'opzione «Doppler in secondo piano»; `active`: il Doppler sta muovendo la radio a pagina chiusa.
#[utoipa::path(get, path = "/api/v1/sat/doppler", responses((status = 200, description = "`{doppler_on, background, active, name}`"), (status = 404, description = "Non disponibile (sat_unavailable)")))]
pub(crate) async fn sat_doppler(State(state): State<AppState>, _: Authed) -> Result<Json<Value>, ApiError> {
    let svc = service(&state)?;
    let s = svc.settings();
    let now = svc.now();
    Ok(Json(json!({ "doppler_on": s.doppler_on, "background": s.doppler_background, "active": now.radio_background, "name": now.name })))
}

/// Salva le impostazioni (satellite scelto, spuntati, transponder, frequenza, Doppler, rotore...).
#[utoipa::path(put, path = "/api/v1/sat", responses((status = 200, description = "Salvate: come `GET`"), (status = 400, description = "Valori non validi (bad_value)")))]
pub(crate) async fn sat_put(State(state): State<AppState>, a: Authed, Json(settings): Json<SatSettings>) -> Result<Json<Value>, ApiError> {
    let svc = service(&state)?;
    let s = Arc::clone(&svc);
    blocking(move || s.apply_settings(settings)).await?.map_err(|e| ApiError::new(StatusCode::BAD_REQUEST, "bad_value").with_message(e))?;
    sat_snapshot(&state, a, None)
}

/// Scarica di nuovo i dati delle orbite da CelesTrak.
#[utoipa::path(post, path = "/api/v1/sat/tle/refresh", responses((status = 200, description = "`{count}`"), (status = 502, description = "Scarico non riuscito (tle_failed)")))]
pub(crate) async fn sat_refresh(State(state): State<AppState>, _: Authed) -> Result<Json<Value>, ApiError> {
    let svc = service(&state)?;
    let count = blocking(move || svc.refresh_tle()).await?.map_err(|e| ApiError::new(StatusCode::BAD_GATEWAY, "tle_failed").with_message(e))?;
    Ok(Json(json!({ "count": count })))
}

#[derive(Deserialize)]
pub(crate) struct PassQuery {
    norad: u64,
    #[serde(default)]
    hours: Option<f64>,
    #[serde(default)]
    min_el: Option<f64>,
}

/// I passaggi di un satellite nelle prossime ore, con orari, azimut ed elevazione.
#[utoipa::path(get, path = "/api/v1/sat/passes", responses((status = 200, description = "`{passes: [{aos_unix, los_unix, max_el_deg, max_el_unix, aos_az_deg, los_az_deg, max_az_deg, duration_s}]}`")))]
pub(crate) async fn sat_passes(State(state): State<AppState>, _: Authed, Query(q): Query<PassQuery>) -> Result<Json<Value>, ApiError> {
    let svc = service(&state)?;
    let passes = blocking(move || svc.passes(q.norad, q.hours.unwrap_or(24.0), q.min_el.unwrap_or(0.0))).await?;
    Ok(Json(json!({ "passes": passes })))
}

#[derive(Deserialize)]
pub(crate) struct PassAllQuery {
    #[serde(default)]
    hours: Option<f64>,
    #[serde(default)]
    min_el: Option<f64>,
}

/// I prossimi passaggi di tutti i satelliti spuntati in un elenco solo, in ordine di inizio.
#[utoipa::path(get, path = "/api/v1/sat/passes-all", responses((status = 200, description = "`{passes: [{norad, name, aos_unix, los_unix, max_el_deg, max_el_unix, aos_az_deg, los_az_deg, max_az_deg, duration_s}]}`")))]
pub(crate) async fn sat_passes_all(State(state): State<AppState>, _: Authed, Query(q): Query<PassAllQuery>) -> Result<Json<Value>, ApiError> {
    let svc = service(&state)?;
    let passes = blocking(move || svc.passes_all(q.hours.unwrap_or(24.0), q.min_el.unwrap_or(0.0))).await?;
    Ok(Json(json!({ "passes": passes })))
}

#[derive(Deserialize)]
pub(crate) struct TrackQuery {
    norad: u64,
    #[serde(default)]
    minutes: Option<f64>,
}

/// La traccia a terra di un satellite (latitudine e longitudine ogni 30 secondi) attorno ad adesso.
#[utoipa::path(get, path = "/api/v1/sat/track", responses((status = 200, description = "`{points: [[lat, lon], ...]}`")))]
pub(crate) async fn sat_track(State(state): State<AppState>, _: Authed, Query(q): Query<TrackQuery>) -> Result<Json<Value>, ApiError> {
    let svc = service(&state)?;
    let points = blocking(move || svc.track(q.norad, q.minutes.unwrap_or(100.0).clamp(10.0, 300.0))).await?;
    Ok(Json(json!({ "points": points })))
}

/// Dove sono adesso i satelliti spuntati e quello scelto, con l'impronta radio.
#[utoipa::path(get, path = "/api/v1/sat/positions", responses((status = 200, description = "`{positions: [{norad, name, lat_deg, lon_deg, alt_km, az_deg, el_deg, footprint_km, visible}]}`")))]
pub(crate) async fn sat_positions(State(state): State<AppState>, _: Authed) -> Result<Json<Value>, ApiError> {
    let svc = service(&state)?;
    Ok(Json(json!({ "positions": svc.positions() })))
}

/// I nomi delle mappe del mondo disponibili.
#[utoipa::path(get, path = "/api/v1/sat/maps", responses((status = 200, description = "`{maps: [nome]}`")))]
pub(crate) async fn sat_maps(State(state): State<AppState>, _: Authed) -> Result<Json<Value>, ApiError> {
    let svc = service(&state)?;
    Ok(Json(json!({ "maps": svc.maps() })))
}

/// Una mappa del mondo (immagine equirettangolare).
#[utoipa::path(get, path = "/api/v1/sat/maps/{name}", responses((status = 200, description = "L'immagine"), (status = 404, description = "Non trovata (not_found)")))]
pub(crate) async fn sat_map(State(state): State<AppState>, _: Authed, Path(name): Path<String>) -> Result<Response, ApiError> {
    let svc = service(&state)?;
    let (ct, bytes) = blocking(move || svc.map_bytes(&name)).await?.ok_or_else(|| ApiError::new(StatusCode::NOT_FOUND, "not_found"))?;
    Ok(([(header::CONTENT_TYPE, ct), (header::CACHE_CONTROL, "public, max-age=3600")], bytes).into_response())
}

#[derive(Deserialize)]
pub(crate) struct MapQuery {
    name: String,
}

/// Aggiunge una mappa (`?name=Mia.jpg`, corpo: l'immagine, al massimo 20 MB). Solo dal PC stesso.
#[utoipa::path(post, path = "/api/v1/sat/maps", responses((status = 200, description = "Salvata"), (status = 400, description = "Nome o tipo non validi (bad_value)"), (status = 403, description = "Solo dal PC (local_only)")))]
pub(crate) async fn sat_map_upload(State(state): State<AppState>, _: Authed, Peer(peer): Peer, headers: HeaderMap, Query(q): Query<MapQuery>, body: Bytes) -> Result<Json<Value>, ApiError> {
    let svc = service(&state)?;
    let local = peer.is_some_and(|p| p.ip().is_loopback()) && !is_proxied(&headers);
    if !local {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "local_only"));
    }
    let s = Arc::clone(&svc);
    blocking(move || s.save_map(&q.name, &body)).await?.map_err(|e| ApiError::new(StatusCode::BAD_REQUEST, "bad_value").with_message(e))?;
    Ok(Json(json!({ "maps": svc.maps() })))
}

#[derive(Deserialize)]
pub(crate) struct MoonQuery {
    /// Frequenza di base per Doppler e perdita del percorso, in Hz (di base 144 MHz).
    #[serde(default)]
    freq_hz: Option<f64>,
    /// Locatore del corrispondente: aggiunge la Luna vista da lui e il Doppler verso di lui.
    #[serde(default)]
    dx_grid: Option<String>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// La Luna vista dalla stazione (locatore delle impostazioni): azimut, elevazione, distanza, prossimi sorgere e tramonto, il Sole,
/// perdita del percorso EME, diametro apparente e Doppler della propria eco a `freq_hz`; con `dx_grid` anche la Luna vista dal
/// corrispondente e il Doppler verso di lui (somma delle due tratte). Serve alla scheda Rotore e alla scheda Luna; il rotore si comanda
/// con `POST /api/v1/rotator/goto`.
#[utoipa::path(get, path = "/api/v1/sat/moon", responses((status = 200, description = "`{moon: {az_deg, el_deg, distance_km, rise_unix, set_unix, time_unix, sun_az_deg, sun_el_deg, freq_hz, path_loss_db, diameter_deg, self_doppler_hz, lon_deg, coords: {geo_ra_deg, geo_dec_deg, gha_deg, topo_ra_deg, topo_dec_deg, lha_deg, parallactic_deg}, dx: {grid, lon_deg, az_deg, el_deg, rise_unix, set_unix, doppler_hz, dx_self_doppler_hz, reciprocal_doppler_hz, polarization_offset_deg} | null} | null}` (null senza locatore)"), (status = 404, description = "Non disponibile (sat_unavailable)")))]
pub(crate) async fn sat_moon(State(state): State<AppState>, _: Authed, Query(q): Query<MoonQuery>) -> Result<Json<Value>, ApiError> {
    let svc = service(&state)?;
    let Some(obs) = svc.observer() else { return Ok(Json(json!({ "moon": null }))) };
    let freq = q.freq_hz.filter(|f| f.is_finite() && (1e6..=300e9).contains(f)).unwrap_or(144e6);
    let dx = q.dx_grid.as_deref().map(str::trim).filter(|g| !g.is_empty()).and_then(|g| mode_sat::orbit::maidenhead_to_latlon(g).map(|ll| (g.to_ascii_uppercase(), ll)));
    let t = now_ms();
    let (lat, lon) = (obs.lat_deg, obs.lon_deg);
    let out = blocking(move || {
        let pos = qmap::astro::moon_position(t, lat, lon);
        let (rise, set) = qmap::astro::moon_rise_set(t, lat, lon);
        let tsec = t as f64 / 1000.0;
        let (slat, slon) = mode_sat::orbit::sun_subpoint(tsec);
        let (sun_az, sun_el) = mode_sat::orbit::subpoint_to_azel(slat, slon, lat, lon);
        let self_dop = qmap::astro::moon_self_doppler_hz(t, lat, lon, freq);
        let coords = qmap::astro::moon_coordinates(t, lat, lon);
        let dx = dx.map(|(grid, (dlat, dlon))| {
            let p = qmap::astro::moon_position(t, dlat, dlon);
            let dx_self = qmap::astro::moon_self_doppler_hz(t, dlat, dlon, freq);
            let (dx_rise, dx_set) = qmap::astro::moon_rise_set(t, dlat, dlon);
            let dx_coords = qmap::astro::moon_coordinates(t, dlat, dlon);
            let secs = |ms: Option<i64>| ms.map(|v| v as f64 / 1000.0);
            // ogni tratta e' meta' dell'eco: chi riceve sente la tratta di chi trasmette piu' la propria.
            // Il Doppler che il DX vede su di me e' la stessa somma (reciproca): stesse due tratte
            json!({
                "grid": grid,
                "lon_deg": dlon,
                "az_deg": p.az_deg,
                "el_deg": p.el_deg,
                "rise_unix": secs(dx_rise),
                "set_unix": secs(dx_set),
                "doppler_hz": (self_dop + dx_self) / 2.0,
                "dx_self_doppler_hz": dx_self,
                "reciprocal_doppler_hz": (self_dop + dx_self) / 2.0,
                "polarization_offset_deg": qmap::astro::spatial_polarization_offset_deg(&coords, &dx_coords),
            })
        });
        let secs = |ms: Option<i64>| ms.map(|v| v as f64 / 1000.0);
        json!({
            "az_deg": pos.az_deg,
            "el_deg": pos.el_deg,
            "distance_km": pos.distance_km,
            "rise_unix": secs(rise),
            "set_unix": secs(set),
            "time_unix": tsec,
            "sun_az_deg": sun_az,
            "sun_el_deg": sun_el,
            "freq_hz": freq,
            "path_loss_db": qmap::astro::eme_path_loss_db(freq, pos.distance_km),
            "diameter_deg": qmap::astro::moon_apparent_diameter_deg(pos.distance_km),
            "self_doppler_hz": self_dop,
            "lon_deg": lon,
            "coords": coords,
            "dx": dx,
        })
    })
    .await?;
    Ok(Json(json!({ "moon": out })))
}

#[derive(Deserialize)]
pub(crate) struct CalendarQuery {
    year: i32,
    month: u32,
}

/// Giorni dal 1/1/1970 della data gregoriana (anno, mese 1-12, giorno).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Il calendario della Luna per un mese: per ogni giorno UTC il primo sorgere e il primo tramonto (secondi Unix, null se quel giorno
/// non c'e') e l'elevazione massima della Luna, per il locatore della stazione.
#[utoipa::path(get, path = "/api/v1/sat/moon/calendar", responses((status = 200, description = "`{days: [{day, rise_unix, set_unix, max_el_deg}]}` o `{days: null}` senza locatore"), (status = 400, description = "Mese non valido (bad_value)")))]
pub(crate) async fn sat_moon_calendar(State(state): State<AppState>, _: Authed, Query(q): Query<CalendarQuery>) -> Result<Json<Value>, ApiError> {
    let svc = service(&state)?;
    if !(1..=12).contains(&q.month) || !(1900..=2200).contains(&q.year) {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "bad_value"));
    }
    let Some(obs) = svc.observer() else { return Ok(Json(json!({ "days": null }))) };
    let (y, m) = (i64::from(q.year), i64::from(q.month));
    let first = days_from_civil(y, m, 1);
    let next = if m == 12 { days_from_civil(y + 1, 1, 1) } else { days_from_civil(y, m + 1, 1) };
    let (lat, lon) = (obs.lat_deg, obs.lon_deg);
    let days = blocking(move || {
        (first..next)
            .map(|day| {
                let start = day * 86_400_000;
                let (rise, set) = qmap::astro::moon_rise_set_within(start, lat, lon, 24);
                let max_el = (0..=48).map(|k| qmap::astro::moon_position(start + k * 1_800_000, lat, lon).el_deg).fold(f64::MIN, f64::max);
                json!({ "day": day - first + 1, "rise_unix": rise.map(|v| v as f64 / 1000.0), "set_unix": set.map(|v| v as f64 / 1000.0), "max_el_deg": max_el })
            })
            .collect::<Vec<_>>()
    })
    .await?;
    Ok(Json(json!({ "days": days })))
}

#[cfg(test)]
mod moon_tests {
    use super::days_from_civil;

    #[test]
    fn days_from_civil_dates() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2024, 1, 1), 19_723);
        assert_eq!(days_from_civil(2026, 3, 1), 20_513);
    }
}
