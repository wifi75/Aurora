//! Impacchettatore automatico del testo di JTTY: da un messaggio a meno trame possibili (`pack_jtty` di WSJT-X 3.3.0, GPL 3).
//!
//! Il testo si porta all'alfabeto di JTTY (maiuscolo, spazi singoli, caratteri non ammessi = `#`); un programma dinamico sulle posizioni
//! sceglie la combinazione di atomi (nominativi, frasi di controllo, numeri, locatori, classe e sezione, o cinque caratteri di testo)
//! che rende esattamente lo stesso testo con meno trame. Il profilo di scambio dice se `599 <numero>` e `599 <localita'>` si
//! leggono come seriale e stato (RTTY Roundup).

use super::source::*;

/// Il massimo di trame di un messaggio.
pub const MAX_FRAMES: usize = 16;
/// Lunghezza massima del testo di un messaggio.
pub const MAX_TEXT: usize = 80;

/// Il profilo di scambio con cui si impacchetta (si prende dall'attivita' speciale in corso).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Profile {
    /// Nessuna attivita': nessun numero e' un seriale.
    #[default]
    Unknown,
    /// Field Day: `classe sezione` e' gia' riconoscibile da solo, non aggiunge candidati.
    FieldDay,
    /// RTTY Roundup: `599 <numero>` seriale, `599 <localita'>` stato o provincia, seriali normalizzati a tre cifre.
    Rtty,
}

/// Il risultato dell'impacchettamento.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packed {
    /// Il testo come lo portano le trame (normalizzato, con i seriali RTTY canonici).
    pub text: String,
    /// Le trame da 34 bit.
    pub frames: Vec<u64>,
    /// La colonna (da 0) del testo da cui parte ogni trama.
    pub starts: Vec<usize>,
}

/// Porta il testo all'alfabeto di JTTY: al massimo 80 caratteri, `~` e NUL come spazio, minuscolo in maiuscolo, caratteri non ammessi
/// `#`, spazi in testa, in coda e ripetuti tolti.
pub fn normalize(raw: &str) -> String {
    let mut out = String::new();
    let mut last_space = true;
    for c in raw.chars().take(MAX_TEXT) {
        let mut c = if c == '\0' || c == '~' { ' ' } else { c };
        c = c.to_ascii_uppercase();
        if !ALPHABET.contains(c) {
            c = '#';
        }
        if c == ' ' {
            if last_space {
                continue;
            }
            last_space = true;
        } else {
            last_space = false;
        }
        out.push(c);
    }
    out.truncate(out.trim_end().len());
    out
}

/// Il testo mostrato di un messaggio decodificato: `~` (spazio dentro TEXT5) torna spazio, spazi in coda tolti.
pub fn display_message(decoded: &str) -> String {
    decoded.replace('~', " ").trim_end().to_string()
}

fn decimal_value(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 6 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let value: u32 = text.parse().ok()?;
    (value <= 131_071).then_some(value)
}

/// RTTY Roundup: le cifre dopo un `599` completo diventano il seriale canonico (almeno tre cifre). `None` se il risultato supera 80 caratteri.
fn normalize_serials(msg: &str) -> Option<String> {
    let words: Vec<&str> = msg.split(' ').collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let mut rendered = words[i].to_string();
        let mut next = i + 1;
        if rendered == "599" && next < words.len() {
            if let Some(value) = decimal_value(words[next]) {
                rendered = render_atom(&Atom::exch_num(ROLE_FULL, NUM_SERIAL, value))?;
                next += 1;
            }
        }
        out.push(rendered);
        if out.join(" ").len() > MAX_TEXT {
            return None;
        }
        i = next;
    }
    Some(out.join(" "))
}

/// Un atomo e' un candidato in `pos` solo se impacchettato, riletto e reso torna lo stesso testo; restituisce la posizione successiva.
fn offer(atom: &Atom, msg: &[u8], pos: usize) -> Option<usize> {
    let frame = pack_atom(atom, false)?;
    let (decoded, _) = unpack_atom(frame)?;
    let rendered = render_atom(&decoded)?;
    let r = rendered.as_bytes();
    if r.is_empty() {
        return None;
    }
    let end = pos + r.len();
    if end > msg.len() || &msg[pos..end] != r {
        return None;
    }
    if end < msg.len() {
        // Le trame strutturate offrono una sola colonna di separazione.
        if msg[end] != b' ' {
            return None;
        }
        Some(end + 1)
    } else {
        Some(msg.len())
    }
}

#[derive(Clone)]
struct Choice {
    atom: Atom,
    next: usize,
}

fn atom_key(a: &Atom) -> u32 {
    100 * (a.kind as u32) + 2 * u32::from(a.subtype) + u32::from(a.role)
}

/// Il candidato `atom` per la posizione `pos`, con la regola di spareggio: meno trame, prima gli atomi strutturati, poi il tratto piu'
/// lungo, poi l'ordine tipo/sottotipo/ruolo.
fn consider(dp: &mut [usize], choice: &mut [Option<Choice>], pos: usize, atom: Atom, next: usize) {
    let cost = 1 + dp[next];
    if cost > MAX_FRAMES || cost > dp[pos] {
        return;
    }
    if cost == dp[pos] {
        if let Some(best) = &choice[pos] {
            let rank = u8::from(atom.kind == Kind::Text5);
            let best_rank = u8::from(best.atom.kind == Kind::Text5);
            if rank > best_rank {
                return;
            }
            if rank == best_rank {
                if next < best.next {
                    return;
                }
                if next == best.next && atom_key(&atom) >= atom_key(&best.atom) {
                    return;
                }
            }
        }
    }
    dp[pos] = cost;
    choice[pos] = Some(Choice { atom, next });
}

/// Fino a tre parole del messaggio a partire da `pos`.
fn words_from(msg: &str, pos: usize) -> Vec<&str> {
    msg[pos..].split(' ').take(3).collect()
}

fn try_compact(msg: &str, pos: usize, profile: Profile, dp: &mut [usize], choice: &mut [Option<Choice>]) {
    let bytes = msg.as_bytes();
    let words = words_from(msg, pos);
    let nwords = words.len();
    let mut cands: Vec<Atom> = Vec::new();
    for w in &words {
        if w.len() > 13 {
            continue;
        }
        for action in CALL_CQ..=CALL_TU_NOW {
            cands.push(Atom::call(action, w));
        }
    }
    for phrase in 0..CONTROL_TEXT.len() {
        cands.push(Atom::control(phrase as u8));
    }
    for role in [ROLE_FIELD_ONLY, ROLE_FULL] {
        let field = if role == ROLE_FULL {
            if words[0] != "599" || nwords < 2 {
                continue;
            }
            1
        } else {
            0
        };
        let word = words[field];
        let length = word.len();
        let numeric = decimal_value(word);
        if let Some(value) = numeric {
            cands.push(Atom::exch_num(role, NUM_GENERIC, value));
            if role == ROLE_FULL && profile == Profile::Rtty {
                cands.push(Atom::exch_num(role, NUM_SERIAL, value));
            }
        }
        if length == 4 {
            cands.push(Atom::grid4(role, word));
        }
        if role != ROLE_FULL || !(2..=3).contains(&length) || !word.bytes().any(|b| b.is_ascii_uppercase()) {
            continue;
        }
        cands.push(Atom::exch_loc(role, LOC_QTH, word));
        if profile == Profile::Rtty {
            cands.push(Atom::exch_loc(role, LOC_STATE_PROVINCE, word));
        }
    }
    // Classe e sezione: «1D EMA».
    let first = words[0];
    if nwords >= 2 && (2..=3).contains(&first.len()) {
        let (count_text, class) = first.split_at(first.len() - 1);
        if let (Some(count), Some(class_char)) = (decimal_value(count_text), class.chars().next()) {
            if let Some(section) = section_index(words[1]) {
                cands.push(Atom::class_section(count, class_char, section));
            }
        }
    }
    for atom in cands {
        if let Some(next) = offer(&atom, bytes, pos) {
            consider(dp, choice, pos, atom, next);
        }
    }
}

/// Impacchetta il testo di un messaggio. `is_final` a `false` non mette il bit di fine messaggio nell'ultima trama (il messaggio continua).
/// `None` se il testo non si puo' codificare in 16 trame o un seriale canonico supera 80 caratteri; un testo vuoto da' zero trame.
pub fn pack_text(raw: &str, profile: Profile, is_final: bool) -> Option<Packed> {
    let mut msg = normalize(raw);
    if profile == Profile::Rtty {
        msg = normalize_serials(&msg)?;
    }
    let n = msg.len();
    if n == 0 {
        return Some(Packed { text: msg, frames: Vec::new(), starts: Vec::new() });
    }
    let inf = 999usize;
    let mut dp = vec![inf; n + 1];
    let mut choice: Vec<Option<Choice>> = vec![None; n + 1];
    dp[n] = 0;
    for pos in (0..n).rev() {
        let end = (pos + 5).min(n);
        consider(&mut dp, &mut choice, pos, Atom::text5(&format!("{:<5}", &msg[pos..end])), end);
        if pos > 0 && msg.as_bytes()[pos - 1] != b' ' {
            continue;
        }
        try_compact(&msg, pos, profile, &mut dp, &mut choice);
    }
    if dp[0] > MAX_FRAMES {
        return None;
    }
    let mut atoms = Vec::new();
    let mut starts = Vec::new();
    let mut pos = 0;
    while pos < n {
        let c = choice[pos].clone()?;
        starts.push(pos);
        atoms.push(c.atom);
        pos = c.next;
    }
    let frames = pack_atoms(&atoms, is_final)?;
    Some(Packed { text: msg, frames, starts })
}

/// Impacchetta una sequenza di atomi (da 1 a 16); il bit di fine messaggio sta sull'ultimo se `is_final`.
pub fn pack_atoms(atoms: &[Atom], is_final: bool) -> Option<Vec<u64>> {
    if atoms.is_empty() || atoms.len() > MAX_FRAMES {
        return None;
    }
    let last = atoms.len() - 1;
    atoms.iter().enumerate().map(|(i, a)| pack_atom(a, i == last && is_final)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tipo (`i2`) e sottotipo (`n2`) di una trama, come li legge la prova di WSJT-X.
    fn i2n2(frame: u64) -> (u64, u64) {
        let n32 = frame >> 2;
        (n32 & 3, (n32 >> 2) & 3)
    }

    fn check(text: &str, nf: usize, a: Option<(i64, i64)>, b: Option<(i64, i64)>, profile: Profile, canonical: Option<&str>) {
        let packed = pack_text(text, profile, true).unwrap_or_else(|| panic!("«{text}» non si impacchetta"));
        let want = canonical.map(str::to_string).unwrap_or_else(|| normalize(text));
        assert_eq!(packed.text, want, "{text}");
        assert_eq!(packed.frames.len(), nf, "trame di «{text}»");
        if nf == 0 {
            return;
        }
        let (decoded, valid, last) = unpack_frames(&packed.frames);
        assert!(valid, "{text}");
        assert!(last || nf == 0, "{text}");
        assert_eq!(display_message(&decoded), want, "{text}");
        for (i, f) in packed.frames.iter().enumerate() {
            assert_eq!((f >> 1) & 1, 0, "bit riservato");
            // una trama alla volta
            let (_, ok, eom) = unpack_frames(&[*f]);
            assert!(ok && eom == (i == nf - 1), "{text}");
        }
        if let Some((i2, n2)) = a {
            let Some(f0) = packed.frames.first() else { return };
            let (gi, gn) = i2n2(*f0);
            if i2 >= 0 {
                assert_eq!(gi as i64, i2, "i2 prima trama di «{text}»");
            }
            if n2 >= 0 {
                assert_eq!(gn as i64, n2, "n2 prima trama di «{text}»");
            }
        }
        if let (Some((i2, n2)), Some(f1)) = (b, packed.frames.get(1)) {
            let (gi, gn) = i2n2(*f1);
            if i2 >= 0 {
                assert_eq!(gi as i64, i2, "i2 seconda trama di «{text}»");
            }
            if n2 >= 0 {
                assert_eq!(gn as i64, n2, "n2 seconda trama di «{text}»");
            }
        }
    }

    fn u(text: &str, nf: usize, a: (i64, i64), b: (i64, i64)) {
        check(text, nf, Some(a), Some(b), Profile::Unknown, None);
    }

    /// Le attese di `test_jtty_pack.f90` di WSJT-X: numero di trame e tipo/sottotipo delle prime due (-1 = non conta).
    #[test]
    fn attese_di_wsjtx() {
        u("CQ KA1ABC CQ", 1, (0, 0), (-1, -1));
        u("CQ K1ABC CQ", 1, (0, 0), (-1, -1));
        u("K1A", 1, (0, 1), (-1, -1));
        u("WB9XYZ", 1, (0, 1), (-1, -1));
        u("TU WB9XYZ CQ", 1, (0, 2), (-1, -1));
        u("WB9XYZ TU", 1, (0, 3), (-1, -1));
        u("WB9XYZ AGN?", 1, (1, 0), (-1, -1));
        u("TU NOW WB9XYZ", 1, (1, 1), (-1, -1));
        u("WB9XYZ TU CQ KA1ABC CQ", 2, (0, 3), (0, 0));
        u("K1ABC TU NOW W1XYZ", 2, (0, 1), (1, 1));
        u("WB9XYZ 599 123", 2, (0, 1), (2, -1));
        for t in ["599 MA", "599 FN42", "FN42", "1D EMA", "32F EMA", "1F DX", "2A CT", "10A CT", "32F DX", "0", "131071", "599 131071"] {
            u(t, 1, (2, -1), (-1, -1));
        }
        u("599 001", 2, (-1, -1), (-1, -1));
        u("599 05", 2, (-1, -1), (-1, -1));
        u("599 BRUCE", 2, (-1, -1), (-1, -1));
        for t in ["131072", "000001", "01D EMA", "33D EMA", "1G EMA", "1D ZZZ", "1D EMAX"] {
            u(t, 2, (3, -1), (3, -1));
        }
        u("131072", 2, (3, -1), (3, -1));
        u("K1ABC 1D EMAX QSL TU", 4, (0, 1), (3, -1));
        u("K1ABC 1D EMAX X QSL TU", 4, (0, 1), (3, -1));
        u("599 SA00", 2, (-1, -1), (-1, -1));
        u("599 A!", 2, (-1, -1), (-1, -1));
        u("599 XYZ", 1, (2, -1), (-1, -1));
        u("599 0AB", 2, (-1, -1), (-1, -1));
        u("CQ K1ABC CQ!", 3, (-1, -1), (-1, -1));
        u("TEST WB9XYZ", 2, (3, -1), (0, 1));
        u("HI WB9XYZ", 2, (3, -1), (3, -1));
        u("K1ABC HELLO", 2, (0, 1), (3, -1));
        u("TEST AGN NR", 2, (3, -1), (2, -1));
        u(&"A".repeat(80), 16, (3, -1), (3, -1));
        u("", 0, (-1, -1), (-1, -1));
        u("   ", 0, (-1, -1), (-1, -1));
        u("599 A", 1, (3, -1), (-1, -1));
        u("599 BRUCE F", 3, (-1, -1), (-1, -1));
        u("A599 MA", 2, (3, -1), (3, -1));
        u("VP2/KF2GHI", 2, (3, -1), (3, -1));
        u("VP2/KA1ABC", 2, (3, -1), (3, -1));
        u("QU1RK", 1, (3, -1), (-1, -1));
        u("TU QU1RKP CQ", 3, (2, -1), (3, -1));
        u("WB9XYZABC", 2, (3, -1), (3, -1));
        u("K1A A", 1, (3, -1), (-1, -1));
        u("PSE AGN NR", 2, (-1, -1), (-1, -1));
        u("AGN NR PSE", 2, (2, -1), (3, -1));
        u("cq  ka1abc   cq", 1, (0, 0), (-1, -1));
        u("  vp2/kf2ghi  ", 2, (3, -1), (3, -1));
        u("A\0B", 1, (3, -1), (-1, -1));
        u("A~B", 1, (3, -1), (-1, -1));
        u("HELLO~", 1, (3, -1), (-1, -1));
        u("HELLO\tWORLD", 3, (3, -1), (3, -1));
        u("HELLO\nWORLD", 3, (3, -1), (3, -1));
    }

    #[test]
    fn profili_di_scambio() {
        use Profile::*;
        check("599 001", 1, Some((2, -1)), None, Rtty, None);
        check("K1ABC 599 001", 2, Some((0, 1)), Some((2, -1)), Rtty, None);
        check("K1ABC 599 001", 3, Some((0, 1)), None, Unknown, None);
        check("599 05", 1, Some((2, -1)), None, Rtty, Some("599 005"));
        check("599 0123", 1, Some((2, -1)), None, Rtty, Some("599 123"));
        check("K1ABC 599 05 QSL TU", 3, Some((0, 1)), Some((2, -1)), Rtty, Some("K1ABC 599 005 QSL TU"));
        check("599 05 599 0123", 2, Some((2, -1)), Some((2, -1)), Rtty, Some("599 005 599 123"));
        check("599 000005", 1, Some((2, -1)), None, Rtty, Some("599 005"));
        check("599 0", 1, Some((2, -1)), None, Rtty, Some("599 000"));
        check("599 0000005", 3, None, None, Rtty, None);
        check("599 131072", 2, None, None, Rtty, None);
        check("599 05A", 2, None, None, Rtty, None);
        check("A599 05", 2, Some((3, -1)), Some((3, -1)), Rtty, None);
        check("599 05!", 2, None, None, Rtty, None);
        check("05", 1, Some((3, -1)), None, Rtty, None);
        check("599 05", 2, None, None, FieldDay, None);
        check(&format!("{} 599 05", "A".repeat(72)), 16, Some((3, -1)), Some((3, -1)), Rtty, Some(&format!("{} 599 005", "A".repeat(72))));
        check(&format!("{} 599 05 599 0123", "A".repeat(64)), 15, Some((3, -1)), Some((3, -1)), Rtty, Some(&format!("{} 599 005 599 123", "A".repeat(64))));
        check("001", 1, Some((3, -1)), None, Rtty, None);
        // il seriale e lo stato vincono sui generici in RTTY, non negli altri profili
        let rtty = pack_text("599 123", Rtty, true).unwrap();
        assert_eq!(unpack_atom(rtty.frames[0]).unwrap().0, Atom::exch_num(ROLE_FULL, NUM_SERIAL, 123));
        let rtty = pack_text("599 MA", Rtty, true).unwrap();
        assert_eq!(unpack_atom(rtty.frames[0]).unwrap().0, Atom::exch_loc(ROLE_FULL, LOC_STATE_PROVINCE, "MA"));
        let fd = pack_text("599 123", FieldDay, true).unwrap();
        assert_eq!(unpack_atom(fd.frames[0]).unwrap().0, Atom::exch_num(ROLE_FULL, NUM_GENERIC, 123));
        // l'oltre 80 caratteri e' rifiutato
        assert!(pack_text(&format!("{} 599 05", "A".repeat(73)), Rtty, true).is_none());
    }

    #[test]
    fn frasi_di_controllo_e_fine_messaggio() {
        for (i, phrase) in CONTROL_TEXT.iter().enumerate() {
            let p = pack_text(phrase, Profile::Unknown, true).unwrap();
            assert_eq!(p.frames.len(), 1, "{phrase}");
            let (atom, eom) = unpack_atom(p.frames[0]).unwrap();
            assert!(eom);
            assert_eq!(atom, Atom::control(i as u8));
        }
        // senza il bit di fine il messaggio continua
        let p = pack_text("CQ IU3ABC CQ", Profile::Unknown, false).unwrap();
        assert!(!unpack_atom(p.frames[0]).unwrap().1);
    }

    #[test]
    fn andata_e_ritorno_del_testo_di_prova() {
        for t in [
            "THE QUICK BROWN FOX JUMPED OVER THE LAZY DOG.",
            "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ +-./?!\"#$%,&*()_'=[]{}<>|:;",
            "TU NOW JA6DEF 599 123",
            "WB9XYZ 599 0123",
            "PJ4/KA1ABC 599 124",
        ] {
            let p = pack_text(t, Profile::Unknown, true).unwrap();
            let (decoded, valid, last) = unpack_frames(&p.frames);
            assert!(valid && last, "{t}");
            assert_eq!(display_message(&decoded), p.text, "{t}");
        }
    }
}
