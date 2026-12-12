//! FSK ID in condizioni difficili: scarto di sintonia, rumore, evanescenza, immagine troncata prima della fine (la stazione smette
//! qualche riga prima e manda subito il nominativo), immagine presa senza VIS.

use mode_sstv::{Decoder, DecoderConfig, DecoderEvent, RATE, RgbImage, SstvMode, encoder};

fn image(w: u32, h: u32) -> RgbImage {
    let data = (0..w * h).flat_map(|i| {
        let (x, y) = (i % w, i / w);
        [(x * 255 / w) as u8, (y * 255 / h) as u8, ((x + y) % 256) as u8]
    });
    RgbImage { width: w, height: h, data: data.collect() }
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

/// Immagine (senza le ultime `cut` righe-gruppo e, se `skip` > 0, senza VIS e senza i primi `skip` gruppi) seguita dall'FSK ID.
fn audio(mode: SstvMode, shift: f32, cut: u32, skip: u32) -> Vec<f32> {
    let spec = mode.spec();
    let img = image(spec.width, spec.height);
    let with = encoder::encode_with_id(mode, &img, RATE, shift, Some("IU3ABC")).expect("codifica");
    let without = encoder::encode_shifted(mode, &img, RATE, shift).expect("codifica");
    let id = &with[without.len()..];
    let group = spec.group_seconds() * f64::from(RATE);
    let end = without.len() - (f64::from(cut) * group) as usize;
    let start = if skip > 0 { (mode_sstv::modes::HEADER_SECONDS * f64::from(RATE) + f64::from(skip) * group) as usize } else { 0 };
    let mut out = vec![0.0f32; RATE as usize / 2];
    out.extend_from_slice(&without[start..end]);
    out.extend_from_slice(id);
    out.extend(vec![0.0f32; RATE as usize * 3]);
    out
}

fn read(mut a: Vec<f32>, sigma: f32, qsb_hz: f32, seed: u64) -> bool {
    let mut n = Noise(seed);
    let ph = n.uniform() as f32 * 6.28;
    for (i, s) in a.iter_mut().enumerate() {
        if qsb_hz > 0.0 {
            let t = i as f32 / RATE as f32;
            *s *= (0.55 + 0.45 * (std::f32::consts::TAU * qsb_hz * t + ph).sin()).clamp(0.05, 1.0);
        }
        *s += sigma * n.gauss();
    }
    let mut dec = Decoder::new(DecoderConfig::default());
    a.chunks(1024).flat_map(|c| dec.push(c)).any(|e| e == DecoderEvent::FskId("IU3ABC".into()))
}

#[test]
fn fsk_id_is_read_in_hard_conditions() {
    let modes = [SstvMode::Robot36, SstvMode::Martin1, SstvMode::Scottie1, SstvMode::Pd120];
    let mut tot = 0;
    let mut ok = 0;
    let mut fails = Vec::new();
    for mode in modes {
        // (scarto, troncate, senza VIS dal gruppo, rumore, QSB)
        let cases: [(f32, u32, u32, f32, f32); 9] = [
            (0.0, 0, 0, 0.1, 0.0),
            (60.0, 0, 0, 0.1, 0.0),
            (-100.0, 0, 0, 0.1, 0.0),
            (0.0, 3, 0, 0.1, 0.0),
            (0.0, 10, 0, 0.1, 0.0),
            (80.0, 6, 0, 0.1, 0.0),
            (0.0, 0, 20, 0.1, 0.0),
            (0.0, 0, 0, 0.25, 0.0),
            (0.0, 0, 0, 0.05, 1.0),
        ];
        for (i, &(shift, cut, skip, sigma, qsb)) in cases.iter().enumerate() {
            tot += 1;
            if read(audio(mode, shift, cut, skip), sigma, qsb, 3 + i as u64) {
                ok += 1;
            } else {
                fails.push(format!("{} scarto {shift} troncate {cut} senza VIS {skip} rumore {sigma} QSB {qsb}", mode.spec().name));
            }
        }
    }
    eprintln!("FSK ID letti: {ok}/{tot}; mancati: {fails:#?}");
    assert!(fails.is_empty(), "{fails:#?}");
}
