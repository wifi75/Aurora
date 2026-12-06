//! Scarico delle conferme da LoTW contro un server finto locale (nessuna rete).

use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    time::Duration,
};

use logbook::{conferme::CONFIRM_TOLERANCE_MIN, Logbook};
use reporting::lotw_download::{Downloader, FIRST_SINCE, MANUAL_GAP_SECS};

const ADIF: &str = "ARRL Logbook of the World Status Report\n<PROGRAMID:4>LoTW\n<APP_LoTW_LASTQSL:19>2026-12-01 10:11:12\n<APP_LoTW_NUMREC:2>2\n<eoh>\n\
<STATION_CALLSIGN:6>IU3ABC<CALL:6>DL1ABC<BAND:3>20M<MODE:3>FT8<QSO_DATE:8>20261120<TIME_ON:6>100200<QSL_RCVD:1>Y<QSLRDATE:8>20261201<APP_LoTW_MODEGROUP:4>DATA<eor>\n\
<STATION_CALLSIGN:6>IU3ABC<CALL:5>K1ABC<BAND:3>40M<MODE:2>CW<QSO_DATE:8>20261120<TIME_ON:6>110000<QSL_RCVD:1>Y<QSLRDATE:8>20261201<eor>\n<APP_LoTW_EOF>\n";
const HTML: &str = "<html><head><title>LoTW</title></head><body><p>Username/password incorrect</p></body></html>";

/// Un server HTTP finto: risponde nell'ordine i testi dati (codice, corpo) e ricorda le righe di richiesta.
fn serve(answers: Vec<(u16, &'static str)>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/lotwuser/lotwreport.adi", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        for (code, body) in answers {
            let Ok((mut s, _)) = listener.accept() else { return };
            let mut buf = [0u8; 8192];
            let n = s.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            log.lock().unwrap().push(req);
            let _ = write!(s, "HTTP/1.1 {code} X\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        }
    });
    (url, seen)
}

/// 2026-11-20 10:00:00 UTC.
const AT: u64 = 1_795_168_800_000;

fn book() -> Arc<Logbook> {
    let lb = Logbook::open_in_memory().unwrap();
    let q = aurora_core::QsoRecord { call: "DL1ABC".into(), band: "20m".into(), mode: "FT8".into(), time_on_unix_ms: AT, time_off_unix_ms: AT + 60_000, time_ms: (AT % 86_400_000) as u32, ..Default::default() };
    lb.add(&q).unwrap();
    Arc::new(lb)
}

fn apply(lb: &Arc<Logbook>) -> impl Fn(&[aurora_core::adif::AdifQso]) -> Result<(usize, usize, usize), String> + '_ {
    move |q| lb.apply_confirmations(q, CONFIRM_TOLERANCE_MIN).map(|r| (r.received, r.newly_confirmed, r.unmatched)).map_err(|e| e.to_string())
}

#[test]
fn a_download_confirms_the_matching_qso_creates_nothing_and_moves_the_cursor() {
    let (url, seen) = serve(vec![(200, ADIF), (200, "<PROGRAMID:4>LoTW<eoh>\n<APP_LoTW_EOF>")]);
    let d = Downloader::new(&url, "Aurora/prova", Duration::from_secs(5), None);
    let lb = book();
    let s = d.run("IU3ABC", "se&greto pw", 1_000_000, true, &apply(&lb)).unwrap();
    assert_eq!((s.received, s.new_confirmed, s.unmatched), (2, 1, 1));
    assert_eq!(s.since, "2026-12-01 10:11:12");
    assert_eq!(lb.count().unwrap(), 1);
    assert_eq!(lb.all_qsos().unwrap()[0].confirmed, Some(true));
    let first = seen.lock().unwrap()[0].clone();
    assert!(first.starts_with("GET /lotwuser/lotwreport.adi?"), "{first}");
    assert!(first.contains("login=IU3ABC") && first.contains("qso_query=1") && first.contains("qso_qsl=yes") && first.contains("qso_withown=yes"));
    // la password con caratteri speciali e' codificata, la prima data e' quella di partenza
    assert!(first.contains("password=se%26greto") && !first.contains("se&greto"));
    assert!(first.contains(&format!("qso_qslsince={FIRST_SINCE}")));
    assert!(first.to_ascii_lowercase().contains("user-agent: aurora/prova"));
    // a mano, subito dopo: troppo presto, nessuna richiesta
    let early = d.run("IU3ABC", "x", 1_000_000 + 60, true, &apply(&lb)).unwrap_err();
    assert!(early.contains("troppo presto"), "{early}");
    assert_eq!(seen.lock().unwrap().len(), 1);
    // dopo la pausa si chiede solo dalla data dell'ultima conferma
    d.run("IU3ABC", "x", 1_000_000 + MANUAL_GAP_SECS, true, &apply(&lb)).unwrap();
    let second = seen.lock().unwrap()[1].clone();
    assert!(second.contains("qso_qslsince=2026-12-01") && second.contains("10%3A11%3A12"), "{second}");
}

#[test]
fn a_wrong_password_is_an_html_page_and_nothing_changes() {
    let (url, _) = serve(vec![(200, HTML)]);
    let d = Downloader::new(&url, "Aurora/prova", Duration::from_secs(5), None);
    d.set_retry_pauses(vec![Duration::from_millis(1)]);
    let lb = book();
    let err = d.run("IU3ABC", "sbagliata", 1_000, false, &apply(&lb)).unwrap_err();
    assert!(err.contains("utente o password sbagliati"), "{err}");
    assert!(!err.contains("sbagliata"));
    let s = d.status();
    assert_eq!(s.result, "login");
    assert!(s.since.is_empty());
    assert_eq!(lb.all_qsos().unwrap()[0].confirmed, None);
    // dopo un accesso rifiutato lo scarico automatico aspetta molto di piu'
    assert!(!d.auto_due(1_000 + 3600, 0));
    assert!(d.auto_due(1_000 + 4 * 3600, 0), "otto volte i 30 minuti fissi");
}

#[test]
fn a_network_error_is_retried_with_a_pause_and_then_reported_without_the_address() {
    let (url, seen) = serve(vec![(503, "busy"), (200, ADIF)]);
    let d = Downloader::new(&url, "Aurora/prova", Duration::from_secs(5), None);
    d.set_retry_pauses(vec![Duration::from_millis(10)]);
    let lb = book();
    let s = d.run("IU3ABC", "pw", 5_000, false, &apply(&lb)).unwrap();
    assert_eq!(s.new_confirmed, 1);
    assert_eq!(seen.lock().unwrap().len(), 2);
    // un server che non c'e': messaggio senza indirizzo ne' password
    let d = Downloader::new("http://127.0.0.1:9/x", "Aurora/prova", Duration::from_secs(2), None);
    d.set_retry_pauses(vec![]);
    let err = d.run("IU3ABC", "segreta", 5_000, false, &apply(&lb)).unwrap_err();
    assert!(!err.contains("segreta") && !err.contains("127.0.0.1"), "{err}");
}

#[test]
fn the_access_test_asks_no_records_and_has_its_own_pause() {
    let (url, seen) = serve(vec![(200, "<PROGRAMID:4>LoTW<eoh>")]);
    let d = Downloader::new(&url, "Aurora/prova", Duration::from_secs(5), None);
    assert!(d.test("IU3ABC", "pw", 100).is_ok());
    assert!(!seen.lock().unwrap()[0].contains("qso_query"));
    assert!(d.test("IU3ABC", "pw", 110).unwrap_err().contains("troppo presto"));
}

#[test]
fn the_state_is_saved_without_the_password() {
    let dir = std::env::temp_dir().join(format!("aurora-lotw-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("lotw_download.json");
    let (url, _) = serve(vec![(200, ADIF)]);
    let d = Downloader::new(&url, "Aurora/prova", Duration::from_secs(5), Some(path.clone()));
    let lb = book();
    d.run("IU3ABC", "segretissima", 42, false, &apply(&lb)).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("segretissima") && text.contains("2026-12-01 10:11:12"));
    let again = Downloader::new(&url, "Aurora/prova", Duration::from_secs(5), Some(path));
    assert_eq!(again.status().last_ok, 42);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn another_user_starts_again_from_the_beginning() {
    let (url, seen) = serve(vec![(200, ADIF), (200, ADIF)]);
    let d = Downloader::new(&url, "Aurora/prova", Duration::from_secs(5), None);
    let lb = book();
    d.run("IU3ABC", "pw", 1_000, false, &apply(&lb)).unwrap();
    d.run("IU3ABD", "pw", 1_000 + MANUAL_GAP_SECS, false, &apply(&lb)).unwrap();
    assert!(seen.lock().unwrap()[1].contains(&format!("qso_qslsince={FIRST_SINCE}")));
}
