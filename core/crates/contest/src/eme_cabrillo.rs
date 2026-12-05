//! Il Cabrillo del contest internazionale EME dell'ARRL, fatto dal log ADIF (porting di `logbook/EmeCabrillo.cpp` di WSJT-X 3.3.0 beta 11,
//! GPL-3.0).
//!
//! Le regole chiedono i locatori a 4 caratteri di tutte e due le stazioni su ogni riga QSO («QSO: banda modo data ora mio-nominativo
//! mio-locatore nominativo locatore»), contano una stazione una volta per banda da ogni locatore da cui lavora (in qualunque modo), danno 100
//! punti a QSO e prendono come moltiplicatori i locatori diversi lavorati su ogni banda, sommati sulle bande. Un solo log copre tutti i fine
//! settimana del contest; i fine settimana si ricavano dai giorni scelti, senza date incorporate.
//!
//! Scelte come in WSJT-X: i QSO ripetuti (stessa banda, stessa stazione, stesso locatore) restano nel log ma valgono zero punti; i QSO senza
//! locatore restano nel log (il rapporto ricevuto prende il posto del locatore) e fanno punti ma nessun moltiplicatore; le copie dello stesso QSO
//! in log diversi si fondono in uno.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// Un record ADIF: nome del campo (maiuscolo) → valore.
pub type Record = HashMap<String, String>;

/// Una data civile (anno, mese, giorno); l'ordine e' quello del calendario.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Date {
    pub fn new(year: i32, month: u32, day: u32) -> Option<Date> {
        let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
        let days = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => 28 + u32::from(leap),
            _ => return None,
        };
        (1..=days).contains(&day).then_some(Date { year, month, day })
    }

    /// `aaaammgg`, otto cifre e una data valida.
    pub fn parse8(text: &str) -> Option<Date> {
        if text.len() != 8 || !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Date::new(text[..4].parse().ok()?, text[4..6].parse().ok()?, text[6..8].parse().ok()?)
    }

    /// Il numero del giorno (giorni dal 1970-01-01), per sapere se due date sono consecutive.
    pub fn day_number(&self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let mp = (i64::from(self.month) + 9) % 12;
        let doy = (153 * mp + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// `aaaa-mm-gg`.
    pub fn iso(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// Le bande del contest, dalla piu' bassa: nome ADIF, codice Cabrillo, estremi in MHz.
const BANDS: [(&str, &str, f64, f64); 17] = [
    ("6m", "50", 50., 54.),
    ("4m", "70", 70., 71.),
    ("2m", "144", 144., 148.),
    ("1.25m", "222", 222., 225.),
    ("70cm", "432", 420., 450.),
    ("33cm", "902", 902., 928.),
    ("23cm", "1.2G", 1240., 1300.),
    ("13cm", "2.3G", 2300., 2450.),
    ("9cm", "3.4G", 3300., 3500.),
    ("6cm", "5.7G", 5650., 5925.),
    ("3cm", "10G", 10000., 10500.),
    ("1.25cm", "24G", 24000., 24250.),
    ("6mm", "47G", 47000., 47200.),
    ("4mm", "75G", 75500., 81000.),
    ("2.5mm", "122G", 119_980., 123_000.),
    ("2mm", "134G", 134_000., 149_000.),
    ("1mm", "241G", 241_000., 250_000.),
];

fn band_order(code: &str) -> usize {
    BANDS.iter().position(|b| b.1 == code).unwrap_or(99)
}

fn value<'a>(record: &'a Record, name: &str) -> &'a str {
    record.get(name).map_or("", String::as_str)
}

fn is_satellite(record: &Record) -> bool {
    !value(record, "SAT_NAME").trim().is_empty() || value(record, "PROP_MODE").trim().eq_ignore_ascii_case("SAT")
}

/// Un'altra propagazione di EME, come scritta nel log («SAT», «TR», «MS»...); vuota per l'EME e per i record senza `PROP_MODE`
/// (WSJT-X non lo scrive).
fn other_propagation(record: &Record) -> String {
    if is_satellite(record) {
        return "SAT".into();
    }
    let mode = value(record, "PROP_MODE").trim().to_uppercase();
    if mode == "EME" { String::new() } else { mode }
}

/// `hhmmss` di `TIME_ON`, altrimenti di `TIME_OFF` (secondi 00 se non scritti); vuoto se nessuno e' un'ora.
fn time6(record: &Record) -> String {
    for name in ["TIME_ON", "TIME_OFF"] {
        let t = value(record, name).trim();
        if (t.len() == 4 || t.len() == 6) && t.bytes().all(|b| b.is_ascii_digit()) {
            return format!("{t}00").chars().take(6).collect();
        }
    }
    String::new()
}

/// `aaaammgg` di `QSO_DATE`, altrimenti di `QSO_DATE_OFF`; vuoto se nessuno e' una data.
fn date8(record: &Record) -> String {
    for name in ["QSO_DATE", "QSO_DATE_OFF"] {
        let d = value(record, name).trim();
        if Date::parse8(d).is_some() {
            return d.to_string();
        }
    }
    String::new()
}

pub fn record_date(record: &Record) -> Option<Date> {
    Date::parse8(&date8(record))
}

/// L'ora del QSO, `hhmm`; vuota se non c'e'. Un QSO senza ora e' segnalato, mai scritto come 0000.
pub fn record_time(record: &Record) -> String {
    time6(record).chars().take(4).collect()
}

/// L'identita' di un QSO: nominativo, data e ora.
pub fn record_key(record: &Record) -> String {
    format!("{}|{}|{}", value(record, "CALL").trim().to_uppercase(), date8(record), record_time(record))
}

/// I record di un file ADIF (l'intestazione e' saltata; le lunghezze sono in byte, quindi un `<EOR>` dentro un campo non e' preso per quello vero).
pub fn read_adif(adif: &[u8]) -> Vec<Record> {
    let mut records = Vec::new();
    let mut current = Record::new();
    let mut pos = 0;
    while pos < adif.len() {
        let Some(lt) = adif[pos..].iter().position(|&b| b == b'<') else { break };
        let start = pos + lt;
        // <nome[:lunghezza[:tipo]]>
        let Some(gt) = adif[start..].iter().position(|&b| b == b'>').map(|g| start + g) else { break };
        let inner = &adif[start + 1..gt];
        let mut parts = inner.split(|&b| b == b':');
        let name = parts.next().unwrap_or_default();
        let length = parts.next();
        let kind = parts.next();
        let well_formed = !name.is_empty()
            && name.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_')
            && length.is_none_or(|l| !l.is_empty() && l.iter().all(u8::is_ascii_digit))
            && kind.is_none_or(|k| k.len() == 1 && k[0].is_ascii_alphabetic())
            && parts.next().is_none()
            && (length.is_some() || kind.is_none());
        if !well_formed {
            pos = start + 1;
            continue;
        }
        let name = String::from_utf8_lossy(name).to_uppercase();
        pos = gt + 1;
        if name == "EOH" {
            if records.is_empty() {
                current.clear();
            }
        } else if name == "EOR" {
            if !current.is_empty() {
                records.push(std::mem::take(&mut current));
            }
            current.clear();
        } else if let Some(length) = length {
            let n: usize = String::from_utf8_lossy(length).parse().unwrap_or(0);
            let end = (pos + n).min(adif.len());
            current.insert(name, String::from_utf8_lossy(&adif[pos..end]).into_owned());
            pos = end;
        }
    }
    // un ultimo record senza `<EOR>` (file tagliato) conta lo stesso
    if !value(&current, "CALL").trim().is_empty() {
        records.push(current);
    }
    records
}

/// La banda Cabrillo di un record («50», «144», «1.2G», «10G»...); vuota se non e' una banda del contest, se e' un QSO via satellite o se
/// il log dice un'altra propagazione che non sia EME.
pub fn band_code(record: &Record) -> String {
    if !other_propagation(record).is_empty() {
        return String::new();
    }
    let band = value(record, "BAND").trim().to_lowercase();
    if !band.is_empty() {
        return BANDS.iter().find(|b| b.0 == band).map(|b| b.1.to_string()).unwrap_or_default();
    }
    if let Ok(mhz) = value(record, "FREQ").trim().parse::<f64>() {
        if let Some(b) = BANDS.iter().find(|b| b.2 <= mhz && mhz <= b.3) {
            return b.1.to_string();
        }
    }
    String::new()
}

/// Il modo Cabrillo: CW, PH o DG (qualunque modo digitale).
pub fn mode_code(record: &Record) -> &'static str {
    let mode = value(record, "MODE").trim().to_uppercase();
    if mode == "CW" {
        "CW"
    } else if ["SSB", "USB", "LSB", "AM", "FM", "DIGITALVOICE"].contains(&mode.as_str()) {
        "PH"
    } else {
        "DG"
    }
}

/// Il modo come lo chiama il log: `SUBMODE` se c'e' (Q65, FT8, MSK144...), altrimenti `MODE` (CW, SSB...).
pub fn mode_name(record: &Record) -> String {
    let mut name = value(record, "SUBMODE").trim().to_uppercase();
    if name.is_empty() {
        name = value(record, "MODE").trim().to_uppercase();
    }
    if name.is_empty() { "?".into() } else { name }
}

/// La lettera senza accento, per le lettere latine con accento piu' comuni (come la scomposizione NFKD di Qt); `None` se non si scompone.
fn base_letter(c: char) -> Option<&'static str> {
    const TABLE: [(&str, &str); 24] = [
        ("ÀÁÂÃÄÅĀĂĄ", "A"),
        ("àáâãäåāăą", "a"),
        ("ÇĆĈĊČ", "C"),
        ("çćĉċč", "c"),
        ("ĎĐ", "D"),
        ("ďđ", "d"),
        ("ÈÉÊËĒĔĖĘĚ", "E"),
        ("èéêëēĕėęě", "e"),
        ("ĜĞĠĢ", "G"),
        ("ĝğġģ", "g"),
        ("ÌÍÎÏĨĪĬĮİ", "I"),
        ("ìíîïĩīĭįı", "i"),
        ("ĹĻĽĿŁ", "L"),
        ("ĺļľŀł", "l"),
        ("ÑŃŅŇ", "N"),
        ("ñńņň", "n"),
        ("ÒÓÔÕÖØŌŎŐ", "O"),
        ("òóôõöøōŏő", "o"),
        ("ŔŖŘ", "R"),
        ("ŕŗř", "r"),
        ("ŚŜŞŠ", "S"),
        ("śŝşš", "s"),
        ("ÙÚÛÜŨŪŬŮŰŲ", "U"),
        ("ùúûüũūŭůűų", "u"),
    ];
    const TABLE2: [(&str, &str); 6] = [("ŢŤ", "T"), ("ţť", "t"), ("ÝŶŸ", "Y"), ("ýÿŷ", "y"), ("ŹŻŽ", "Z"), ("źżž", "z")];
    TABLE.iter().chain(TABLE2.iter()).find(|(set, _)| set.contains(c)).map(|(_, base)| *base)
}

/// Testo in ASCII semplice, come vuole il Cabrillo: gli accenti tolti (Jürgen → Jurgen), alcune lettere scritte per esteso; quel che resta
/// fuori dall'ASCII diventa «?».
pub fn ascii(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let spelled = match c {
            'ß' => Some("ss"),
            'ø' => Some("o"),
            'Ø' => Some("O"),
            'æ' => Some("ae"),
            'Æ' => Some("AE"),
            'ł' => Some("l"),
            'Ł' => Some("L"),
            'đ' => Some("d"),
            'Đ' => Some("D"),
            'œ' => Some("oe"),
            'Œ' => Some("OE"),
            _ => None,
        };
        if let Some(s) = spelled {
            out.push_str(s);
        } else if c.is_ascii() {
            out.push(c);
        } else if let Some(b) = base_letter(c) {
            out.push_str(b);
        } else {
            out.push('?');
        }
    }
    out
}

/// Un locatore a 4 caratteri («JN68») da un locatore; vuoto se non lo e' («RR73» e' il saluto, mai un locatore).
pub fn grid4(grid: &str) -> String {
    let g: String = grid.trim().to_uppercase().chars().take(4).collect();
    let b = g.as_bytes();
    let ok = b.len() == 4 && b[..2].iter().all(|c| (b'A'..=b'R').contains(c)) && b[2..].iter().all(u8::is_ascii_digit);
    if ok && g != "RR73" { g } else { String::new() }
}

/// Un log pronto per [`select`]: cio' che non dipende da giorni, bande, modi o locatori scritti a mano e' calcolato una volta.
#[derive(Debug, Default)]
pub struct Log {
    /// In ordine di tempo.
    pub records: Vec<Record>,
    /// `record_date` di ciascuno (anch'esse in ordine).
    pub dates: Vec<Option<Date>>,
    /// Nominativo → l'ultimo locatore scritto per lui.
    pub known: HashMap<String, String>,
}

pub fn prepare(records: &[Record]) -> Log {
    let keys: Vec<String> = records.iter().map(|r| format!("{}{}", date8(r), time6(r))).collect();
    let mut order: Vec<usize> = (0..records.len()).collect();
    order.sort_by(|&a, &b| keys[a].cmp(&keys[b]));
    let mut log = Log::default();
    for index in order {
        let record = &records[index];
        log.records.push(record.clone());
        log.dates.push(Date::parse8(&keys[index][..keys[index].len().min(8)]));
        let grid = value(record, "GRIDSQUARE");
        if !grid.is_empty() {
            let g = grid4(grid);
            if !g.is_empty() {
                log.known.insert(value(record, "CALL").trim().to_uppercase(), g);
            }
        }
    }
    log
}

/// Il gruppo di bande: «50-1296 MHz» o «2.3 GHz and up». Ogni gruppo ha i suoi fine settimana.
pub fn band_group(code: &str) -> &'static str {
    if band_order(code) <= band_order("1.2G") { "50-1296 MHz" } else { "2.3 GHz and up" }
}

/// I giorni scelti come fine settimana: serie di date consecutive, in ordine di data.
pub fn weekends(days: &BTreeSet<Date>) -> Vec<Vec<Date>> {
    let mut result: Vec<Vec<Date>> = Vec::new();
    for &day in days {
        match result.last_mut() {
            Some(last) if last.last().is_some_and(|l| day.day_number() - l.day_number() == 1) => last.push(day),
            _ => result.push(vec![day]),
        }
    }
    result
}

/// I record di piu' log (per esempio uno per PC di una stazione multi-operatore) in un solo elenco, ognuno con `_FILE` = l'indice del suo log.
/// Lo stesso QSO (`record_key` e banda) in un log successivo e' una copia e si lascia fuori (nelle `copies` se date); i ripetuti dentro un
/// solo log restano: sono i doppi del contest. Una copia puo' sapere di piu': il suo locatore si prende se quello tenuto non ne ha, e uno
/// diverso va in `_GRID2` perche' lo decida l'operatore.
pub fn merge(logs: &[Vec<Record>], mut copies: Option<&mut Vec<Record>>) -> Vec<Record> {
    let mut first: HashMap<String, (usize, usize)> = HashMap::new();
    let mut result: Vec<Record> = Vec::new();
    for (i, log) in logs.iter().enumerate() {
        for record in log {
            let mut record = record.clone();
            let mut band = band_code(&record);
            if band.is_empty() {
                band = value(&record, "BAND").trim().to_lowercase();
            }
            let key = format!("{}|{band}", record_key(&record));
            record.insert("_FILE".into(), i.to_string());
            match first.get(&key).copied() {
                Some((log_of, index)) if log_of != i => {
                    let kept = &mut result[index];
                    let grid = grid4(value(&record, "GRIDSQUARE"));
                    let kept_grid = grid4(value(kept, "GRIDSQUARE"));
                    if !grid.is_empty() && kept_grid.is_empty() {
                        kept.insert("GRIDSQUARE".into(), value(&record, "GRIDSQUARE").to_string());
                    } else if !grid.is_empty() && grid != kept_grid {
                        kept.insert("_GRID2".into(), grid);
                    }
                    if let Some(c) = copies.as_deref_mut() {
                        c.push(record);
                    }
                }
                seen => {
                    if seen.is_none() {
                        first.insert(key, (i, result.len()));
                    }
                    result.push(record);
                }
            }
        }
    }
    result
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Qso {
    pub band: String,
    pub mode: String,
    pub date: Option<Date>,
    /// `hhmm`.
    pub time: String,
    pub my_call: String,
    pub my_grid: String,
    pub call: String,
    pub grid: String,
    /// `RST_RCVD`: va nella colonna del locatore se non se ne conosce uno (come negli esempi dell'ARRL).
    pub report: String,
    pub key: String,
    /// Il locatore e' preso da un altro QSO con lo stesso nominativo.
    pub filled: bool,
    /// Il locatore e' stato scritto a mano.
    pub entered: bool,
    /// Gia' lavorato sulla banda da quel locatore.
    pub dupe: bool,
    /// Un altro log ha questo altro locatore per il QSO.
    pub grid2: String,
    pub mode_name: String,
    pub op: String,
}

#[derive(Debug, Clone, Default)]
pub struct Weekend {
    pub days: Vec<Date>,
    /// Il gruppo di bande con piu' QSO; vuoto se pari o nessuno.
    pub group: String,
    pub qsos: BTreeMap<String, i32>,
}

#[derive(Debug, Default)]
pub struct Selection {
    /// Il log da inviare, in ordine di tempo.
    pub qsos: Vec<Qso>,
    pub dupes: Vec<Qso>,
    /// Senza locatore: nella colonna va il rapporto.
    pub no_grid: Vec<Qso>,
    /// Ne' locatore ne' rapporto: l'ARRL rifiuta un log con la colonna vuota, quindi lo deve scrivere l'operatore.
    pub no_grid_or_report: Vec<Qso>,
    /// Scritti senza locatore (anche quelli che un locatore preso o scritto rende doppi, per poterlo correggere).
    pub need_grid: Vec<Qso>,
    pub modes: BTreeMap<String, i32>,
    pub mode_out: i32,
    pub bands: BTreeSet<String>,
    pub no_time: Vec<String>,
    pub not_eme: i32,
    pub weekends: Vec<Weekend>,
    pub off_weekend: Vec<Qso>,
    pub operators: Vec<String>,
    pub satellite: i32,
    pub other: i32,
}

/// I QSO di un log da inviare: fatti in uno dei `days`, su una banda di `bands` (tutte se vuoto). `fixes` sono i locatori scritti a mano per
/// i record senza locatore (`record_key` → locatore): valgono piu' di uno trovato in un altro QSO con lo stesso nominativo e riempiono gli
/// altri QSO di quel nominativo che non ne hanno. Un QSO su una banda dell'altro gruppo rispetto al suo fine settimana va in `off_weekend` e,
/// con `leave_out_off_weekend`, si lascia fuori. `modes` (valori di `mode_name`, vuoto = tutti) lascia fuori gli altri modi.
#[allow(clippy::too_many_arguments)]
pub fn select(
    log: &Log,
    days: &BTreeSet<Date>,
    my_call: &str,
    my_grid: &str,
    bands: &BTreeSet<String>,
    fixes: &HashMap<String, String>,
    leave_out_off_weekend: bool,
    modes: &BTreeSet<String>,
) -> Selection {
    let mut result = Selection::default();
    // i record dei giorni scelti, in ordine di tempo: le date del log sono in ordine
    let mut chosen: Vec<usize> = Vec::new();
    for &day in days {
        for (i, d) in log.dates.iter().enumerate() {
            if *d == Some(day) && !value(&log.records[i], "CALL").trim().is_empty() {
                chosen.push(i);
            }
        }
    }
    for days_of_weekend in weekends(days) {
        result.weekends.push(Weekend { days: days_of_weekend, ..Weekend::default() });
    }
    let mut weekend_of_day: HashMap<Date, usize> = HashMap::new();
    for (i, w) in result.weekends.iter().enumerate() {
        for &d in &w.days {
            weekend_of_day.insert(d, i);
        }
    }
    // un locatore scritto serve anche agli altri QSO dello stesso nominativo, se nessuno ne ha uno nel log
    let mut known = log.known.clone();
    let mut typed: HashMap<String, String> = HashMap::new();
    for &index in &chosen {
        let record = &log.records[index];
        let band = band_code(record);
        let date = log.dates[index];
        if let (Some(date), false) = (date, band.is_empty()) {
            if (bands.is_empty() || bands.contains(&band)) && (modes.is_empty() || modes.contains(&mode_name(record))) {
                if let Some(&w) = weekend_of_day.get(&date) {
                    *result.weekends[w].qsos.entry(band_group(&band).to_string()).or_insert(0) += 1;
                }
            }
        }
        if fixes.is_empty() {
            continue;
        }
        let g = grid4(fixes.get(&record_key(record)).map_or("", String::as_str));
        let call = value(record, "CALL").trim().to_uppercase();
        if !g.is_empty() {
            typed.entry(call).or_insert(g);
        }
    }
    for (call, g) in typed {
        known.entry(call).or_insert(g);
    }
    let mut group_of_day: HashMap<Date, String> = HashMap::new();
    for weekend in &mut result.weekends {
        let mut most = 0;
        for (group, &count) in &weekend.qsos {
            if count > most {
                most = count;
                weekend.group = group.clone();
            } else if count == most {
                weekend.group.clear(); // pari: non si sa
            }
        }
        for &d in &weekend.days {
            group_of_day.insert(d, weekend.group.clone());
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    for &index in &chosen {
        let record = &log.records[index];
        let call = value(record, "CALL").trim().to_uppercase();
        let date = log.dates[index];
        let band = band_code(record);
        if band.is_empty() {
            let propagation = other_propagation(record);
            if propagation == "SAT" {
                result.satellite += 1;
            } else if !propagation.is_empty() {
                result.not_eme += 1; // scritto come TR, MS...
            } else {
                result.other += 1;
            }
            continue;
        }
        result.bands.insert(band.clone());
        if !bands.is_empty() && !bands.contains(&band) {
            result.other += 1;
            continue;
        }
        let name = mode_name(record);
        *result.modes.entry(name.clone()).or_insert(0) += 1;
        if !modes.is_empty() && !modes.contains(&name) {
            result.mode_out += 1;
            continue;
        }
        let mut qso = Qso { mode_name: name, band: band.clone(), mode: mode_code(record).to_string(), date, time: record_time(record), ..Qso::default() };
        if qso.time.is_empty() {
            // niente `TIME_ON` ne' `TIME_OFF`: segnalato, mai 0000
            result.no_time.push(call);
            continue;
        }
        qso.my_call = value(record, "STATION_CALLSIGN").trim().to_uppercase();
        if qso.my_call.is_empty() {
            qso.my_call = my_call.trim().to_uppercase();
        }
        qso.my_grid = grid4(value(record, "MY_GRIDSQUARE"));
        if qso.my_grid.is_empty() {
            qso.my_grid = grid4(my_grid);
        }
        qso.call = call.clone();
        qso.key = record_key(record);
        qso.grid = grid4(value(record, "GRIDSQUARE"));
        qso.grid2 = grid4(value(record, "_GRID2")); // un altro log ha un altro locatore
        let fixed = grid4(fixes.get(&qso.key).map_or("", String::as_str));
        if (qso.grid.is_empty() || !qso.grid2.is_empty()) && !fixed.is_empty() {
            qso.grid = fixed;
            qso.entered = true;
        } else if qso.grid.is_empty() {
            if let Some(g) = known.get(&call) {
                qso.grid = g.clone();
                qso.filled = true;
            }
        }
        qso.report = ascii(value(record, "RST_RCVD").trim()).split_whitespace().collect::<Vec<_>>().join(" ");
        qso.op = value(record, "OPERATOR").trim().to_uppercase();
        let weekend_group = date.and_then(|d| group_of_day.get(&d)).cloned().unwrap_or_default();
        if !weekend_group.is_empty() && band_group(&band) != weekend_group {
            result.off_weekend.push(qso.clone());
            if leave_out_off_weekend {
                continue;
            }
        }
        if qso.grid.is_empty() {
            // nel log comunque: l'ARRL riempie il locatore, e un QSO che manca dal nostro conta contro la stazione che l'ha scritto; fa un QSO ma
            // nessun moltiplicatore, e senza locatore non si controllano i ripetuti
            result.no_grid.push(qso.clone());
            if qso.report.is_empty() {
                result.no_grid_or_report.push(qso.clone());
            }
            result.need_grid.push(qso.clone());
            result.qsos.push(qso);
            continue;
        }
        let once = format!("{band}|{call}|{}", qso.grid);
        if seen.contains(&once) {
            // un ripetuto non vale nulla ma resta nel log: chi controlla incrocia i log
            qso.dupe = true;
            result.dupes.push(qso.clone());
        } else {
            seen.insert(once);
        }
        // anche quando i log non concordano sul locatore: lo decide l'operatore
        if qso.filled || qso.entered || !qso.grid2.is_empty() {
            result.need_grid.push(qso.clone());
        }
        result.qsos.push(qso);
    }
    let operators: BTreeSet<String> = result.qsos.iter().filter(|q| !q.op.is_empty()).map(|q| q.op.clone()).collect();
    result.operators = operators.into_iter().collect();
    result
}

/// Come [`select`], dai record come letti.
#[allow(clippy::too_many_arguments)]
pub fn select_records(
    records: &[Record],
    days: &BTreeSet<Date>,
    my_call: &str,
    my_grid: &str,
    bands: &BTreeSet<String>,
    fixes: &HashMap<String, String>,
    leave_out_off_weekend: bool,
    modes: &BTreeSet<String>,
) -> Selection {
    select(&prepare(records), days, my_call, my_grid, bands, fixes, leave_out_off_weekend, modes)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BandScore {
    pub band: String,
    pub qsos: i32,
    pub grids: i32,
}

#[derive(Debug, Default)]
pub struct Score {
    /// 100 a QSO.
    pub points: i32,
    /// I locatori diversi per banda, sommati.
    pub multipliers: i32,
    /// Punti per moltiplicatori.
    pub claimed: i64,
    /// Dalla banda piu' bassa.
    pub bands: Vec<BandScore>,
}

pub fn score(qsos: &[Qso]) -> Score {
    let mut result = Score::default();
    let mut grids: HashMap<&str, HashSet<&str>> = HashMap::new();
    let mut count: HashMap<&str, i32> = HashMap::new();
    let mut scored = 0;
    for qso in qsos {
        if qso.dupe {
            continue; // nel log, ma non vale nulla
        }
        if !qso.grid.is_empty() {
            grids.entry(&qso.band).or_default().insert(&qso.grid); // niente locatore, niente moltiplicatore
        }
        *count.entry(&qso.band).or_insert(0) += 1;
        scored += 1;
    }
    for (band, set) in &grids {
        result.bands.push(BandScore { band: (*band).to_string(), qsos: count.get(band).copied().unwrap_or(0), grids: set.len() as i32 });
        result.multipliers += set.len() as i32;
    }
    result.bands.sort_by_key(|b| band_order(&b.band));
    result.points = 100 * scored;
    result.claimed = i64::from(result.points) * i64::from(result.multipliers);
    result
}

#[derive(Debug, Clone, Default)]
pub struct Header {
    pub callsign: String,
    pub grid: String,
    /// `SINGLE-OP` o `MULTI-OP`.
    pub category_operator: String,
    pub operators: String,
    /// Sezione ARRL o `DX`.
    pub location: String,
    pub name: String,
    pub address: String,
    pub city: String,
    pub state: String,
    pub postcode: String,
    pub country: String,
    pub email: String,
    pub created_by: String,
}

fn simplified(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Il file Cabrillo 3.0 (righe che finiscono in `\n`; le voci vuote dell'intestazione si lasciano).
pub fn cabrillo_text(header: &Header, qsos: &[Qso]) -> String {
    let bands: BTreeSet<&str> = qsos.iter().map(|q| q.band.as_str()).collect();
    let modes: BTreeSet<&str> = qsos.iter().map(|q| q.mode.as_str()).collect();
    let category_mode = if modes.len() == 1 {
        match modes.iter().next().copied().unwrap_or("") {
            "DG" => "DIGI",
            "CW" => "CW",
            _ => "SSB",
        }
    } else {
        "MIXED"
    };
    let total = score(qsos);
    // la categoria chiama 6 m, 4 m e 2 m in modo diverso dalle righe dei QSO
    let category_band = if bands.len() != 1 {
        "ALL".to_string()
    } else {
        match bands.iter().next().copied().unwrap_or("") {
            "50" => "6M".to_string(),
            "70" => "4M".to_string(),
            "144" => "2M".to_string(),
            other => other.to_string(),
        }
    };
    let mut lines: Vec<String> = vec![
        "START-OF-LOG: 3.0".into(),
        format!("CALLSIGN: {}", header.callsign.trim().to_uppercase()),
        "CONTEST: ARRL-EME".into(),
        format!("CATEGORY-OPERATOR: {}", if header.category_operator.is_empty() { "SINGLE-OP" } else { &header.category_operator }),
        format!("CATEGORY-BAND: {category_band}"),
        format!("CATEGORY-MODE: {category_mode}"),
        format!("GRID-LOCATOR: {}", grid4(&header.grid)),
        format!("CLAIMED-SCORE: {}", total.claimed),
    ];
    let mut add = |tag: &str, v: &str| {
        let v = simplified(v);
        if !v.is_empty() {
            lines.push(format!("{tag}: {v}"));
        }
    };
    add("LOCATION", &header.location);
    add("OPERATORS", &header.operators);
    add("NAME", &header.name);
    add("ADDRESS", &header.address);
    add("ADDRESS-CITY", &header.city);
    add("ADDRESS-STATE-PROVINCE", &header.state);
    add("ADDRESS-POSTALCODE", &header.postcode);
    add("ADDRESS-COUNTRY", &header.country);
    add("EMAIL", &header.email);
    add("CREATED-BY", &header.created_by);
    for qso in qsos {
        lines.push(format!(
            "QSO: {:>5} {} {} {} {:<13} {} {:<13} {}",
            qso.band,
            qso.mode,
            qso.date.map(|d| d.iso()).unwrap_or_default(),
            qso.time,
            qso.my_call,
            qso.my_grid,
            qso.call,
            if qso.grid.is_empty() { &qso.report } else { &qso.grid }
        ));
    }
    lines.push("END-OF-LOG:".into());
    ascii(&(lines.join("\n") + "\n")) // il Cabrillo e' ASCII semplice
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str, value: &str) -> Vec<u8> {
        format!("<{name}:{}>{value} ", value.len()).into_bytes()
    }

    fn record(call: &str, date: &str, time: &str, band: &str, grid: &str, mode: &str, extra: &[u8]) -> Vec<u8> {
        let mut r = field("CALL", call);
        r.extend(field("QSO_DATE", date));
        r.extend(field("TIME_ON", time));
        r.extend(field("BAND", band));
        if !grid.is_empty() {
            r.extend(field("GRIDSQUARE", grid));
        }
        r.extend(field("MODE", mode));
        r.extend_from_slice(extra);
        r.extend_from_slice(b"<EOR>\n");
        r
    }

    fn rec(call: &str, date: &str, time: &str, band: &str, grid: &str) -> Vec<u8> {
        record(call, date, time, band, grid, "MFSK", b"")
    }

    fn contest_log() -> Vec<u8> {
        let mut log = b"WSJT-X ADIF Export<eoh>\n".to_vec();
        log.extend(rec("K1JT", "20261031", "010000", "23cm", "FN20"));
        log.extend(rec("K1JT", "20261101", "020000", "23cm", "FN20")); // doppio
        log.extend(record("K1JT", "20261031", "030000", "2m", "FN20", "CW", b""));
        log.extend(rec("W5LUA", "20261031", "040000", "23cm", "EM13"));
        log.extend(rec("W5LUA", "20261101", "050000", "23cm", "EM12")); // locatore nuovo: vale
        log.extend(rec("OK1KIR", "20261031", "060000", "23cm", "")); // locatore noto
        log.extend(rec("OK1KIR", "20261105", "070000", "23cm", "JO70")); // fra i fine settimana
        log.extend(rec("G4CCH", "20261031", "080000", "23cm", "")); // senza locatore
        log.extend(record("ON8BB", "20261031", "090000", "13cm", "JO20", "FT8", &field("SAT_NAME", "QO-100")));
        log.extend(record("PA3DZL", "20261031", "100000", "6m", "JO22", "SSB", b""));
        log
    }

    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::new(y, m, day).expect("data")
    }

    fn days(list: &[(i32, u32, u32)]) -> BTreeSet<Date> {
        list.iter().map(|&(y, m, day)| d(y, m, day)).collect()
    }

    fn contest_days() -> BTreeSet<Date> {
        days(&[(2026, 10, 31), (2026, 11, 1), (2026, 11, 28), (2026, 11, 29)])
    }

    fn calls(qsos: &[Qso]) -> Vec<&str> {
        qsos.iter().map(|q| q.call.as_str()).collect()
    }

    fn none() -> (BTreeSet<String>, HashMap<String, String>, BTreeSet<String>) {
        (BTreeSet::new(), HashMap::new(), BTreeSet::new())
    }

    fn pick(records: &[Record], days: &BTreeSet<Date>, bands: &[&str]) -> Selection {
        let (_, fixes, modes) = none();
        let bands: BTreeSet<String> = bands.iter().map(|b| (*b).to_string()).collect();
        select_records(records, days, "dl3wdg", "JN68LM", &bands, &fixes, false, &modes)
    }

    #[test]
    fn adif_is_read_by_byte_length() {
        let mut text = b"header <adif_ver:5>3.1.4 <EOH>".to_vec();
        text.extend(field("CALL", "OH2XYZ"));
        text.extend(field("NAME", "Jürgen"));
        text.extend(field("GRIDSQUARE", "kp20lf"));
        text.extend_from_slice(b"<eor><CALL:4:S>K1JT<eor>");
        let records = read_adif(&text);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0]["NAME"], "Jürgen");
        assert_eq!(records[0]["GRIDSQUARE"], "kp20lf");
        assert_eq!(records[1]["CALL"], "K1JT");
        assert!(!records[0].contains_key("ADIF_VER"));
        // l'ultimo record di un file tagliato, senza <EOR>, conta lo stesso
        assert_eq!(read_adif(b"<CALL:4>K1JT<EOR><CALL:5>W5LUA <BAND:2>2m").len(), 2);
        assert_eq!(read_adif(b"<CALL:4>K1JT<EOR>\n").len(), 1);
    }

    #[test]
    fn band_and_mode_codes_follow_the_log() {
        let r = |pairs: &[(&str, &str)]| -> Record { pairs.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect() };
        assert_eq!(band_code(&r(&[("BAND", "3cm")])), "10G");
        assert_eq!(band_code(&r(&[("BAND", "23CM")])), "1.2G");
        assert_eq!(band_code(&r(&[("BAND", "2m")])), "144");
        assert_eq!(band_code(&r(&[("FREQ", "10368.100")])), "10G");
        assert_eq!(band_code(&r(&[("BAND", "20m")])), "");
        assert_eq!(band_code(&r(&[("BAND", "13cm"), ("SAT_NAME", "QO-100")])), "");
        assert_eq!(band_code(&r(&[("BAND", "13cm"), ("PROP_MODE", "SAT")])), "");
        assert_eq!(mode_code(&r(&[("MODE", "MFSK"), ("SUBMODE", "Q65")])), "DG");
        assert_eq!(mode_code(&r(&[("MODE", "CW")])), "CW");
        assert_eq!(mode_code(&r(&[("MODE", "SSB")])), "PH");
        assert_eq!(grid4("jn68lm"), "JN68");
        assert_eq!(grid4("RR73"), "");
        assert_eq!(mode_name(&r(&[("MODE", "ssb")])), "SSB");
    }

    #[test]
    fn the_entry_keeps_repeats_and_qsos_without_a_grid() {
        let records = read_adif(&contest_log());
        let s = pick(&records, &contest_days(), &[]);
        assert_eq!(calls(&s.qsos), ["K1JT", "K1JT", "W5LUA", "OK1KIR", "G4CCH", "PA3DZL", "K1JT", "W5LUA"]);
        let bands: Vec<&str> = s.qsos.iter().map(|q| q.band.as_str()).collect();
        assert_eq!(bands, ["1.2G", "144", "1.2G", "1.2G", "1.2G", "50", "1.2G", "1.2G"]);
        let modes: Vec<&str> = s.qsos.iter().map(|q| q.mode.as_str()).collect();
        assert_eq!(modes, ["DG", "CW", "DG", "DG", "DG", "PH", "DG", "DG"]);
        assert_eq!(s.qsos[3].grid, "JO70"); // dal QSO fra i fine settimana
        assert!(s.qsos[3].filled);
        assert_eq!(s.dupes.len(), 1);
        assert_eq!(s.dupes[0].time, "0200");
        assert!(s.qsos[4].grid.is_empty()); // senza locatore, ma nel log
        assert!(s.qsos[6].dupe); // nel log, vale zero
        assert_eq!(calls(&s.no_grid), ["G4CCH"]);
        assert_eq!(calls(&s.need_grid), ["OK1KIR", "G4CCH"]);
        assert_eq!(s.satellite, 1);
        assert_eq!(s.bands, ["1.2G", "144", "50"].iter().map(|b| (*b).to_string()).collect());
        assert_eq!(s.qsos[0].my_call, "DL3WDG");
        assert_eq!(s.qsos[0].my_grid, "JN68");
        let one = pick(&records, &contest_days(), &["1.2G"]);
        assert_eq!(one.qsos.len(), 6); // quattro che valgono, quello senza locatore e il doppio
        assert_eq!(one.other, 2);
        assert_eq!(one.bands, s.bands); // le bande restano tutte offerte
        assert!(pick(&records, &BTreeSet::new(), &[]).qsos.is_empty());
    }

    #[test]
    fn typed_grids_win_over_the_grid_found() {
        let records = read_adif(&contest_log());
        let mut fixes = HashMap::new();
        fixes.insert(record_key(&records[7]), "io91".to_string()); // G4CCH
        fixes.insert(record_key(&records[5]), "JO60".to_string()); // OK1KIR: vale piu' di quello trovato
        let s = select_records(&records, &contest_days(), "DL3WDG", "JN68", &BTreeSet::new(), &fixes, false, &BTreeSet::new());
        assert_eq!(s.qsos.len(), 8); // sette che valgono, piu' il doppio
        assert!(s.no_grid.is_empty());
        let by_call = |c: &str| s.qsos.iter().find(|q| q.call == c).cloned().expect("qso");
        assert_eq!(by_call("G4CCH").grid, "IO91");
        assert!(by_call("G4CCH").entered);
        assert_eq!(by_call("OK1KIR").grid, "JO60");
        assert!(!by_call("OK1KIR").filled);
        assert_eq!(calls(&s.need_grid), ["OK1KIR", "G4CCH"]);
    }

    #[test]
    fn the_report_stands_in_for_a_missing_grid() {
        let weekend = days(&[(2026, 10, 31)]);
        let mut log = b"<EOH>\n".to_vec();
        log.extend(rec("W5LUA", "20261031", "0400", "23cm", "EM13"));
        log.extend(record("ON4MU", "20261031", "0500", "23cm", "", "MFSK", &field("RST_RCVD", "-13")));
        log.extend(rec("DL5CN", "20261031", "0600", "23cm", ""));
        let records = read_adif(&log);
        let s = pick(&records, &weekend, &[]);
        assert_eq!(s.qsos.len(), 3);
        assert_eq!(s.no_grid.len(), 2);
        assert_eq!(calls(&s.no_grid_or_report), ["DL5CN"]);
        let header = Header { callsign: "DL3WDG".into(), grid: "JN68".into(), ..Header::default() };
        let text = cabrillo_text(&header, &s.qsos);
        let line_for = |call: &str| text.lines().find(|l| l.starts_with("QSO:") && l.contains(call)).unwrap_or("").to_string();
        assert!(line_for("W5LUA").ends_with("EM13"));
        assert!(line_for("ON4MU").ends_with("-13"));
        assert!(line_for("DL5CN").trim_end().ends_with("DL5CN"));
        let sc = score(&s.qsos);
        assert_eq!(sc.points, 300);
        assert_eq!(sc.multipliers, 1);
    }

    #[test]
    fn score_and_text_match_the_reference() {
        let records = read_adif(&contest_log());
        let s = pick(&records, &contest_days(), &[]);
        let sc = score(&s.qsos);
        assert_eq!(sc.points, 700); // anche il QSO senza locatore vale
        assert_eq!(sc.multipliers, 6); // ma non da' moltiplicatore
        assert_eq!(sc.claimed, 4200);
        assert_eq!(sc.bands.len(), 3);
        assert_eq!(sc.bands[0].band, "50");
        assert_eq!(sc.bands[2].band, "1.2G");
        assert_eq!(sc.bands[2].qsos, 5);
        assert_eq!(sc.bands[2].grids, 4);
        let header = Header { callsign: "dl3wdg".into(), grid: "JN68LM".into(), location: "DX".into(), ..Header::default() };
        let text = cabrillo_text(&header, &s.qsos);
        let lines: Vec<&str> = text.split('\n').collect();
        assert_eq!(lines[0], "START-OF-LOG: 3.0");
        assert_eq!(lines[lines.len() - 2], "END-OF-LOG:");
        for want in [
            "CALLSIGN: DL3WDG",
            "CONTEST: ARRL-EME",
            "CATEGORY-OPERATOR: SINGLE-OP",
            "CATEGORY-BAND: ALL",
            "CATEGORY-MODE: MIXED",
            "GRID-LOCATOR: JN68",
            "CLAIMED-SCORE: 4200",
            "LOCATION: DX",
            "QSO:  1.2G DG 2026-10-31 0100 DL3WDG        JN68 K1JT          FN20",
        ] {
            assert!(lines.contains(&want), "manca {want}");
        }
        // il doppio sta nel log e non aggiunge nulla al punteggio
        let qso_lines = lines.iter().filter(|l| l.starts_with("QSO:")).count();
        assert_eq!(qso_lines, s.qsos.len());
        assert!(lines.iter().any(|l| l.starts_with("QSO:") && l.contains(" 0200 ")));
        assert_eq!(sc.points, 100 * (s.qsos.len() as i32 - 1));
        assert!(lines.iter().all(|l| !l.starts_with("NAME")));
        let one = pick(&records, &contest_days(), &["1.2G"]);
        let text = cabrillo_text(&header, &one.qsos);
        assert!(text.contains("CATEGORY-BAND: 1.2G\n"));
        assert!(text.contains("CATEGORY-MODE: DIGI\n"));
    }

    #[test]
    fn several_logs_make_weekends_and_copies() {
        assert_eq!(band_group("1.2G"), "50-1296 MHz");
        assert_eq!(band_group("50"), "50-1296 MHz");
        assert_eq!(band_group("2.3G"), "2.3 GHz and up");
        let w = weekends(&days(&[(2026, 11, 1), (2026, 10, 31), (2026, 9, 6), (2026, 9, 5), (2026, 11, 28)]));
        assert_eq!(w.len(), 3);
        assert_eq!(w[0], vec![d(2026, 9, 5), d(2026, 9, 6)]);
        assert_eq!(w[2], vec![d(2026, 11, 28)]);

        let mut pc10 = b"<EOH>\n".to_vec();
        pc10.extend(record("IT9EQO", "20260905", "0417", "3cm", "JM76", "MFSK", &field("OPERATOR", "DL4KGC")));
        pc10.extend(record("OK1KIR", "20260906", "0100", "3cm", "JO70", "MFSK", &field("OPERATOR", "DL3WDG")));
        pc10.extend(rec("W5LUA", "20261031", "0200", "3cm", "EM13")); // fuori fine settimana
        pc10.extend(rec("K1JT", "20261031", "0300", "23cm", "FN20")); // anche in pc23
        let mut pc23 = b"<EOH>\n".to_vec();
        pc23.extend(rec("K1JT", "20261031", "0300", "23cm", "FN20")); // una copia
        pc23.extend(rec("G4CCH", "20261031", "0400", "23cm", "IO91"));
        pc23.extend(rec("SP6JLW", "20261101", "0500", "23cm", "JO80"));
        pc23.extend(rec("OZ4MM", "20260905", "0600", "23cm", "JO55")); // fuori fine settimana
        pc23.extend(rec("DF3RU", "20261128", "0700", "2m", "JN58")); // tanti di uno e dell'altro
        pc23.extend(rec("ES5PC", "20261129", "0800", "3cm", "KO38"));
        let mut copies = Vec::new();
        let records = merge(&[read_adif(&pc10), read_adif(&pc23)], Some(&mut copies));
        assert_eq!(records.len(), 9);
        assert_eq!(copies.len(), 1);
        assert_eq!(copies[0]["_FILE"], "1");
        // il ripetuto dentro un solo log sopravvive: e' il doppio del contest
        let mut twice = pc23.clone();
        twice.extend(rec("G4CCH", "20261031", "0410", "23cm", "IO91"));
        assert_eq!(merge(&[read_adif(&twice)], None).len(), 7);
        // la chiave e' il minuto: i secondi, o la loro assenza, non fanno un altro QSO
        let mut same = Vec::new();
        let mut second = rec("K1JT", "20261031", "0300", "23cm", "FN20");
        second.extend(rec("K1JT", "20261031", "0301", "23cm", "FN20"));
        merge(&[read_adif(&rec("K1JT", "20261031", "030059", "23cm", "FN20")), read_adif(&second)], Some(&mut same));
        assert_eq!(same.len(), 1);

        let six = days(&[(2026, 9, 5), (2026, 9, 6), (2026, 10, 31), (2026, 11, 1), (2026, 11, 28), (2026, 11, 29)]);
        let s = select_records(&records, &six, "DL3WDG", "JN68", &BTreeSet::new(), &HashMap::new(), true, &BTreeSet::new());
        assert_eq!(s.weekends.len(), 3);
        assert_eq!(s.weekends[0].group, "2.3 GHz and up");
        assert_eq!(s.weekends[1].group, "50-1296 MHz");
        assert_eq!(s.weekends[2].group, ""); // uno per gruppo
        let mut off = calls(&s.off_weekend);
        off.sort_unstable();
        assert_eq!(off, ["OZ4MM", "W5LUA"]);
        assert_eq!(calls(&s.qsos), ["IT9EQO", "OK1KIR", "K1JT", "G4CCH", "SP6JLW", "DF3RU", "ES5PC"]);
        assert_eq!(s.operators, ["DL3WDG", "DL4KGC"]);
        // di base restano e sono solo segnalati
        let kept = select_records(&records, &six, "DL3WDG", "JN68", &BTreeSet::new(), &HashMap::new(), false, &BTreeSet::new());
        assert_eq!(kept.qsos.len(), 9);
        assert_eq!(kept.off_weekend.len(), 2);
    }

    #[test]
    fn review_points_hold() {
        let weekend = days(&[(2026, 10, 31), (2026, 11, 1)]);
        let mut log = b"<EOH>\n".to_vec();
        log.extend(rec("W5LUA", "20261031", "0400", "23cm", "EM13"));
        log.extend(rec("W5LUA", "20261101", "0500", "23cm", "")); // in realta' da EM12
        log.extend(rec("K1JT", "20261031", "0600", "23cm", "FN20"));
        log.extend(rec("K1JT", "20261101", "0700", "23cm", "")); // FN20 scritto: un doppio
        log.extend(rec("G4CCH", "20261031", "0800", "23cm", "")); // IO91 scritto
        log.extend(rec("G4CCH", "20261101", "0900", "2m", "")); // senza locatore: prende IO91
        log.extend(record("OK1KIR", "20261031", "1000", "2m", "JO70", "MFSK", &field("SUBMODE", "FT8")));
        log.extend(record("OK1KIR", "20261031", "1100", "2m", "JO70", "MFSK", &field("SUBMODE", "Q65")));
        let records = read_adif(&log);
        let none_bands = BTreeSet::new();
        let none_modes = BTreeSet::new();
        let s = select_records(&records, &weekend, "DL3WDG", "JN68", &none_bands, &HashMap::new(), false, &none_modes);
        let need: HashMap<String, &Qso> = s.need_grid.iter().map(|q| (format!("{}{}", q.call, q.time), q)).collect();
        assert!(need["W5LUA0500"].dupe && need["W5LUA0500"].filled); // il doppio tiene la sua riga
        assert!(need["K1JT0700"].dupe);

        let mut fixes = HashMap::new();
        fixes.insert(record_key(&records[1]), "EM12".to_string());
        fixes.insert(record_key(&records[3]), "FN20".to_string());
        fixes.insert(record_key(&records[4]), "IO91".to_string());
        let t = select_records(&records, &weekend, "DL3WDG", "JN68", &none_bands, &fixes, false, &none_modes);
        let inn: HashMap<String, &Qso> = t.qsos.iter().map(|q| (format!("{}{}", q.call, q.time), q)).collect();
        assert_eq!(inn["W5LUA0500"].grid, "EM12"); // il moltiplicatore e' tornato
        assert!(t.need_grid.iter().any(|q| q.call == "K1JT" && q.dupe && q.entered)); // un locatore sbagliato resta alla portata
        assert_eq!(inn["G4CCH0900"].grid, "IO91"); // da quello scritto per 0800
        assert!(inn["G4CCH0900"].filled);
        let want: BTreeMap<String, i32> = [("MFSK", 6), ("FT8", 1), ("Q65", 1)].iter().map(|(k, v)| ((*k).to_string(), *v)).collect();
        assert_eq!(t.modes, want);
        assert!(inn["OK1KIR1100"].dupe); // ripete il QSO in FT8, vale 0
        let q65: BTreeSet<String> = ["MFSK", "Q65"].iter().map(|m| (*m).to_string()).collect();
        let no_ft8 = select_records(&records, &weekend, "DL3WDG", "JN68", &none_bands, &fixes, false, &q65);
        assert_eq!(no_ft8.mode_out, 1);
        assert_eq!(no_ft8.qsos.len(), t.qsos.len() - 1);
        let kept: HashMap<String, &Qso> = no_ft8.qsos.iter().map(|q| (format!("{}{}", q.call, q.time), q)).collect();
        assert!(!kept["OK1KIR1100"].dupe); // cosi' conta il QSO in Q65

        let header = Header { callsign: "DL3WDG".into(), name: "Jürgen Łódź ß Я".into(), ..Header::default() };
        let two: BTreeSet<String> = ["144".to_string()].into_iter().collect();
        let two_m = select_records(&records, &weekend, "DL3WDG", "JN68", &two, &fixes, false, &none_modes);
        let text = cabrillo_text(&header, &two_m.qsos);
        assert!(text.contains("CATEGORY-BAND: 2M\n"), "{text}");
        assert!(text.contains("QSO:   144 "));
        assert!(text.contains("NAME: Jurgen Lodz ss ?\n"), "{text}");
        assert!(text.is_ascii());
        let mut six = two_m.qsos.clone();
        for q in &mut six {
            q.band = "50".into();
        }
        assert!(cabrillo_text(&header, &six).contains("CATEGORY-BAND: 6M\n"));
        for q in &mut six {
            q.band = "70".into();
        }
        assert!(cabrillo_text(&header, &six).contains("CATEGORY-BAND: 4M\n"));
    }

    #[test]
    fn no_time_and_propagation_are_reported() {
        let day = days(&[(2026, 10, 31)]);
        let mut log = b"<EOH>\n".to_vec();
        log.extend(rec("K1JT", "20261031", "", "23cm", "FN20")); // senza ora
        log.extend(record("W5LUA", "20261031", "0400", "23cm", "EM13", "MFSK", &field("PROP_MODE", "TR")));
        log.extend(record("G4CCH", "20261031", "0500", "23cm", "IO91", "MFSK", &field("PROP_MODE", "EME")));
        let records = read_adif(&log);
        let s = pick(&records, &day, &[]);
        assert_eq!(s.no_time, ["K1JT"]);
        assert_eq!(s.not_eme, 1);
        assert_eq!(calls(&s.qsos), ["G4CCH"]);
    }
}
