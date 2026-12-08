use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

const PSK_BODY: &str = r#"<receptionReports><receptionReport receiverCallsign="K1ABC" receiverLocator="FN42" frequency="14075500" flowStartSeconds="100" mode="FT8" sNR="-9"/></receptionReports>"#;
const SOLAR_BODY: &str = "<solar><solardata><solarflux>120</solarflux></solardata></solar>";

/// Una rete finta: risponde in base all'indirizzo e conta le richieste.
struct Fake {
    psk: Mutex<Result<String, String>>,
    solar: Mutex<Result<String, String>>,
    psk_calls: AtomicUsize,
    solar_calls: AtomicUsize,
    last_url: Mutex<String>,
}

impl Fake {
    fn new() -> Arc<Fake> {
        Arc::new(Fake {
            psk: Mutex::new(Ok(PSK_BODY.into())),
            solar: Mutex::new(Ok(SOLAR_BODY.into())),
            psk_calls: AtomicUsize::new(0),
            solar_calls: AtomicUsize::new(0),
            last_url: Mutex::new(String::new()),
        })
    }
}

impl Fetch for Fake {
    fn get(&self, url: &str) -> Result<String, String> {
        *self.last_url.lock().unwrap() = url.to_string();
        if url.contains("pskreporter") {
            self.psk_calls.fetch_add(1, Ordering::SeqCst);
            self.psk.lock().unwrap().clone()
        } else {
            self.solar_calls.fetch_add(1, Ordering::SeqCst);
            self.solar.lock().unwrap().clone()
        }
    }
}

fn service(name: &str, fake: &Arc<Fake>) -> (Arc<OnlineService>, PathBuf) {
    let path = std::env::temp_dir().join(format!("aurora-online-{}-{name}.json", std::process::id()));
    std::fs::remove_file(&path).ok();
    (OnlineService::open(&path, fake.clone()), path)
}

fn on(psk: bool, solar: bool) -> Settings {
    Settings { psk, solar, dxped: false, pota: false, pota_dupes: false, pota_park_dupes: false, pota_spot: false, pota_spot_auto: false, psk_tls: true }
}

#[test]
fn everything_is_on_from_the_factory_and_nothing_is_asked_once_switched_off() {
    let fake = Fake::new();
    let (s, path) = service("off", &fake);
    assert_eq!(s.settings(), Settings { psk: true, solar: true, dxped: true, pota: false, pota_dupes: false, pota_park_dupes: false, pota_spot: false, pota_spot_auto: false, psk_tls: true }, "accesi di fabbrica, POTA spento");
    s.set_settings(Settings { psk: false, solar: false, dxped: false, pota: false, pota_dupes: false, pota_park_dupes: false, pota_spot: false, pota_spot_auto: false, psk_tls: true }).expect("salvato");
    assert!(!s.refresh_due(1_000_000, "IU3ABC"));
    assert!(!s.refresh_now(1_000_000, "IU3ABC"));
    assert_eq!((fake.psk_calls.load(Ordering::SeqCst), fake.solar_calls.load(Ordering::SeqCst)), (0, 0));
    std::fs::remove_file(path).ok();
}

#[test]
fn the_choice_is_remembered_across_restarts() {
    let fake = Fake::new();
    let (s, path) = service("persist", &fake);
    s.set_settings(on(true, false)).unwrap();
    assert_eq!(OnlineService::open(&path, fake.clone()).settings(), on(true, false));
    std::fs::remove_file(path).ok();
}

#[test]
fn asks_psk_reporter_with_the_callsign_and_keeps_the_reports() {
    let fake = Fake::new();
    let (s, path) = service("psk", &fake);
    s.set_settings(on(true, false)).unwrap();
    assert!(s.refresh_due(1_000_000, "iu3abc"));
    assert!(fake.last_url.lock().unwrap().contains("senderCallsign=IU3ABC"));
    let snap = s.psk();
    assert_eq!((snap.fetched_ms, snap.callsign.as_str(), snap.reports.len(), snap.error.clone()), (1_000_000, "IU3ABC", 1, None));
    assert_eq!(fake.solar_calls.load(Ordering::SeqCst), 0, "il servizio spento non si chiede");
    std::fs::remove_file(path).ok();
}

#[test]
fn does_not_ask_again_before_the_interval_and_asks_again_after() {
    let fake = Fake::new();
    let (s, path) = service("interval", &fake);
    s.set_settings(on(true, true)).unwrap();
    assert!(s.refresh_due(1_000_000, "IU3ABC"));
    assert!(!s.refresh_due(1_000_000 + PSK_EVERY_MS - 1, "IU3ABC"));
    assert!(s.refresh_due(1_000_000 + PSK_EVERY_MS, "IU3ABC"), "PSK scaduto, la propagazione no");
    assert_eq!((fake.psk_calls.load(Ordering::SeqCst), fake.solar_calls.load(Ordering::SeqCst)), (2, 1));
    assert!(s.refresh_due(1_000_000 + SOLAR_EVERY_MS, "IU3ABC"));
    assert_eq!(fake.solar_calls.load(Ordering::SeqCst), 2);
    std::fs::remove_file(path).ok();
}

#[test]
fn a_failure_keeps_the_old_reports_says_why_and_waits_before_retrying() {
    let fake = Fake::new();
    let (s, path) = service("fail", &fake);
    s.set_settings(on(true, false)).unwrap();
    s.refresh_due(1_000_000, "IU3ABC");
    *fake.psk.lock().unwrap() = Err("il servizio ha risposto 503".into());
    assert!(s.refresh_due(1_000_000 + PSK_EVERY_MS, "IU3ABC"));
    let snap = s.psk();
    assert_eq!((snap.reports.len(), snap.error.as_deref()), (1, Some("il servizio ha risposto 503")));
    assert_eq!(snap.fetched_ms, 1_000_000, "l'ultimo scaricato bene resta quello");
    assert!(!s.refresh_due(1_000_000 + PSK_EVERY_MS + 1000, "IU3ABC"), "dopo un errore non si insiste");
    std::fs::remove_file(path).ok();
}

#[test]
fn an_unrecognised_answer_is_an_error_not_an_empty_list() {
    let fake = Fake::new();
    *fake.psk.lock().unwrap() = Ok("<html>429</html>".into());
    *fake.solar.lock().unwrap() = Ok("<html>oops</html>".into());
    let (s, path) = service("garbage", &fake);
    s.set_settings(on(true, true)).unwrap();
    s.refresh_due(1_000_000, "IU3ABC");
    assert!(s.psk().error.is_some() && s.psk().reports.is_empty());
    assert!(s.solar().error.is_some() && s.solar().data.is_none());
    std::fs::remove_file(path).ok();
}

#[test]
fn an_empty_but_valid_answer_is_zero_reports_without_an_error() {
    let fake = Fake::new();
    *fake.psk.lock().unwrap() = Ok("<receptionReports></receptionReports>".into());
    let (s, path) = service("empty", &fake);
    s.set_settings(on(true, false)).unwrap();
    s.refresh_due(1_000_000, "IU3ABC");
    assert_eq!((s.psk().reports.len(), s.psk().error), (0, None));
    std::fs::remove_file(path).ok();
}

#[test]
fn without_a_usable_callsign_psk_is_not_asked() {
    let fake = Fake::new();
    let (s, path) = service("nocall", &fake);
    s.set_settings(on(true, false)).unwrap();
    assert!(!s.refresh_due(1_000_000, ""));
    assert!(!s.refresh_due(1_000_000, "a&b"));
    assert_eq!(fake.psk_calls.load(Ordering::SeqCst), 0);
    std::fs::remove_file(path).ok();
}

#[test]
fn a_changed_callsign_is_looked_up_at_once_but_not_more_than_once_a_minute() {
    let fake = Fake::new();
    let (s, path) = service("changed", &fake);
    s.set_settings(on(true, false)).unwrap();
    s.refresh_due(1_000_000, "IU3ABC");
    assert!(!s.refresh_due(1_000_000 + 30_000, "IU3XYZ"), "troppo presto");
    assert!(s.refresh_due(1_000_000 + MANUAL_MIN_MS, "IU3XYZ"));
    assert_eq!(s.psk().callsign, "IU3XYZ");
    std::fs::remove_file(path).ok();
}

#[test]
fn the_manual_refresh_is_limited_to_once_a_minute() {
    let fake = Fake::new();
    let (s, path) = service("manual", &fake);
    s.set_settings(on(true, true)).unwrap();
    assert!(s.refresh_now(1_000_000, "IU3ABC"));
    assert!(!s.refresh_now(1_000_000 + MANUAL_MIN_MS - 1, "IU3ABC"));
    assert!(s.refresh_now(1_000_000 + MANUAL_MIN_MS, "IU3ABC"));
    assert_eq!((fake.psk_calls.load(Ordering::SeqCst), fake.solar_calls.load(Ordering::SeqCst)), (2, 2));
    std::fs::remove_file(path).ok();
}

#[test]
fn turning_a_service_off_forgets_what_it_had_downloaded() {
    let fake = Fake::new();
    let (s, path) = service("forget", &fake);
    s.set_settings(on(true, true)).unwrap();
    s.refresh_due(1_000_000, "IU3ABC");
    assert!(!s.psk().reports.is_empty() && s.solar().data.is_some());
    s.set_settings(on(false, true)).unwrap();
    assert_eq!(s.psk(), PskSnapshot::default());
    assert!(s.solar().data.is_some());
    std::fs::remove_file(path).ok();
}

/// Rete finta per POTA: risponde solo all'indirizzo degli spot e conta le richieste.
struct PotaFake {
    calls: AtomicUsize,
    body: Mutex<Result<String, String>>,
}

impl Fetch for PotaFake {
    fn get(&self, url: &str) -> Result<String, String> {
        if url != pota::URL {
            return Err("non usato".into());
        }
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.body.lock().unwrap().clone()
    }
}

#[test]
fn pota_spots_are_read_only_when_switched_on_every_90_seconds() {
    let body = r#"[{"activator":"IU3ABC/P","frequency":"14074","mode":"FT8","reference":"IT-0001","name":"Parco di prova"}]"#;
    let fake = Arc::new(PotaFake { calls: AtomicUsize::new(0), body: Mutex::new(Ok(body.into())) });
    let path = std::env::temp_dir().join(format!("aurora-online-{}-pota.json", std::process::id()));
    std::fs::remove_file(&path).ok();
    let s = OnlineService::open(&path, fake.clone());
    let off = Settings { psk: false, solar: false, dxped: false, pota: false, pota_dupes: false, pota_park_dupes: false, pota_spot: false, pota_spot_auto: false, psk_tls: true };
    s.set_settings(off).unwrap();
    assert!(!s.refresh_due(1_000_000, "IU3ABC"));
    assert_eq!(fake.calls.load(Ordering::SeqCst), 0, "spento: nessuna richiesta");
    s.set_settings(Settings { pota: true, ..off }).unwrap();
    assert!(s.refresh_due(1_000_000, "IU3ABC"));
    let snap = s.pota();
    assert_eq!(snap.fetched_ms, 1_000_000);
    assert_eq!(snap.spots["IU3ABC/P"].reference, "IT-0001");
    // il parco per il doppione al cambio di parco (#176): solo con l'opzione accesa e con spot freschi
    assert_eq!(s.current_park("IU3ABC", 1_000_000), None, "doppione al cambio di parco spento");
    s.set_settings(Settings { pota: true, pota_park_dupes: true, ..off }).unwrap();
    assert_eq!(s.current_park("IU3ABC", 1_000_000).as_deref(), Some("IT-0001"));
    assert_eq!(s.current_park("IU3ABC/P", 1_000_000).as_deref(), Some("IT-0001"));
    assert_eq!(s.current_park("IU3ABC", 1_000_000 + 10 * 60_000 + 1), None, "spot vecchi");
    s.set_settings(Settings { pota: true, ..off }).unwrap();
    assert!(!s.refresh_due(1_000_000 + POTA_EVERY_MS - 1, "IU3ABC"), "non prima di 90 s");
    assert!(s.refresh_due(1_000_000 + POTA_EVERY_MS, "IU3ABC"));
    assert_eq!(fake.calls.load(Ordering::SeqCst), 2);
    // un errore tiene gli spot di prima e lo dice
    *fake.body.lock().unwrap() = Ok("<html>busy</html>".into());
    assert!(s.refresh_due(1_000_000 + 2 * POTA_EVERY_MS, "IU3ABC"));
    let snap = s.pota();
    assert!(snap.error.is_some() && snap.spots.contains_key("IU3ABC/P"));
    // spegnere dimentica tutto
    s.set_settings(off).unwrap();
    assert_eq!(s.pota(), PotaSnapshot::default());
    std::fs::remove_file(path).ok();
}

#[test]
fn psk_tls_is_on_by_default_and_for_old_settings_files() {
    assert!(Settings::default().psk_tls);
    let old: Settings = serde_json::from_str(r#"{"psk":true,"solar":false}"#).expect("vecchio file");
    assert!(old.psk_tls, "un file senza il campo resta cifrato");
}

/// Una rete finta per l'autospot: conta i POST e risponde con lo stato scelto.
struct FakePost {
    status: Mutex<u16>,
    posts: AtomicUsize,
    last_body: Mutex<String>,
}

impl Fetch for FakePost {
    fn get(&self, _url: &str) -> Result<String, String> {
        Err("niente GET qui".into())
    }
    fn post_json(&self, url: &str, body: &str) -> Result<(u16, String), String> {
        assert_eq!(url, pota_spot::URL);
        self.posts.fetch_add(1, Ordering::SeqCst);
        *self.last_body.lock().unwrap() = body.to_string();
        Ok((*self.status.lock().unwrap(), "no".into()))
    }
}

#[test]
fn pota_spot_obeys_switches_and_limits() {
    let fake = Arc::new(FakePost { status: Mutex::new(200), posts: AtomicUsize::new(0), last_body: Mutex::new(String::new()) });
    let path = std::env::temp_dir().join(format!("aurora-online-{}-spot.json", std::process::id()));
    std::fs::remove_file(&path).ok();
    let s = OnlineService::open(&path, fake.clone());
    let posts = || fake.posts.load(Ordering::SeqCst);
    // spento di fabbrica: niente rete
    assert!(!s.settings().pota_spot && !s.settings().pota_spot_auto);
    assert!(s.send_pota_spot("IU3ABC", "IT-0001", 14_074_000, "FT8", false, 1_000_000).is_err());
    assert_eq!(posts(), 0);
    let mut on = Settings::default();
    on.pota_spot = true;
    s.set_settings(on).expect("salvato");
    // reinvio automatico spento: rifiutato
    assert!(s.send_pota_spot("IU3ABC", "IT-0001", 14_074_000, "FT8", true, 1_000_000).is_err());
    // modo non di POTA: rifiutato senza rete
    assert!(s.send_pota_spot("IU3ABC", "IT-0001", 14_074_000, "FT2", false, 1_000_000).is_err());
    assert_eq!(posts(), 0);
    // manuale: parte
    let st = s.send_pota_spot("IU3ABC", "IT-0001", 14_074_000, "FT8", false, 1_000_000).expect("inviato");
    assert!(st.ok && st.frequency == "14074");
    assert_eq!(posts(), 1);
    assert!(fake.last_body.lock().unwrap().contains(r#""spotter":"IU3ABC""#));
    // stesso parco e frequenza entro 60 s: niente rete
    assert!(s.send_pota_spot("IU3ABC", "IT-0001", 14_074_000, "FT8", false, 1_030_000).is_err());
    assert_eq!(posts(), 1);
    // reinvio automatico acceso: dopo 60 s e su frequenza nuova parte, sulla stessa no
    on.pota_spot_auto = true;
    s.set_settings(on).expect("salvato");
    assert!(s.send_pota_spot("IU3ABC", "IT-0001", 7_074_000, "FT8", true, 1_030_000).is_err());
    assert!(s.send_pota_spot("IU3ABC", "IT-0001", 14_074_000, "FT8", true, 1_100_000).is_err());
    assert!(s.send_pota_spot("IU3ABC", "IT-0001", 7_074_000, "FT8", true, 1_100_000).is_ok());
    assert_eq!(posts(), 2);
    // solo il modo cambia (FT8 -> FT4 sulla stessa frequenza): dopo 60 s il reinvio parte
    assert!(s.send_pota_spot("IU3ABC", "IT-0001", 7_074_000, "FT4", true, 1_160_000).is_ok());
    assert_eq!(posts(), 3);
    // errore di POTA: stato visibile
    *fake.status.lock().unwrap() = 403;
    let e = s.send_pota_spot("IU3ABC", "IT-0001", 10_136_000, "FT8", false, 1_300_000).expect_err("rifiutato");
    assert!(e.detail.contains("403") && e.code == "rejected");
    let st = s.pota_spot_status();
    assert!(!st.ok && st.error.is_some());
    // spegnere la lettura degli spot non cancella lo stato dell'ultimo spot
    on.pota = false;
    s.set_settings(on).expect("salvato");
    assert_eq!(s.pota_spot_status().frequency, "10136");
    std::fs::remove_file(&path).ok();
}
