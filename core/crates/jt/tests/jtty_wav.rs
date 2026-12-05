//! Prova sul file di esempio di WSJT-X per JTTY (`samples/JTTY/261105_101915_567.wav`, 12 kHz, 48 s). Non e' nel repository: si indica con
//! `AURORA_JTTY_WAV` (di serie `D:/wsjtx-3.3/samples/JTTY/261105_101915_567.wav`). Lenta e a mano:
//! `cargo test --release -p jt --test jtty_wav -- --ignored --nocapture --test-threads=1`.

use jt::jtty::rx::{Options, assemble, decode_frames};

fn read_wav(path: &str) -> Option<Vec<f32>> {
    let d = std::fs::read(path).ok()?;
    let pos = d.windows(4).position(|w| w == b"data")?;
    let n = u32::from_le_bytes(d[pos + 4..pos + 8].try_into().ok()?) as usize;
    let body = &d[pos + 8..(pos + 8 + n).min(d.len())];
    let (pairs, _) = body.as_chunks::<2>();
    Some(pairs.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0).collect())
}

#[test]
#[ignore]
fn file_di_esempio() {
    let path = std::env::var("AURORA_JTTY_WAV").unwrap_or_else(|_| "D:/wsjtx-3.3/samples/JTTY/261105_101915_567.wav".into());
    let Some(samples) = read_wav(&path) else {
        eprintln!("file {path} assente: prova saltata");
        return;
    };
    let hits = decode_frames(&samples, &Options::default());
    for h in &hits {
        println!("{:6.2} s {:7.1} Hz {:5.1} dB sync {:2} eom {} «{}»", h.time_s, h.freq_hz, h.snr_db, h.nsync, h.eom, h.text);
    }
    let msgs = assemble(&hits);
    for m in &msgs {
        println!("{:6.2} s {:7.1} Hz {:5.1} dB {} «{}»", m.time_s, m.freq_hz, m.snr_db, if m.complete { "completo" } else { "parziale" }, m.text);
    }
    // Quello che mostra WSJT-X su questo file (guida utente, immagine jtty.png).
    for want in [
        "OK2PDH PD1ADA +12 OPR GEERT",
        "GLAD TO BE 1ST JTTY NAME ALAN ES QTH NOTTINGHAM BTU",
        "PD1ADA",
        "IN",
        "OK2PDH PD1ADA R+12",
    ] {
        assert!(msgs.iter().any(|m| m.text == want), "manca «{want}»");
    }
}
