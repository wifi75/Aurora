//! Adattatore dell'SSTV digitale (HamDRM): il ricevitore a flusso e il trasmettitore di `mode-dsstv` dietro il tratto
//! [`mode_sstv::digital::DigitalBackend`] del servizio SSTV. Il programma lo installa all'avvio con
//! `SstvService::set_digital_backend(Box::new(HamDrmBackend::new()))`.
//!
//! # Frequenze di campionamento
//! Il servizio lavora a 12 kHz, `mode-dsstv` a 48 kHz.
//! - **Ingresso** (12 -> 48 kHz): fra due campioni si mettono tre zeri e si moltiplica per quattro. Il filtraggio lo fa il primo
//!   stadio del ricevitore (`stream::Baseband`: filtro complesso di 511 prese con finestra di Blackman, banda passante 150-3050 Hz
//!   audio), che e' anche un ottimo filtro d'interpolazione: le immagini dello zero-stuffing cadono sopra i 6 kHz, nella sua banda
//!   oscura (oltre 70 dB sotto). Il ricevitore non ha un ingresso pubblico a 12 kHz (la banda base e' privata).
//! - **Uscita** (48 -> 12 kHz): il trasmettitore filtra gia' con il passa-banda di Dream (niente sopra ~3,1 kHz, oltre 90 dB sotto):
//!   basta un campione ogni quattro, con il passo mantenuto fra un blocco e l'altro. Il filtro va tenuto acceso (`bandpass: true`).
//!
//! # Trasmissione
//! Robustezza, banda, QAM, interleaver, protezione e Reed-Solomon dalle impostazioni SSTV (di fabbrica come [`TxConfig::default`]:
//! 16-QAM, interleaver corto, protezione alta, RS2); run-in 24 e run-out 10 come QSSTV. Il tempo massimo non e' nelle impostazioni: [`DEFAULT_MAX_SECONDS`] (120 s, come
//! [`ImageLimits::default`]); l'immagine si riduce e si comprime quanto basta per starci. Resta sotto i 330 s che la catena di
//! trasmissione di Aurora concede a una trasmissione SSTV. L'onda si calcola tutta prima (a 12 kHz sono pochi MB) e parte con la
//! stessa catena dell'analogico: PTT, Abilita Tx, protezioni e Stop sono quelli del servizio.
//!
//! # Ricezione
//! Gli eventi nascono dal confronto dello stato del ricevitore fra un blocco e l'altro: aggancio, avanzamento (segmenti, qualita'
//! dai pacchetti recenti), file completi (immagine JPEG2000), perdita. A fine trasmissione con il file incompleto: l'immagine
//! parziale se si puo' leggere (solo file senza Reed-Solomon: quelli col RS si leggono solo interi) e il BSR dei segmenti mancanti.
//! Un BSR ricevuto dal corrispondente (`bsr.bin`) si annota nel registro e basta: Aurora non trasmette mai da sola.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use mode_dsstv::bsr;
use mode_dsstv::image::{self as dimage, RgbImage as DImage};
use mode_dsstv::params::{Interleaving, MscCoding, RobustnessMode, SpectrumOccupancy};
use mode_dsstv::rs::RsType;
use mode_dsstv::stream::{ObjectStatus, RxStatus, StreamReceiver};
use mode_dsstv::tuning::{SPECTRUM_STEP_HZ, SpectrumMeter, frequency_pilots_hz};
use mode_dsstv::tx::{ImageLimits, TxConfig, TxError, TxPlan, max_bytes};
use mode_sstv::RgbImage;
use mode_sstv::digital::{Bandwidth, DigitalBackend, DigitalEncoder, DigitalEvent, DigitalSettings, DigitalSignal, Interleave, Protection, Qam, ReedSolomon, Robustness};

/// Tempo massimo di una trasmissione digitale d'immagine, in secondi (non c'e' una scelta nelle impostazioni).
pub const DEFAULT_MAX_SECONDS: f64 = 120.0;
/// Quanti indici di segmenti mancanti viaggiano con un avanzamento (la griglia dell'interfaccia).
const MISSING_SENT: usize = 512;
/// Rapporto fra la frequenza di `mode-dsstv` (48 kHz) e quella del servizio (12 kHz).
const FACTOR: usize = 4;
/// Ogni quanti campioni a 12 kHz parte lo spettro dell'indicatore di sintonia (0,1 s).
const SPECTRUM_EVERY: usize = 1200;

fn mode_of(r: Robustness) -> RobustnessMode {
    match r {
        Robustness::A => RobustnessMode::A,
        Robustness::B => RobustnessMode::B,
        Robustness::E => RobustnessMode::E,
    }
}

fn robustness_of(m: RobustnessMode) -> Robustness {
    match m {
        RobustnessMode::A => Robustness::A,
        RobustnessMode::B => Robustness::B,
        RobustnessMode::E => Robustness::E,
    }
}

fn occupancy_of(b: Bandwidth) -> SpectrumOccupancy {
    match b {
        Bandwidth::Narrow => SpectrumOccupancy::So0,
        Bandwidth::Wide => SpectrumOccupancy::So1,
    }
}

fn bandwidth_of(o: SpectrumOccupancy) -> Bandwidth {
    match o {
        SpectrumOccupancy::So0 => Bandwidth::Narrow,
        SpectrumOccupancy::So1 => Bandwidth::Wide,
    }
}

fn msc_of(q: Qam) -> MscCoding {
    match q {
        Qam::Qam4 => MscCoding::Qam4,
        Qam::Qam16 => MscCoding::Qam16,
        Qam::Qam64 => MscCoding::Qam64,
    }
}

fn qam_of(m: MscCoding) -> Qam {
    match m {
        MscCoding::Qam4 => Qam::Qam4,
        MscCoding::Qam16 => Qam::Qam16,
        MscCoding::Qam64 => Qam::Qam64,
    }
}

fn interleaving_of(i: Interleave) -> Interleaving {
    match i {
        Interleave::Short => Interleaving::Short,
        Interleave::Long => Interleaving::Long,
    }
}

fn interleave_of(i: Interleaving) -> Interleave {
    match i {
        Interleaving::Short => Interleave::Short,
        Interleaving::Long => Interleave::Long,
    }
}

/// Protezione del FAC/`TxConfig`: 0 alta, 1 normale.
fn protection_level(p: Protection) -> u8 {
    match p {
        Protection::High => 0,
        Protection::Normal => 1,
    }
}

fn protection_of(level: u8) -> Protection {
    if level == 0 { Protection::High } else { Protection::Normal }
}

fn rs_of(r: ReedSolomon) -> Option<RsType> {
    match r {
        ReedSolomon::None => None,
        ReedSolomon::Rs1 => Some(RsType::Rs1),
        ReedSolomon::Rs2 => Some(RsType::Rs2),
        ReedSolomon::Rs3 => Some(RsType::Rs3),
        ReedSolomon::Rs4 => Some(RsType::Rs4),
    }
}

/// I parametri del segnale agganciato, se il ricevitore li ha tutti.
fn signal_of(st: &RxStatus) -> Option<DigitalSignal> {
    Some(DigitalSignal {
        robustness: robustness_of(st.mode?),
        bandwidth: bandwidth_of(st.occupancy?),
        qam: qam_of(st.msc?),
        interleave: interleave_of(st.interleaving?),
        protection: protection_of(st.protection?),
    })
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn message(e: &TxError) -> String {
    match e {
        TxError::TooLong { seconds, limit } => {
            format!("l'immagine non entra in {limit:.0} s neanche alla misura e qualita' piu' basse (servirebbero {seconds:.0} s): scegli la robustezza A, la banda larga, una QAM piu' alta o meno Reed-Solomon")
        }
        other => other.to_string(),
    }
}

/// Il trasmettitore HamDRM: dall'immagine (o da un file) all'onda a 12 kHz.
#[derive(Clone, Debug)]
pub struct HamDrmEncoder {
    limits: ImageLimits,
    run: Option<(usize, usize)>,
}

impl Default for HamDrmEncoder {
    fn default() -> Self {
        Self { limits: ImageLimits { max_seconds: DEFAULT_MAX_SECONDS, ..ImageLimits::default() }, run: None }
    }
}

impl HamDrmEncoder {
    /// Con limiti propri (prove, o un tempo massimo diverso); `run`: run-in e run-out del MOT (`None` = come QSSTV).
    pub fn with_limits(limits: ImageLimits, run: Option<(usize, usize)>) -> Self {
        Self { limits, run }
    }

    fn config(&self, settings: DigitalSettings, call: &str) -> Result<TxConfig, String> {
        let call = call.trim();
        if call.is_empty() {
            return Err("nominativo della stazione mancante: serve per il FAC dell'SSTV digitale".into());
        }
        let mut cfg = TxConfig {
            mode: mode_of(settings.robustness),
            occupancy: occupancy_of(settings.bandwidth),
            msc: msc_of(settings.qam),
            interleaving: interleaving_of(settings.interleave),
            protection: protection_level(settings.protection),
            rs: rs_of(settings.rs),
            callsign: call.to_ascii_uppercase(),
            bandpass: true,
            ..TxConfig::default()
        };
        if let Some((run_in, run_out)) = self.run {
            cfg.run_in = run_in;
            cfg.run_out = run_out;
        }
        Ok(cfg)
    }

    /// Tutto l'audio del piano, un campione ogni quattro.
    fn render(plan: &TxPlan) -> Result<Vec<f32>, String> {
        let mut stream = plan.start().map_err(|e| message(&e))?;
        let mut out = Vec::with_capacity(plan.total_samples() / FACTOR + 1);
        let mut phase = 0usize;
        while let Some(block) = stream.next_block() {
            for v in block {
                if phase == 0 {
                    out.push(v);
                }
                phase = (phase + 1) % FACTOR;
            }
        }
        if stream.clamped() > 0 {
            tracing::warn!("SSTV digitale: {} campioni tagliati dal limite di sicurezza", stream.clamped());
        }
        Ok(out)
    }

    /// Il piano di un'immagine (misura e compressione scelte per il tempo massimo).
    pub fn plan_image(&self, image: &RgbImage, settings: DigitalSettings, call: &str) -> Result<TxPlan, String> {
        let cfg = self.config(settings, call)?;
        let img = DImage::new(image.width, image.height, image.data.clone()).ok_or("immagine non valida")?;
        // nome diverso a ogni immagine: l'identificativo di trasporto nasce dal nome, e due immagini con lo stesso nome si
        // mescolerebbero nel ricevitore del corrispondente
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() % 1_000_000).unwrap_or(0);
        let base = format!("{}_{stamp:06}", cfg.callsign.replace('/', "-"));
        TxPlan::from_image(&cfg, &base, &img, &self.limits).map_err(|e| message(&e))
    }
}

impl DigitalEncoder for HamDrmEncoder {
    fn encode(&self, image: &RgbImage, settings: DigitalSettings, call: &str) -> Result<Vec<f32>, String> {
        let plan = self.plan_image(image, settings, call)?;
        if let Some(e) = plan.image() {
            tracing::info!("SSTV digitale: immagine {}x{}, JPEG2000 {} byte, {:.0} s", e.width, e.height, e.jp2.len(), plan.seconds());
        }
        Self::render(&plan)
    }

    fn encode_file(&self, name: &str, data: &[u8], settings: DigitalSettings, call: &str) -> Result<Vec<f32>, String> {
        // i file piccoli (il BSR) vanno senza Reed-Solomon, col nome com'e': EasyPal e QSSTV cercano `bsr.bin`
        let cfg = TxConfig { rs: None, ..self.config(settings, call)? };
        let plan = TxPlan::from_file(&cfg, name, data).map_err(|e| message(&e))?;
        Self::render(&plan)
    }

    fn capacity_bytes(&self, settings: DigitalSettings) -> Option<u32> {
        // il nominativo serve solo al FAC: per il conto basta uno qualunque
        let cfg = self.config(settings, "N0CALL").ok()?;
        max_bytes(&cfg, "N0CALL_000000.jp2", self.limits.max_seconds).ok().map(to_u32)
    }

    fn max_seconds(&self) -> Option<f32> {
        Some(self.limits.max_seconds as f32)
    }
}

/// Ricevitore e trasmettitore HamDRM per il servizio SSTV.
pub struct HamDrmBackend {
    rx: StreamReceiver,
    encoder: Arc<HamDrmEncoder>,
    up: Vec<f32>,
    locked: bool,
    acquisitions: usize,
    call: Option<String>,
    /// (ricevuti, attesi, mancanti) dell'ultimo avanzamento mandato.
    last_progress: Option<(u32, u32, u32)>,
    /// Spie FAC e MSC dell'ultimo evento `Sync`.
    last_sync: Option<(bool, bool)>,
    /// Pacchetti buoni e cattivi all'ultimo avanzamento.
    last_packets: (usize, usize),
    quality: f32,
    /// Oggetti gia' consegnati come immagine completa.
    delivered: Vec<u16>,
    /// Spettro dell'audio per l'indicatore di sintonia e campioni dall'ultimo invio.
    meter: SpectrumMeter,
    since_spectrum: usize,
    /// Piloti di frequenza di ogni modo (calcolati una volta: la mappa delle celle costa).
    pilots: Vec<(RobustnessMode, Vec<f32>)>,
}

impl Default for HamDrmBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl HamDrmBackend {
    pub fn new() -> Self {
        Self::with_encoder(HamDrmEncoder::default())
    }

    pub fn with_encoder(encoder: HamDrmEncoder) -> Self {
        Self::fresh(Arc::new(encoder))
    }

    fn fresh(encoder: Arc<HamDrmEncoder>) -> Self {
        Self {
            rx: StreamReceiver::new(),
            encoder,
            up: Vec::new(),
            locked: false,
            acquisitions: 0,
            call: None,
            last_progress: None,
            last_sync: None,
            last_packets: (0, 0),
            quality: 0.0,
            delivered: Vec::new(),
            meter: SpectrumMeter::new(12_000),
            since_spectrum: 0,
            pilots: RobustnessMode::ALL.iter().map(|&m| (m, frequency_pilots_hz(m).into_iter().map(|f| f as f32).collect())).collect(),
        }
    }

    /// Qualita' dai pacchetti arrivati dall'ultimo avanzamento (media mobile), non da quelli di tutta la sessione.
    fn update_quality(&mut self, ok: usize, bad: usize) {
        let (d_ok, d_bad) = (ok.saturating_sub(self.last_packets.0), bad.saturating_sub(self.last_packets.1));
        self.last_packets = (ok, bad);
        if d_ok + d_bad > 0 {
            let q = d_ok as f32 / (d_ok + d_bad) as f32;
            self.quality = if self.last_progress.is_none() { q } else { 0.6 * self.quality + 0.4 * q };
        }
    }

    fn progress_of(o: &ObjectStatus) -> (u32, u32, u32) {
        (to_u32(o.received), o.total.map(to_u32).unwrap_or(0), to_u32(o.missing.len()))
    }

    /// Fine del segnale: immagine parziale e BSR se il file e' rimasto a meta'.
    fn on_lost(&mut self, events: &mut Vec<DigitalEvent>) {
        let object = self.rx.status().object.clone();
        if let Some(o) = object.filter(|o| !o.complete && !self.delivered.contains(&o.transport_id)) {
            if let Some(img) = self.rx.image() {
                events.push(DigitalEvent::Finished { image: RgbImage { width: img.width, height: img.height, data: img.pixels }, call: self.call.clone(), quality: self.quality, complete: false });
                self.delivered.push(o.transport_id);
            }
            events.push(DigitalEvent::Lost);
            if let Some(text) = self.rx.mot().object(o.transport_id).and_then(|b| b.bsr(true)) {
                events.push(DigitalEvent::Incomplete { missing: o.missing.iter().map(|&m| to_u32(m)).collect(), total: o.total.map(to_u32).unwrap_or(0), bsr: text });
            }
        } else {
            events.push(DigitalEvent::Lost);
        }
        self.last_progress = None;
    }
}

impl HamDrmBackend {
    /// Spettro per l'indicatore di sintonia: piloti del modo agganciato (prima dell'aggancio quelli del modo B, uguali negli altri
    /// due), errore di sintonia solo agganciati. Niente col silenzio.
    fn push_spectrum(&mut self, samples: &[f32], st: &RxStatus, events: &mut Vec<DigitalEvent>) {
        self.meter.push(samples);
        self.since_spectrum += samples.len();
        if self.since_spectrum < SPECTRUM_EVERY {
            return;
        }
        self.since_spectrum = 0;
        if self.meter.is_silent() {
            return;
        }
        let mode = st.mode.filter(|_| st.locked).unwrap_or(RobustnessMode::B);
        events.push(DigitalEvent::Spectrum {
            levels: self.meter.levels(),
            step_hz: SPECTRUM_STEP_HZ as f32,
            pilots_hz: self.pilots.iter().find(|p| p.0 == mode).map(|p| p.1.clone()).unwrap_or_default(),
            offset_hz: (st.locked && st.freq_offset_hz.is_finite()).then_some(st.freq_offset_hz as f32),
        });
    }
}

impl DigitalBackend for HamDrmBackend {
    fn rx_available(&self) -> bool {
        true
    }

    fn encoder(&self) -> Option<Arc<dyn DigitalEncoder>> {
        Some(Arc::clone(&self.encoder) as Arc<dyn DigitalEncoder>)
    }

    fn reset(&mut self) {
        *self = Self::fresh(Arc::clone(&self.encoder));
    }

    fn push(&mut self, samples: &[f32]) -> Vec<DigitalEvent> {
        // 12 -> 48 kHz: tre zeri fra due campioni, guadagno 4 (vedi il modulo)
        self.up.clear();
        self.up.reserve(samples.len() * FACTOR);
        for &v in samples {
            let v = if v.is_finite() { v } else { 0.0 };
            self.up.push(v * FACTOR as f32);
            self.up.extend([0.0; FACTOR - 1]);
        }
        self.rx.push(&self.up);

        let mut events = Vec::new();
        let st = self.rx.status().clone();
        // aggancio nuovo (anche un riaggancio senza perdita in mezzo) o nominativo arrivato dopo
        let relocked = st.locked && st.acquisitions != self.acquisitions;
        let new_call = st.locked && st.callsign.is_some() && st.callsign != self.call;
        if st.locked && (!self.locked || relocked || new_call) {
            self.call = st.callsign.clone().filter(|c| !c.trim().is_empty());
            if let Some(signal) = signal_of(&st) {
                events.push(DigitalEvent::Locked { signal, call: self.call.clone() });
                self.last_progress = None;
                self.last_sync = None;
            }
        }
        if st.locked {
            let sync = (st.fac_ok, st.msc_ok);
            if self.last_sync != Some(sync) {
                self.last_sync = Some(sync);
                events.push(DigitalEvent::Sync { fac: sync.0, msc: sync.1 });
            }
        } else {
            self.last_sync = None;
        }
        self.acquisitions = st.acquisitions;

        for file in self.rx.take_files() {
            if bsr::parse(&String::from_utf8_lossy(&file.data)).is_some() {
                // richiesta di ripetizione del corrispondente: si annota, non si trasmette da soli
                tracing::info!("SSTV digitale: ricevuto un BSR ({}) da {}", file.name, file.callsign.as_deref().unwrap_or("?"));
                continue;
            }
            match dimage::decode(&file.data) {
                Some(img) => {
                    self.delivered.push(file.transport_id);
                    let call = file.callsign.clone().or_else(|| self.call.clone());
                    events.push(DigitalEvent::Finished { image: RgbImage { width: img.width, height: img.height, data: img.pixels }, call, quality: self.quality.max(0.01), complete: true });
                }
                None => tracing::info!("SSTV digitale: ricevuto il file {} ({} byte), non e' un'immagine", file.name, file.data.len()),
            }
        }

        if st.locked {
            if let Some(o) = st.object.as_ref().filter(|o| !self.delivered.contains(&o.transport_id)) {
                let before = self.last_progress;
                self.update_quality(st.packets_ok, st.packets_bad);
                let p = Self::progress_of(o);
                if before != Some(p) {
                    self.last_progress = Some(p);
                    // i noti sono i ricevuti piu' i mancanti fra loro (il totale, appena arriva l'ultimo segmento)
                    let known = o.total.unwrap_or(o.received + o.missing.len());
                    events.push(DigitalEvent::Progress {
                        received: p.0,
                        total: p.1,
                        known: to_u32(known),
                        missing: p.2,
                        missing_list: o.missing.iter().take(MISSING_SENT).map(|&m| to_u32(m)).collect(),
                        quality: self.quality,
                    });
                }
            } else {
                self.update_quality(st.packets_ok, st.packets_bad);
            }
        } else if self.locked {
            self.on_lost(&mut events);
        }
        self.locked = st.locked;
        self.push_spectrum(samples, &st, &mut events);
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_impostazioni_diventano_la_configurazione_del_trasmettitore() {
        let enc = HamDrmEncoder::default();
        let cfg = enc.config(DigitalSettings { robustness: Robustness::E, bandwidth: Bandwidth::Narrow, ..DigitalSettings::default() }, " iu3abc ").expect("cfg");
        assert_eq!((cfg.mode, cfg.occupancy, cfg.callsign.as_str(), cfg.bandpass), (RobustnessMode::E, SpectrumOccupancy::So0, "IU3ABC", true));
        // di fabbrica come prima delle opzioni avanzate
        let def = TxConfig::default();
        assert_eq!((cfg.msc, cfg.interleaving, cfg.protection, cfg.rs), (def.msc, def.interleaving, def.protection, def.rs));
        let adv = enc
            .config(DigitalSettings { qam: Qam::Qam64, interleave: Interleave::Long, protection: Protection::Normal, rs: ReedSolomon::None, ..DigitalSettings::default() }, "IU3ABC")
            .expect("avanzate");
        assert_eq!((adv.msc, adv.interleaving, adv.protection, adv.rs), (MscCoding::Qam64, Interleaving::Long, 1, None));
        assert_eq!(protection_of(protection_level(Protection::Normal)), Protection::Normal);
        // piu' robusto = meno byte nello stesso tempo
        let fast = enc.capacity_bytes(DigitalSettings { robustness: Robustness::A, qam: Qam::Qam64, rs: ReedSolomon::None, ..DigitalSettings::default() }).expect("veloce");
        let slow = enc.capacity_bytes(DigitalSettings { robustness: Robustness::E, bandwidth: Bandwidth::Narrow, qam: Qam::Qam4, rs: ReedSolomon::Rs4, ..DigitalSettings::default() }).expect("lento");
        assert!(fast > slow && slow > 0, "{fast} {slow}");
        assert_eq!(enc.max_seconds(), Some(DEFAULT_MAX_SECONDS as f32));
        assert!(enc.config(DigitalSettings::default(), "  ").is_err(), "senza nominativo niente FAC");
        assert_eq!(robustness_of(mode_of(Robustness::A)), Robustness::A);
        assert_eq!(bandwidth_of(occupancy_of(Bandwidth::Wide)), Bandwidth::Wide);
    }

    #[test]
    fn il_silenzio_non_da_eventi() {
        let mut b = HamDrmBackend::new();
        assert!(b.rx_available() && b.encoder().is_some());
        for _ in 0..10 {
            assert!(b.push(&[0.0; 1200]).is_empty());
        }
        b.reset();
        assert!(b.push(&[f32::NAN; 600]).is_empty());
    }

    #[test]
    fn lo_spettro_parte_ogni_decimo_di_secondo_con_i_piloti() {
        let mut b = HamDrmBackend::new();
        let tone: Vec<f32> = (0..600).map(|i| (i as f32 * 0.77).sin() * 0.2).collect();
        assert!(b.push(&tone).is_empty(), "mezzo decimo: ancora niente");
        let evs = b.push(&tone);
        let spec = evs.iter().find_map(|e| match e {
            DigitalEvent::Spectrum { levels, step_hz, pilots_hz, offset_hz } => Some((levels.len(), *step_hz, pilots_hz.clone(), *offset_hz)),
            _ => None,
        });
        let (n, step, pilots, off) = spec.expect("spettro");
        assert_eq!(n, 256);
        assert!((step - 11.71875).abs() < 1e-4);
        assert_eq!(pilots, vec![725.0, 1475.0, 1850.0]);
        assert_eq!(off, None, "senza aggancio niente errore di sintonia");
    }

    #[test]
    fn l_onda_e_a_12_khz_e_dura_quanto_il_piano() {
        let enc = HamDrmEncoder::with_limits(ImageLimits { max_seconds: 20.0, max_width: 48, max_height: 48, ..ImageLimits::default() }, Some((2, 1)));
        let src = dimage::test_pattern(64, 48);
        let img = RgbImage { width: src.width, height: src.height, data: src.pixels };
        let plan = enc.plan_image(&img, DigitalSettings::default(), "IU3ABC").expect("piano");
        let wave = HamDrmEncoder::render(&plan).expect("onda");
        assert_eq!(wave.len(), plan.total_samples().div_ceil(FACTOR));
        assert!(wave.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
        assert!(plan.seconds() <= 20.0);
        let bsr = enc.encode_file("bsr.bin", b"1\nH_OK\n100\n4\n-99\n", DigitalSettings::default(), "IU3ABC").expect("bsr");
        assert!(!bsr.is_empty());
    }
}
