//! Righe senza impulso di sincronismo (#145): un quarto degli impulsi cancellati, anche a blocchi di righe consecutive. Le righe devono
//! essere ricostruite sul ritmo di riga, non restare nere; e il solo rumore non deve produrre immagini.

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

fn psnr(a: &RgbImage, b: &RgbImage) -> f64 {
    let rows = a.height.min(b.height) as usize;
    let n = rows * a.width as usize * 3;
    let mse: f64 = a.data[..n].iter().zip(&b.data[..n]).map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2)).sum::<f64>() / n as f64;
    10.0 * (255.0f64.powi(2) / mse.max(1e-9)).log10()
}

/// Righe quasi nere (l'immagine di prova non ne ha).
fn black_rows(img: &RgbImage) -> u32 {
    let w = img.width as usize * 3;
    img.data.chunks(w).filter(|row| row.iter().map(|&v| u32::from(v)).sum::<u32>() < 3 * w as u32).count() as u32
}

/// Il gruppo `g` perde il sincronismo: blocchi di 6 righe consecutive ogni 24 dalla riga 40 in poi (un quarto delle righe).
fn lost(g: u32) -> bool {
    g >= 40 && (g / 6).is_multiple_of(4)
}

fn run(mode: SstvMode) -> (RgbImage, mode_sstv::DecodedImage, u32) {
    let spec = mode.spec();
    let img = test_image(spec.width, spec.height);
    let lead = RATE as usize / 2;
    let mut audio = vec![0.0f32; lead];
    audio.extend(encode_shifted(mode, &img, RATE, 0.0).expect("codifica"));
    audio.extend(vec![0.0f32; RATE as usize]);
    let rate = f64::from(RATE);
    let mut erased = 0;
    for g in (0..spec.groups()).filter(|&g| lost(g)) {
        // buco (evanescenza, disturbo breve) sull'impulso con un millisecondo di margine per parte
        let at = lead as f64 + (HEADER_SECONDS + spec.lead_sync() + spec.group_seconds() * f64::from(g) + spec.sync_offset()) * rate;
        let (a, b) = ((at - 0.001 * rate) as usize, (at + (spec.sync + 0.001) * rate) as usize);
        let end = b.min(audio.len());
        for s in &mut audio[a..end] {
            *s = 0.0;
        }
        erased += 1;
    }
    let mut noise = Noise(41);
    for s in &mut audio {
        *s += 0.05 * noise.gauss();
    }
    let mut dec = Decoder::new(DecoderConfig::default());
    let events: Vec<DecoderEvent> = audio.chunks(1024).flat_map(|c| dec.push(c)).collect();
    let done = events.iter().rev().find_map(|e| if let DecoderEvent::Finished(d) = e { Some(d.clone()) } else { None });
    (img, done.unwrap_or_else(|| panic!("{}: immagine non finita", spec.name)), erased)
}

#[test]
fn lines_without_sync_are_rebuilt_on_the_line_rhythm() {
    let mut bad = Vec::new();
    for mode in [SstvMode::Martin1, SstvMode::Martin2, SstvMode::Scottie1, SstvMode::Scottie2, SstvMode::Pd120, SstvMode::Robot36] {
        let (img, done, erased) = run(mode);
        let name = mode.spec().name;
        let black = black_rows(&done.image);
        let q = psnr(&img, &done.image);
        eprintln!("{name}: {erased} sincronismi cancellati, righe nere {black}, PSNR {q:.1} dB, sync {:.0} %, completa {}", done.sync_quality * 100.0, done.complete);
        if !done.complete || black > 2 || q < 22.0 {
            bad.push(format!("{name}: completa {}, righe nere {black}, PSNR {q:.1}", done.complete));
        }
        // la percentuale conta solo i sincronismi trovati davvero
        if done.sync_quality > 0.85 {
            bad.push(format!("{name}: sincronismo {:.2} con un quarto degli impulsi cancellati", done.sync_quality));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn noise_alone_still_gives_no_image() {
    for seed in [3u64, 77] {
        let mut noise = Noise(seed);
        let audio: Vec<f32> = (0..RATE as usize * 120).map(|_| 0.3 * noise.gauss()).collect();
        let mut dec = Decoder::new(DecoderConfig::default());
        let events: Vec<DecoderEvent> = audio.chunks(1024).flat_map(|c| dec.push(c)).collect();
        assert!(!events.iter().any(|e| matches!(e, DecoderEvent::Finished(_))), "immagine dal rumore (seme {seed})");
    }
}
