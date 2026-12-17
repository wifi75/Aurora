//! Segnale continuo ma rumoroso, a livello costante (#218, registrazione di Luc): il sincronismo si vede in quasi tutte le righe, ma
//! l'inviluppo e' gia' vicino alla soglia del fruscio. Un tratto di un paio di secondi con piu' disturbo (righe sporche, sincronismi persi)
//! non e' la fine della trasmissione: l'immagine prosegue e si salva intera, senza ripartire.

use mode_sstv::{Decoder, DecoderConfig, DecoderEvent, RATE, RgbImage, SstvMode, encoder::encode_shifted, modes::HEADER_SECONDS};

fn test_image(w: u32, h: u32) -> RgbImage {
    let mut data = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (f64::from(x) / f64::from(w), f64::from(y) / f64::from(h));
            let r = 40.0 + 180.0 * fx;
            let g = 60.0 + 150.0 * fy + 25.0 * (fx * 9.0).sin();
            let b = 200.0 - 140.0 * fx * fy;
            data.extend([r, g, b].map(|v: f64| v.clamp(0.0, 255.0) as u8));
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

fn rms(audio: &[f32]) -> f32 {
    (audio.iter().map(|v| v * v).sum::<f32>() / audio.len().max(1) as f32).sqrt()
}

/// Immagine con rumore `base` volte il segnale per tutta la durata e, dal 25 % e dal 55 % dell'immagine, `burst_s` secondi di rumore
/// `burst` volte il segnale (il segnale c'e' sempre, con lo scarto di sintonia `offset_hz`).
fn noisy(mode: SstvMode, base: f32, burst: f32, burst_s: f64, offset_hz: f32, seed: u64) -> Vec<DecoderEvent> {
    let spec = mode.spec();
    let img = test_image(spec.width, spec.height);
    let lead = RATE as usize / 2;
    let full = encode_shifted(mode, &img, RATE, offset_hz).expect("codifica");
    let level = rms(&full);
    let mut audio = vec![0.0f32; lead];
    audio.extend(&full);
    audio.extend(vec![0.0f32; 12 * RATE as usize]);
    let start = HEADER_SECONDS + spec.lead_sync();
    let rate = f64::from(RATE);
    let bursts: Vec<(usize, usize)> = [0.25, 0.55]
        .iter()
        .map(|at| {
            let from = lead + ((start + spec.image_seconds() * at) * rate) as usize;
            (from, from + (burst_s * rate) as usize)
        })
        .collect();
    let mut noise = Noise(seed);
    for (n, s) in audio.iter_mut().enumerate() {
        let r = if bursts.iter().any(|&(a, b)| n >= a && n < b) { burst } else { base };
        *s += r * level * noise.gauss();
    }
    let mut dec = Decoder::new(DecoderConfig::default());
    audio.chunks(1024).flat_map(|c| dec.push(c)).collect()
}

#[test]
fn a_noisy_continuous_picture_is_not_given_up_on_a_dirty_stretch() {
    let mut bad = Vec::new();
    for (base, burst, burst_s, offset, seed) in [(0.8, 2.0, 2.5, 0.0, 13), (0.8, 2.0, 2.5, 60.0, 5), (0.75, 2.5, 3.0, -40.0, 21)] {
        let mode = SstvMode::Martin1;
        let spec = mode.spec();
        let events = noisy(mode, base, burst, burst_s, offset, seed);
        let starts = events.iter().filter(|e| matches!(e, DecoderEvent::Started { .. })).count();
        let lost = events.iter().filter(|e| matches!(e, DecoderEvent::Lost)).count();
        let done: Vec<_> = events.iter().filter_map(|e| if let DecoderEvent::Finished(d) = e { Some(d) } else { None }).collect();
        let rows = done.first().map_or(0, |d| d.image.height);
        eprintln!("rumore {base}, disturbo {burst} per {burst_s} s, scarto {offset} Hz: partenze {starts}, perse {lost}, immagini {}, righe {rows}", done.len());
        if starts != 1 || lost != 0 || done.len() != 1 || rows * 10 < spec.height * 9 {
            bad.push(format!("rumore {base}, scarto {offset}: partenze {starts}, perse {lost}, immagini {}, righe {rows}", done.len()));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
