//! Atomi sorgente di JTTY: i 34 bit di una trama (32 di grammatica, il bit 33 riservato a zero, il bit 34 di fine messaggio).
//!
//! Porta `lib/jtty/jtty_source_codec.f90` e la specifica `jtty_source_encoding.txt` di WSJT-X 3.3.0 (GPL 3). Un atomo e' il
//! contenuto di una trama: un'azione sul nominativo, uno scambio tipizzato (STRUCT30) o cinque caratteri (TEXT5).
//! Una trama sta in un `u64` con il bit 1 della specifica come bit 33 del numero (da sinistra a destra, il piu' significativo per primo).

use ft8::message::{pack28_standard, unpack28_standard};

/// L'alfabeto dei caratteri TEXT5 (indice 0..63).
pub const ALPHABET: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ +-./?!\"#$%,&*()_'=[]{}<>|:;";

/// Le 86 sezioni ARRL, nell'ordine del protocollo (indice da 1).
pub const SECTIONS: [&str; 86] = [
    "AB", "AK", "AL", "AR", "AZ", "BC", "CO", "CT", "DE", "EB", "EMA", "ENY", "EPA", "EWA", "GA", "GH", "IA", "ID", "IL", "IN", "KS", "KY", "LA",
    "LAX", "NS", "MB", "MDC", "ME", "MI", "MN", "MO", "MS", "MT", "NC", "ND", "NE", "NFL", "NH", "NL", "NLI", "NM", "NNJ", "NNY", "TER", "NTX",
    "NV", "OH", "OK", "ONE", "ONN", "ONS", "OR", "ORG", "PAC", "PR", "QC", "RI", "SB", "SC", "SCV", "SD", "SDG", "SF", "SFL", "SJV", "SK", "SNJ",
    "STX", "SV", "TN", "UT", "VA", "VI", "VT", "WCF", "WI", "WMA", "WNY", "WPA", "WTX", "WV", "WWA", "WY", "DX", "PE", "NB",
];

/// Le 18 frasi di controllo (CONTROL), nell'ordine dei codici.
pub const CONTROL_TEXT: [&str; 18] = [
    "AGN?", "CALL?", "AGN CALL", "NR?", "AGN NR", "EXCH?", "STATE?", "SECTION?", "ZONE?", "GRID?", "RPRT?", "QSL TU", "TU", "QRZ?", "QSO B4", "WAIT", "NIL?",
    "OK?",
];

pub const CALL_CQ: u8 = 0;
pub const CALL_CALL: u8 = 1;
pub const CALL_TU_CQ: u8 = 2;
pub const CALL_CALL_TU: u8 = 3;
pub const CALL_CALL_AGN: u8 = 4;
pub const CALL_TU_NOW: u8 = 5;

pub const NUM_SERIAL: u8 = 0;
pub const NUM_CQ_ZONE: u8 = 1;
pub const NUM_ITU_ZONE: u8 = 2;
pub const NUM_GENERIC: u8 = 7;
pub const LOC_STATE_PROVINCE: u8 = 0;
pub const LOC_QTH: u8 = 3;

pub const PAIR_ZONE_LOC3: u8 = 0;
pub const PAIR_CLASS_SECTION: u8 = 1;

/// Ruolo: 0 = solo il campo, 1 = scambio intero (si anteppone «599 »).
pub const ROLE_FIELD_ONLY: u8 = 0;
pub const ROLE_FULL: u8 = 1;

/// Il tipo di atomo; i valori numerici contano per lo spareggio dell'impacchettatore.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum Kind {
    #[default]
    Call = 0,
    ExchNum = 1,
    ExchLoc = 2,
    ExchPair = 3,
    ExchNumTime = 4,
    Control = 5,
    Grid4 = 6,
    Text5 = 7,
}

/// Un atomo sorgente. Il significato di `subtype`, `role`, `value`, `value2` e `text` dipende dal tipo, come in `jtty_source_atom`:
/// - `Call`: `subtype` e' l'azione (`CALL_*`), `text` il nominativo;
/// - `ExchNum`: `role`, `subtype` = genere numerico, `value`;
/// - `ExchLoc`: `role`, `subtype` = genere, `text` = gettone da 2 o 3 caratteri;
/// - `ExchPair`: `subtype` = schema; zona+localita': `value` = zona, `text` = gettone; classe+sezione: `value` = numero, `text` = classe, `value2` = sezione (da 1);
/// - `ExchNumTime`: `role`, `value` = seriale, `value2` = minuto del giorno;
/// - `Control`: `subtype` = frase;
/// - `Grid4`: `role`, `text` = locatore;
/// - `Text5`: `text` = cinque caratteri.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Atom {
    pub kind: Kind,
    pub subtype: u8,
    pub role: u8,
    pub value: u32,
    pub value2: u32,
    pub text: String,
}

impl Atom {
    pub fn call(action: u8, call: &str) -> Atom {
        Atom { kind: Kind::Call, subtype: action, text: call.to_string(), ..Atom::default() }
    }
    pub fn exch_num(role: u8, kind: u8, value: u32) -> Atom {
        Atom { kind: Kind::ExchNum, role, subtype: kind, value, ..Atom::default() }
    }
    pub fn exch_loc(role: u8, kind: u8, token: &str) -> Atom {
        Atom { kind: Kind::ExchLoc, role, subtype: kind, text: token.to_string(), ..Atom::default() }
    }
    pub fn zone_loc(zone: u32, token: &str) -> Atom {
        Atom { kind: Kind::ExchPair, subtype: PAIR_ZONE_LOC3, value: zone, text: token.to_string(), ..Atom::default() }
    }
    pub fn class_section(count: u32, class: char, section_index: u32) -> Atom {
        Atom { kind: Kind::ExchPair, subtype: PAIR_CLASS_SECTION, value: count, value2: section_index, text: class.to_string(), ..Atom::default() }
    }
    pub fn exch_num_time(role: u8, serial: u32, minute_of_day: u32) -> Atom {
        Atom { kind: Kind::ExchNumTime, role, value: serial, value2: minute_of_day, ..Atom::default() }
    }
    pub fn control(phrase: u8) -> Atom {
        Atom { kind: Kind::Control, subtype: phrase, ..Atom::default() }
    }
    pub fn grid4(role: u8, grid: &str) -> Atom {
        Atom { kind: Kind::Grid4, role, text: grid.to_string(), ..Atom::default() }
    }
    pub fn text5(text: &str) -> Atom {
        Atom { kind: Kind::Text5, text: text.chars().take(5).collect(), ..Atom::default() }
    }
}

/// Indice di una sezione ARRL (da 1), `None` se il nome non esiste. Il nome e' confrontato sui primi tre caratteri.
pub fn section_index(name: &str) -> Option<u32> {
    let n: String = name.chars().take(3).collect();
    SECTIONS.iter().position(|s| *s == n).map(|i| i as u32 + 1)
}

fn source_index(c: char) -> Option<u64> {
    ALPHABET.find(c).map(|i| i as u64)
}

fn source_char(i: u64) -> char {
    ALPHABET.as_bytes()[(i & 63) as usize] as char
}

/// Un nominativo che passa nei 28 bit: standard, senza `/`, senza Q iniziale, che l'andata e ritorno di `pack28` restituisce uguale.
fn standard_call(call: &str) -> Option<u32> {
    if call.is_empty() || call.starts_with('Q') || !call.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()) {
        return None;
    }
    let n28 = pack28_standard(call)?;
    (unpack28_standard(n28).as_deref() == Some(call)).then_some(n28)
}

fn pack_base36(token: &str) -> Option<u64> {
    if !(2..=3).contains(&token.len()) {
        return None;
    }
    let mut value = 0u64;
    for c in token.bytes() {
        let digit = match c {
            b'0'..=b'9' => c - b'0',
            b'A'..=b'Z' => c - b'A' + 10,
            _ => return None,
        };
        value = 36 * value + u64::from(digit);
    }
    if token.len() == 3 && value < 36 * 36 {
        return None;
    }
    Some(value)
}

fn unpack_base36(value: u64, n: usize) -> String {
    let mut out = vec![b'0'; n];
    let mut work = value;
    for i in (0..n).rev() {
        let digit = (work % 36) as u8;
        work /= 36;
        out[i] = if digit < 10 { b'0' + digit } else { b'A' + digit - 10 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn grid4_to_index(grid: &str) -> Option<u64> {
    let b = grid.as_bytes();
    if b.len() != 4 {
        return None;
    }
    let a = i32::from(b[0]) - i32::from(b'A');
    let c = i32::from(b[1]) - i32::from(b'A');
    let d = i32::from(b[2]) - i32::from(b'0');
    let e = i32::from(b[3]) - i32::from(b'0');
    if !(0..18).contains(&a) || !(0..18).contains(&c) || !(0..10).contains(&d) || !(0..10).contains(&e) {
        return None;
    }
    Some((((a * 18 + c) * 10 + d) * 10 + e) as u64)
}

fn index_to_grid4(index: u64) -> String {
    let mut work = index;
    let d = work % 10;
    work /= 10;
    let c = work % 10;
    work /= 10;
    let b = work % 18;
    let a = work / 18;
    let ch = |base: u8, v: u64| (base + v as u8) as char;
    format!("{}{}{}{}", ch(b'A', a), ch(b'A', b), ch(b'0', c), ch(b'0', d))
}

fn valid_number(kind: u8, value: u32) -> bool {
    if kind > 7 || value > 131_071 {
        return false;
    }
    match kind {
        NUM_CQ_ZONE => (1..=40).contains(&value),
        NUM_ITU_ZONE => (1..=90).contains(&value),
        6 => value <= 9999,
        _ => true,
    }
}

fn finish_struct(body: u64, family: u64) -> u64 {
    4 * (8 * body + family) + 2
}

/// Impacchetta un atomo in 34 bit (`eom` = ultimo atomo del messaggio). `None` se l'atomo non e' valido.
pub fn pack_atom(atom: &Atom, eom: bool) -> Option<u64> {
    let n32: u64 = match atom.kind {
        Kind::Call => {
            if atom.subtype > 5 {
                return None;
            }
            let n28 = u64::from(standard_call(&atom.text)?);
            let (i2, n2) = if atom.subtype <= 3 { (0, u64::from(atom.subtype)) } else { (1, u64::from(atom.subtype) - 4) };
            (n28 << 4) + 4 * n2 + i2
        }
        Kind::ExchNum => {
            if atom.role > 1 || !valid_number(atom.subtype, atom.value) {
                return None;
            }
            let body = (u64::from(atom.role) << 26) + (u64::from(atom.subtype) << 22) + (u64::from(atom.value) << 5);
            finish_struct(body, 0)
        }
        Kind::ExchLoc => {
            let n = atom.text.len();
            if atom.role > 1 || atom.subtype > 4 || !(2..=3).contains(&n) {
                return None;
            }
            let token = pack_base36(&atom.text)?;
            let body = (u64::from(atom.role) << 26) + (u64::from(atom.subtype) << 22) + (((n - 2) as u64) << 21) + (token << 5);
            finish_struct(body, 1)
        }
        Kind::ExchPair => {
            let pair_data = match atom.subtype {
                PAIR_ZONE_LOC3 => {
                    let n = atom.text.len();
                    if !(1..=40).contains(&atom.value) || !(2..=3).contains(&n) {
                        return None;
                    }
                    let token = pack_base36(&atom.text)?;
                    (u64::from(atom.value) << 17) + (((n - 2) as u64) << 16) + token
                }
                PAIR_CLASS_SECTION => {
                    if !(1..=32).contains(&atom.value) || !(1..=86).contains(&atom.value2) || atom.text.len() != 1 {
                        return None;
                    }
                    let class = i64::from(atom.text.as_bytes()[0]) - i64::from(b'A');
                    if !(0..=5).contains(&class) {
                        return None;
                    }
                    (u64::from(atom.value) << 17) + ((class as u64) << 14) + (u64::from(atom.value2) << 7)
                }
                _ => return None,
            };
            finish_struct((u64::from(atom.subtype) << 24) + (pair_data << 1), 2)
        }
        Kind::ExchNumTime => {
            if atom.role > 1 || atom.value > 16_383 || atom.value2 > 1439 {
                return None;
            }
            let body = (u64::from(atom.role) << 26) + (u64::from(atom.value) << 12) + (u64::from(atom.value2) << 1);
            finish_struct(body, 3)
        }
        Kind::Control => {
            if atom.subtype > 17 {
                return None;
            }
            finish_struct(u64::from(atom.subtype) << 16, 4)
        }
        Kind::Grid4 => {
            if atom.role > 1 {
                return None;
            }
            let grid = grid4_to_index(&atom.text)?;
            let data = (u64::from(atom.role) << 22) + (grid << 7);
            finish_struct((1u64 << 23) + data, 4)
        }
        Kind::Text5 => {
            let chars: Vec<char> = atom.text.chars().collect();
            if chars.len() != 5 {
                return None;
            }
            let mut top30 = 0u64;
            for c in chars {
                top30 = 64 * top30 + source_index(c)?;
            }
            4 * top30 + 3
        }
    };
    Some((n32 << 2) | u64::from(eom))
}

/// Legge i 34 bit di una trama: l'atomo e il bit di fine messaggio, o `None` se la trama non e' valida (bit riservato diverso da zero,
/// parola a 32 bit tutta zero, tipo, famiglia o campo non assegnato).
pub fn unpack_atom(frame: u64) -> Option<(Atom, bool)> {
    if frame >> 34 != 0 || (frame >> 1) & 1 != 0 {
        return None;
    }
    let n32 = frame >> 2;
    if n32 == 0 {
        return None;
    }
    let eom = frame & 1 == 1;
    let top30 = n32 >> 2;
    let i2 = n32 & 3;
    let atom = match i2 {
        0 | 1 => {
            let n28 = (n32 >> 4) as u32;
            let n2 = ((n32 >> 2) & 3) as u8;
            if i2 == 1 && n2 > 1 {
                return None;
            }
            let call = unpack28_standard(n28)?;
            if standard_call(&call)? != n28 {
                return None;
            }
            Atom::call(if i2 == 0 { n2 } else { n2 + 4 }, &call)
        }
        2 => {
            let family = top30 & 7;
            let body = top30 >> 3;
            let bits = |pos: u32, len: u32| (body >> pos) & ((1u64 << len) - 1);
            match family {
                0 => {
                    let role = bits(26, 1) as u8;
                    let kind = bits(22, 4) as u8;
                    let value = bits(5, 17) as u32;
                    if bits(0, 5) != 0 || !valid_number(kind, value) {
                        return None;
                    }
                    Atom::exch_num(role, kind, value)
                }
                1 => {
                    let role = bits(26, 1) as u8;
                    let kind = bits(22, 4) as u8;
                    let n = bits(21, 1) as usize + 2;
                    let token = bits(5, 16);
                    if bits(0, 5) != 0 || kind > 4 || token >= 36u64.pow(n as u32) || (n == 3 && token < 36 * 36) {
                        return None;
                    }
                    Atom::exch_loc(role, kind, &unpack_base36(token, n))
                }
                2 => {
                    let schema = bits(24, 3) as u8;
                    let pair = bits(1, 23);
                    if bits(0, 1) != 0 {
                        return None;
                    }
                    let pbits = |pos: u32, len: u32| (pair >> pos) & ((1u64 << len) - 1);
                    match schema {
                        PAIR_ZONE_LOC3 => {
                            let zone = pbits(17, 6) as u32;
                            let n = pbits(16, 1) as usize + 2;
                            let token = pbits(0, 16);
                            if !(1..=40).contains(&zone) || token >= 36u64.pow(n as u32) || (n == 3 && token < 36 * 36) {
                                return None;
                            }
                            Atom::zone_loc(zone, &unpack_base36(token, n))
                        }
                        PAIR_CLASS_SECTION => {
                            let count = pbits(17, 6) as u32;
                            let class = pbits(14, 3) as u8;
                            let section = pbits(7, 7) as u32;
                            if !(1..=32).contains(&count) || class > 5 || !(1..=86).contains(&section) || pbits(0, 7) != 0 {
                                return None;
                            }
                            Atom::class_section(count, (b'A' + class) as char, section)
                        }
                        _ => return None,
                    }
                }
                3 => {
                    let role = bits(26, 1) as u8;
                    let serial = bits(12, 14) as u32;
                    let minute = bits(1, 11) as u32;
                    if bits(0, 1) != 0 || minute > 1439 {
                        return None;
                    }
                    Atom::exch_num_time(role, serial, minute)
                }
                4 => {
                    let subtype = bits(23, 4);
                    let data = bits(0, 23);
                    match subtype {
                        0 => {
                            let phrase = ((data >> 16) & 127) as u8;
                            if data & 0xFFFF != 0 || phrase > 17 {
                                return None;
                            }
                            Atom::control(phrase)
                        }
                        1 => {
                            let role = ((data >> 22) & 1) as u8;
                            let grid = (data >> 7) & 0x7FFF;
                            if data & 127 != 0 || grid >= 32_400 {
                                return None;
                            }
                            Atom::grid4(role, &index_to_grid4(grid))
                        }
                        _ => return None,
                    }
                }
                _ => return None,
            }
        }
        _ => {
            let text: String = (0..5).map(|i| source_char(top30 >> (6 * (4 - i)))).collect();
            Atom { kind: Kind::Text5, text, ..Atom::default() }
        }
    };
    Some((atom, eom))
}

fn render_number(kind: u8, value: u32) -> String {
    match kind {
        NUM_SERIAL if value < 1000 => format!("{value:03}"),
        NUM_CQ_ZONE | NUM_ITU_ZONE | 5 if value < 100 => format!("{value:02}"),
        6 => format!("{value:04}"),
        _ => value.to_string(),
    }
}

fn render_role(role: u8, field: &str) -> String {
    if role == ROLE_FULL { format!("599 {field}") } else { field.to_string() }
}

/// La resa canonica di un atomo (senza lo spazio separatore implicito); `None` se l'atomo non e' valido.
pub fn render_atom(atom: &Atom) -> Option<String> {
    Some(match atom.kind {
        Kind::Call => match atom.subtype {
            CALL_CQ => format!("CQ {} CQ", atom.text),
            CALL_CALL => atom.text.clone(),
            CALL_TU_CQ => format!("TU {} CQ", atom.text),
            CALL_CALL_TU => format!("{} TU", atom.text),
            CALL_CALL_AGN => format!("{} AGN?", atom.text),
            CALL_TU_NOW => format!("TU NOW {}", atom.text),
            _ => return None,
        },
        Kind::ExchNum => {
            if atom.role > 1 || !valid_number(atom.subtype, atom.value) {
                return None;
            }
            render_role(atom.role, &render_number(atom.subtype, atom.value))
        }
        Kind::ExchLoc => {
            if atom.subtype > 4 {
                return None;
            }
            render_role(atom.role, &atom.text)
        }
        Kind::ExchPair => match atom.subtype {
            PAIR_ZONE_LOC3 => format!("599 {:02} {}", atom.value, atom.text),
            PAIR_CLASS_SECTION => {
                let section = SECTIONS.get((atom.value2 as usize).checked_sub(1)?)?;
                format!("{}{} {}", atom.value, atom.text.chars().next()?, section)
            }
            _ => return None,
        },
        Kind::ExchNumTime => {
            if atom.role > 1 || atom.value > 16_383 || atom.value2 > 1439 {
                return None;
            }
            let field = format!("{} {:02}{:02}", render_number(NUM_SERIAL, atom.value), atom.value2 / 60, atom.value2 % 60);
            render_role(atom.role, &field)
        }
        Kind::Control => CONTROL_TEXT.get(usize::from(atom.subtype))?.to_string(),
        Kind::Grid4 => render_role(atom.role, atom.text.get(..4)?),
        Kind::Text5 => atom.text.chars().take(5).collect(),
    })
}

/// Il testo di un messaggio dalle sue trame (`unpack_jtty`): ogni atomo strutturato lascia una colonna vuota dopo di se', TEXT5 mette
/// `~` al posto dello spazio. Il testo e' troncato a 80 caratteri. Il secondo valore dice se tutte le trame sono valide; il terzo se
/// l'ultima trama ha il bit di fine messaggio (e tutte erano valide).
pub fn unpack_frames(frames: &[u64]) -> (String, bool, bool) {
    let mut out: Vec<char> = Vec::new();
    let mut all_valid = !frames.is_empty() && frames.len() <= 16;
    let mut last_eom = false;
    for &frame in frames.iter().take(16) {
        last_eom = false;
        let Some((atom, eom)) = unpack_atom(frame) else {
            all_valid = false;
            continue;
        };
        let Some(text) = render_atom(&atom) else {
            all_valid = false;
            continue;
        };
        last_eom = eom;
        if atom.kind == Kind::Text5 {
            out.extend(text.chars().map(|c| if c == ' ' { '~' } else { c }));
        } else {
            out.extend(text.chars());
            out.push(' ');
        }
    }
    out.truncate(80);
    let text: String = out.into_iter().collect();
    (text.trim_end().to_string(), all_valid, last_eom && all_valid)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vettori della specifica di WSJT-X: i 34 bit, da sinistra a destra.
    fn bits(s: &str) -> u64 {
        u64::from_str_radix(s, 2).unwrap()
    }

    #[test]
    fn vettori_della_specifica() {
        let casi: Vec<(Atom, bool, u64, &str)> = vec![
            (Atom::call(CALL_CQ, "K1ABC"), true, 0x026F78D41, "CQ K1ABC CQ"),
            (Atom::exch_num(ROLE_FULL, NUM_SERIAL, 123), false, 0x20007B008, "599 123"),
            (Atom::exch_num(ROLE_FULL, NUM_SERIAL, 123), true, 0x20007B009, "599 123"),
            (Atom::exch_loc(ROLE_FULL, LOC_STATE_PROVINCE, "CA"), true, 0x2001BA019, "599 CA"),
            (Atom::zone_loc(5, "NWT"), true, 0x00B790D29, "599 05 NWT"),
            (Atom::class_section(1, 'D', 11), true, 0x082C58029, "1D EMA"),
            (Atom::exch_num_time(ROLE_FULL, 156, 17 * 60 + 49), true, 0x204E42D39, "599 156 1749"),
            (Atom::control(0), true, 0x000000049, "AGN?"),
            (Atom::grid4(ROLE_FIELD_ONLY, "FN42"), true, 0x04A198049, "FN42"),
            (Atom::text5("HELLO"), true, 0x11395558D, "HELLO"),
        ];
        for (atom, eom, hex, testo) in casi {
            let frame = pack_atom(&atom, eom).unwrap_or_else(|| panic!("non si impacchetta {atom:?}"));
            assert_eq!(frame, hex, "{atom:?}");
            let (letto, e) = unpack_atom(frame).unwrap();
            assert_eq!(e, eom);
            assert_eq!(letto, atom);
            assert_eq!(render_atom(&letto).unwrap(), testo);
        }
        // I vettori in binario della specifica (bit 1-34).
        assert_eq!(pack_atom(&Atom::call(CALL_CQ, "K1ABC"), true), Some(bits("0000100110111101111000110101000001")));
        assert_eq!(pack_atom(&Atom::text5("HELLO"), true), Some(bits("0100010011100101010101010110001101")));
    }

    #[test]
    fn invalidi() {
        assert!(unpack_atom(0).is_none());
        // bit riservato
        assert!(unpack_atom(0x026F78D41 | 2).is_none());
        // 1.2 e 1.3 non assegnati
        let n28 = u64::from(pack28_standard("IU3ABC").unwrap());
        for n2 in [2u64, 3] {
            assert!(unpack_atom(((n28 << 4) + 4 * n2 + 1) << 2).is_none());
        }
        // famiglie 5-7 non valide
        for family in 5u64..8 {
            assert!(unpack_atom((4 * (8 * 1234 + family) + 2) << 2 | 1).is_none());
        }
        // fuori campo
        assert!(pack_atom(&Atom::exch_num(ROLE_FIELD_ONLY, NUM_CQ_ZONE, 41), false).is_none());
        assert!(pack_atom(&Atom::control(18), false).is_none());
        assert!(pack_atom(&Atom::grid4(0, "SA00"), false).is_none());
        assert!(pack_atom(&Atom::call(CALL_CALL, "IU3ABC/P"), false).is_none());
        assert!(pack_atom(&Atom::call(CALL_CALL, "QU1RK"), false).is_none());
        assert!(pack_atom(&Atom::exch_loc(0, 3, "05A"), false).is_none()); // tre caratteri con zero iniziale: scritto in due
        assert!(pack_atom(&Atom::text5("ab123"), false).is_none());
    }

    #[test]
    fn messaggio_dalle_trame() {
        let f = |a: Atom, eom| pack_atom(&a, eom).unwrap();
        let frames = [f(Atom::call(CALL_CALL, "IU3ABC"), false), f(Atom::exch_num(ROLE_FULL, NUM_SERIAL, 5), false), f(Atom::text5("OK 73"), true)];
        let (testo, valido, fine) = unpack_frames(&frames);
        assert_eq!(testo, "IU3ABC 599 005 OK~73");
        assert!(valido && fine);
        let (_, valido, _) = unpack_frames(&[0x026F78D41, 0]);
        assert!(!valido);
    }
}
