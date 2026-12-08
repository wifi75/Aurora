//! Trasmissione HamDRM: dall'immagine (o da un file qualunque) all'audio a 48 kHz, a blocchi.
//!
//! # Uso (per chi collega il servizio)
//!
//! ```text
//! let cfg = TxConfig { callsign: "IU3ABC".into(), ..TxConfig::default() };
//! // prima di trasmettere: durata e misura scelte per stare nel tempo massimo
//! let plan = TxPlan::from_image(&cfg, "IU3ABC", &img, &ImageLimits::default())?;
//! plan.seconds();                      // durata esatta, filtro compreso
//! let mut tx = plan.start()?;          // generatore: niente audio calcolato in anticipo
//! while let Some(block) = tx.next_block() { scheda_audio.scrivi(&block); }  // o tx.fill(&mut buf)
//! // interrompere = smettere di chiamare next_block e lasciar cadere `tx`
//! // BSR ricevuto dal corrispondente: si ritrasmettono solo i segmenti chiesti
//! let again = plan.repeat(&testo_bsr)?;
//! ```
//!
//! - [`TxConfig`]: robustezza A/B/E, banda SO_0/SO_1, interleaver, QAM, protezione, nominativo
//!   (nel FAC), Reed-Solomon dei file (`.rs1`..`.rs4`, o niente), passate del corpo, run-in e
//!   run-out (QSSTV: 24 e 10), cresta massima, picco d'uscita, filtro passa-banda.
//! - [`TxPlan`]: tutta la codifica fatta prima (JPEG2000, Reed-Solomon, MOT, pacchetti, bit
//!   delle trame); durata esatta con [`TxPlan::seconds`]; [`estimate_seconds`] la da' per una
//!   misura di file senza codificare niente.
//! - [`TxStream`]: un simbolo OFDM per volta (26,7 ms con A e B, 20 ms con E), gia' filtrato e
//!   limitato, valori in `[-peak, peak]`; `fill` riempie un buffer di qualunque misura.
//! - Uscita a 12 kHz: dopo il passa-banda non c'e' niente sopra ~3,1 kHz (attenuazione del
//!   filtro di Nuttall oltre 90 dB), quindi basta tenere un campione ogni quattro.
//!
//! # Catena del segnale
//! Celle di ogni simbolo -> IFFT -> limitazione della cresta sull'inviluppo complesso
//! (taglio del modulo e ripulitura delle portanti non usate, due giri: «clip and filter») ->
//! guardia ciclica e spostamento a 350 Hz -> passa-banda -> guadagno fisso e limite di
//! sicurezza. Il livello non dipende da modo e banda: si normalizza con la potenza media per
//! simbolo, come Dream (`rAvPowPerSymbol`).
//!
//! Il passa-banda e' quello del trasmettitore di Dream (`CDRMBandpassFilt`, V. Fischer, TU
//! Darmstadt, GPL 2 o successive, letto nella copia di QSSTV `drmtx/common/util/Utilities.cpp`):
//! passa-basso a finestra (sinc con finestra di Nuttall, lunghezza pari al simbolo) spostato
//! col coseno al centro della banda e applicato con la FFT a blocchi sovrapposti. Differenze
//! volute: centro e larghezza si ricavano dalle portanti vere del modo (la tabella SO_0 di
//! PA0MBO, 450-2450 Hz, taglierebbe le ultime portanti dei modi A ed E), il coseno e' centrato
//! sul filtro e il guadagno in banda e' 1. QSSTV prepara il filtro ma non lo applica.

use std::fmt;
use std::sync::Arc;

use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::TxSettings;
use crate::bsr;
use crate::cellmap::CellMap;
use crate::fac::{self, FacInfo};
use crate::image::{self, RgbImage};
use crate::mot::{MotEncoder, frames_for};
use crate::msc::{CellInterleaver, MscParams, encode_frame, interleaver_depth};
use crate::ofdm::superframe_cells;
use crate::packet::{PacketEncoder, packet_bytes};
use crate::params::{
    DC_FREQ_HZ, FRAME_SAMPLES_TX, FRAMES_PER_SUPERFRAME, Interleaving, MscCoding, RobustnessMode,
    SAMPLE_RATE_TX, SpectrumOccupancy, carrier_freq_hz, carrier_kmax, carrier_kmin,
};
use crate::rs::{RsType, encode_file};

/// Errori della trasmissione.
#[derive(Debug, Clone, PartialEq)]
pub enum TxError {
    /// Combinazione di parametri non valida (protezione, nominativo, file vuoto...).
    Settings(String),
    /// L'immagine non entra nel tempo massimo neanche alla misura e qualita' piu' basse.
    TooLong { seconds: f64, limit: f64 },
    /// Errore del codificatore JPEG2000.
    Image(String),
    /// BSR illeggibile o di un altro oggetto.
    Bsr(String),
}

impl fmt::Display for TxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TxError::Settings(s) => write!(f, "parametri non validi: {s}"),
            TxError::TooLong { seconds, limit } => {
                write!(
                    f,
                    "trasmissione di {seconds:.0} s oltre il limite di {limit:.0} s"
                )
            }
            TxError::Image(s) => write!(f, "immagine: {s}"),
            TxError::Bsr(s) => write!(f, "BSR: {s}"),
        }
    }
}

impl std::error::Error for TxError {}

/// Parametri di una trasmissione.
#[derive(Debug, Clone, PartialEq)]
pub struct TxConfig {
    pub mode: RobustnessMode,
    pub occupancy: SpectrumOccupancy,
    pub interleaving: Interleaving,
    pub msc: MscCoding,
    /// Protezione del MSC: 0 (piu' robusta) o 1.
    pub protection: u8,
    /// Nominativo nel FAC (al massimo 9 caratteri).
    pub callsign: String,
    /// Reed-Solomon a livello di file; `None` per il file nudo.
    pub rs: Option<RsType>,
    /// Quante volte si manda il corpo fra run-in e run-out (almeno 1).
    pub passes: usize,
    /// Segmenti di run-in e run-out (QSSTV: 24 e 10).
    pub run_in: usize,
    pub run_out: usize,
    /// Rapporto picco/valore efficace massimo dell'audio, in dB; `None` = secondo la QAM
    /// ([`TxConfig::crest_db`]); `Some(x)` con x >= 14 equivale a nessuna limitazione.
    pub crest_db: Option<f32>,
    /// Picco dell'audio in uscita (fondo scala = 1).
    pub peak: f32,
    /// Filtro passa-banda del trasmettitore.
    pub bandpass: bool,
}

impl Default for TxConfig {
    fn default() -> Self {
        Self {
            mode: RobustnessMode::B,
            occupancy: SpectrumOccupancy::So1,
            interleaving: Interleaving::Short,
            msc: MscCoding::Qam16,
            protection: 0,
            callsign: String::new(),
            rs: Some(RsType::Rs2),
            passes: 1,
            run_in: crate::mot::RUN_IN,
            run_out: crate::mot::RUN_OUT,
            crest_db: None,
            peak: 0.95,
            bandpass: true,
        }
    }
}

/// Cresta di fabbrica per QAM: piu' bassa dove la costellazione sopporta piu' errore
/// (misure in `tests`: MER del MSC dopo la limitazione).
fn default_crest(msc: MscCoding) -> f32 {
    match msc {
        MscCoding::Qam4 => 7.0,
        MscCoding::Qam16 => 8.0,
        MscCoding::Qam64 => 9.5,
    }
}

/// Oltre questa cresta non si taglia niente.
const NO_LIMIT_DB: f32 = 14.0;

impl TxConfig {
    pub fn settings(&self) -> TxSettings {
        TxSettings {
            mode: self.mode,
            occupancy: self.occupancy,
            interleaving: self.interleaving,
            msc: self.msc,
            protection: self.protection,
            callsign: self.callsign.clone(),
        }
    }

    /// Cresta effettiva in dB.
    pub fn crest_db(&self) -> f32 {
        self.crest_db
            .unwrap_or_else(|| default_crest(self.msc))
            .clamp(4.0, NO_LIMIT_DB)
    }

    fn msc_params(&self) -> Result<MscParams, TxError> {
        let map = CellMap::new(self.mode, self.occupancy);
        MscParams::new(self.msc, self.protection, map.msc_cells_per_frame)
            .ok_or_else(|| TxError::Settings(format!("protezione {}", self.protection)))
    }

    /// Bit utili (prima dei pacchetti e del MOT) al secondo.
    pub fn bits_per_second(&self) -> Option<f64> {
        let p = self.msc_params().ok()?;
        Some(p.input_bits() as f64 * f64::from(SAMPLE_RATE_TX) / FRAME_SAMPLES_TX as f64)
    }

    /// Campioni a 48 kHz per `frames` trame MSC: trame che svuotano l'interleaver, supertrama
    /// intera, coda del filtro.
    pub fn samples_for_frames(&self, frames: usize) -> usize {
        let logical = frames + interleaver_depth(self.interleaving) - 1;
        let sf = logical.div_ceil(FRAMES_PER_SUPERFRAME).max(1);
        sf * FRAMES_PER_SUPERFRAME * FRAME_SAMPLES_TX
            + if self.bandpass {
                self.mode.symbol_size_tx()
            } else {
                0
            }
    }
}

/// Limiti per l'immagine.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageLimits {
    /// Durata massima della trasmissione (passate comprese), in secondi.
    pub max_seconds: f64,
    /// Misura massima: l'immagine si riduce per entrarci, mai ingrandita.
    pub max_width: u32,
    pub max_height: u32,
    /// Compressione minima (qualita' piu' alta) e massima accettata prima di ridurre la misura.
    pub min_ratio: f32,
    pub max_ratio: f32,
}

impl Default for ImageLimits {
    fn default() -> Self {
        Self {
            max_seconds: 120.0,
            max_width: 320,
            max_height: 256,
            min_ratio: 6.0,
            max_ratio: 120.0,
        }
    }
}

/// Immagine come e' stata codificata.
#[derive(Debug, Clone, PartialEq)]
pub struct EncodedImage {
    pub width: u32,
    pub height: u32,
    /// Compressione chiesta al codificatore.
    pub ratio: f32,
    /// File JPEG2000 (prima del Reed-Solomon).
    pub jp2: Vec<u8>,
}

/// Trasmissione pronta: tutti i bit delle trame calcolati, audio no.
#[derive(Debug, Clone)]
pub struct TxPlan {
    cfg: TxConfig,
    name: String,
    payload: Vec<u8>,
    frames: Vec<Vec<u8>>,
    transport_id: u16,
    segment_size: usize,
    body_segments: usize,
    image: Option<EncodedImage>,
}

struct Built {
    frames: Vec<Vec<u8>>,
    transport_id: u16,
    segment_size: usize,
    body_segments: usize,
}

fn build_frames(
    cfg: &TxConfig,
    name: &str,
    payload: &[u8],
    fix: &[usize],
    passes: usize,
    run: (usize, usize),
) -> Result<Built, TxError> {
    let p = cfg.msc_params()?;
    let bits = p.input_bits();
    let plen = packet_bytes(bits);
    let mut enc = MotEncoder::new(name, payload, plen).ok_or_else(|| {
        TxError::Settings("file vuoto, nome vuoto o pacchetto troppo corto".into())
    })?;
    let mut pk = PacketEncoder::new(plen, 0)
        .ok_or_else(|| TxError::Settings("pacchetto troppo corto".into()))?;
    let list = enc.segment_list_passes(run.0, run.1, fix, passes);
    let frames = frames_for(&mut enc, &mut pk, &list, bits)
        .ok_or_else(|| TxError::Settings("segmenti".into()))?;
    Ok(Built {
        frames,
        transport_id: enc.transport_id,
        segment_size: enc.segment_size(),
        body_segments: enc.body_segments(),
    })
}

/// Nome trasmesso e contenuto: col Reed-Solomon `base.rsN` con l'estensione vera dentro.
fn wrap(cfg: &TxConfig, name: &str, data: &[u8]) -> (String, Vec<u8>) {
    match cfg.rs {
        Some(ty) => {
            let (base, ext) = name.rsplit_once('.').unwrap_or((name, ""));
            let ext: String = ext.chars().take(3).collect();
            (
                format!("{base}.{}", ty.extension()),
                encode_file(data, &ext, ty),
            )
        }
        None => (name.to_string(), data.to_vec()),
    }
}

/// Durata (secondi) della trasmissione di un file di `len` byte chiamato `name`, senza
/// codificarlo: Reed-Solomon, MOT, passate, run-in e run-out compresi.
pub fn estimate_seconds(cfg: &TxConfig, name: &str, len: usize) -> Result<f64, TxError> {
    let frames = frames_for_len(cfg, name, len)?;
    Ok(cfg.samples_for_frames(frames) as f64 / f64::from(SAMPLE_RATE_TX))
}

/// Byte massimi di un file chiamato `name` che stanno in `max_seconds` con queste impostazioni
/// (Reed-Solomon, MOT, run-in e run-out compresi); 0 se non ci sta neanche un byte. Ricerca
/// binaria su [`estimate_seconds`], senza codificare niente.
pub fn max_bytes(cfg: &TxConfig, name: &str, max_seconds: f64) -> Result<usize, TxError> {
    let bps = cfg
        .bits_per_second()
        .ok_or_else(|| TxError::Settings(format!("protezione {}", cfg.protection)))?;
    // limite alto: il flusso nudo, senza intestazioni ne' Reed-Solomon
    let mut hi = (bps * max_seconds.max(0.0) / 8.0).ceil() as usize + 1;
    let mut lo = 0usize;
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if estimate_seconds(cfg, name, mid)? <= max_seconds {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    Ok(lo)
}

fn frames_for_len(cfg: &TxConfig, name: &str, len: usize) -> Result<usize, TxError> {
    if len == 0 {
        return Err(TxError::Settings("file vuoto".into()));
    }
    let (sent, payload) = wrap(cfg, name, &vec![0u8; len]);
    let p = cfg.msc_params()?;
    let plen = packet_bytes(p.input_bits());
    let enc = MotEncoder::new(&sent, &payload, plen)
        .ok_or_else(|| TxError::Settings("pacchetto troppo corto".into()))?;
    let pk = PacketEncoder::new(plen, 0)
        .ok_or_else(|| TxError::Settings("pacchetto troppo corto".into()))?;
    let data_len = pk.data_len().max(1);
    let list = enc.segment_list_passes(cfg.run_in, cfg.run_out, &[], cfg.passes);
    // gruppo = segmento + intestazioni; un pacchetto per ogni `data_len` byte del gruppo
    let mut probe = enc.clone();
    let mut n = 0usize;
    for s in list {
        let g = probe
            .group(s)
            .ok_or_else(|| TxError::Settings("segmenti".into()))?;
        n += g.len().div_ceil(data_len);
    }
    Ok(n)
}

impl TxPlan {
    /// Un file qualunque (nome con estensione, per esempio `IU3ABC.jp2`).
    pub fn from_file(cfg: &TxConfig, name: &str, data: &[u8]) -> Result<Self, TxError> {
        if data.is_empty() || name.is_empty() {
            return Err(TxError::Settings("file o nome vuoto".into()));
        }
        let (sent, payload) = wrap(cfg, name, data);
        let b = build_frames(
            cfg,
            &sent,
            &payload,
            &[],
            cfg.passes,
            (cfg.run_in, cfg.run_out),
        )?;
        Ok(Self {
            cfg: cfg.clone(),
            name: sent,
            payload,
            frames: b.frames,
            transport_id: b.transport_id,
            segment_size: b.segment_size,
            body_segments: b.body_segments,
            image: None,
        })
    }

    /// Un'immagine: ridotta a `limits` e compressa in JPEG2000 quanto basta per stare in
    /// `limits.max_seconds`; il file si chiama `base.jp2` (o `base.rsN`).
    pub fn from_image(
        cfg: &TxConfig,
        base: &str,
        img: &RgbImage,
        limits: &ImageLimits,
    ) -> Result<Self, TxError> {
        let name = format!("{base}.jp2");
        let enc = encode_image_for(cfg, &name, img, limits)?;
        let mut plan = Self::from_file(cfg, &name, &enc.jp2)?;
        plan.image = Some(enc);
        Ok(plan)
    }

    pub fn config(&self) -> &TxConfig {
        &self.cfg
    }
    /// Nome del file trasmesso (con `.rsN` se c'e' il Reed-Solomon).
    pub fn file_name(&self) -> &str {
        &self.name
    }
    /// Byte trasmessi (dopo il Reed-Solomon).
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
    pub fn image(&self) -> Option<&EncodedImage> {
        self.image.as_ref()
    }
    pub fn transport_id(&self) -> u16 {
        self.transport_id
    }
    pub fn segment_size(&self) -> usize {
        self.segment_size
    }
    pub fn body_segments(&self) -> usize {
        self.body_segments
    }
    /// Bit delle trame MSC (per le prove e per chi vuole il proprio modulatore).
    pub fn frames(&self) -> &[Vec<u8>] {
        &self.frames
    }
    /// Campioni a 48 kHz che produrra' [`TxPlan::start`].
    pub fn total_samples(&self) -> usize {
        self.cfg.samples_for_frames(self.frames.len())
    }
    /// Durata esatta in secondi.
    pub fn seconds(&self) -> f64 {
        self.total_samples() as f64 / f64::from(SAMPLE_RATE_TX)
    }

    /// Nuovo invio dei soli segmenti chiesti da un BSR (testo di `bsr.bin`), con gli stessi
    /// byte e gli stessi parametri: run-in e run-out accorciati (al massimo 8 e 4), una
    /// passata. Rifiuta i BSR di un altro oggetto o con un'altra misura dei segmenti.
    pub fn repeat(&self, bsr_text: &str) -> Result<Self, TxError> {
        let req = bsr::parse(bsr_text).ok_or_else(|| TxError::Bsr("illeggibile".into()))?;
        self.repeat_segments(req.transport_id, req.segment_size, &req.segments)
    }

    /// Come [`TxPlan::repeat`] con la richiesta gia' letta.
    pub fn repeat_segments(
        &self,
        transport_id: u16,
        segment_size: usize,
        segments: &[usize],
    ) -> Result<Self, TxError> {
        if transport_id != self.transport_id {
            return Err(TxError::Bsr(format!(
                "oggetto {transport_id}, trasmesso {}",
                self.transport_id
            )));
        }
        if segment_size != self.segment_size {
            return Err(TxError::Bsr(format!(
                "segmenti di {segment_size} byte, trasmessi di {}",
                self.segment_size
            )));
        }
        let mut fix: Vec<usize> = segments
            .iter()
            .copied()
            .filter(|&s| s < self.body_segments)
            .collect();
        fix.sort_unstable();
        fix.dedup();
        if fix.is_empty() {
            return Err(TxError::Bsr("nessun segmento valido".into()));
        }
        let b = build_frames(
            &self.cfg,
            &self.name,
            &self.payload,
            &fix,
            1,
            (self.cfg.run_in.min(8), self.cfg.run_out.min(4)),
        )?;
        Ok(Self {
            frames: b.frames,
            ..self.clone()
        })
    }

    /// Generatore dell'audio.
    pub fn start(&self) -> Result<TxStream, TxError> {
        TxStream::new(&self.cfg, self.frames.clone())
    }
}

/// Codifica l'immagine per stare nel tempo massimo: riduce alla misura massima, cerca la
/// compressione sui secondi misurati (al massimo 8 codifiche per misura) e, se non basta
/// neanche `max_ratio`, riduce ancora la misura (fino a quattro volte).
pub fn encode_image(
    cfg: &TxConfig,
    img: &RgbImage,
    limits: &ImageLimits,
) -> Result<EncodedImage, TxError> {
    encode_image_for(cfg, "image.jp2", img, limits)
}

fn encode_image_for(
    cfg: &TxConfig,
    name: &str,
    img: &RgbImage,
    limits: &ImageLimits,
) -> Result<EncodedImage, TxError> {
    let (mut w, mut h) =
        image::fit_size(img.width, img.height, limits.max_width, limits.max_height);
    let min_ratio = limits.min_ratio.max(1.0);
    let max_ratio = limits.max_ratio.max(min_ratio);
    let fits = |len: usize| -> Result<bool, TxError> {
        Ok(estimate_seconds(cfg, name, len)? <= limits.max_seconds)
    };
    let mut best_secs = f64::INFINITY;
    for _ in 0..5 {
        let im =
            image::resize(img, w, h).ok_or_else(|| TxError::Image("misura non valida".into()))?;
        let raw = w as usize * h as usize * 3;
        // byte massimi del JPEG2000: ricerca binaria sulla durata misurata
        let (mut lo, mut hi) = (0usize, raw);
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if fits(mid)? {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let target = lo;
        if target > 0 {
            let mut ratio = (raw as f32 / target as f32).clamp(min_ratio, max_ratio);
            let mut best: Option<EncodedImage> = None;
            for _ in 0..8 {
                let jp2 = image::encode_jp2(&im, ratio).map_err(TxError::Image)?;
                let len = jp2.len();
                if len <= target {
                    let better = best.as_ref().is_none_or(|b| len > b.jp2.len());
                    if better {
                        best = Some(EncodedImage {
                            width: w,
                            height: h,
                            ratio,
                            jp2,
                        });
                    }
                    // abbastanza vicino al budget, o gia' alla qualita' massima
                    if len as f32 >= 0.9 * target as f32 || ratio <= min_ratio {
                        break;
                    }
                    ratio = (ratio * len as f32 / (0.97 * target as f32)).max(min_ratio);
                } else {
                    best_secs = best_secs.min(estimate_seconds(cfg, name, len)?);
                    if ratio >= max_ratio {
                        break;
                    }
                    ratio = (ratio * len as f32 / (0.95 * target as f32)).min(max_ratio);
                }
            }
            if let Some(b) = best {
                return Ok(b);
            }
        }
        if w <= 16 || h <= 16 {
            break;
        }
        w = (w * 3 / 4).max(1);
        h = (h * 3 / 4).max(1);
    }
    Err(TxError::TooLong {
        seconds: if best_secs.is_finite() {
            best_secs
        } else {
            estimate_seconds(cfg, name, 1)?
        },
        limit: limits.max_seconds,
    })
}

/// Banda occupata dalle portanti, in Hz (prima e ultima portante).
pub fn carrier_band_hz(mode: RobustnessMode, occupancy: SpectrumOccupancy) -> (f64, f64) {
    (
        carrier_freq_hz(mode, carrier_kmin(mode, occupancy)),
        carrier_freq_hz(mode, carrier_kmax(mode, occupancy)),
    )
}

/// Bordi del passa-banda (-6 dB): portanti estreme piu' mezza spaziatura e la meta' della
/// transizione della finestra di Nuttall (circa 4 righe della FFT lunga quanto il filtro).
pub fn bandpass_edges_hz(mode: RobustnessMode, occupancy: SpectrumOccupancy) -> (f64, f64) {
    let (lo, hi) = carrier_band_hz(mode, occupancy);
    let l = mode.symbol_size_tx() as f64;
    let margin = mode.carrier_spacing_hz() / 2.0 + 4.0 * f64::from(SAMPLE_RATE_TX) / l + 25.0;
    ((lo - margin).max(20.0), hi + margin)
}

/// Passa-banda del trasmettitore (Dream `CDRMBandpassFilt`), sovrapposizione e somma.
struct Bandpass {
    len: usize,
    h: Vec<Complex32>,
    fft: Arc<dyn Fft<f32>>,
    ifft: Arc<dyn Fft<f32>>,
    tail: Vec<f32>,
    buf: Vec<Complex32>,
}

impl Bandpass {
    fn new(len: usize, f_lo: f64, f_hi: f64) -> Self {
        let fs = f64::from(SAMPLE_RATE_TX);
        let bw = (f_hi - f_lo) / fs;
        let f0 = (f_hi + f_lo) / 2.0 / fs;
        let half = (len / 2) as f64;
        let arg = 2.0 * std::f64::consts::PI / (len as f64 - 1.0);
        let n2 = 2 * len;
        let mut planner = FftPlanner::new();
        let fft = planner.plan_fft_forward(n2);
        let ifft = planner.plan_fft_inverse(n2);
        let mut h = vec![Complex32::new(0.0, 0.0); n2];
        for (i, v) in h.iter_mut().take(len).enumerate() {
            let fi = i as f64;
            // Nuttall (coefficienti di Dream, `Nuttallwin`)
            let win = 0.363_581_9 - 0.489_177_5 * (arg * fi).cos()
                + 0.136_599_5 * (2.0 * arg * fi).cos()
                - 0.010_641_1 * (3.0 * arg * fi).cos();
            let x = bw * (fi - half);
            let sinc = if x.abs() < 1e-12 {
                1.0
            } else {
                (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
            };
            // passa-basso `FirLP` per due (guadagno 1 in banda) spostato col coseno
            let lp = bw * sinc * win;
            let tap = 2.0 * lp * (2.0 * std::f64::consts::PI * f0 * (fi - half)).cos();
            // scala della IFFT non normalizzata compresa qui
            *v = Complex32::new((tap / n2 as f64) as f32, 0.0);
        }
        fft.process(&mut h);
        Self {
            len,
            h,
            fft,
            ifft,
            tail: vec![0.0; len],
            buf: vec![Complex32::new(0.0, 0.0); n2],
        }
    }

    /// Un blocco di `len` campioni (o meno, completato con zeri).
    fn process(&mut self, x: &[f32]) -> Vec<f32> {
        for (i, b) in self.buf.iter_mut().enumerate() {
            *b = Complex32::new(
                if i < self.len {
                    x.get(i).copied().unwrap_or(0.0)
                } else {
                    0.0
                },
                0.0,
            );
        }
        self.fft.process(&mut self.buf);
        for (b, h) in self.buf.iter_mut().zip(&self.h) {
            *b *= *h;
        }
        self.ifft.process(&mut self.buf);
        let mut out = Vec::with_capacity(self.len);
        for i in 0..self.len {
            out.push(self.buf[i].re + self.tail[i]);
        }
        for i in 0..self.len {
            self.tail[i] = self.buf[self.len + i].re;
        }
        out
    }

    /// Coda del filtro (ultimo blocco).
    fn flush(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.tail)
    }
}

/// Modulatore OFDM con limitazione della cresta (stesso spostamento di `ofdm::Modulator`).
struct Shaper {
    kmin: i32,
    n: usize,
    guard: usize,
    used: Vec<usize>,
    fft: Arc<dyn Fft<f32>>,
    ifft: Arc<dyn Fft<f32>>,
    step: f64,
    phase: f64,
}

/// Giri di taglio e ripulitura.
const CLIP_ROUNDS: usize = 4;

impl Shaper {
    fn new(map: &CellMap) -> Self {
        let n = map.mode.fft_size_tx();
        let mut planner = FftPlanner::new();
        let used = (0..map.num_carriers())
            .map(|i| (map.kmin + i as i32).rem_euclid(n as i32) as usize)
            .collect();
        Self {
            kmin: map.kmin,
            n,
            guard: map.mode.guard_size_tx(),
            used,
            fft: planner.plan_fft_forward(n),
            ifft: planner.plan_fft_inverse(n),
            step: 2.0 * std::f64::consts::PI * DC_FREQ_HZ / f64::from(SAMPLE_RATE_TX),
            phase: 0.0,
        }
    }

    /// Parte utile complessa (banda base) del simbolo, con valore quadratico medio
    /// `sum |c|^2 * norm^2`, limitata a `clip` se c'e'.
    fn useful(&self, cells: &[Complex32], norm: f32, clip: Option<f32>) -> Vec<Complex32> {
        let n = self.n;
        let mut buf = vec![Complex32::new(0.0, 0.0); n];
        for (i, c) in cells.iter().enumerate() {
            let bin = (self.kmin + i as i32).rem_euclid(n as i32) as usize;
            buf[bin] = *c * norm;
        }
        self.ifft.process(&mut buf);
        if let Some(a) = clip {
            let mut keep = vec![false; n];
            for &b in &self.used {
                keep[b] = true;
            }
            for _ in 0..CLIP_ROUNDS {
                let mut any = false;
                for z in buf.iter_mut() {
                    let m = z.norm();
                    if m > a {
                        *z *= a / m;
                        any = true;
                    }
                }
                if !any {
                    break;
                }
                self.fft.process(&mut buf);
                let inv = 1.0 / n as f32;
                for (k, z) in buf.iter_mut().enumerate() {
                    *z = if keep[k] {
                        *z * inv
                    } else {
                        Complex32::new(0.0, 0.0)
                    };
                }
                self.ifft.process(&mut buf);
            }
        }
        buf
    }

    /// Simbolo intero (guardia + parte utile), reale, a 350 Hz.
    fn symbol(&mut self, cells: &[Complex32], norm: f32, clip: Option<f32>) -> Vec<f32> {
        let n = self.n;
        let buf = self.useful(cells, norm, clip);
        let mut out = Vec::with_capacity(n + self.guard);
        for i in 0..n + self.guard {
            let z = buf[(i + n - self.guard) % n];
            let (s, c) = self.phase.sin_cos();
            out.push(z.re * c as f32 - z.im * s as f32);
            self.phase = (self.phase + self.step) % (2.0 * std::f64::consts::PI);
        }
        out
    }
}

/// Generatore dell'audio a 48 kHz, un simbolo per volta.
pub struct TxStream {
    map: CellMap,
    p: MscParams,
    frames: Vec<Vec<u8>>,
    fac: [Vec<Complex32>; 3],
    il: CellInterleaver<Complex32>,
    superframes: usize,
    sf_done: usize,
    rows: Vec<Vec<Complex32>>,
    row: usize,
    shaper: Shaper,
    bp: Option<Bandpass>,
    flushed: bool,
    norm: f32,
    clip: Option<f32>,
    gain: f32,
    peak: f32,
    pending: Vec<f32>,
    pending_pos: usize,
    done: usize,
    total: usize,
    clamped: usize,
}

impl TxStream {
    fn new(cfg: &TxConfig, frames: Vec<Vec<u8>>) -> Result<Self, TxError> {
        let map = CellMap::new(cfg.mode, cfg.occupancy);
        let p = cfg.msc_params()?;
        let mut fac_cells: [Vec<Complex32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        for (f, slot) in fac_cells.iter_mut().enumerate() {
            let info = FacInfo::for_frame(
                f as u8,
                &cfg.callsign,
                cfg.occupancy,
                cfg.interleaving,
                cfg.msc,
                cfg.protection,
            );
            *slot = fac::encode_cells(&info)
                .ok_or_else(|| TxError::Settings(format!("nominativo «{}»", cfg.callsign)))?;
        }
        let depth = interleaver_depth(cfg.interleaving);
        let superframes = (frames.len() + depth - 1)
            .div_ceil(FRAMES_PER_SUPERFRAME)
            .max(1);
        let total = cfg.samples_for_frames(frames.len());
        let bp = cfg.bandpass.then(|| {
            let (lo, hi) = bandpass_edges_hz(cfg.mode, cfg.occupancy);
            Bandpass::new(cfg.mode.symbol_size_tx(), lo, hi)
        });
        let crest = cfg.crest_db();
        // inviluppo complesso a potenza media 1: parte reale con valore efficace 1/sqrt(2)
        let a = 10f32.powf(crest / 20.0) / std::f32::consts::SQRT_2;
        let clip = (crest < NO_LIMIT_DB).then_some(a);
        let peak = cfg.peak.clamp(0.01, 1.0);
        let mut s = Self {
            shaper: Shaper::new(&map),
            il: CellInterleaver::new(p.n_mux, cfg.interleaving),
            map,
            p,
            frames,
            fac: fac_cells,
            superframes,
            sf_done: 0,
            rows: Vec::new(),
            row: 0,
            bp,
            flushed: false,
            norm: 1.0,
            clip,
            // il filtro e la ripulitura fanno ricrescere un po' i picchi: margine di 2 dB (il picco massimo e' salito da 0,8 a 0,95: +1,5 dB di livello, il DRM era basso)
            gain: 0.8 * peak / a,
            peak,
            pending: Vec::new(),
            pending_pos: 0,
            done: 0,
            total,
            clamped: 0,
        };
        s.next_superframe()?;
        // normalizzazione con la potenza media per simbolo della prima supertrama (Dream)
        let pw: f64 = s
            .rows
            .iter()
            .map(|r| r.iter().map(|c| f64::from(c.norm_sqr())).sum::<f64>())
            .sum::<f64>()
            / s.rows.len().max(1) as f64;
        s.norm = if pw > 0.0 {
            (1.0 / pw.sqrt()) as f32
        } else {
            1.0
        };
        Ok(s)
    }

    fn next_superframe(&mut self) -> Result<(), TxError> {
        let k = self.sf_done;
        let nbits = self.p.input_bits();
        let mut msc = Vec::with_capacity(FRAMES_PER_SUPERFRAME * self.p.n_mux);
        for f in 0..FRAMES_PER_SUPERFRAME {
            let mut bits = self
                .frames
                .get(k * FRAMES_PER_SUPERFRAME + f)
                .cloned()
                .unwrap_or_default();
            bits.resize(nbits, 0);
            let cells = encode_frame(&self.p, &bits)
                .ok_or_else(|| TxError::Settings("trama MSC".into()))?;
            msc.extend(
                self.il
                    .push(&cells)
                    .ok_or_else(|| TxError::Settings("interleaver".into()))?,
            );
        }
        self.rows = superframe_cells(&self.map, &self.fac, &msc);
        self.row = 0;
        self.sf_done += 1;
        Ok(())
    }

    /// Prossimo blocco (un simbolo OFDM; l'ultimo e' la coda del filtro); `None` alla fine.
    pub fn next_block(&mut self) -> Option<Vec<f32>> {
        if self.row >= self.rows.len() {
            if self.sf_done < self.superframes {
                self.next_superframe().ok()?;
            } else {
                let bp = self.bp.as_mut().filter(|_| !self.flushed)?;
                self.flushed = true;
                let tail = bp.flush();
                return Some(self.finish(tail));
            }
        }
        let raw = self
            .shaper
            .symbol(&self.rows[self.row], self.norm, self.clip);
        self.row += 1;
        let x = match self.bp.as_mut() {
            Some(bp) => bp.process(&raw),
            None => raw,
        };
        Some(self.finish(x))
    }

    fn finish(&mut self, mut x: Vec<f32>) -> Vec<f32> {
        for v in x.iter_mut() {
            let y = *v * self.gain;
            *v = if y > self.peak {
                self.clamped += 1;
                self.peak
            } else if y < -self.peak {
                self.clamped += 1;
                -self.peak
            } else {
                y
            };
        }
        self.done += x.len();
        x
    }

    /// Riempie `out` (qualunque misura); restituisce i campioni scritti, meno di `out.len()`
    /// solo alla fine della trasmissione.
    pub fn fill(&mut self, out: &mut [f32]) -> usize {
        let mut w = 0usize;
        while w < out.len() {
            if self.pending_pos >= self.pending.len() {
                match self.next_block() {
                    Some(b) => {
                        self.pending = b;
                        self.pending_pos = 0;
                    }
                    None => break,
                }
            }
            let n = (self.pending.len() - self.pending_pos).min(out.len() - w);
            out[w..w + n].copy_from_slice(&self.pending[self.pending_pos..self.pending_pos + n]);
            self.pending_pos += n;
            w += n;
        }
        w
    }

    /// Campioni gia' prodotti e totali.
    pub fn samples_done(&self) -> usize {
        self.done
    }
    pub fn total_samples(&self) -> usize {
        self.total
    }
    /// Avanzamento fra 0 e 1.
    pub fn progress(&self) -> f64 {
        if self.total == 0 {
            1.0
        } else {
            (self.done as f64 / self.total as f64).min(1.0)
        }
    }
    /// Campioni fermati dal limite di sicurezza (dovrebbero restare pochissimi).
    pub fn clamped(&self) -> usize {
        self.clamped
    }
}

impl Iterator for TxStream {
    type Item = Vec<f32>;
    fn next(&mut self) -> Option<Vec<f32>> {
        self.next_block()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::qam;

    /// MER (dB) delle celle dopo la limitazione, su simboli casuali di una supertrama.
    fn mer_after_clip(mode: RobustnessMode, msc: MscCoding, crest: f32) -> (f64, f64) {
        let map = CellMap::new(mode, SpectrumOccupancy::So1);
        let sh = Shaper::new(&map);
        let mut seed = 12345u32;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed & 7) as u8
        };
        let bpa = qam::bits_per_axis(msc);
        let mask = (1u8 << bpa) - 1;
        let (mut ps, mut pe, mut peak2, mut mean2) = (0f64, 0f64, 0f64, 0f64);
        let nsym = 40;
        for _ in 0..nsym {
            let cells: Vec<Complex32> = (0..map.num_carriers())
                .map(|_| qam::map_point(msc, rnd() & mask, rnd() & mask))
                .collect();
            let p: f32 = cells.iter().map(|c| c.norm_sqr()).sum();
            let norm = 1.0 / p.sqrt();
            let a = 10f32.powf(crest / 20.0) / std::f32::consts::SQRT_2;
            let z = sh.useful(&cells, norm, Some(a));
            for v in &z {
                peak2 = peak2.max(f64::from(v.norm_sqr()));
                mean2 += f64::from(v.norm_sqr()) / z.len() as f64 / nsym as f64;
            }
            let mut f = z.clone();
            sh.fft.process(&mut f);
            for (i, c) in cells.iter().enumerate() {
                let bin = (map.kmin + i as i32).rem_euclid(sh.n as i32) as usize;
                let got = f[bin] / (sh.n as f32 * norm);
                ps += f64::from(c.norm_sqr());
                pe += f64::from((got - c).norm_sqr());
            }
        }
        // cresta della parte reale: inviluppo di picco contro valore efficace reale
        let crest_real = 10.0 * (peak2 / (mean2 / 2.0)).log10();
        (10.0 * (ps / pe).log10(), crest_real)
    }

    #[test]
    fn limitazione_della_cresta_e_mer() {
        for (msc, need) in [
            (MscCoding::Qam4, 15.0),
            (MscCoding::Qam16, 21.0),
            (MscCoding::Qam64, 27.0),
        ] {
            let crest = default_crest(msc);
            let (mer, cr) = mer_after_clip(RobustnessMode::B, msc, crest);
            let (_, free) = mer_after_clip(RobustnessMode::B, msc, NO_LIMIT_DB + 10.0);
            eprintln!("{msc:?}: cresta {free:.1} -> {cr:.1} dB, MER {mer:.1} dB");
            assert!(mer > need, "{msc:?} MER {mer:.1}");
            assert!(cr < crest as f64 + 2.0, "{msc:?} cresta {cr:.1}");
            assert!(free > cr + 1.5, "{msc:?} senza limite {free:.1}");
        }
    }

    #[test]
    fn bordi_del_filtro_contengono_le_portanti() {
        for mode in RobustnessMode::ALL {
            for occ in SpectrumOccupancy::ALL {
                let (lo, hi) = carrier_band_hz(mode, occ);
                let (a, b) = bandpass_edges_hz(mode, occ);
                assert!(a < lo - 100.0 && b > hi + 100.0);
                assert!(b < 3_100.0, "{mode:?} {occ:?} {b}");
            }
        }
    }

    #[test]
    fn durata_esatta() {
        let cfg = TxConfig {
            callsign: "IU3ABC".into(),
            run_in: 4,
            run_out: 2,
            ..TxConfig::default()
        };
        let data = vec![7u8; 1500];
        let plan = TxPlan::from_file(&cfg, "IU3ABC.jp2", &data).unwrap();
        let est = estimate_seconds(&cfg, "IU3ABC.jp2", data.len()).unwrap();
        assert!(
            (plan.seconds() - est).abs() < 1e-9,
            "{} {}",
            plan.seconds(),
            est
        );
        let mut tx = plan.start().unwrap();
        let mut n = 0usize;
        let mut buf = vec![0f32; 1234];
        loop {
            let w = tx.fill(&mut buf);
            n += w;
            if w < buf.len() {
                break;
            }
        }
        assert_eq!(n, plan.total_samples());
        assert!((tx.progress() - 1.0).abs() < 1e-12);
        // due passate: il corpo una volta in piu'
        let two = TxPlan::from_file(
            &TxConfig {
                passes: 2,
                ..cfg.clone()
            },
            "IU3ABC.jp2",
            &data,
        )
        .unwrap();
        assert!(two.frames().len() > plan.frames().len() + plan.body_segments() - 1);
        assert_eq!(cfg.bits_per_second().map(|b| b > 1000.0), Some(true));
    }

    #[test]
    fn byte_massimi_nel_tempo() {
        for (msc, rs) in [
            (MscCoding::Qam4, Some(RsType::Rs4)),
            (MscCoding::Qam64, None),
        ] {
            let cfg = TxConfig {
                callsign: "IU3ABC".into(),
                msc,
                rs,
                ..TxConfig::default()
            };
            let n = max_bytes(&cfg, "IU3ABC.jp2", 60.0).unwrap();
            assert!(n > 100, "{msc:?}: {n}");
            assert!(estimate_seconds(&cfg, "IU3ABC.jp2", n).unwrap() <= 60.0);
            assert!(estimate_seconds(&cfg, "IU3ABC.jp2", n + 1).unwrap() > 60.0);
        }
    }

    #[test]
    fn bsr_di_un_altro_oggetto_rifiutato() {
        let cfg = TxConfig {
            callsign: "IU3ABC".into(),
            ..TxConfig::default()
        };
        let plan = TxPlan::from_file(&cfg, "IU3ABC.jp2", &[1u8; 3000]).unwrap();
        let ok = bsr::build(
            plan.transport_id(),
            plan.segment_size(),
            &[1, 2],
            true,
            None,
        )
        .unwrap();
        let again = plan.repeat(&ok).unwrap();
        assert!(again.frames().len() < plan.frames().len());
        let other = bsr::build(
            plan.transport_id() ^ 1,
            plan.segment_size(),
            &[1],
            true,
            None,
        )
        .unwrap();
        assert!(matches!(plan.repeat(&other), Err(TxError::Bsr(_))));
        let size = bsr::build(
            plan.transport_id(),
            plan.segment_size() + 1,
            &[1],
            true,
            None,
        )
        .unwrap();
        assert!(matches!(plan.repeat(&size), Err(TxError::Bsr(_))));
        assert!(plan.repeat("rumore").is_err());
    }
}
