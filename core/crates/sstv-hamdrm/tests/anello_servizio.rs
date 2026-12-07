//! Anello completo a livello di servizio, senza radio: il servizio SSTV trasmette un'immagine in digitale con l'adattatore, la
//! catena finta raccoglie l'onda a 12 kHz, l'onda (con rumore) torna all'ingresso del servizio come una scheda audio e
//! l'immagine ricevuta deve finire nella cronologia col modo `hamdrm`. Poi un pezzo perso: segmenti mancanti e BSR pronto.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mode_dsstv::tx::ImageLimits;
use mode_sstv::digital::{DIGITAL_MODE_ID, SstvFamily};
use mode_sstv::{RATE, SstvService, SstvSettings, SstvTxPort};
use sstv_hamdrm::{HamDrmBackend, HamDrmEncoder};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aurora-hamdrm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("cartella di prova");
    dir
}

/// La catena di trasmissione finta: tiene l'onda e non resta occupata.
#[derive(Default)]
struct Capture(Mutex<Vec<f32>>);

impl SstvTxPort for Capture {
    fn start(&self, wave: Vec<f32>) -> Result<(), String> {
        *self.0.lock().map_err(|e| e.to_string())? = wave;
        Ok(())
    }
    fn halt(&self) {}
    fn is_busy(&self) -> bool {
        false
    }
}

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

/// Silenzio prima e dopo, rumore bianco con SNR riferito a 2,5 kHz (il rumore a 12 kHz occupa 6 kHz).
fn channel(wave: &[f32], snr_db: f64, seed: u64) -> Vec<f32> {
    let mut audio = vec![0.0f32; 2 * RATE as usize];
    audio.extend_from_slice(wave);
    audio.extend(vec![0.0f32; 8 * RATE as usize]);
    let p = wave.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / wave.len().max(1) as f64;
    let sigma = (p / 10f64.powf(snr_db / 10.0) * 6_000.0 / 2_500.0).sqrt();
    let mut n = Noise(seed);
    for v in audio.iter_mut() {
        *v += (sigma * n.gauss()) as f32;
    }
    audio
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut data = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            data.extend_from_slice(&[(x * 255 / w) as u8, (y * 255 / h) as u8, ((x + y) % 64 * 4) as u8]);
        }
    }
    mode_sstv::image_io::encode_png(&mode_sstv::RgbImage { width: w, height: h, data }).expect("png")
}

fn open(data: &Path) -> (SstvService, Arc<Capture>) {
    let svc = SstvService::open(data);
    let s = SstvSettings { folder: data.join("immagini").display().to_string(), family: SstvFamily::Digital, save_tx: false, auto_save: true, ..svc.settings() };
    svc.apply_settings(s).expect("impostazioni");
    // trasmissione corta: immagine piccola, 25 s al massimo, run-in e run-out brevi
    let enc = HamDrmEncoder::with_limits(ImageLimits { max_seconds: 25.0, max_width: 64, max_height: 48, ..ImageLimits::default() }, Some((3, 2)));
    svc.set_digital_backend(Box::new(HamDrmBackend::with_encoder(enc)));
    let port = Arc::new(Capture::default());
    svc.set_tx_port(Arc::clone(&port) as Arc<dyn SstvTxPort>);
    (svc, port)
}

/// Trasmette e aspetta che il servizio torni libero (l'ingresso e' sordo durante la propria trasmissione).
fn transmit(svc: &SstvService, port: &Capture) -> Vec<f32> {
    let st = svc.transmit_digital(&png(160, 120), Some("IU3ABC".into()), Some("IU3ABC")).expect("trasmissione partita");
    assert_eq!(st.state, "sending");
    assert!(st.total_s > 3.0 && st.total_s <= 26.0, "durata {}", st.total_s);
    let started = Instant::now();
    while svc.snapshot().tx.state == "sending" && started.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let wave = port.0.lock().expect("onda").clone();
    assert!(!wave.is_empty());
    wave
}

/// L'audio entra a blocchi di un secondo: meno di 128 blocchi, la coda del servizio non ne perde nessuno.
fn feed(svc: &SstvService, audio: &[f32]) {
    assert!(audio.len() / (RATE as usize) < 120);
    for c in audio.chunks(RATE as usize) {
        svc.feed(RATE, c);
    }
}

#[test]
fn trasmissione_e_ricezione_attraverso_il_servizio_con_rumore() {
    let data = temp("anello");
    let (svc, port) = open(&data);
    let snap = svc.snapshot();
    assert!(snap.digital_rx_available && snap.digital_tx_available);
    let wave = transmit(&svc, &port);
    svc.start_rx();
    feed(&svc, &channel(&wave, 16.0, 7));
    let started = Instant::now();
    let found = loop {
        if let Some(e) = svc.images().into_iter().find(|e| e.direction == "rx" && e.mode == DIGITAL_MODE_ID) {
            break Some(e);
        }
        if started.elapsed() > Duration::from_secs(120) {
            break None;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let e = found.expect("immagine digitale ricevuta in cronologia");
    assert!(e.complete);
    assert_eq!(e.call.as_deref(), Some("IU3ABC"));
    assert!(e.width > 0 && e.width <= 64 && e.height <= 48, "{}x{}", e.width, e.height);
    let _ = std::fs::remove_dir_all(&data);
}

#[test]
fn un_pezzo_perso_da_segmenti_mancanti_e_bsr() {
    let data = temp("bsr");
    let (svc, port) = open(&data);
    let mut wave = transmit(&svc, &port);
    // tre secondi di silenzio a meta': troppe trame perse per il Reed-Solomon
    let mid = wave.len() / 2;
    for v in &mut wave[mid..mid + 3 * RATE as usize] {
        *v = 0.0;
    }
    svc.start_rx();
    feed(&svc, &channel(&wave, 22.0, 11));
    let started = Instant::now();
    let d = loop {
        let d = svc.snapshot().rx.digital;
        if d.as_ref().is_some_and(|d| d.bsr_ready) || started.elapsed() > Duration::from_secs(120) {
            break d;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let d = d.expect("stato digitale");
    assert!(d.bsr_ready, "BSR pronto");
    assert!(d.missing > 0 && !d.missing_list.is_empty() && d.total > d.missing);
    assert!(svc.images().iter().all(|e| e.direction != "rx" || !e.complete), "nessuna immagine completa");
    // il BSR parte con la stessa catena
    let st = svc.transmit_digital_bsr(Some("IU3ABC")).expect("BSR trasmesso");
    assert_eq!(st.state, "sending");
    let _ = std::fs::remove_dir_all(&data);
}
