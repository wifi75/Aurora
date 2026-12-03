//! Tono di accesso al ripetitore: una sinusoide pulita che apre un ripetitore FM prima dell'immagine.
//!
//! Il tono parte e finisce con una salita e una discesa a coseno rialzato, cosi' in aria non ci sono click; dopo il tono una breve pausa
//! di silenzio separa l'apertura del ripetitore dall'intestazione SSTV, che resta intera (toni di calibrazione, leader e VIS).

use std::f64::consts::{PI, TAU};

use crate::{SstvError, encoder::AMPLITUDE};

/// Frequenza di fabbrica del tono (Hz): quella piu' usata dai ripetitori FM in Europa.
pub const DEFAULT_HZ: f32 = 1750.0;
/// Durata di fabbrica del tono (secondi).
pub const DEFAULT_SECONDS: f32 = 3.0;
/// Frequenze ammesse (Hz): dentro la banda audio di una radio in FM.
pub const MIN_HZ: f32 = 300.0;
pub const MAX_HZ: f32 = 3000.0;
/// Durate ammesse (secondi).
pub const MIN_SECONDS: f32 = 0.5;
pub const MAX_SECONDS: f32 = 10.0;
/// Salita e discesa del tono (secondi).
pub const RAMP_SECONDS: f64 = 0.015;
/// Silenzio fra il tono e l'immagine (secondi).
pub const GAP_SECONDS: f64 = 0.1;

/// Controlla frequenza e durata del tono: fuori dagli intervalli ammessi non si trasmette.
pub fn check(hz: f32, seconds: f32) -> Result<(), SstvError> {
    if !hz.is_finite() || !(MIN_HZ..=MAX_HZ).contains(&hz) {
        return Err(SstvError::BadImage(format!("tono di accesso fra {MIN_HZ:.0} e {MAX_HZ:.0} Hz")));
    }
    if !seconds.is_finite() || !(MIN_SECONDS..=MAX_SECONDS).contains(&seconds) {
        return Err(SstvError::BadImage(format!("durata del tono di accesso fra {MIN_SECONDS} e {MAX_SECONDS} secondi")));
    }
    Ok(())
}

/// Il tono di accesso a `rate` Hz: `seconds` secondi esatti di sinusoide a `hz`, con salita e discesa morbide, senza la pausa.
pub fn access_tone(hz: f32, seconds: f32, rate: u32) -> Result<Vec<f32>, SstvError> {
    check(hz, seconds)?;
    if rate < 8000 {
        return Err(SstvError::BadRate(rate));
    }
    let rate = f64::from(rate);
    let n = (f64::from(seconds) * rate).round() as usize;
    let ramp = ((RAMP_SECONDS * rate).round() as usize).clamp(1, n / 2);
    let step = TAU * f64::from(hz) / rate;
    let wave = (0..n)
        .map(|i| {
            // l'inviluppo vale 0 sul primo e sull'ultimo campione e 1 nel mezzo
            let edge = i.min(n - 1 - i);
            let env = if edge >= ramp { 1.0 } else { 0.5 - 0.5 * (PI * edge as f64 / ramp as f64).cos() };
            (AMPLITUDE * env * (step * i as f64).sin()) as f32
        })
        .collect();
    Ok(wave)
}

/// Il tono di accesso seguito dalla pausa di silenzio e poi da `image` (l'onda SSTV gia' pronta, che non si tocca).
pub fn with_access_tone(hz: f32, seconds: f32, rate: u32, image: &[f32]) -> Result<Vec<f32>, SstvError> {
    let mut wave = access_tone(hz, seconds, rate)?;
    let gap = (GAP_SECONDS * f64::from(rate)).round() as usize;
    wave.reserve(gap + image.len());
    wave.resize(wave.len() + gap, 0.0);
    wave.extend_from_slice(image);
    Ok(wave)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 12_000;

    /// Frequenza stimata dagli attraversamenti dello zero nella parte piena del tono.
    fn zero_crossing_hz(wave: &[f32], rate: u32) -> f64 {
        let crossings = wave.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        crossings as f64 * f64::from(rate) / wave.len() as f64
    }

    #[test]
    fn the_tone_lasts_exactly_the_chosen_seconds() {
        assert_eq!(access_tone(1750.0, 3.0, RATE).expect("tono").len(), 36_000);
        assert_eq!(access_tone(1750.0, 0.5, RATE).expect("tono").len(), 6_000);
        assert_eq!(access_tone(1000.0, 2.5, 48_000).expect("tono").len(), 120_000);
    }

    #[test]
    fn the_tone_has_the_chosen_frequency() {
        for hz in [300.0_f32, 1750.0, 2135.0, 3000.0] {
            let wave = access_tone(hz, 3.0, RATE).expect("tono");
            let middle = &wave[RATE as usize / 2..wave.len() - RATE as usize / 2];
            let measured = zero_crossing_hz(middle, RATE);
            assert!((measured - f64::from(hz)).abs() < 2.0, "{hz} Hz misurati {measured}");
        }
    }

    #[test]
    fn the_tone_has_the_level_of_the_picture_and_no_clicks() {
        let wave = access_tone(1750.0, 3.0, RATE).expect("tono");
        assert!(wave[0].abs() < 1e-6 && wave[wave.len() - 1].abs() < 1e-3, "il tono deve partire e finire a zero");
        let peak = wave.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
        assert!((f64::from(peak) - AMPLITUDE).abs() < 0.01, "picco {peak}");
        // ai bordi il salto fra due campioni resta piccolo come nella parte piena (nessun gradino)
        let ramp = (RAMP_SECONDS * f64::from(RATE)) as usize;
        let max_step = |s: &[f32]| s.windows(2).fold(0.0_f32, |m, w| m.max((w[1] - w[0]).abs()));
        let full = max_step(&wave[ramp..wave.len() - ramp]);
        assert!(max_step(&wave[..ramp + 1]) <= full + 1e-3);
        assert!(max_step(&wave[wave.len() - ramp - 1..]) <= full + 1e-3);
        // primi 2 ms molto piu' bassi del pieno: la salita c'e'
        let first = wave[..24].iter().fold(0.0_f32, |m, v| m.max(v.abs()));
        assert!(first < 0.1, "salita assente: {first}");
    }

    #[test]
    fn the_tone_comes_before_the_untouched_picture() {
        let image: Vec<f32> = (0..5000).map(|i| ((i as f32) * 0.37).sin() * 0.9).collect();
        let wave = with_access_tone(1750.0, 1.0, RATE, &image).expect("onda");
        let tone = 12_000;
        let gap = 1_200;
        assert_eq!(wave.len(), tone + gap + image.len());
        assert_eq!(&wave[..tone], access_tone(1750.0, 1.0, RATE).expect("tono").as_slice());
        assert!(wave[tone..tone + gap].iter().all(|&v| v == 0.0));
        assert_eq!(&wave[tone + gap..], image.as_slice());
    }

    #[test]
    fn frequency_and_length_out_of_range_are_refused() {
        for (hz, s) in [(299.0, 3.0), (3001.0, 3.0), (f32::NAN, 3.0), (1750.0, 0.4), (1750.0, 10.5), (1750.0, f32::INFINITY), (150.0, 3.0)] {
            assert!(check(hz, s).is_err(), "{hz} Hz {s} s");
            assert!(access_tone(hz, s, RATE).is_err(), "{hz} Hz {s} s");
        }
        assert!(check(MIN_HZ, MIN_SECONDS).is_ok() && check(MAX_HZ, MAX_SECONDS).is_ok());
        assert!(access_tone(1750.0, 3.0, 4000).is_err());
    }
}
