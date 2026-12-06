//! Le impostazioni dei satelliti dalle rotte: l'opzione «Doppler in secondo piano» (#165) si salva e si rilegge, e lo stato per le altre
//! pagine non tiene aperta la pagina dei satelliti.
mod common;

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use common::*;
use remote_api::AppState;

fn with_sat() -> (AppState, Arc<mode_sat::SatService>, std::path::PathBuf) {
    let suffix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("aurora-sat-api-{}-{suffix}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let svc = Arc::new(mode_sat::SatService::open(&dir, Arc::new(|| None)));
    (state().with_sat(Arc::clone(&svc)), svc, dir)
}

#[tokio::test]
async fn doppler_in_secondo_piano_spento_di_fabbrica_si_salva_e_si_rilegge() {
    let (s, svc, dir) = with_sat();
    let cookie = cookie_for(&s);
    let r = call(&router(&s), req(Method::GET, "/api/v1/sat").cookie(&cookie)).await;
    status_is(&r, StatusCode::OK);
    let mut settings = body_json(r).await["settings"].clone();
    assert_eq!(settings["doppler_background"], false);

    settings["doppler_background"] = true.into();
    let r = call(&router(&s), req(Method::PUT, "/api/v1/sat").cookie(&cookie).json(&settings.to_string())).await;
    status_is(&r, StatusCode::OK);
    assert_eq!(body_json(r).await["settings"]["doppler_background"], true);
    assert!(svc.settings().doppler_background);
    // scritto su disco
    let saved = std::fs::read_to_string(dir.join("satelliti.json")).unwrap();
    assert!(saved.contains("\"doppler_background\": true"), "{saved}");

    let r = call(&router(&s), req(Method::GET, "/api/v1/sat/doppler").cookie(&cookie)).await;
    status_is(&r, StatusCode::OK);
    let v = body_json(r).await;
    assert_eq!(v["background"], true);
    assert_eq!(v["active"], false);
    svc.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn lo_stato_del_doppler_non_tiene_aperta_la_pagina() {
    let (s, svc, dir) = with_sat();
    let cookie = cookie_for(&s);
    assert!(!svc.in_use());
    let r = call(&router(&s), req(Method::GET, "/api/v1/sat/doppler").cookie(&cookie)).await;
    status_is(&r, StatusCode::OK);
    assert!(!svc.in_use(), "la spia delle altre pagine non conta come lettura della pagina dei satelliti");
    let r = call(&router(&s), req(Method::GET, "/api/v1/sat").cookie(&cookie)).await;
    status_is(&r, StatusCode::OK);
    assert!(svc.in_use());
    // la lettura di fondo (avvisi dei passaggi) non vale come pagina aperta dall'operatore: il Doppler in secondo piano non parte
    assert!(!svc.opened());
    let r = call(&router(&s), req(Method::GET, "/api/v1/sat?page=1").cookie(&cookie)).await;
    status_is(&r, StatusCode::OK);
    assert!(svc.opened());
    svc.shutdown();
    let _ = std::fs::remove_dir_all(dir);
}
