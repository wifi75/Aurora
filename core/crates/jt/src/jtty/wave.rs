//! Onda 4-GFSK di JTTY (`gen_jttywave` di WSJT-X 3.3.0, GPL 3): 31,25 baud a 12 kHz (384 campioni per simbolo), BT = 2,0, toni distanti
//! 31,25 Hz, fase continua da una trama all'altra, rampa di `nsps/8` campioni solo all'inizio e alla fine dell'intera trasmissione.

use std::f64::consts::PI;

/// Campioni al secondo.
pub const SAMPLE_RATE: f64 = 12_000.0;
/// Campioni per simbolo.
pub const NSPS: usize = 384;
/// Prodotto banda-tempo del filtro gaussiano.
pub const BT: f32 = 2.0;
/// Baud e distanza tra i toni (Hz).
pub const BAUD: f32 = 31.25;
/// Campioni di una trama da 59 simboli.
pub const FRAME_SAMPLES: usize = super::fec::FRAME_SYMBOLS * NSPS;

fn pulse_table() -> Vec<f64> {
    (0..3 * NSPS)
        .map(|i0| {
            let tt = ((i0 + 1) as f64 - 1.5 * NSPS as f64) / NSPS as f64;
            f64::from(ft8::modem::gfsk_pulse(BT, tt as f32))
        })
        .collect()
}

/// L'onda reale (ampiezza 1) dei simboli `tones` (0..3), con il tono 0 alla frequenza `f0_hz`.
pub fn gfsk_wave(tones: &[u8], f0_hz: f32) -> Vec<f32> {
    let nsym = tones.len();
    if nsym == 0 {
        return Vec::new();
    }
    let pulse = pulse_table();
    let dphi_peak = 2.0 * PI / NSPS as f64;
    let mut dphi = vec![0.0f64; (nsym + 2) * NSPS];
    for (j, &tone) in tones.iter().enumerate() {
        let amp = dphi_peak * f64::from(tone);
        for (d, p) in dphi[j * NSPS..j * NSPS + 3 * NSPS].iter_mut().zip(&pulse) {
            *d += amp * p;
        }
    }
    // Simboli fittizi ai bordi, con il tono del primo e dell'ultimo (come in FT8).
    let amp_first = dphi_peak * f64::from(tones[0]);
    for (d, p) in dphi[..2 * NSPS].iter_mut().zip(&pulse[NSPS..3 * NSPS]) {
        *d += amp_first * p;
    }
    let amp_last = dphi_peak * f64::from(tones[nsym - 1]);
    for (d, p) in dphi[nsym * NSPS..(nsym + 2) * NSPS].iter_mut().zip(&pulse[..2 * NSPS]) {
        *d += amp_last * p;
    }
    let shift = 2.0 * PI * f64::from(f0_hz) / SAMPLE_RATE;
    let n = nsym * NSPS;
    let mut phi = 0.0f64;
    let mut wave = Vec::with_capacity(n);
    for &d in &dphi[NSPS..NSPS + n] {
        wave.push(phi.sin() as f32);
        phi = (phi + d + shift) % (2.0 * PI);
    }
    let nramp = NSPS / 8;
    if n >= 2 * nramp {
        for i in 0..nramp {
            let arg = 2.0 * PI * i as f64 / (2.0 * nramp as f64);
            wave[i] *= ((1.0 - arg.cos()) / 2.0) as f32;
            wave[n - nramp + i] *= ((1.0 + arg.cos()) / 2.0) as f32;
        }
    }
    wave
}

/// L'onda di una sequenza di trame da 34 bit.
pub fn frames_wave(frames: &[u64], f0_hz: f32) -> Vec<f32> {
    gfsk_wave(&super::fec::tones_of_frames(frames), f0_hz)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lunghezza_e_rampe() {
        let w = frames_wave(&[0x026F78D41, 0x20007B009], 1500.0);
        assert_eq!(w.len(), 2 * FRAME_SAMPLES);
        assert!(w[0].abs() < 1e-3);
        let peak = w.iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.99 && peak <= 1.0001, "{peak}");
        assert!(w[w.len() - 1].abs() < 0.05);
        assert!((FRAME_SAMPLES as f32 / 12_000.0 - 1.888).abs() < 1e-3);
    }
}
