use aurora_core::{adif::parse_qsos, QsoRecord};
use logbook::{conferme::CONFIRM_TOLERANCE_MIN, Logbook};

/// 2026-11-20 10:00:00 UTC.
const AT: u64 = 1_795_168_800_000;

fn qso(call: &str, band: &str, mode: &str, on_ms: u64) -> QsoRecord {
    QsoRecord {
        call: call.into(),
        grid: "IO91".into(),
        band: band.into(),
        mode: mode.into(),
        freq_hz: 14_074_000,
        rst_sent: "-08".into(),
        rst_rcvd: "-12".into(),
        time_ms: (on_ms % 86_400_000) as u32,
        time_on_unix_ms: on_ms,
        time_off_unix_ms: on_ms + 60_000,
        ..Default::default()
    }
}

fn rec(call: &str, band: &str, mode: &str, time: &str, qsl: &str) -> String {
    format!("<CALL:{}>{call}<BAND:{}>{band}<MODE:{}>{mode}<QSO_DATE:8>20261120<TIME_ON:{}>{time}<QSL_RCVD:1>{qsl}<QSLRDATE:8>20261201<EOR>\n", call.len(), band.len(), mode.len(), time.len())
}

fn confirmed(lb: &Logbook) -> Vec<(String, Option<bool>)> {
    lb.all_qsos().unwrap().into_iter().map(|q| (q.call, q.confirmed)).collect()
}

#[test]
fn a_confirmation_within_the_tolerance_marks_the_qso_and_creates_nothing() {
    let lb = Logbook::open_in_memory().unwrap();
    lb.add(&qso("IU3ABC", "20m", "FT8", AT)).unwrap();
    lb.add(&qso("DL1ABC", "40m", "CW", AT)).unwrap();
    // 4 minuti dopo: dentro la tolleranza; il secondo e' un QSO che il log non ha; il terzo e' QSL_RCVD=N
    let text = format!("ARRL Logbook of the World Status Report<EOH>\n{}{}{}", rec("IU3ABC", "20M", "FT8", "100400", "Y"), rec("K1ABC", "20M", "FT8", "100000", "Y"), rec("DL1ABC", "40M", "CW", "100000", "N"));
    let report = lb.apply_confirmations(&parse_qsos(&text), CONFIRM_TOLERANCE_MIN).unwrap();
    assert_eq!((report.received, report.newly_confirmed, report.unmatched, report.already), (2, 1, 1, 0));
    assert_eq!(lb.count().unwrap(), 2);
    assert_eq!(confirmed(&lb), vec![("IU3ABC".into(), Some(true)), ("DL1ABC".into(), None)]);
    // la stessa conferma una seconda volta non conta come nuova
    let again = lb.apply_confirmations(&parse_qsos(&text), CONFIRM_TOLERANCE_MIN).unwrap();
    assert_eq!((again.newly_confirmed, again.already), (0, 1));
}

#[test]
fn time_band_and_mode_must_agree() {
    let lb = Logbook::open_in_memory().unwrap();
    lb.add(&qso("IU3ABC", "20m", "FT4", AT)).unwrap();
    lb.add(&qso("IU3ABD", "20m", "SSB", AT)).unwrap();
    lb.add(&qso("IU3ABE", "20m", "FT8", AT)).unwrap();
    let text = format!(
        "<EOH>{}{}{}{}",
        // FT4 come lo scrive LoTW: MFSK con sottomodo
        "<CALL:6>IU3ABC<BAND:3>20M<MODE:4>MFSK<SUBMODE:3>FT4<QSO_DATE:8>20261120<TIME_ON:6>100100<QSL_RCVD:1>Y<EOR>",
        // fonia: SSB nel log, SSB da LoTW
        rec("IU3ABD", "20M", "SSB", "095800", "Y"),
        // troppo lontano nel tempo (30 minuti)
        rec("IU3ABE", "20M", "FT8", "103000", "Y"),
        // banda sbagliata
        rec("IU3ABE", "40M", "FT8", "100000", "Y")
    );
    let report = lb.apply_confirmations(&parse_qsos(&text), CONFIRM_TOLERANCE_MIN).unwrap();
    assert_eq!((report.newly_confirmed, report.unmatched), (2, 2));
    assert_eq!(confirmed(&lb), vec![("IU3ABC".into(), Some(true)), ("IU3ABD".into(), Some(true)), ("IU3ABE".into(), None)]);
}

#[test]
fn a_cw_confirmation_does_not_confirm_a_digital_qso() {
    let lb = Logbook::open_in_memory().unwrap();
    lb.add(&qso("IU3ABC", "20m", "FT8", AT)).unwrap();
    let report = lb.apply_confirmations(&parse_qsos(&format!("<EOH>{}", rec("IU3ABC", "20M", "CW", "100000", "Y"))), CONFIRM_TOLERANCE_MIN).unwrap();
    assert_eq!(report.newly_confirmed, 0);
    // un altro modo digitale dello stesso gruppo invece si', come per LoTW (gruppo DATA)
    let report = lb.apply_confirmations(&parse_qsos(&format!("<EOH>{}", rec("IU3ABC", "20M", "FT4", "100000", "Y"))), CONFIRM_TOLERANCE_MIN).unwrap();
    assert_eq!(report.newly_confirmed, 1);
}
