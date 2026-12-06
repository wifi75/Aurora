//! Pagina «LoTW» delle Impostazioni: voci, password nei segreti, «Scarica ora» con la pausa minima, nessun QSO creato.

mod common;

use std::{
    collections::BTreeMap,
    io::{Read, Write},
    net::TcpListener,
    sync::{atomic::{AtomicUsize, Ordering}, Arc},
    time::Duration,
};

use axum::http::{Method, StatusCode};
use common::*;
use remote_api::{engine_settings::EngineSettingsStore, AppState};
use reporting::{lotw_download::Downloader, secret::{MemorySecrets, SecretStore}};

const ADIF: &str = "<PROGRAMID:4>LoTW<APP_LoTW_LASTQSL:19>2026-12-01 10:11:12<eoh>\n<CALL:6>DL1ABC<BAND:3>20M<MODE:3>FT8<QSO_DATE:8>20261120<TIME_ON:6>100100<QSL_RCVD:1>Y<eor>\n<CALL:5>K1ABC<BAND:3>20M<MODE:3>FT8<QSO_DATE:8>20261120<TIME_ON:6>100100<QSL_RCVD:1>Y<eor>\n<APP_LoTW_EOF>\n";

fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/lotwuser/lotwreport.adi", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        while let Ok((mut s, _)) = listener.accept() {
            let mut buf = [0u8; 8192];
            let _ = s.read(&mut buf);
            let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ADIF}", ADIF.len());
        }
    });
    url
}

fn setup(name: &str) -> (AppState, Arc<EngineSettingsStore>, Arc<AtomicUsize>) {
    let dir = std::env::temp_dir().join(format!("aurora-route-lotw-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let store = Arc::new(EngineSettingsStore::open(&dir.join("settings-motore.json"), remote_api::engine_settings::defaults));
    store.set_secrets(Arc::new(MemorySecrets::default()) as Arc<dyn SecretStore>);
    let d = Arc::new(Downloader::new(&serve(), "Aurora/prova", Duration::from_secs(5), None));
    d.set_retry_pauses(vec![]);
    let changed = Arc::new(AtomicUsize::new(0));
    let c = Arc::clone(&changed);
    let s = state().with_engine_settings(Arc::clone(&store)).with_lotw_download(d).with_log_changed(Arc::new(move || {
        c.fetch_add(1, Ordering::SeqCst);
    }));
    (s, store, changed)
}

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[tokio::test]
async fn the_settings_are_off_by_default_need_user_and_password_and_keep_the_password_secret() {
    let (_, store, _) = setup("settings");
    let doc = store.document();
    assert_eq!(doc["values"]["LoTWDownload"], "false");
    assert!(doc["values"].get("LoTWDownloadMinutes").is_none(), "l'intervallo e' fisso: nessuna voce");
    assert!(store.update(&map(&[("LoTWDownload", "true")])).is_err(), "senza utente e password non si accende");
    assert!(store.update(&map(&[("LoTWDownloadMinutes", "10")])).is_err(), "la vecchia voce dell'intervallo non si scrive piu'");
    store.update(&map(&[("LoTWUser", "iu3abc"), ("LoTWPasswd", "segreta"), ("LoTWDownload", "true")])).unwrap();
    let r = store.reports();
    assert!(r.lotw_download);
    assert_eq!(store.lotw_download_settings().map(|c| c.1), Some("segreta".to_string()));
    let doc = store.document().to_string();
    assert!(!doc.contains("segreta"), "la password non esce mai");
}

#[test]
fn an_old_saved_interval_is_read_without_errors_and_ignored() {
    let dir = std::env::temp_dir().join(format!("aurora-route-lotw-old-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings-motore.json");
    std::fs::write(&path, r#"{"version":1,"values":{"LoTWDownload":"false","LoTWUser":"iu3abc","LoTWDownloadMinutes":"120"}}"#).unwrap();
    let store = EngineSettingsStore::open(&path, remote_api::engine_settings::defaults);
    store.set_secrets(Arc::new(MemorySecrets::default()) as Arc<dyn SecretStore>);
    let doc = store.document();
    assert_eq!(doc["values"]["LoTWUser"], "iu3abc", "il resto del file si legge");
    assert!(doc["values"].get("LoTWDownloadMinutes").is_none());
    store.update(&map(&[("LoTWUser", "iu3abd")])).unwrap();
}

#[tokio::test]
async fn download_now_confirms_only_existing_qsos_and_then_asks_to_wait() {
    let (s, store, changed) = setup("run");
    let at = 1_795_168_800_000u64;
    s.logbook.add(&aurora_core::QsoRecord { call: "DL1ABC".into(), band: "20m".into(), mode: "FT8".into(), time_on_unix_ms: at, time_off_unix_ms: at + 60_000, time_ms: (at % 86_400_000) as u32, ..Default::default() }).unwrap();
    let cookie = cookie_for(&s);
    // senza credenziali
    status_is(&call(&router(&s), req(Method::POST, "/api/v1/lotw-download/run").cookie(&cookie).via_loopback()).await, StatusCode::BAD_REQUEST);
    store.update(&map(&[("LoTWUser", "iu3abc"), ("LoTWPasswd", "segreta")])).unwrap();
    // solo dal PC
    status_is(&call(&router(&s), req(Method::POST, "/api/v1/lotw-download/run").cookie(&cookie)).await, StatusCode::FORBIDDEN);
    let resp = call(&router(&s), req(Method::POST, "/api/v1/lotw-download/run").cookie(&cookie).via_loopback()).await;
    status_is(&resp, StatusCode::OK);
    let v = body_json(resp).await;
    assert_eq!(v["status"]["newConfirmed"], 1);
    assert_eq!(v["status"]["unmatched"], 1);
    assert_eq!(s.logbook.count().unwrap(), 1, "nessun QSO creato");
    assert_eq!(s.logbook.all_qsos().unwrap()[0].confirmed, Some(true));
    assert_eq!(changed.load(Ordering::SeqCst), 1, "etichette ricalcolate");
    // subito dopo: troppo presto
    let resp = call(&router(&s), req(Method::POST, "/api/v1/lotw-download/run").cookie(&cookie).via_loopback()).await;
    status_is(&resp, StatusCode::TOO_MANY_REQUESTS);
    let v = body_json(call(&router(&s), req(Method::GET, "/api/v1/lotw-download").cookie(&cookie)).await).await;
    assert_eq!(v["configured"], true);
    assert_eq!(v["result"], "ok");
    assert!(v["manualWaitSecs"].as_u64().unwrap() > 0);
    assert!(!v.to_string().contains("segreta"));
}
