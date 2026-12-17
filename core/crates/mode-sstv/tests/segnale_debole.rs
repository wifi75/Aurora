//! Segnale debole con buchi di solo fruscio (#218): con il sincronismo visto solo in parte delle righe, un tratto di qualche secondo
//! senza segnale a meta' immagine e' un'evanescenza, non la fine della trasmissione. L'immagine non si deve chiudere ne' ripartire, e alla
//! fine si salva intera.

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

/// Immagine con rumore `noise_ratio` volte il segnale, evanescenze brevi e veloci (il segnale cala di 22 dB per `dip_s` secondi ogni
/// 1,3 s, dal 10 % dell'immagine: il sincronismo si perde in molte righe) e, dal 40 % e dal 60 %, due buchi di `hole_s` secondi di solo
/// fruscio.
fn weak_with_holes(mode: SstvMode, noise_ratio: f32, dip_s: f64, hole_s: f64, seed: u64) -> Vec<DecoderEvent> {
    let spec = mode.spec();
    let img = test_image(spec.width, spec.height);
    let lead = RATE as usize / 2;
    let full = encode_shifted(mode, &img, RATE, 0.0).expect("codifica");
    let level = rms(&full);
    let mut audio = vec![0.0f32; lead];
    audio.extend(&full);
    audio.extend(vec![0.0f32; 12 * RATE as usize]);
    let start = HEADER_SECONDS + spec.lead_sync();
    let rate = f64::from(RATE);
    let fades_from = lead + ((start + spec.image_seconds() * 0.1) * rate) as usize;
    for (n, s) in audio.iter_mut().enumerate().skip(fades_from) {
        if ((n - fades_from) as f64 / rate) % 1.3 < dip_s {
            *s *= 0.08;
        }
    }
    for at in [0.4, 0.6] {
        let from = lead + ((start + spec.image_seconds() * at) * f64::from(RATE)) as usize;
        let len = (hole_s * f64::from(RATE)) as usize;
        for s in &mut audio[from..from + len] {
            *s = 0.0;
        }
    }
    let mut noise = Noise(seed);
    for s in &mut audio {
        *s += noise_ratio * level * noise.gauss();
    }
    let mut dec = Decoder::new(DecoderConfig::default());
    audio.chunks(1024).flat_map(|c| dec.push(c)).collect()
}

#[test]
fn a_weak_picture_survives_short_fades_and_is_saved() {
    let mut bad = Vec::new();
    for mode in [SstvMode::Martin1, SstvMode::Scottie1] {
        let spec = mode.spec();
        for (seed, dip) in [(3, 0.3), (3, 0.6), (7, 0.45)] {
            let events = weak_with_holes(mode, 0.5, dip, 2.5, seed);
            let starts = events.iter().filter(|e| matches!(e, DecoderEvent::Started { .. })).count();
            let lost = events.iter().filter(|e| matches!(e, DecoderEvent::Lost)).count();
            let done: Vec<_> = events.iter().filter_map(|e| if let DecoderEvent::Finished(d) = e { Some(d) } else { None }).collect();
            let rows = done.first().map_or(0, |d| d.image.height);
            let quality = done.first().map_or(0.0, |d| d.sync_quality);
            eprintln!("{} seme {seed}, evanescenze di {dip} s: partenze {starts}, perse {lost}, immagini {}, righe {rows}, sincronismo {:.0} %", spec.name, done.len(), quality * 100.0);
            if starts != 1 || lost != 0 || done.len() != 1 || rows * 10 < spec.height * 9 {
                bad.push(format!("{} seme {seed}: partenze {starts}, perse {lost}, immagini {}, righe {rows}", spec.name, done.len()));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
