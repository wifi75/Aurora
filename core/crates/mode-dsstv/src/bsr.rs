//! BSR («bad segment report»): richiesta di ripetizione dei segmenti persi, come EasyPal e
//! QSSTV. Il ricevitore manda un file `bsr.bin` di testo, una voce per riga:
//! identificativo di trasporto, `H_OK`, misura dei segmenti, primo segmento mancante, poi gli
//! altri; `-1` indica una serie continua fino al numero seguente; `-99` chiude. Nella forma
//! estesa seguono il nome del file e il codice del modo in cinque cifre.
//!
//! Formato da QSSTV (`sourceDecoder::storeBSR`, `drmTx::processFIX`, J. Maes ON4QZ, GPL).
//! Differenza voluta: QSSTV chiude una serie con `-1` e il numero *dopo* la serie (chiedendo
//! segmenti in piu'); qui si scrive l'ultimo della serie, che ogni lettore intende allo stesso
//! modo.

use std::fmt::Write as _;

/// Testo del BSR per i segmenti `missing` (ordinati) dell'oggetto `transport_id`.
/// `compact`: serie con `-1` (forma compatibile); `extended`: nome del file e codice del modo.
pub fn build(
    transport_id: u16,
    segment_size: usize,
    missing: &[usize],
    compact: bool,
    extended: Option<(&str, u32)>,
) -> Option<String> {
    let (&first, rest) = missing.split_first()?;
    let mut s = String::new();
    let _ = write!(s, "{transport_id}\nH_OK\n{segment_size}\n{first}\n");
    let mut prev = first;
    let mut run_end: Option<usize> = None;
    for &m in rest {
        if compact && m == prev + 1 {
            run_end = Some(m);
        } else {
            if let Some(e) = run_end.take() {
                let _ = write!(s, "-1\n{e}\n");
            }
            let _ = writeln!(s, "{m}");
        }
        prev = m;
    }
    if let Some(e) = run_end {
        let _ = write!(s, "-1\n{e}\n");
    }
    s.push_str("-99\n");
    if let Some((name, mode)) = extended {
        let _ = write!(s, "{name}\n{mode:05}");
    }
    Some(s)
}

/// Richiesta letta da un BSR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub transport_id: u16,
    /// Byte di un segmento pieno secondo il ricevitore.
    pub segment_size: usize,
    pub segments: Vec<usize>,
    pub file_name: Option<String>,
}

/// Legge un BSR (anche nella forma di QSSTV che chiede segmenti in piu').
pub fn parse(text: &str) -> Option<Request> {
    let lines: Vec<&str> = text
        .split('\n')
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.is_empty())
        .collect();
    if lines.get(1).copied() != Some("H_OK") {
        return None;
    }
    let transport_id: u16 = lines.first()?.trim().parse().ok()?;
    let segment_size: usize = lines.get(2)?.trim().parse().ok()?;
    let first: usize = lines.get(3)?.trim().parse().ok()?;
    let mut segments = vec![first];
    let mut next = first + 1;
    let mut in_series = false;
    let mut i = 4;
    while i < lines.len() {
        let v: i64 = lines[i].trim().parse().ok()?;
        i += 1;
        if v == -99 {
            break;
        }
        if v < 0 {
            in_series = true;
            continue;
        }
        let b = usize::try_from(v).ok()?;
        if in_series {
            in_series = false;
            segments.extend(next..b);
        }
        segments.push(b);
        next = b + 1;
    }
    let file_name = lines.get(i).map(|s| s.to_string());
    segments.sort_unstable();
    segments.dedup();
    Some(Request {
        transport_id,
        segment_size,
        segments,
        file_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forma_compatta_avanti_e_indietro() {
        let missing = [3usize, 4, 5, 9, 11, 12];
        let t = build(4660, 186, &missing, true, None).unwrap();
        assert_eq!(t, "4660\nH_OK\n186\n3\n-1\n5\n9\n11\n-1\n12\n-99\n");
        let r = parse(&t).unwrap();
        assert_eq!(r.transport_id, 4660);
        assert_eq!(r.segments, missing.to_vec());
        assert_eq!(r.file_name, None);
    }

    #[test]
    fn forma_estesa() {
        let t = build(7, 100, &[0, 1, 2], false, Some(("IU3ABC.rs2", 1011))).unwrap();
        assert_eq!(t, "7\nH_OK\n100\n0\n1\n2\n-99\nIU3ABC.rs2\n01011");
        let r = parse(&t).unwrap();
        assert_eq!(r.segments, vec![0, 1, 2]);
        assert_eq!(r.file_name.as_deref(), Some("IU3ABC.rs2"));
    }

    #[test]
    fn bsr_di_qsstv_con_segmenti_in_piu() {
        // QSSTV per 3,4,5,9 scrive 3,-1,9: si chiedono 3..=9
        let r = parse("12\r\nH_OK\r\n186\r\n3\r\n-1\r\n9\r\n-99\r\n").unwrap();
        assert_eq!(r.segments, (3..=9).collect::<Vec<_>>());
        assert!(parse("12\nNO\n186\n3\n-99\n").is_none());
        assert!(build(1, 1, &[], true, None).is_none());
    }
}
