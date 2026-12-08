//! La stazione smette di trasmettere a meta' immagine: la ricezione si chiude entro poche righe (come MixW) e non scrive righe di
//! fruscio, anche se il CAG della radio alza il fruscio fino al livello del segnale. Un buco breve (evanescenza di una o due righe) non
//! interrompe l'immagine.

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

/// Cosa resta dopo il taglio.
#[derive(Clone, Copy)]
enum Tail {
    /// Fruscio forte quanto il segnale (il CAG della radio alza il rumore quando la portante sparisce).
    LoudNoise,
    /// Silenzio con un filo di rumore.
    Silence,
}

struct Outcome {
    /// Gruppi letti (dall'audio) fra il taglio e la chiusura della ricezione.
    groups_after_cut: f64,
    /// Ultima riga scritta a schermo (eventi `Rows`) e riga del taglio.
    last_row: u32,
    cut_row: u32,
    saved_rows: Option<u32>,
}

/// Un'immagine tagliata a `fraction` seguita da 20 s di `tail`, letta a blocchi come dalla scheda audio.
fn cut_at(mode: SstvMode, fraction: f64, tail: Tail, seed: u64) -> Outcome {
    let spec = mode.spec();
    let img = test_image(spec.width, spec.height);
    let lead = RATE as usize / 2;
    let full = encode_shifted(mode, &img, RATE, 0.0).expect("codifica");
    let level = rms(&full);
    let image_start = HEADER_SECONDS + spec.lead_sync();
    let cut_s = image_start + spec.image_seconds() * fraction;
    let cut = lead + (cut_s * f64::from(RATE)) as usize;
    let mut audio = vec![0.0f32; lead];
    audio.extend(&full[..cut - lead]);
    audio.extend(vec![0.0f32; 20 * RATE as usize]);
    let mut noise = Noise(seed);
    for (n, s) in audio.iter_mut().enumerate() {
        let sigma = match tail {
            Tail::LoudNoise if n >= cut => level,
            _ => 0.03,
        };
        *s += sigma * noise.gauss();
    }
    let mut dec = Decoder::new(DecoderConfig::default());
    let (mut last_row, mut closed_at, mut saved_rows) = (0u32, None, None);
    let mut read = 0usize;
    for chunk in audio.chunks(1024) {
        read += chunk.len();
        for ev in dec.push(chunk) {
            match ev {
                DecoderEvent::Rows { first, count } => last_row = last_row.max(first + count),
                DecoderEvent::Finished(d) => {
                    closed_at.get_or_insert(read);
                    saved_rows = Some(d.image.height);
                }
                DecoderEvent::Lost => {
                    closed_at.get_or_insert(read);
                }
                _ => {}
            }
        }
    }
    let closed = closed_at.unwrap_or_else(|| panic!("{}: la ricezione non si e' chiusa", spec.name));
    let groups_after_cut = (closed as f64 - cut as f64) / f64::from(RATE) / spec.group_seconds();
    let cut_row = ((f64::from(spec.groups()) * fraction).floor() as u32) * spec.rows_per_group();
    Outcome { groups_after_cut, last_row, cut_row, saved_rows }
}

#[test]
fn a_transmission_that_stops_closes_within_a_few_lines_without_noise_rows() {
    let mut bad = Vec::new();
    for mode in [SstvMode::Martin1, SstvMode::Martin2, SstvMode::Scottie1, SstvMode::Pd120, SstvMode::Robot36] {
        let spec = mode.spec();
        // 4 gruppi e almeno 1 s, piu' un gruppo per l'attesa dei campioni della riga e uno per il blocco audio
        let limit = (4.0f64).max(1.0 / spec.group_seconds()).ceil() + 2.0;
        let rpg = spec.rows_per_group();
        for tail in [Tail::LoudNoise, Tail::Silence] {
            let what = if matches!(tail, Tail::LoudNoise) { "fruscio forte" } else { "silenzio" };
            let o = cut_at(mode, 0.5, tail, 11);
            eprintln!(
                "{} con {what}: chiusa dopo {:.1} gruppi, ultima riga a schermo {} (taglio {}), salvate {:?}",
                spec.name, o.groups_after_cut, o.last_row, o.cut_row, o.saved_rows
            );
            if o.groups_after_cut > limit {
                bad.push(format!("{} {what}: chiusa dopo {:.1} gruppi (max {limit})", spec.name, o.groups_after_cut));
            }
            // a schermo al piu' la riga tagliata a meta': niente righe di fruscio dopo il taglio
            if o.last_row > o.cut_row + rpg {
                bad.push(format!("{} {what}: righe a schermo fino a {} con il taglio a {}", spec.name, o.last_row, o.cut_row));
            }
            match o.saved_rows {
                Some(h) if h <= o.cut_row + rpg && h + 3 * rpg >= o.cut_row => {}
                h => bad.push(format!("{} {what}: salvate {h:?} righe con il taglio a {}", spec.name, o.cut_row)),
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Un buco di `lines` gruppi (evanescenza profonda: solo fruscio debole) a meta' immagine.
fn with_gap(mode: SstvMode, lines: f64, seed: u64) -> Vec<DecoderEvent> {
    let spec = mode.spec();
    let img = test_image(spec.width, spec.height);
    let lead = RATE as usize / 2;
    let mut audio = vec![0.0f32; lead];
    audio.extend(encode_shifted(mode, &img, RATE, 0.0).expect("codifica"));
    audio.extend(vec![0.0f32; RATE as usize]);
    let at = lead + ((HEADER_SECONDS + spec.lead_sync() + spec.image_seconds() * 0.5) * f64::from(RATE)) as usize;
    let len = (lines * spec.group_seconds() * f64::from(RATE)) as usize;
    for s in &mut audio[at..at + len] {
        *s = 0.0;
    }
    let mut noise = Noise(seed);
    for s in &mut audio {
        *s += 0.03 * noise.gauss();
    }
    let mut dec = Decoder::new(DecoderConfig::default());
    audio.chunks(1024).flat_map(|c| dec.push(c)).collect()
}

#[test]
fn a_short_fade_does_not_close_the_picture() {
    let mut bad = Vec::new();
    for mode in [SstvMode::Martin1, SstvMode::Scottie1, SstvMode::Pd120, SstvMode::Robot36] {
        let spec = mode.spec();
        for lines in [1.0, 2.0] {
            let events = with_gap(mode, lines, 5);
            let starts = events.iter().filter(|e| matches!(e, DecoderEvent::Started { .. })).count();
            let lost = events.iter().filter(|e| matches!(e, DecoderEvent::Lost)).count();
            let done: Vec<_> = events.iter().filter_map(|e| if let DecoderEvent::Finished(d) = e { Some(d) } else { None }).collect();
            let ok = starts == 1 && lost == 0 && done.len() == 1 && done[0].complete && done[0].image.height == spec.height;
            eprintln!("{} buco di {lines} gruppi: partenze {starts}, immagini {}, completa {:?}", spec.name, done.len(), done.first().map(|d| d.complete));
            if !ok {
                bad.push(format!("{} buco di {lines}: partenze {starts}, perse {lost}, immagini {}", spec.name, done.len()));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
