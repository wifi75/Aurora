//! Statistiche del log: totali, mesi, bande, modi, ore, conferme, QSO piu' lontano e filtri.

use logbook::{
    statistiche::{grid_distance_km, StatsFilter},
    Logbook,
};

fn rec(call: &str, grid: &str, band: &str, mode: &str, date: &str, time: &str, extra: &str) -> String {
    format!(
        "<CALL:{}>{call} <GRIDSQUARE:{}>{grid} <BAND:{}>{band} <MODE:{}>{mode} <QSO_DATE:8>{date} <TIME_ON:6>{time} {extra}<EOR>\n",
        call.len(),
        grid.len(),
        band.len(),
        mode.len()
    )
}

fn book() -> Logbook {
    let book = Logbook::open_in_memory().unwrap();
    let mut text = String::from("<EOH>\n");
    // 2026-01-05 e' un lunedi', 2026-01-11 una domenica
    text += &rec("DL1ABC", "JO62", "20m", "FT8", "20260105", "080000", "<LOTW_QSL_RCVD:1>Y ");
    text += &rec("DL1ABC", "JO62", "40m", "FT8", "20260105", "090000", "");
    text += &rec("K1ABC", "FN42", "20m", "FT8", "20260111", "230000", "<QSL_RCVD:1>Y <EQSL_QSL_RCVD:1>Y ");
    text += &rec("JA1ABC", "PM95", "20m", "FT4", "20260310", "070000", "<QRZCOM_QSO_DOWNLOAD_STATUS:1>Y ");
    text += &rec("F1ABC", "JN18", "40m", "SSB", "20261224", "120000", "");
    text += &rec("VK2ABC", "QF56", "15m", "FT8", "20251201", "100000", "<LOTW_QSL_RCVD:1>Y ");
    text += &rec("G1ABC", "", "20m", "CW", "20251202", "101500", "");
    let report = book.import_adif(&text).unwrap();
    assert_eq!(report.added, 7);
    book
}

#[test]
fn totals_months_bands_modes_and_hours() {
    let s = book().stats(&StatsFilter::default(), "IO91wm").unwrap();
    assert_eq!(s.total, 7);
    assert_eq!(s.calls, 6);
    assert_eq!(s.confirmed, 4);
    assert_eq!(s.by_month[0], 3);
    assert_eq!(s.by_month[2], 1);
    assert_eq!(s.by_month[11], 3);
    assert_eq!(s.by_band[0].key, "20m");
    assert_eq!(s.by_band[0].qsos, 4);
    assert_eq!(s.by_mode[0].key, "FT8");
    assert_eq!(s.by_mode[0].qsos, 4);
    // lunedi' 08 e 09, domenica 23
    assert_eq!(s.by_hour[0][8], 1);
    assert_eq!(s.by_hour[0][9], 1);
    assert_eq!(s.by_hour[6][23], 1);
    assert_eq!(s.by_hour.iter().flatten().sum::<u64>(), 7);
    let conf = |k: &str| s.confirmed_by.iter().find(|c| c.key == k).map(|c| c.qsos);
    assert_eq!(conf("lotw"), Some(2));
    assert_eq!(conf("qsl"), Some(1));
    assert_eq!(conf("eqsl"), Some(1));
    assert_eq!(conf("qrz"), Some(1));
    assert_eq!(s.years, vec![2026, 2025]);
    assert_eq!(s.distinct_calls.len(), 6);
    let far = s.farthest.expect("QSO piu' lontano");
    assert_eq!(far.call, "VK2ABC");
    assert!(far.km > 16_000, "{}", far.km);
}

#[test]
fn filters_by_year_band_and_mode() {
    let b = book();
    let y = b.stats(&StatsFilter { year: Some(2025), ..Default::default() }, "").unwrap();
    assert_eq!(y.total, 2);
    assert!(y.farthest.is_none(), "senza locatore della stazione niente distanza");
    // anni, bande e modi dei filtri restano quelli di tutto il log
    assert_eq!(y.years.len(), 2);
    let band = b.stats(&StatsFilter { band: Some("20M".into()), ..Default::default() }, "IO91wm").unwrap();
    assert_eq!(band.total, 4);
    let all = b.stats(&StatsFilter { year: Some(2026), band: Some("20m".into()), mode: Some("ft8".into()) }, "IO91wm").unwrap();
    assert_eq!(all.total, 2);
    assert_eq!(all.calls, 2);
    let none = b.stats(&StatsFilter { year: Some(1999), ..Default::default() }, "IO91wm").unwrap();
    assert_eq!(none.total, 0);
    assert!(none.by_band.is_empty());
}

#[test]
fn grid_distance_is_reasonable() {
    let km = grid_distance_km("IO91wm", "JN45").unwrap();
    assert!((800.0..1200.0).contains(&km), "{km}");
    assert!(grid_distance_km("XX", "JN45").is_none());
}
