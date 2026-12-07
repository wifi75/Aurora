//! Anello chiuso del FAC attraverso l'audio: trasmettitore di prova -> rumore -> ricevitore a
//! tempo noto. Nessuna radio, nessun file: il segnale e' prodotto dal crate stesso.

use mode_dsstv::fac::{FacInfo, callsign_from};
use mode_dsstv::params::{Interleaving, MscCoding, RobustnessMode, SpectrumOccupancy};
use mode_dsstv::{TxSettings, decode_fac_known_timing, synth_superframes};

/// Rumore gaussiano riproducibile (xorshift + Box-Muller).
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

fn settings(mode: RobustnessMode, occupancy: SpectrumOccupancy) -> TxSettings {
    TxSettings {
        mode,
        occupancy,
        interleaving: Interleaving::Long,
        msc: MscCoding::Qam16,
        protection: 0,
        callsign: "IU3ABC".to_string(),
    }
}

/// Segnale di due supertrame preceduto da silenzio, con guadagno e rumore. `snr_db` e' riferito
/// alla potenza del segnale nella sua banda (~2,4 kHz), cioe' il rumore ha densita' tale che in
/// 2,4 kHz valga segnale/SNR.
fn signal(s: &TxSettings, snr_db: Option<f64>, seed: u64) -> (Vec<f32>, usize) {
    let pre = 4 * 517;
    let tx = synth_superframes(s, 2, &[]).expect("sintesi");
    let mut audio = vec![0.0f32; pre];
    audio.extend(tx.iter().map(|x| x * 0.7));
    audio.extend(vec![0.0f32; 4 * 400]);
    if let Some(snr) = snr_db {
        let p_sig = tx
            .iter()
            .map(|x| f64::from(*x) * f64::from(*x))
            .sum::<f64>()
            / tx.len() as f64
            * 0.49;
        // rumore bianco a 48 kHz: in 2,4 kHz cade 2400/24000 della sua potenza
        let p_noise_total = p_sig / 10f64.powf(snr / 10.0) * (24_000.0 / 2_400.0);
        let sigma = p_noise_total.sqrt();
        let mut n = Noise(seed);
        for x in audio.iter_mut() {
            *x += (sigma * n.gauss()) as f32;
        }
    }
    (audio, pre)
}

fn check_all_frames(s: &TxSettings, facs: &[Option<FacInfo>]) -> usize {
    let mut ok = 0;
    for (i, f) in facs.iter().enumerate() {
        if let Some(f) = f {
            assert_eq!(usize::from(f.frame_id), i % 3, "{:?} trama {i}", s.mode);
            assert_eq!(f.occupancy, s.occupancy);
            assert_eq!(f.msc, s.msc);
            ok += 1;
        }
    }
    ok
}

#[test]
fn fac_senza_rumore_in_tutti_i_modi() {
    for mode in RobustnessMode::ALL {
        for occ in SpectrumOccupancy::ALL {
            let s = settings(mode, occ);
            let (audio, pre) = signal(&s, None, 1);
            let facs = decode_fac_known_timing(&audio, pre, mode, occ);
            assert_eq!(facs.len(), 6, "{mode:?} {occ:?}");
            assert_eq!(check_all_frames(&s, &facs), 6, "{mode:?} {occ:?}");
            let first: [Option<FacInfo>; 3] = [facs[0].clone(), facs[1].clone(), facs[2].clone()];
            assert_eq!(callsign_from(&first).as_deref(), Some("IU3ABC"));
        }
    }
}

#[test]
fn fac_con_rumore_a_6_db() {
    // 4-QAM con codice 3/5: a 6 dB di SNR nella banda il FAC deve passare sempre
    for mode in RobustnessMode::ALL {
        let s = settings(mode, SpectrumOccupancy::So1);
        for seed in 1..4u64 {
            let (audio, pre) = signal(&s, Some(6.0), seed * 7919);
            let facs = decode_fac_known_timing(&audio, pre, mode, SpectrumOccupancy::So1);
            assert_eq!(check_all_frames(&s, &facs), 6, "{mode:?} seme {seed}");
        }
    }
}

#[test]
fn fac_scartato_se_rumore_eccessivo() {
    // a -10 dB il CRC deve scartare quasi tutto e non dare mai valori sbagliati
    let s = settings(RobustnessMode::B, SpectrumOccupancy::So1);
    let (audio, pre) = signal(&s, Some(-10.0), 99);
    let facs = decode_fac_known_timing(&audio, pre, RobustnessMode::B, SpectrumOccupancy::So1);
    let ok = check_all_frames(&s, &facs);
    assert!(ok <= 1, "decodificati {ok} FAC a -10 dB");
}
