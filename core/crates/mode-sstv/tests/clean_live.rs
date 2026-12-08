//! La vista «Pulita» in diretta su una ricezione vera: audio codificato con rumore, decodificato a blocchi, righe pulite man mano che
//! arrivano. A fine ricezione la pulita deve essere identica alla passata unica sull'immagine finita.

use std::time::Instant;

use mode_sstv::{Decoder, DecoderConfig, DecoderEvent, RATE, RgbImage, SstvMode, clean_live::LiveClean, denoise, encoder::encode_shifted};

fn test_image(w: u32, h: u32) -> RgbImage {
    let mut data = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (f64::from(x) / f64::from(w), f64::from(y) / f64::from(h));
            let mut p = [40.0 + 180.0 * fx, 60.0 + 150.0 * fy + 25.0 * (fx * 9.0).sin(), 200.0 - 140.0 * fx * fy];
            // scritte: tratti sottili di colore saturo
            if (x % 20 < 2 || y % 30 < 2) && fy < 0.4 {
                p = [255.0, 230.0, 0.0];
            }
            data.extend(p.map(|v: f64| v.clamp(0.0, 255.0) as u8));
        }
    }
    RgbImage { width: w, height: h, data }
}

struct Noise(u64);

impl Noise {
    fn uniform(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }

    fn gauss(&mut self) -> f32 {
        ((-2.0 * self.uniform().ln()).sqrt() * (std::f64::consts::TAU * self.uniform()).cos()) as f32
    }
}

struct Report {
    updates: usize,
    mean_ms: f64,
    worst_ms: f64,
    final_ms: f64,
    line_ms: f64,
}

/// Riceve `mode` con rumore, pulendo in diretta a ogni gruppo di righe; controlla che la pulita segua sempre l'ultima riga arrivata e che
/// alla fine coincida con la passata unica.
fn receive(mode: SstvMode, sigma: f32) -> Report {
    let spec = mode.spec();
    let img = test_image(spec.width, spec.height);
    let mut audio = vec![0.0f32; RATE as usize / 2];
    audio.extend(encode_shifted(mode, &img, RATE, 0.0).expect("codifica"));
    audio.extend(vec![0.0f32; RATE as usize]);
    let mut noise = Noise(5);
    for s in &mut audio {
        *s += sigma * noise.gauss();
    }
    let mut dec = Decoder::new(DecoderConfig::default());
    let mut live = LiveClean::new(denoise::DEFAULT_ORDER, denoise::DEFAULT_SMOOTH);
    let (mut times, mut done) = (Vec::new(), None);
    let mut final_ms = 0.0;
    let mut sent = 0usize;
    for chunk in audio.chunks(1024) {
        for ev in dec.push(chunk) {
            match ev {
                DecoderEvent::Started { .. } => live.reset(),
                DecoderEvent::Rows { first, .. } => {
                    let Some((_, cur, rows)) = dec.current() else { continue };
                    let t = Instant::now();
                    let out = live.update(cur, rows as usize, first as usize, 1);
                    times.push(t.elapsed().as_secs_f64() * 1000.0);
                    if let Some((a, n)) = out {
                        assert!(a + n <= rows as usize, "niente oltre l'ultima riga ricevuta");
                        sent += n;
                    }
                }
                DecoderEvent::Finished(d) => {
                    let t = Instant::now();
                    live.full(&d.image, d.image.height as usize, 2);
                    final_ms = t.elapsed().as_secs_f64() * 1000.0;
                    done = Some(d);
                }
                _ => {}
            }
        }
    }
    let d = done.unwrap_or_else(|| panic!("{}: immagine non finita", spec.name));
    assert_eq!(live.image(), denoise::denoise(&d.image, denoise::DEFAULT_ORDER, denoise::DEFAULT_SMOOTH), "{}: pulita finale diversa dalla passata unica", spec.name);
    let n = times.len().max(1);
    eprintln!("{}: righe pulite mandate in diretta {sent} (immagine di {} righe)", spec.name, spec.height);
    Report {
        updates: times.len(),
        mean_ms: times.iter().sum::<f64>() / n as f64,
        worst_ms: times.iter().copied().fold(0.0, f64::max),
        final_ms,
        line_ms: spec.group_seconds() * 1000.0 / f64::from(spec.rows_per_group()),
    }
}

#[test]
fn robot36_in_diretta_poi_uguale_alla_passata_unica() {
    let r = receive(SstvMode::Robot36, 0.15);
    assert!(r.updates > 50, "aggiornamenti: {}", r.updates);
}

/// Misura su tutti i modi della richiesta (in release): `cargo test -p mode-sstv --release --test clean_live -- --ignored --nocapture`.
#[test]
#[ignore]
fn misura_su_ricezioni_vere() {
    for mode in [SstvMode::Scottie1, SstvMode::Scottie2, SstvMode::Martin1, SstvMode::Martin2, SstvMode::Robot36, SstvMode::Pd120] {
        let r = receive(mode, 0.15);
        eprintln!(
            "{}: {} aggiornamenti, una riga ogni {:.0} ms; pulizia per aggiornamento media {:.1} ms, peggiore {:.1} ms; passata finale (2 thread) {:.0} ms",
            mode.spec().name,
            r.updates,
            r.line_ms,
            r.mean_ms,
            r.worst_ms,
            r.final_ms
        );
    }
}
