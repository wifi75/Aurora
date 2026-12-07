//! Catena completa attraverso l'audio con sincronismo vero: trasmettitore -> canale simulato
//! (silenzio e rumore davanti, errore di sintonia, eco, deriva del campionamento, rumore) ->
//! ricevitore che trova da solo modo, banda, tempo e frequenza. Segnali prodotti dal crate.

use mode_dsstv::TxSettings;
use mode_dsstv::params::{Interleaving, MscCoding, RobustnessMode, SpectrumOccupancy};
use mode_dsstv::rx::{msc_params, receive, transmit_with_offset};

struct Noise(u64);
impl Noise {
    fn uniform(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }
    fn gauss(&mut self) -> f64 {
        let (u1, u2) = (self.uniform(), self.uniform());
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    }
}

struct Channel {
    offset_hz: f64,
    snr_db: f64,
    /// Eco: ritardo in secondi e ampiezza.
    echo: Option<(f64, f32)>,
    /// Deriva del campionamento del ricevitore, parti per milione.
    clock_ppm: f64,
    /// Campioni tolti dall'inizio della trasmissione (ricezione presa a meta').
    skip: usize,
}

const PRE: usize = 4 * 517 + 3;

fn payload(n_frames: usize, bits: usize, seed: u64) -> Vec<Vec<u8>> {
    let mut r = Noise(seed);
    (0..n_frames)
        .map(|_| (0..bits).map(|_| u8::from(r.uniform() < 0.5)).collect())
        .collect()
}

fn channel(tx: &[f32], ch: &Channel, seed: u64) -> Vec<f32> {
    let mut x: Vec<f32> = tx.iter().skip(ch.skip).map(|v| v * 0.7).collect();
    if let Some((delay, amp)) = ch.echo {
        let d = (delay * 48_000.0).round() as usize;
        let orig = x.clone();
        for i in d..x.len() {
            x[i] += amp * orig[i - d];
        }
    }
    let mut audio = vec![0.0f32; PRE];
    audio.extend(x);
    audio.extend(vec![0.0f32; 4 * 911]);
    if ch.clock_ppm != 0.0 {
        // il ricevitore campiona piu' in fretta: piu' campioni per lo stesso segnale
        let r = 1.0 / (1.0 + ch.clock_ppm * 1e-6);
        let n = ((audio.len() - 2) as f64 / r) as usize;
        audio = (0..n)
            .map(|m| {
                let t = m as f64 * r;
                let i = t as usize;
                let u = (t - i as f64) as f32;
                // interpolazione lineare a 48 kHz (segnale sotto 3 kHz: errore trascurabile)
                audio[i] * (1.0 - u) + audio[i + 1] * u
            })
            .collect();
    }
    let p_sig = tx.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / tx.len() as f64 * 0.49;
    let sigma = (p_sig / 10f64.powf(ch.snr_db / 10.0) * 10.0).sqrt();
    let mut n = Noise(seed);
    for v in audio.iter_mut() {
        *v += (sigma * n.gauss()) as f32;
    }
    audio
}

fn run(s: &TxSettings, ch: &Channel, n_frames: usize) {
    let p = msc_params(s).expect("parametri");
    let data = payload(n_frames, p.input_bits(), 0x5eed);
    let tx = transmit_with_offset(s, &data, ch.offset_hz).expect("trasmissione");
    let audio = channel(&tx, ch, 77);
    let rx = receive(&audio).expect("ricezione");
    let what = format!(
        "{:?} {:?} {:?} {:?}",
        s.mode, s.occupancy, s.msc, s.interleaving
    );
    assert_eq!(rx.mode, s.mode, "{what}");
    assert_eq!(rx.occupancy, s.occupancy, "{what}");
    assert_eq!(rx.fac.msc, s.msc, "{what}");
    assert_eq!(rx.callsign.as_deref(), Some("IU3ABC"), "{what}");
    assert!(
        (rx.freq_offset_hz - ch.offset_hz).abs() < 1.0,
        "{what}: frequenza {}",
        rx.freq_offset_hz
    );
    assert!(
        (rx.clock_ppm - ch.clock_ppm).abs() < 40.0,
        "{what}: orologio {}",
        rx.clock_ppm
    );
    let sf_len = 3.0 * 19_200.0 * (1.0 + ch.clock_ppm * 1e-6);
    let k = ((rx.first_superframe_48k + ch.skip as f64 - PRE as f64) / sf_len).round() as usize;
    let mut checked = 0usize;
    for (i, got) in rx.frames.iter().enumerate() {
        if let Some(want) = data.get(3 * k + i) {
            let errors = got.iter().zip(want.iter()).filter(|(a, b)| a != b).count();
            assert_eq!(errors, 0, "{what}: trama {} con {errors} errori", 3 * k + i);
            checked += 1;
        }
    }
    eprintln!(
        "{what}: k={k} trame={} verificate={checked} f={:.2} ppm={:.1}",
        rx.frames.len(),
        rx.freq_offset_hz,
        rx.clock_ppm
    );
    assert!(
        checked + 3 * k + 3 >= n_frames,
        "{what}: solo {checked} trame su {n_frames}"
    );
}

fn settings(
    mode: RobustnessMode,
    occupancy: SpectrumOccupancy,
    msc: MscCoding,
    protection: u8,
    interleaving: Interleaving,
) -> TxSettings {
    TxSettings {
        mode,
        occupancy,
        interleaving,
        msc,
        protection,
        callsign: "IU3ABC".to_string(),
    }
}

#[test]
fn modo_b_16qam_interleaver_lungo_con_errore_di_sintonia() {
    let s = settings(
        RobustnessMode::B,
        SpectrumOccupancy::So1,
        MscCoding::Qam16,
        0,
        Interleaving::Long,
    );
    let ch = Channel {
        offset_hz: 37.3,
        snr_db: 22.0,
        echo: None,
        clock_ppm: 0.0,
        skip: 0,
    };
    run(&s, &ch, 9);
}

#[test]
fn modo_a_4qam_banda_stretta_con_eco_e_sintonia_negativa() {
    let s = settings(
        RobustnessMode::A,
        SpectrumOccupancy::So0,
        MscCoding::Qam4,
        0,
        Interleaving::Short,
    );
    let ch = Channel {
        offset_hz: -61.0,
        snr_db: 15.0,
        echo: Some((0.0005, 0.5)),
        clock_ppm: 0.0,
        skip: 0,
    };
    run(&s, &ch, 6);
}

#[test]
fn modo_e_64qam_con_deriva_del_campionamento() {
    let s = settings(
        RobustnessMode::E,
        SpectrumOccupancy::So1,
        MscCoding::Qam64,
        1,
        Interleaving::Short,
    );
    let ch = Channel {
        offset_hz: 12.0,
        snr_db: 30.0,
        echo: None,
        clock_ppm: 300.0,
        skip: 0,
    };
    run(&s, &ch, 9);
}

#[test]
fn modo_b_eco_lungo_deriva_e_sintonia() {
    let s = settings(
        RobustnessMode::B,
        SpectrumOccupancy::So0,
        MscCoding::Qam16,
        1,
        Interleaving::Long,
    );
    let ch = Channel {
        offset_hz: -95.0,
        snr_db: 24.0,
        echo: Some((0.0015, 0.4)),
        clock_ppm: -150.0,
        skip: 0,
    };
    run(&s, &ch, 6);
}

#[test]
fn ricezione_presa_a_meta_di_una_supertrama() {
    let s = settings(
        RobustnessMode::B,
        SpectrumOccupancy::So1,
        MscCoding::Qam4,
        0,
        Interleaving::Short,
    );
    let ch = Channel {
        offset_hz: 5.0,
        snr_db: 18.0,
        echo: None,
        clock_ppm: 0.0,
        skip: 31_111,
    };
    run(&s, &ch, 12);
}

#[test]
fn solo_rumore_nessuna_ricezione() {
    let mut n = Noise(3);
    let audio: Vec<f32> = (0..48_000 * 3).map(|_| (0.1 * n.gauss()) as f32).collect();
    assert!(receive(&audio).is_none());
}
