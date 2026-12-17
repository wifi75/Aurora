//! Registrazioni vere di segnali SSTV deboli (#218): legge i WAV elencati in WAVS (separati da `;`), non nel repository, e stampa
//! partenze, immagini e ricezioni interrotte.

use mode_sstv::{Decoder, DecoderConfig, DecoderEvent, resample::Resampler};

fn read_wav(path: &str) -> (u32, Vec<f32>) {
    let b = std::fs::read(path).expect("file");
    let rate = u32::from_le_bytes([b[24], b[25], b[26], b[27]]);
    let mut i = 12;
    while i + 8 < b.len() {
        let id = &b[i..i + 4];
        let n = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        if id == b"data" {
            let d = &b[i + 8..(i + 8 + n).min(b.len())];
            return (rate, d.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c) as f32 / 32768.0).collect());
        }
        i += 8 + n + (n & 1);
    }
    (rate, vec![])
}

/// Prova sulle registrazioni vere: `WAVS=a.wav;b.wav cargo test -p mode-sstv --test wav_deboli -- --ignored --nocapture`.
#[test]
#[ignore]
fn wav218() {
    let Ok(wavs) = std::env::var("WAVS") else { return };
    for p in wavs.split(';') {
        let (rate, x) = read_wav(p);
        let mut rs = Resampler::new(rate);
        let mut y = Vec::new();
        rs.process(&x, &mut y);
        for auto_sync in [true, false] {
            let mut d = Decoder::new(DecoderConfig { lock: None, offset_hz: 0.0, slant_ppm: 0.0, auto_sync, squelch: 0.0 });
            println!("== {p} auto_sync={auto_sync}");
            for (k, c) in y.chunks(1200).enumerate() {
                for e in d.push(c) {
                    let t = k as f32 * 0.1;
                    match e {
                        DecoderEvent::Started { mode, by_sync, .. } => println!("{t:6.1}s avvio {mode:?} by_sync={by_sync}"),
                        DecoderEvent::Finished(img) => println!("{t:6.1}s fine {:?} righe={} sync={:.0}% completa={}", img.mode, img.image.height, img.sync_quality * 100.0, img.complete),
                        DecoderEvent::Lost => println!("{t:6.1}s PERSA"),
                        _ => {}
                    }
                }
            }
            if let Some(DecoderEvent::Finished(img)) = d.finish(true) {
                println!("  coda: fine {:?} righe={} sync={:.0}%", img.mode, img.image.height, img.sync_quality * 100.0);
            }
        }
    }
}
