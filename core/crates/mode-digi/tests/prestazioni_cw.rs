//! Costo dei ricevitori CW e di BIGScan per i requisiti del PC (vedi `docs/prestazioni-cw.md`): secondi di CPU per secondo di audio a
//! 12 kHz, un thread, blocchi di 100 ms come nel servizio. Stampa il fattore di tempo reale e la quota di un core.
//! `cargo test -p mode-digi --release --test prestazioni_cw -- --ignored --nocapture --test-threads=1`

mod common;

use std::time::Instant;

use common::{Rng, aggiungi_rumore, sigma_per_snr, testo};
use mode_digi::cw_hybrid::CwHybrid;
use mode_digi::skim::psk::PskBandDecoder;
use mode_digi::skim::rtty::RttyBandDecoder;
use mode_digi::skim::{BandDecoder, CwBandDecoder, Sensitivity};
use mode_digi::{CwDemodulator, PskMode, RATE, RttyParams, cw, psk, rtty};

const AMP: f32 = 0.3;
/// Secondi di audio per prova.
const DUR_S: usize = 60;
/// Blocco come nel servizio (100 ms).
const BLOCK: usize = 1_200;

/// Una banda di `n` segnali fra 400 e 3600 Hz (o uno solo a 700 Hz), rumore a -3 dB in 500 Hz sul singolo segnale.
fn banda(n: usize, mut wave_at: impl FnMut(usize, f32) -> Vec<f32>) -> Vec<f32> {
    let len = DUR_S * RATE as usize;
    let mut band = vec![0.0_f32; len];
    for i in 0..n {
        let hz = if n == 1 { 700.0 } else { 400.0 + 3_200.0 * i as f32 / n as f32 };
        let w = wave_at(i, hz);
        for (k, s) in band.iter_mut().enumerate() {
            *s += w[k % w.len().max(1)];
        }
    }
    let mut rng = Rng(77 + n as u64);
    aggiungi_rumore(&mut band, sigma_per_snr(f64::from(AMP), 3.0), &mut rng);
    band
}

fn cw_banda(n: usize) -> Vec<f32> {
    let mut rng = Rng(5);
    banda(n, |i, hz| cw::modulate(format!("CQ CQ DE IU{}ABC K {}", i % 10, testo(&mut rng, 60).to_uppercase()).as_bytes(), hz, 18.0 + (i % 6) as f32 * 3.0, AMP))
}

fn riporta(nome: &str, audio: &[f32], mut rx: impl FnMut(&[f32])) {
    let t0 = Instant::now();
    for b in audio.chunks(BLOCK) {
        rx(b);
    }
    let cpu = t0.elapsed().as_secs_f64();
    let secs = audio.len() as f64 / f64::from(RATE);
    println!("{nome:<44} fattore {:.4} s/s  ({:5.1}% di un core)", cpu / secs, 100.0 * cpu / secs);
}

#[test]
#[ignore]
fn costo_cw_e_bigscan() {
    let uno = cw_banda(1);
    for bw in [150.0_f32, 1000.0] {
        let mut d = CwDemodulator::new(700.0, 22.0);
        d.set_bandwidth(bw);
        riporta(&format!("CW canale, preciso, filtro {bw} Hz"), &uno, |b| {
            d.process(b);
        });
        let mut d = CwDemodulator::new(700.0, 22.0);
        d.set_bandwidth(bw);
        let mut h = CwHybrid::new(d, 22.0);
        riporta(&format!("CW canale, veloce (CwHybrid), filtro {bw} Hz"), &uno, |b| {
            h.process(b);
        });
    }
    // panoramica: tre stazioni dentro il filtro largo
    let tre = {
        let mut rng = Rng(9);
        let len = DUR_S * RATE as usize;
        let mut a = vec![0.0_f32; len];
        for (i, hz) in [550.0_f32, 700.0, 900.0].into_iter().enumerate() {
            let w = cw::modulate(testo(&mut rng, 300).to_uppercase().as_bytes(), hz, 20.0 + 4.0 * i as f32, AMP);
            for (k, s) in a.iter_mut().enumerate() {
                *s += w[k % w.len()];
            }
        }
        aggiungi_rumore(&mut a, sigma_per_snr(f64::from(AMP), 3.0), &mut rng);
        a
    };
    let mut d = CwDemodulator::new(700.0, 22.0);
    d.set_bandwidth(1000.0);
    let mut h = CwHybrid::new(d, 22.0);
    riporta("CW veloce, filtro 1000 Hz, 3 stazioni dentro", &tre, |b| {
        h.process(b);
    });

    for n in [1_usize, 10, 30] {
        let audio = cw_banda(n);
        for (max, sens) in [(40, Sensitivity::Medium), (16, Sensitivity::Medium), (40, Sensitivity::Low)] {
            let mut sk = CwBandDecoder::new(150.0, 4_000.0, max);
            sk.set_sensitivity(sens);
            riporta(&format!("BIGScan CW, {n} segnali, max {max} canali, {sens:?}"), &audio, |b| sk.process(b));
        }
    }
    for n in [1_usize, 10, 30] {
        let mut rng = Rng(11);
        let audio = banda(n, |_, hz| psk::modulate(testo(&mut rng, 120).as_bytes(), hz, PskMode::Psk31, AMP));
        for max in [40, 16] {
            let mut sk = PskBandDecoder::new(PskMode::Psk31, 150.0, 4_000.0, max);
            riporta(&format!("BIGScan PSK31, {n} segnali, max {max} canali"), &audio, |b| sk.process(b));
        }
    }
    for n in [1_usize, 8] {
        let mut rng = Rng(13);
        let audio = banda(n, |_, hz| rtty::modulate(testo(&mut rng, 120).to_uppercase().as_bytes(), RttyParams { centre_hz: hz, ..RttyParams::default() }, AMP));
        for max in [40, 16] {
            let mut sk = RttyBandDecoder::new(170.0, 45.45, false, max);
            riporta(&format!("BIGScan RTTY, {n} segnali, max {max} canali"), &audio, |b| sk.process(b));
        }
    }
}
