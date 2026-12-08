//! Trasmissione vera: immagine -> piano (JPEG2000, Reed-Solomon, MOT) -> generatore a blocchi
//! (limitazione della cresta, passa-banda) -> canale (eco, rumore, sintonia) -> ricevitore a
//! flusso -> file identico. Poi spettro e cresta del segnale, BSR e nuovo invio.

use mode_dsstv::image::{decode, test_pattern};
use mode_dsstv::params::{Interleaving, MscCoding, RobustnessMode, SpectrumOccupancy};
use mode_dsstv::rs::RsType;
use mode_dsstv::rx::receive;
use mode_dsstv::stream::StreamReceiver;
use mode_dsstv::tx::{ImageLimits, TxConfig, TxPlan, bandpass_edges_hz};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex32;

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

/// Tutto l'audio del piano, letto a blocchi di misura variabile come una scheda audio.
fn play(plan: &TxPlan) -> Vec<f32> {
    let mut tx = plan.start().expect("avvio");
    let mut out = Vec::new();
    let mut buf = vec![0f32; 4096];
    let mut r = Noise(99);
    loop {
        let n = (r.uniform() * 4000.0) as usize + 1;
        let w = tx.fill(&mut buf[..n]);
        out.extend_from_slice(&buf[..w]);
        if w < n {
            break;
        }
    }
    assert_eq!(out.len(), plan.total_samples());
    assert_eq!(tx.clamped(), 0, "limite di sicurezza scattato");
    out
}

/// Spostamento di frequenza dell'audio reale (segnale analitico via FFT).
fn shift(x: &[f32], hz: f64) -> Vec<f32> {
    let n = x.len();
    let mut planner = FftPlanner::<f32>::new();
    let mut b: Vec<Complex32> = x.iter().map(|&v| Complex32::new(v, 0.0)).collect();
    planner.plan_fft_forward(n).process(&mut b);
    for (k, v) in b.iter_mut().enumerate() {
        if k == 0 || k > n / 2 {
            *v = Complex32::new(0.0, 0.0);
        } else {
            *v *= 2.0 / n as f32;
        }
    }
    planner.plan_fft_inverse(n).process(&mut b);
    let w = 2.0 * std::f64::consts::PI * hz / 48_000.0;
    b.iter()
        .enumerate()
        .map(|(i, z)| {
            let (s, c) = (w * i as f64).sin_cos();
            z.re * c as f32 - z.im * s as f32
        })
        .collect()
}

fn channel(tx: &[f32], echo: (f64, f32), offset_hz: f64, snr_db: f64, seed: u64) -> Vec<f32> {
    let mut x = shift(tx, offset_hz);
    let d = (echo.0 * 48_000.0).round() as usize;
    let orig = x.clone();
    for i in d..x.len() {
        x[i] += echo.1 * orig[i - d];
    }
    let mut audio = vec![0.0f32; 9_000];
    audio.extend(x);
    audio.extend(vec![0.0f32; 20_000]);
    let p_sig = tx.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / tx.len() as f64;
    // SNR riferito a 2,5 kHz di banda; il rumore bianco occupa 24 kHz
    let sigma = (p_sig / 10f64.powf(snr_db / 10.0) * 24_000.0 / 2_500.0).sqrt();
    let mut n = Noise(seed);
    for v in audio.iter_mut() {
        *v += (sigma * n.gauss()) as f32;
    }
    audio
}

fn feed(rx: &mut StreamReceiver, audio: &[f32]) {
    for c in audio.chunks(4_800) {
        rx.push(c);
    }
}

fn cfg(mode: RobustnessMode, occ: SpectrumOccupancy, msc: MscCoding) -> TxConfig {
    TxConfig {
        mode,
        occupancy: occ,
        interleaving: Interleaving::Short,
        msc,
        protection: 0,
        callsign: "IU3ABC".into(),
        rs: Some(RsType::Rs2),
        passes: 1,
        run_in: 3,
        run_out: 2,
        ..TxConfig::default()
    }
}

#[test]
fn catena_immagine_per_ogni_robustezza() {
    let img = test_pattern(120, 90);
    let limits = ImageLimits {
        max_seconds: 30.0,
        max_width: 64,
        max_height: 64,
        ..ImageLimits::default()
    };
    for (mode, occ, msc, echo, off, snr) in [
        (
            RobustnessMode::A,
            SpectrumOccupancy::So0,
            MscCoding::Qam4,
            (0.0007, 0.3f32),
            -37.0,
            12.0,
        ),
        (
            RobustnessMode::B,
            SpectrumOccupancy::So1,
            MscCoding::Qam16,
            (0.0015, 0.4),
            52.0,
            18.0,
        ),
        (
            RobustnessMode::E,
            SpectrumOccupancy::So1,
            MscCoding::Qam64,
            (0.002, 0.3),
            15.0,
            26.0,
        ),
    ] {
        let c = cfg(mode, occ, msc);
        let plan = TxPlan::from_image(&c, "IU3ABC", &img, &limits).expect("piano");
        let enc = plan.image().expect("immagine").clone();
        assert!(plan.seconds() <= limits.max_seconds);
        assert!(enc.width <= 64 && enc.height <= 64);
        let audio = channel(&play(&plan), echo, off, snr, 7);
        let mut rx = StreamReceiver::new();
        feed(&mut rx, &audio);
        let st = rx.status().clone();
        let files = rx.take_files();
        eprintln!(
            "{mode:?} {occ:?} {msc:?}: {}x{} jp2 {} byte, {:.1} s, {:?}",
            enc.width,
            enc.height,
            enc.jp2.len(),
            plan.seconds(),
            st.object
        );
        assert_eq!(files.len(), 1, "{mode:?}: stato {st:?}");
        assert_eq!(files[0].name, "IU3ABC.jp2");
        assert_eq!(files[0].data, enc.jp2, "{mode:?}: file diverso");
        assert_eq!(st.callsign.as_deref(), Some("IU3ABC"));
        assert!(
            (st.freq_offset_hz - off).abs() < 2.0,
            "{mode:?} {}",
            st.freq_offset_hz
        );
        assert!(decode(&files[0].data).is_some());
    }
}

/// Spettro medio (periodogrammi con finestra di Hann), potenza per riga a 48 kHz.
fn spectrum(x: &[f32], n: usize) -> Vec<f64> {
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);
    let mut acc = vec![0f64; n / 2];
    let win: Vec<f32> = (0..n)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos())
        .collect();
    for blk in x.chunks_exact(n).step_by(1) {
        let mut b: Vec<Complex32> = blk
            .iter()
            .zip(&win)
            .map(|(&v, &w)| Complex32::new(v * w, 0.0))
            .collect();
        fft.process(&mut b);
        for (a, v) in acc.iter_mut().zip(&b) {
            *a += f64::from(v.norm_sqr());
        }
    }
    acc
}

/// Potenza fuori banda (sotto `lo` e sopra `hi`) rispetto al totale, in dB.
fn out_of_band_db(x: &[f32], lo: f64, hi: f64) -> f64 {
    let n = 4096;
    let s = spectrum(x, n);
    let hz = 48_000.0 / n as f64;
    let total: f64 = s.iter().sum();
    let out: f64 = s
        .iter()
        .enumerate()
        .filter(|(k, _)| {
            let f = *k as f64 * hz;
            f < lo || f > hi
        })
        .map(|(_, v)| v)
        .sum();
    10.0 * (out / total).log10()
}

fn crest_db(x: &[f32]) -> f64 {
    let peak = x.iter().fold(0f32, |m, v| m.max(v.abs()));
    let rms = (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
    20.0 * (f64::from(peak) / rms).log10()
}

#[test]
fn spettro_cresta_e_livello() {
    let data: Vec<u8> = (0..4_000u32).map(|i| (i * 131 % 251) as u8).collect();
    let mut rms_seen = Vec::new();
    for (mode, occ, msc) in [
        (RobustnessMode::B, SpectrumOccupancy::So1, MscCoding::Qam64),
        (RobustnessMode::A, SpectrumOccupancy::So0, MscCoding::Qam16),
        (RobustnessMode::E, SpectrumOccupancy::So0, MscCoding::Qam4),
    ] {
        let base = cfg(mode, occ, msc);
        let (lo, hi) = bandpass_edges_hz(mode, occ);
        let plan = TxPlan::from_file(&base, "IU3ABC.bin", &data).expect("piano");
        let good = play(&plan);
        let bare_cfg = TxConfig {
            crest_db: Some(30.0),
            bandpass: false,
            ..base.clone()
        };
        let bare = play(&TxPlan::from_file(&bare_cfg, "IU3ABC.bin", &data).expect("piano"));
        let clip_only = TxConfig {
            bandpass: false,
            ..base.clone()
        };
        let clip = play(&TxPlan::from_file(&clip_only, "IU3ABC.bin", &data).expect("piano"));
        let (oob_good, oob_bare, oob_clip) = (
            out_of_band_db(&good, lo - 300.0, hi + 300.0),
            out_of_band_db(&bare, lo - 300.0, hi + 300.0),
            out_of_band_db(&clip, lo - 300.0, hi + 300.0),
        );
        let (cg, cb) = (crest_db(&good), crest_db(&bare));
        let peak = good.iter().fold(0f32, |m, v| m.max(v.abs()));
        let rms =
            (good.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / good.len() as f64).sqrt();
        eprintln!(
            "{mode:?} {occ:?} {msc:?}: fuori banda {oob_bare:.1} (nudo) {oob_clip:.1} (solo \
             cresta) -> {oob_good:.1} dB; cresta {cb:.1} -> {cg:.1} dB; picco {peak:.2} rms {rms:.3}"
        );
        assert!(oob_good < -45.0, "{mode:?} fuori banda {oob_good:.1}");
        assert!(oob_good < oob_bare - 5.0);
        assert!(cg < cb - 1.5, "{mode:?} cresta {cb:.1} -> {cg:.1}");
        assert!(
            cg < f64::from(base.crest_db()) + 2.0,
            "{mode:?} cresta {cg:.1}"
        );
        assert!(peak <= base.peak + 1e-6);
        rms_seen.push((rms, base.crest_db()));

        // il ricevitore legge tutte le trame senza rumore, anche col 64-QAM limitato
        let mut audio = vec![0f32; 5_000];
        audio.extend(&good);
        audio.extend(vec![0f32; 20_000]);
        let r = receive(&audio).expect("ricezione");
        let n = r.frames.len().min(plan.frames().len());
        assert!(n + 6 >= plan.frames().len(), "{mode:?}: {n} trame");
        assert_eq!(
            &r.frames[..n],
            &plan.frames()[..n],
            "{mode:?}: trame diverse"
        );
    }
    // livello: stesso valore efficace a parita' di cresta (modi e bande diversi)
    for w in rms_seen.windows(2) {
        let expect = 10f64.powf(f64::from(w[1].1 - w[0].1) / -20.0);
        let ratio = w[1].0 / w[0].0;
        assert!((ratio / expect - 1.0).abs() < 0.1, "livelli {rms_seen:?}");
    }
}

#[test]
fn segnale_interrotto_bsr_e_nuovo_invio() {
    let c = TxConfig {
        rs: None,
        ..cfg(RobustnessMode::B, SpectrumOccupancy::So1, MscCoding::Qam16)
    };
    let data: Vec<u8> = (0..3_000u32).map(|i| (i * 7 % 253) as u8).collect();
    let plan = TxPlan::from_file(&c, "IU3ABC.bin", &data).expect("piano");
    let mut audio = play(&plan);
    // tre secondi di silenzio a meta': trame perse
    let mid = audio.len() / 2;
    audio[mid..mid + 3 * 48_000]
        .iter_mut()
        .for_each(|v| *v = 0.0);
    let audio = channel(&audio, (0.001, 0.3), 20.0, 20.0, 3);
    let mut rx = StreamReceiver::new();
    feed(&mut rx, &audio);
    assert!(
        rx.take_files().is_empty(),
        "non doveva bastare: {:?}",
        rx.status()
    );
    let obj = rx.status().object.clone().expect("oggetto");
    assert!(!obj.missing.is_empty());
    let text = rx
        .mot()
        .object(obj.transport_id)
        .and_then(|o| o.bsr(true))
        .expect("bsr");
    let again = plan.repeat(&text).expect("ripetizione");
    assert!(again.seconds() < plan.seconds());
    let audio = channel(&play(&again), (0.001, 0.3), -10.0, 20.0, 4);
    feed(&mut rx, &audio);
    let files = rx.take_files();
    assert_eq!(files.len(), 1, "{:?}", rx.status());
    assert_eq!(files[0].data, data);

    // due passate: lo stesso buco si richiude senza BSR
    let two = TxPlan::from_file(
        &TxConfig {
            passes: 2,
            ..c.clone()
        },
        "IU3ABC.bin",
        &data,
    )
    .expect("piano");
    let mut audio = play(&two);
    let at = plan.total_samples() / 2;
    audio[at..at + 3 * 48_000].iter_mut().for_each(|v| *v = 0.0);
    let audio = channel(&audio, (0.001, 0.3), 20.0, 20.0, 5);
    let mut rx = StreamReceiver::new();
    feed(&mut rx, &audio);
    let files = rx.take_files();
    assert_eq!(files.len(), 1, "{:?}", rx.status());
    assert_eq!(files[0].data, data);
}

/// Le opzioni avanzate del trasmettitore (interleaver lungo, protezione normale, Reed-Solomon
/// RS1 e RS4, QAM 4 e 64) arrivano intere al ricevitore a flusso, che le legge dal FAC.
#[test]
fn opzioni_avanzate_dal_trasmettitore_al_ricevitore() {
    let data: Vec<u8> = (0..400u32).map(|i| (i * 7 % 251) as u8).collect();
    for (mode, msc, il, prot, rs) in [
        (
            RobustnessMode::B,
            MscCoding::Qam16,
            Interleaving::Long,
            1u8,
            Some(RsType::Rs1),
        ),
        (
            RobustnessMode::A,
            MscCoding::Qam4,
            Interleaving::Short,
            1,
            Some(RsType::Rs4),
        ),
        (
            RobustnessMode::E,
            MscCoding::Qam64,
            Interleaving::Long,
            0,
            None,
        ),
    ] {
        let c = TxConfig {
            interleaving: il,
            protection: prot,
            rs,
            ..cfg(mode, SpectrumOccupancy::So1, msc)
        };
        let plan = TxPlan::from_file(&c, "IU3ABC.bin", &data).expect("piano");
        let audio = channel(&play(&plan), (0.0, 0.0), 10.0, 30.0, 3);
        let mut rx = StreamReceiver::new();
        feed(&mut rx, &audio);
        let st = rx.status().clone();
        let files = rx.take_files();
        assert_eq!(
            files.len(),
            1,
            "{mode:?} {msc:?} {il:?} {prot} {rs:?}: stato {st:?}"
        );
        assert_eq!(files[0].data, data, "{mode:?}: file diverso");
        assert_eq!(
            (st.msc, st.interleaving, st.protection),
            (Some(msc), Some(il), Some(prot))
        );
    }
}
