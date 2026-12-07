//! Catena di un file intero: immagine -> JPEG2000 -> Reed-Solomon (.rs2) -> MOT e pacchetti ->
//! audio -> canale (rumore, eco, sintonia, deriva del campionamento che cambia nel tempo) ->
//! ricevitore a flusso a blocchi di misura casuale -> file e immagine. Segnali del crate.

use mode_dsstv::TxSettings;
use mode_dsstv::bsr;
use mode_dsstv::image::{decode, encode_jp2, psnr, test_pattern};
use mode_dsstv::params::{Interleaving, MscCoding, RobustnessMode, SpectrumOccupancy};
use mode_dsstv::rs::{RsType, encode_file};
use mode_dsstv::rx::{file_frames, receive, transmit_with_offset};
use mode_dsstv::stream::StreamReceiver;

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

/// Canale: eco, deriva del ricevitore da `ppm0` a `ppm1` lungo la trasmissione, rumore.
fn channel(tx: &[f32], echo: (f64, f32), ppm0: f64, ppm1: f64, snr_db: f64, seed: u64) -> Vec<f32> {
    let mut x: Vec<f32> = tx.iter().map(|v| v * 0.7).collect();
    let d = (echo.0 * 48_000.0).round() as usize;
    let orig = x.clone();
    for i in d..x.len() {
        x[i] += echo.1 * orig[i - d];
    }
    let mut audio = vec![0.0f32; 7_000];
    audio.extend(x);
    audio.extend(vec![0.0f32; 20_000]);
    // passo variabile: t avanza di 1/(1 + ppm(t))
    let len = audio.len() as f64;
    let mut out = Vec::with_capacity(audio.len());
    let mut t = 0.0f64;
    while t < len - 2.0 {
        let i = t as usize;
        let u = (t - i as f64) as f32;
        out.push(audio[i] * (1.0 - u) + audio[i + 1] * u);
        let ppm = ppm0 + (ppm1 - ppm0) * t / len;
        t += 1.0 / (1.0 + ppm * 1e-6);
    }
    let p_sig = tx.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / tx.len() as f64 * 0.49;
    let sigma = (p_sig / 10f64.powf(snr_db / 10.0) * 10.0).sqrt();
    let mut n = Noise(seed);
    for v in out.iter_mut() {
        *v += (sigma * n.gauss()) as f32;
    }
    out
}

fn settings() -> TxSettings {
    TxSettings {
        mode: RobustnessMode::B,
        occupancy: SpectrumOccupancy::So1,
        interleaving: Interleaving::Short,
        msc: MscCoding::Qam16,
        protection: 0,
        callsign: "IU3ABC".to_string(),
    }
}

fn feed(rx: &mut StreamReceiver, audio: &[f32], seed: u64) {
    let mut r = Noise(seed);
    let mut pos = 0usize;
    while pos < audio.len() {
        let n = ((r.uniform() * 9000.0) as usize + 1).min(audio.len() - pos);
        rx.push(&audio[pos..pos + n]);
        pos += n;
    }
}

#[test]
fn immagine_attraverso_il_ricevitore_a_flusso() {
    let s = settings();
    let img = test_pattern(64, 48);
    let jp2 = encode_jp2(&img, 10.0).expect("jp2");
    let sent = decode(&jp2).expect("jp2 leggibile");
    let tx_file = encode_file(&jp2, "jp2", RsType::Rs2);
    let frames = file_frames(&s, "IU3ABC.rs2", &tx_file, 6, 4, &[]).expect("trame");
    let tx = transmit_with_offset(&s, &frames, 23.0).expect("audio");
    // deriva che cambia di 300 ppm lungo la trasmissione, eco di 1 ms, 18 dB
    let audio = channel(&tx, (0.001, 0.4), -100.0, 200.0, 18.0, 5);
    eprintln!(
        "jp2 {} byte, rs2 {} byte, {} trame, {:.1} s",
        jp2.len(),
        tx_file.len(),
        frames.len(),
        audio.len() as f64 / 48_000.0
    );

    let mut rx = StreamReceiver::new();
    feed(&mut rx, &audio, 11);
    let st = rx.status().clone();
    eprintln!("{st:?}");
    let files = rx.take_files();
    assert_eq!(files.len(), 1, "stato {st:?}");
    assert_eq!(files[0].name, "IU3ABC.jp2");
    assert_eq!(files[0].data, jp2, "file diverso");
    assert_eq!(st.callsign.as_deref(), Some("IU3ABC"));
    assert!(
        (st.freq_offset_hz - 23.0).abs() < 2.0,
        "frequenza {}",
        st.freq_offset_hz
    );
    let got = rx.image().expect("immagine");
    assert_eq!(got, sent);
    assert!(psnr(&img, &got).unwrap_or(0.0) > 25.0);

    // il ricevitore a blocco unico, con la deriva che cambia, perde trame
    if let Some(b) = receive(&audio) {
        eprintln!(
            "ricevitore a blocco: {} trame su {}",
            b.frames.len(),
            frames.len()
        );
    }
}

#[test]
fn trame_perse_reed_solomon_e_bsr() {
    let s = settings();
    let img = test_pattern(48, 32);
    let jp2 = encode_jp2(&img, 8.0).expect("jp2");
    let tx_file = encode_file(&jp2, "jp2", RsType::Rs2);
    let name = "IU3ABC.rs2";
    let mut frames = file_frames(&s, name, &tx_file, 3, 3, &[]).expect("trame");
    let n = frames.len();
    // prima prova: si perdono poche trame del corpo, il Reed-Solomon le ricostruisce
    let mut few = frames.clone();
    for k in [8usize, 15] {
        few[k].iter_mut().for_each(|b| *b ^= 1);
    }
    let tx = transmit_with_offset(&s, &few, -40.0).expect("audio");
    let audio = channel(&tx, (0.0005, 0.3), 50.0, 50.0, 20.0, 9);
    let mut rx = StreamReceiver::new();
    feed(&mut rx, &audio, 3);
    let files = rx.take_files();
    assert_eq!(files.len(), 1, "{:?}", rx.status());
    assert_eq!(files[0].data, jp2);

    // seconda prova: troppe trame perse, BSR e ripetizione dei soli segmenti mancanti
    for k in (6..n - 6).filter(|k| k % 3 != 0) {
        frames[k].iter_mut().for_each(|b| *b ^= 1);
    }
    let tx = transmit_with_offset(&s, &frames, 0.0).expect("audio");
    let audio = channel(&tx, (0.0, 0.0), 0.0, 0.0, 25.0, 4);
    let mut rx = StreamReceiver::new();
    feed(&mut rx, &audio, 8);
    assert!(rx.take_files().is_empty(), "non doveva bastare");
    let st = rx.status().clone();
    let obj = st.object.clone().expect("oggetto");
    assert!(!obj.missing.is_empty());
    let o = rx.mot().object(obj.transport_id).expect("oggetto");
    let req = bsr::parse(&o.bsr(true).expect("bsr")).expect("bsr leggibile");
    assert_eq!(req.segments, obj.missing);
    let fix = file_frames(&s, name, &tx_file, 2, 2, &req.segments).expect("ripetizione");
    let tx = transmit_with_offset(&s, &fix, 0.0).expect("audio");
    let audio = channel(&tx, (0.0, 0.0), 0.0, 0.0, 25.0, 6);
    feed(&mut rx, &audio, 2);
    let files = rx.take_files();
    assert_eq!(files.len(), 1, "{:?}", rx.status());
    assert_eq!(files[0].data, jp2);
}

/// File ricostruito dalle trame del ricevitore a blocco unico, se ci riesce.
fn batch_file(audio: &[f32]) -> Option<Vec<u8>> {
    use mode_dsstv::mot::MotDecoder;
    use mode_dsstv::packet::{PacketDecoder, bits_to_bytes};
    let r = receive(audio)?;
    let mut pd = PacketDecoder::new();
    let mut md = MotDecoder::new();
    let mut tid = None;
    for f in &r.frames {
        if let Some(g) = pd.push(&bits_to_bytes(f)) {
            tid = md.push_group(&g).or(tid);
        }
    }
    md.object(tid?)?.file().map(|(_, d)| d)
}

#[test]
fn trasmissione_lunga_con_deriva_che_cambia() {
    let s = settings();
    let img = test_pattern(160, 120);
    let jp2 = encode_jp2(&img, 6.0).expect("jp2");
    let tx_file = encode_file(&jp2, "jp2", RsType::Rs1);
    let frames = file_frames(&s, "IU3ABC_lunga.rs1", &tx_file, 24, 10, &[]).expect("trame");
    let tx = transmit_with_offset(&s, &frames, 61.0).expect("audio");
    let audio = channel(&tx, (0.0012, 0.35), -700.0, 700.0, 16.0, 21);
    eprintln!(
        "jp2 {} byte, {} trame, {:.1} s",
        jp2.len(),
        frames.len(),
        audio.len() as f64 / 48_000.0
    );
    let mut rx = StreamReceiver::new();
    feed(&mut rx, &audio, 17);
    let st = rx.status().clone();
    eprintln!("{st:?}");
    let files = rx.take_files();
    assert_eq!(files.len(), 1, "stato {st:?}");
    assert_eq!(files[0].data, jp2);
    assert!(st.clock_ppm > 500.0, "deriva inseguita {}", st.clock_ppm);
    let batch_ok = batch_file(&audio).as_deref() == Some(&jp2[..]);
    eprintln!(
        "ricevitore a blocco: file {}",
        if batch_ok { "si'" } else { "no" }
    );
    let _ = batch_ok;
}

#[test]
fn due_trasmissioni_con_pausa_e_sintonia_diversa() {
    // il ricevitore a flusso perde il segnale, torna a cercare e riaggancia la seconda
    // trasmissione su un'altra frequenza; quello a blocco unico ne prende al massimo una
    let s = settings();
    let a = encode_file(
        &encode_jp2(&test_pattern(48, 32), 8.0).expect("jp2"),
        "jp2",
        RsType::Rs2,
    );
    let b = encode_file(
        &encode_jp2(&test_pattern(40, 40), 8.0).expect("jp2"),
        "jp2",
        RsType::Rs2,
    );
    let fa = file_frames(&s, "IU3ABC_a.rs2", &a, 4, 3, &[]).expect("trame");
    let fb = file_frames(&s, "IU3ABC_b.rs2", &b, 4, 3, &[]).expect("trame");
    let mut tx = transmit_with_offset(&s, &fa, 35.0).expect("audio");
    tx.extend(vec![0.0f32; 48_000 * 5]);
    tx.extend(transmit_with_offset(&s, &fb, -70.0).expect("audio"));
    let audio = channel(&tx, (0.0008, 0.3), 80.0, 80.0, 20.0, 31);
    let mut rx = StreamReceiver::new();
    feed(&mut rx, &audio, 5);
    let names: Vec<String> = rx.take_files().into_iter().map(|f| f.name).collect();
    assert_eq!(
        names,
        vec!["IU3ABC_a.jp2", "IU3ABC_b.jp2"],
        "{:?}",
        rx.status()
    );
    assert!(rx.status().acquisitions >= 2);
    assert!((rx.status().freq_offset_hz + 70.0).abs() < 2.0);
}
