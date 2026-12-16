//! Conferme per servizio (versione 9 del log): migrazione, `confirmed` calcolato, scarico LoTW, ADIF andata e ritorno, invio segnato.

use aurora_core::{adif::parse_qsos, QsoRecord};
use logbook::{adif::Station, conferme::CONFIRM_TOLERANCE_MIN, LogEdit, Logbook, QslStatus};

/// 2026-11-20 10:00:00 UTC.
const AT: u64 = 1_795_168_800_000;

fn qso(call: &str) -> QsoRecord {
    QsoRecord { call: call.into(), band: "20m".into(), mode: "FT8".into(), time_on_unix_ms: AT, time_off_unix_ms: AT + 60_000, ..Default::default() }
}

fn svc<'a>(list: &'a [QslStatus], key: &str) -> &'a QslStatus {
    list.iter().find(|s| s.service == key).expect("servizio presente")
}

#[test]
fn a_v8_log_keeps_its_confirmations_in_the_right_service() {
    let dir = std::env::temp_dir().join(format!("aurora-qsl-v8-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("log.db");
    let _ = std::fs::remove_file(&path);
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(
            "CREATE TABLE qso (id INTEGER PRIMARY KEY, call TEXT NOT NULL, grid TEXT NOT NULL, band TEXT NOT NULL, mode TEXT NOT NULL,
                freq_hz INTEGER NOT NULL, rst_sent TEXT NOT NULL, rst_rcvd TEXT NOT NULL, time_ms INTEGER NOT NULL, date TEXT NOT NULL,
                time_on TEXT NOT NULL DEFAULT '', date_off TEXT NOT NULL DEFAULT '', time_off TEXT NOT NULL DEFAULT '', confirmed INTEGER,
                state TEXT NOT NULL DEFAULT '', name TEXT NOT NULL DEFAULT '', qth TEXT NOT NULL DEFAULT '', comment TEXT NOT NULL DEFAULT '',
                exch_sent TEXT NOT NULL DEFAULT '', exch_rcvd TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT '',
                qsl_sent TEXT NOT NULL DEFAULT '', qsl_rcvd TEXT NOT NULL DEFAULT '');
             INSERT INTO qso (call, grid, band, mode, freq_hz, rst_sent, rst_rcvd, time_ms, date, time_on, confirmed, qsl_sent, qsl_rcvd) VALUES
               ('IU3ABC', 'IO91', '20m', 'FT8', 0, '', '', 0, '20261120', '100000', 1, 'Y', 'Y'),
               ('DL1ABC', '', '20m', 'FT8', 0, '', '', 0, '20261120', '100100', 1, '', ''),
               ('K1ABC', '', '20m', 'FT8', 0, '', '', 0, '20261120', '100200', NULL, 'Y', ''),
               ('F1ABC', '', '20m', 'FT8', 0, '', '', 0, '20261120', '100300', 0, '', 'N'),
               ('G1ABC', '', '20m', 'FT8', 0, '', '', 0, '20261120', '100400', 1, '', 'N');
             PRAGMA user_version = 8;",
        )
        .unwrap();
    }
    let book = Logbook::open(&path).unwrap();
    assert_eq!(book.schema_version().unwrap(), 9);
    let all = book.entries().unwrap();
    let by = |c: &str| all.iter().find(|e| e.call == c).expect("c'e'").clone();
    let (paper, old, sent, no, lotw) = (by("IU3ABC"), by("DL1ABC"), by("K1ABC"), by("F1ABC"), by("G1ABC"));
    // carta ricevuta: resta carta; LoTW non inventata
    assert!(paper.confirmed);
    assert_eq!((svc(&paper.services, "qsl").rcvd.as_str(), svc(&paper.services, "lotw").rcvd.as_str()), ("Y", ""));
    // confermato con la carta non indicata (log di prima della versione 8): la conferma passa alla carta
    assert!(old.confirmed);
    assert_eq!((svc(&old.services, "qsl").rcvd.as_str(), svc(&old.services, "lotw").rcvd.as_str()), ("Y", ""));
    // confermato con la carta indicata ma non ricevuta: veniva dallo scarico LoTW
    assert!(lotw.confirmed);
    assert_eq!((svc(&lotw.services, "qsl").rcvd.as_str(), svc(&lotw.services, "lotw").rcvd.as_str()), ("N", "Y"));
    assert!(!sent.confirmed && svc(&sent.services, "qsl").sent == "Y");
    assert!(!no.confirmed);
    // i diplomi leggono la stessa conferma
    let confirmed: Vec<(String, Option<bool>)> = book.all_qsos().unwrap().into_iter().map(|q| (q.call, q.confirmed)).collect();
    assert_eq!(confirmed[0], ("IU3ABC".into(), Some(true)));
    assert_eq!(confirmed[1], ("DL1ABC".into(), Some(true)));
    // togliere la carta non toglie LoTW
    let mut edit = LogEdit::from_entry(&lotw);
    edit.qsl_rcvd = "".into();
    let change = book.update(lotw.id, &edit).unwrap().unwrap();
    assert!(change.new.confirmed);
    drop(book);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn confirmed_follows_the_receipts_of_every_service() {
    let book = Logbook::open_in_memory().unwrap();
    let id = book.add(&qso("IU3ABC")).unwrap();
    let e = book.entry(id).unwrap().unwrap();
    assert!(!e.confirmed);
    assert_eq!(e.services.len(), 7);
    // eQSL ricevuta: confermato
    let mut edit = LogEdit::from_entry(&e);
    edit.services = vec![QslStatus { service: "eqsl".into(), rcvd: "y".into(), rcvd_date: "2026-12-01".into(), ..QslStatus::default() }];
    let e = book.update(id, &edit).unwrap().unwrap().new;
    assert!(e.confirmed);
    assert_eq!((svc(&e.services, "eqsl").rcvd.as_str(), svc(&e.services, "eqsl").rcvd_date.as_str()), ("Y", "20261201"));
    // carta Y poi tolta: resta confermato per eQSL
    let e = book.update(id, &LogEdit { qsl_rcvd: "Y".into(), ..LogEdit::from_entry(&e) }).unwrap().unwrap().new;
    let e = book.update(id, &LogEdit { qsl_rcvd: "".into(), ..LogEdit::from_entry(&e) }).unwrap().unwrap().new;
    assert!(e.confirmed);
    // eQSL tolta: non piu' confermato; Club Log inviata non conferma
    let mut edit = LogEdit::from_entry(&e);
    edit.services = vec![
        QslStatus { service: "eqsl".into(), rcvd: "N".into(), ..QslStatus::default() },
        QslStatus { service: "clublog".into(), sent: "Y".into(), rcvd: "Y".into(), ..QslStatus::default() },
    ];
    let e = book.update(id, &edit).unwrap().unwrap().new;
    assert!(!e.confirmed);
    assert_eq!((svc(&e.services, "clublog").sent.as_str(), svc(&e.services, "clublog").rcvd.as_str()), ("Y", ""));
    // stato R (richiesta) e Q (in coda) si conservano e non confermano
    let e = book.update(id, &LogEdit { qsl_sent: "q".into(), qsl_rcvd: "R".into(), ..LogEdit::from_entry(&e) }).unwrap().unwrap().new;
    assert_eq!((e.qsl_sent.as_str(), e.qsl_rcvd.as_str(), e.confirmed), ("Q", "R", false));
}

#[test]
fn the_lotw_download_touches_only_lotw() {
    let book = Logbook::open_in_memory().unwrap();
    let id = book.add(&qso("IU3ABC")).unwrap();
    let e = book.update(id, &LogEdit { qsl_rcvd: "Y".into(), ..LogEdit::from_entry(&book.entry(id).unwrap().unwrap()) }).unwrap().unwrap().new;
    assert!(e.confirmed);
    // gia' confermato dalla carta: LoTW si accende lo stesso, la carta resta
    let text = "<EOH><CALL:6>IU3ABC<BAND:3>20M<MODE:3>FT8<QSO_DATE:8>20261120<TIME_ON:6>100100<QSL_RCVD:1>Y<EOR>";
    let report = book.apply_confirmations(&parse_qsos(text), CONFIRM_TOLERANCE_MIN).unwrap();
    assert_eq!((report.newly_confirmed, report.already), (1, 0));
    let e = book.entry(id).unwrap().unwrap();
    assert_eq!((svc(&e.services, "lotw").rcvd.as_str(), svc(&e.services, "lotw").rcvd_date.len()), ("Y", 8));
    assert_eq!((svc(&e.services, "lotw").sent.as_str(), e.qsl_rcvd.as_str(), e.qsl_sent.as_str()), ("", "Y", ""));
    // tolta la carta resta confermato
    let e = book.update(id, &LogEdit { qsl_rcvd: "N".into(), ..LogEdit::from_entry(&e) }).unwrap().unwrap().new;
    assert!(e.confirmed && svc(&e.services, "lotw").rcvd == "Y");
}

#[test]
fn services_go_through_adif_and_back() {
    let file = "<EOH><call:6>IU3ABC <mode:3>FT8 <qso_date:8>20261120 <time_on:6>100000 <band:3>20m <qsl_sent:1>Y <qslsdate:8>20261121 \
        <qsl_sent_via:1>B <qsl_rcvd:1>R <lotw_qsl_sent:1>Y <lotw_qslsdate:8>20261122 <lotw_qsl_rcvd:1>Y <lotw_qslrdate:8>20261130 \
        <eqsl_qsl_sent:1>Q <qrzcom_qso_upload_status:1>Y <qrzcom_qso_download_status:1>N <hamqth_qso_upload_status:1>Y \
        <hrdlog_qso_upload_status:1>N <clublog_qso_upload_status:1>Y <clublog_qso_upload_date:8>20261123 <eor>";
    let book = Logbook::open_in_memory().unwrap();
    assert_eq!(book.import_adif(file).unwrap().added, 1);
    let e = book.entries().unwrap().remove(0);
    assert!(e.confirmed, "LoTW ricevuta conferma");
    assert_eq!((e.qsl_sent.as_str(), e.qsl_rcvd.as_str()), ("Y", "R"));
    let q = svc(&e.services, "qsl");
    assert_eq!((q.sent_date.as_str(), q.sent_via.as_str()), ("20261121", "B"));
    assert_eq!(svc(&e.services, "lotw").rcvd_date, "20261130");
    assert_eq!(svc(&e.services, "eqsl").sent, "Q");
    assert_eq!((svc(&e.services, "qrz").sent.as_str(), svc(&e.services, "qrz").rcvd.as_str()), ("Y", "N"));
    assert_eq!((svc(&e.services, "hamqth").sent.as_str(), svc(&e.services, "hrdlog").sent.as_str()), ("Y", "N"));
    assert_eq!(svc(&e.services, "clublog").sent_date, "20261123");
    let station = Station { call: "IU3ABC".into(), grid: "IO91wm".into(), tx_power: String::new() };
    let (text, n) = book.export_jtdx_adif(&station, None, None).unwrap();
    assert_eq!(n, 1);
    for tag in ["<qsl_sent:1>Y", "<qsl_rcvd:1>R", "<qslsdate:8>20261121", "<qsl_sent_via:1>B", "<lotw_qsl_rcvd:1>Y", "<lotw_qslrdate:8>20261130", "<eqsl_qsl_sent:1>Q", "<qrzcom_qso_download_status:1>N", "<hamqth_qso_upload_status:1>Y", "<clublog_qso_upload_date:8>20261123"] {
        assert!(text.contains(tag), "{tag} in {text}");
    }
    // e di nuovo dentro: stesso QSO, stessi stati
    let other = Logbook::open_in_memory().unwrap();
    other.import_adif(&text).unwrap();
    assert_eq!(other.entries().unwrap().remove(0).services, e.services);
    // un ADIF vecchio senza campi dei servizi si importa come prima
    let old = Logbook::open_in_memory().unwrap();
    old.import_adif("<call:5>K1ABC<mode:3>SSB<band:3>15m<qso_date:8>20261001<time_on:4>1530<qsl_rcvd:1>Y<eor>").unwrap();
    let e = old.entries().unwrap().remove(0);
    assert!(e.confirmed && e.qsl_rcvd == "Y");
}

#[test]
fn a_tqsl_upload_marks_lotw_sent() {
    let book = Logbook::open_in_memory().unwrap();
    let id = book.add(&qso("IU3ABC")).unwrap();
    let record = "<CALL:6>IU3ABC <BAND:3>20m <MODE:3>FT8 <QSO_DATE:8>20261120 <TIME_ON:6>100000 <EOR>".to_string();
    assert_eq!(book.mark_sent("lotw", &[record], "20261206").unwrap(), 1);
    let e = book.entry(id).unwrap().unwrap();
    assert_eq!((svc(&e.services, "lotw").sent.as_str(), svc(&e.services, "lotw").sent_date.as_str()), ("Y", "20261206"));
    assert!(!e.confirmed, "inviata non vuol dire confermata");
}

/// #213: importare un ADIF per aggiornare le conferme dei QSO gia' presenti (scelta spenta di fabbrica).
mod import_conferme {
    use super::svc;
    use logbook::{ImportOptions, Logbook};

    const BASE: &str = "<call:5>K1ABC <mode:3>FT8 <qso_date:8>20261120 <time_on:6>100000 <band:3>20m <eor>\
        <call:5>DL1AB <mode:3>FT8 <qso_date:8>20261120 <time_on:6>101000 <band:3>20m <qsl_rcvd:1>Y <qslrdate:8>20261201 <eor>";
    /// Gli stessi QSO (inizio entro due minuti), con le conferme scaricate da LoTW e una QSL di carta; piu' un QSO nuovo.
    const WITH_CONFIRMATIONS: &str = "<call:5>K1ABC <mode:3>FT8 <qso_date:8>20261120 <time_on:6>100100 <band:3>20m \
        <lotw_qsl_rcvd:1>Y <lotw_qslrdate:8>20261210 <eqsl_qsl_rcvd:1>V <eor>\
        <call:5>DL1AB <mode:3>FT8 <qso_date:8>20261120 <time_on:6>101000 <band:3>20m <qsl_rcvd:1>Y <qslrdate:8>20261215 <eor>\
        <call:5>F1ABC <mode:3>FT8 <qso_date:8>20261120 <time_on:6>102000 <band:3>20m <lotw_qsl_rcvd:1>Y <eor>";

    fn book() -> Logbook {
        let book = Logbook::open_in_memory().unwrap();
        assert_eq!(book.import_adif(BASE).unwrap().added, 2);
        book
    }

    fn by(book: &Logbook, call: &str) -> logbook::LogEntry {
        book.entries().unwrap().into_iter().find(|e| e.call == call).expect("QSO presente")
    }

    #[test]
    fn with_the_option_a_duplicate_gets_the_new_confirmations_and_a_new_qso_is_added() {
        let book = book();
        let r = book.import_adif_with(WITH_CONFIRMATIONS, ImportOptions { update_confirmations: true }).unwrap();
        assert_eq!((r.read, r.added, r.duplicates, r.confirmed), (3, 1, 2, 1));
        let k = by(&book, "K1ABC");
        assert!(k.confirmed);
        assert_eq!((svc(&k.services, "lotw").rcvd.as_str(), svc(&k.services, "lotw").rcvd_date.as_str()), ("Y", "20261210"));
        assert_eq!(svc(&k.services, "eqsl").rcvd, "Y", "V (verificata) conta come ricevuta");
        // la carta gia' ricevuta resta com'era, data compresa
        let d = by(&book, "DL1AB");
        assert_eq!((d.qsl_rcvd.as_str(), svc(&d.services, "qsl").rcvd_date.as_str()), ("Y", "20261201"));
        // il QSO nuovo entra come prima, con le sue conferme
        assert!(by(&book, "F1ABC").confirmed);
        // una seconda volta non c'e' piu' niente da aggiornare
        let again = book.import_adif_with(WITH_CONFIRMATIONS, ImportOptions { update_confirmations: true }).unwrap();
        assert_eq!((again.added, again.duplicates, again.confirmed), (0, 3, 0));
    }

    #[test]
    fn without_the_option_nothing_changes() {
        let book = book();
        let before = book.entries().unwrap();
        let r = book.import_adif(WITH_CONFIRMATIONS).unwrap();
        assert_eq!((r.added, r.duplicates, r.confirmed), (1, 2, 0));
        let k = by(&book, "K1ABC");
        assert!(!k.confirmed && svc(&k.services, "lotw").rcvd.is_empty());
        assert_eq!(by(&book, "DL1AB").services, before.iter().find(|e| e.call == "DL1AB").unwrap().services);
    }

    #[test]
    fn a_confirmation_is_never_taken_away() {
        let book = book();
        // il file dice «non ricevuta» (N) o non dice niente: la carta del log resta
        let file = "<call:5>DL1AB <mode:3>FT8 <qso_date:8>20261120 <time_on:6>101000 <band:3>20m <qsl_rcvd:1>N <lotw_qsl_rcvd:1>N <eor>";
        let r = book.import_adif_with(file, ImportOptions { update_confirmations: true }).unwrap();
        assert_eq!((r.duplicates, r.confirmed), (1, 0));
        let d = by(&book, "DL1AB");
        assert!(d.confirmed);
        assert_eq!((d.qsl_rcvd.as_str(), svc(&d.services, "lotw").rcvd.as_str()), ("Y", ""));
    }
}
