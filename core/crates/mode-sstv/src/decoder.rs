//! Decodificatore a flusso: VIS, poi l'immagine gruppo per gruppo con inseguimento del sincronismo e correzione dell'inclinazione.
//!
//! Lo schema segue `sstvrx.cpp`, `syncprocessor.cpp` e `modes/*.cpp` di QSSTV (Johan Maes ON4QZ, GPL): posizione di ogni sincronismo
//! misurata riga per riga, retta dei sincronismi (orologio vero di chi trasmette) usata per collocare i pixel, e alla fine l'immagine
//! ridisegnata con la retta definitiva, cosi' l'inclinazione sparisce anche dalle prime righe.
//!
//! Il modo arriva dal VIS o, senza VIS, dal periodo delle righe ([`crate::syncdetect`], come il modo automatico di MMSSTV). Una volta
//! agganciato, il modo resta fino alla fine dell'immagine: un VIS che arriva mentre le righe hanno ancora il sincronismo si ignora (come
//! MMSSTV, che durante la ricezione non guarda il VIS), e ne apre una nuova solo se l'immagine in corso ha perso il sincronismo da
//! almeno [`NEW_VIS_AFTER_S`] secondi. Dopo l'immagine si legge l'FSK ID ([`crate::fskid`]).

use std::collections::VecDeque;

use crate::{
    RgbImage,
    color::{hz_to_value, to_u8, yuv_to_rgb},
    demod::{FmDemod, RATE, product_to_hz},
    fskid::FskIdDetector,
    modes::{Chan, Family, ModeSpec, SegKind, SstvMode},
    syncdetect::{SyncDetector, SyncHit},
    vis::{VisDetector, VisHit},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecoderConfig {
    /// Solo questo modo (gli altri VIS si ignorano).
    pub lock: Option<SstvMode>,
    /// Correzione manuale della sintonia (Hz): si somma a quella stimata dal VIS quando si parte senza VIS.
    pub offset_hz: f32,
    /// Correzione manuale dell'orologio di chi trasmette, in parti per milione.
    pub slant_ppm: f32,
    /// Senza VIS il modo si riconosce dal periodo delle righe.
    pub auto_sync: bool,
    /// Squelch (0..100, 0 = spento): un'immagine parte da sola (VIS o periodo delle righe) solo se il livello del segnale
    /// ([`crate::squelch::SignalMeter`]) arriva alla soglia. La partenza a mano e l'immagine gia' in corso non ne risentono.
    pub squelch: f32,
}

impl Default for DecoderConfig {
    fn default() -> Self {
        DecoderConfig { lock: None, offset_hz: 0.0, slant_ppm: 0.0, auto_sync: true, squelch: 0.0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedImage {
    pub mode: SstvMode,
    pub image: RgbImage,
    /// Parte dei gruppi con un sincronismo trovato (0-1).
    pub sync_quality: f32,
    pub offset_hz: f32,
    /// Scarto dell'orologio misurato (ppm).
    pub clock_ppm: f32,
    /// Tutte le righe ricevute.
    pub complete: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DecoderEvent {
    /// `forced`: avviata a mano; `by_sync`: riconosciuta dal periodo delle righe, senza VIS.
    Started { mode: SstvMode, offset_hz: f32, forced: bool, by_sync: bool },
    /// Righe dell'immagine in corso aggiornate (vedi [`Decoder::current`]).
    Rows { first: u32, count: u32 },
    Finished(DecodedImage),
    /// Ricezione interrotta senza abbastanza righe da salvare.
    Lost,
    /// Il nominativo in FSK dopo l'immagine (formato di MMSSTV).
    FskId(String),
}

/// Valori di un gruppo (0-255 per canale).
#[derive(Clone, Debug, Default)]
struct GroupVals {
    r: Vec<f32>,
    g: Vec<f32>,
    b: Vec<f32>,
    y0: Vec<f32>,
    y1: Vec<f32>,
    v: Vec<f32>,
    u: Vec<f32>,
    /// Robot 36: la crominanza di questa riga e' B-Y.
    alt_is_u: bool,
}

struct Rx {
    spec: &'static ModeSpec,
    /// Prodotti del discriminatore, uno per campione.
    buf: Vec<[f32; 2]>,
    /// Scarto di sintonia attuale, inseguito sul tono del sincronismo (AFC).
    offset: f32,
    /// Scarto con cui e' stato letto ogni gruppo: il ridisegno finale non ricolora le righe di prima di un colpo di VFO.
    offsets: Vec<Option<f32>>,
    /// Ampiezza media dei prodotti nei sincronismi trovati: un riaggancio deve avere un tono forte quanto il segnale, non il fruscio.
    sync_mag: f32,
    /// Nuova sintonia vista in un solo sincronismo: diventa buona solo se il sincronismo dopo la conferma.
    retune: Option<f32>,
    /// Scarto misurato all'avvio da VIS o da piu' impulsi concordi: l'AFC non se ne allontana oltre `AFC_SPAN_HZ` (un tratto nero a 1500 Hz
    /// si confonde con un sincronismo spostato di +300 Hz e la sintonia, inseguendolo, scappava; con il segnale forte non serve piu').
    anchor: Option<f32>,
    /// Scarto con cui la ricezione e' partita: il riaggancio della sintonia non se ne allontana oltre `RETUNE_FROM_START_HZ`, a passi o no.
    origin: f32,
    /// Campioni per gruppo attesi (con la correzione manuale).
    b0: f64,
    syncs: Vec<(f64, f64)>,
    fit: (f64, f64),
    next_group: u32,
    groups: Vec<Option<GroupVals>>,
    image: RgbImage,
    missed: u32,
    /// Sincronismi visti, compresi quelli deboli al loro posto (che non correggono la retta): dice se l'immagine c'e' ancora quando arriva
    /// un VIS nuovo.
    seen: u32,
    /// Quanto il sincronismo si e' visto nelle ultime righe (media mobile: 1 sincronismo pieno, 1/2 debole, 0 perso). Le righe di solo
    /// fruscio contano come perse solo se poi il segnale torna (evanescenza): durante un buco dice com'era il segnale prima.
    strength: f32,
    /// Costanza media dell'inviluppo nelle ultime righe con segnale (media mobile, 1 segnale pulito). Un segnale rumoroso ma continuo sta
    /// poco sopra la soglia del fruscio: un tratto un po' piu' sporco non e' la stazione che ha smesso (#218).
    steadiness: f32,
    /// Primo gruppo letto sul ritmo di riga senza sincronismo da piu' righe (#145): diventa buono quando il sincronismo ricompare; se
    /// non ricompare (fine della trasmissione) le righe da qui in poi non entrano nell'immagine salvata.
    guess_from: Option<u32>,
    /// Gruppi di fila senza sincronismo e senza segnale SSTV (fruscio o silenzio): non si disegnano e a [`END_QUIET_GROUPS`] la
    /// ricezione si chiude, come MixW quando la stazione smette di trasmettere.
    quiet: u32,
    phase_known: bool,
    /// Partita dal periodo delle righe, senza VIS: finche' i sincronismi trovati sono pochi puo' essere rumore.
    auto_sync: bool,
}

/// Quanti secondi di fila senza sincronismo chiudono la ricezione. Un'interruzione piu' breve (evanescenza, disturbo, un VFO girato) non chiude
/// l'immagine: le righe di quel tratto restano nere e quelle dopo vanno al loro posto, come in MMSSTV (prima bastavano 6 secondi e al ritorno
/// del segnale l'immagine ripartiva dall'alto del visore, segnalazione di ON7KEC, #93). Vale per le righe che hanno ancora un segnale SSTV:
/// senza segnale (fruscio o silenzio) la ricezione si chiude dopo [`END_QUIET_GROUPS`] gruppi.
const MAX_LOST_S: f64 = 30.0;
/// ...ma negli ultimi tratti dell'immagine (dal 90 %) bastano 6 secondi: il segnale e' quasi certamente finito (la trasmissione e' stata presa a
/// meta' o si e' fermata prima della fine) e l'immagine si chiude e si salva subito, come prima.
const MAX_LOST_END_S: f64 = 6.0;
/// Un'immagine partita senza VIS con meno di questi sincronismi trovati non e' ancora confermata...
const UNCONFIRMED_SYNCS: usize = 6;
/// ...e senza sincronismo da questi secondi si lascia (il riconoscimento era sul rumore), invece dei 30 s di un'interruzione vera.
const UNCONFIRMED_LOST_S: f64 = 4.0;
/// Parte minima dell'immagine per salvarla quando la ricezione si interrompe.
const MIN_SAVE: f32 = 0.3;
/// Un VIS nuovo chiude l'immagine in corso solo se questa e' senza sincronismo da tanto: una trasmissione nuova ha comunque davanti
/// 1,7 s di toni di calibrazione, leader e VIS, mentre un falso VIS in mezzo a un disturbo arriva con il sincronismo appena perso.
pub const NEW_VIS_AFTER_S: f64 = 3.0;
/// Secondi di audio tenuti in memoria (prodotti del discriminatore): l'immagine riconosciuta senza VIS riparte dal primo sincronismo
/// usato, e un VIS rimasto in attesa puo' ancora partire dal suo punto.
const HISTORY_S: usize = 8;

/// Passo della correzione di sintonia a mano: un livello del segnale memorizzato (1/128 del tratto 1100-2700 Hz).
pub const TUNE_STEP_HZ: f32 = 6.25;
/// Passi massimi della correzione a mano (±200 Hz).
pub const TUNE_MAX_STEPS: i32 = 32;
/// Cassetti dell'istogramma dei livelli: livello 128 = 1900 Hz, [`TUNE_STEP_HZ`] per livello (da 1100 a 2700 Hz).
pub const HIST_BINS: usize = 256;
/// Tetto di ogni cassetto: l'istogramma dice dove sta il segnale, non quanto ce n'e'.
pub const HIST_CAP: u16 = 40;
/// Campioni mediati per ogni valore dell'istogramma (1 ms, circa due pixel dei modi piu' veloci).
const HIST_BLOCK: usize = 12;
/// Ogni quanti campioni i cassetti calano (8 ms, di 2: un blocco pieno si svuota in 160 ms e la curva segue il segnale a vista).
const HIST_DECAY: usize = RATE as usize / 125;

/// Livello del segnale memorizzato (0-255) per una frequenza: 1900 Hz = 128.
pub fn hz_to_level(f: f32) -> f32 {
    128.0 + (f - 1900.0) / TUNE_STEP_HZ
}

/// Istogramma dei livelli degli ultimi secondi: ogni valore riempie un triangolo di sette cassetti (1, 2, 3, 4, 3, 2, 1) centrato
/// sul suo livello; i cassetti hanno un tetto e calano di 2 ogni [`HIST_DECAY`] campioni (8 ms).
struct LevelHistogram {
    bins: [u16; HIST_BINS],
    acc: (f32, f32),
    n: usize,
    since_decay: usize,
}

impl LevelHistogram {
    fn new() -> LevelHistogram {
        LevelHistogram { bins: [0; HIST_BINS], acc: (0.0, 0.0), n: 0, since_decay: 0 }
    }

    fn push(&mut self, prods: &[[f32; 2]]) {
        for p in prods {
            self.acc.0 += p[0];
            self.acc.1 += p[1];
            self.n += 1;
            if self.n == HIST_BLOCK {
                let level = hz_to_level(product_to_hz(self.acc.0, self.acc.1)).round();
                self.acc = (0.0, 0.0);
                self.n = 0;
                if level.is_finite() && level > 2.0 && level < (HIST_BINS - 3) as f32 {
                    let c = level as usize;
                    for (k, w) in [1u16, 2, 3, 4, 3, 2, 1].into_iter().enumerate() {
                        let b = &mut self.bins[c + k - 3];
                        *b = b.saturating_add(w);
                    }
                }
            }
            self.since_decay += 1;
            if self.since_decay == HIST_DECAY {
                self.since_decay = 0;
                for b in &mut self.bins {
                    *b = if *b > HIST_CAP { HIST_CAP } else { b.saturating_sub(2) };
                }
            }
        }
    }

    fn values(&self) -> Vec<u8> {
        self.bins.iter().map(|&b| b.min(HIST_CAP) as u8).collect()
    }
}

pub struct Decoder {
    cfg: DecoderConfig,
    demod: FmDemod,
    vis: VisDetector,
    history: VecDeque<[f32; 2]>,
    total: u64,
    rx: Option<Rx>,
    scratch: Vec<f32>,
    products: Vec<[f32; 2]>,
    sync: SyncDetector,
    fsk: FskIdDetector,
    /// Un FSK ID letto mentre l'immagine aspettava ancora di chiudersi (le ultime righe senza sincronismo si contano in ritardo: nei
    /// modi lenti, o con l'immagine finita prima del previsto, l'ID e' gia' passato): si consegna appena l'immagine si chiude.
    held_call: Option<String>,
    /// Un VIS arrivato durante un'immagine con il sincronismo: (VIS, sincronismi e gruppi dell'immagine in quel momento).
    pending: Option<(VisHit, u32, u32)>,
    /// Correzione di sintonia a mano (Hz, multipla di [`TUNE_STEP_HZ`]); 0 = sintonia dell'AFC.
    tune_hz: f32,
    /// L'ultima immagine finita con il suo segnale: la correzione a mano la ridisegna anche dopo la fine.
    last: Option<Rx>,
    hist: LevelHistogram,
    meter: crate::squelch::SignalMeter,
}

/// Frequenza media fra le posizioni `t0` e `t1` (campioni frazionari: il campione n copre [n-0,5; n+0,5)): somma pesata dei
/// prodotti del discriminatore, poi l'angolo.
fn mean_between(buf: &[[f32; 2]], t0: f64, t1: f64) -> Option<f32> {
    if buf.is_empty() || t1 <= t0 {
        return None;
    }
    let first = (t0 + 0.5).floor().max(0.0) as usize;
    let last = ((t1 + 0.5).ceil() as usize).min(buf.len());
    let (mut re, mut im, mut weight) = (0.0f64, 0.0f64, 0.0f64);
    for (n, p) in buf.iter().enumerate().take(last).skip(first) {
        let lo = (n as f64 - 0.5).max(t0);
        let hi = (n as f64 + 0.5).min(t1);
        if hi > lo {
            re += f64::from(p[0]) * (hi - lo);
            im += f64::from(p[1]) * (hi - lo);
            weight += hi - lo;
        }
    }
    (weight > 0.0).then(|| product_to_hz(re as f32, im as f32))
}

impl Decoder {
    pub fn new(cfg: DecoderConfig) -> Decoder {
        Decoder {
            cfg,
            demod: FmDemod::new(),
            vis: VisDetector::new(cfg.offset_hz),
            history: VecDeque::with_capacity(RATE as usize * HISTORY_S),
            total: 0,
            rx: None,
            scratch: Vec::new(),
            products: Vec::new(),
            sync: SyncDetector::new(cfg.offset_hz),
            fsk: FskIdDetector::new(),
            held_call: None,
            pending: None,
            tune_hz: 0.0,
            last: None,
            hist: LevelHistogram::new(),
            meter: crate::squelch::SignalMeter::new(),
        }
    }

    /// Livello del segnale per lo squelch (0..100).
    pub fn signal(&self) -> f32 {
        self.meter.level()
    }

    /// Lo squelch e' chiuso: acceso e segnale sotto la soglia.
    fn squelch_closed(&self) -> bool {
        self.cfg.squelch > 0.0 && self.meter.level() < self.cfg.squelch
    }

    pub fn set_config(&mut self, cfg: DecoderConfig) {
        self.cfg = cfg;
        self.vis.set_manual_offset(cfg.offset_hz);
        self.sync.set_manual_offset(cfg.offset_hz);
        self.fsk.set_offset(cfg.offset_hz);
    }

    /// La correzione di sintonia a mano in Hz.
    pub fn tune_hz(&self) -> f32 {
        self.tune_hz
    }

    /// L'istogramma dei livelli degli ultimi secondi ([`HIST_BINS`] valori da 0 a [`HIST_CAP`]).
    pub fn histogram(&self) -> Vec<u8> {
        self.hist.values()
    }

    /// Imposta la correzione di sintonia a mano (passi da [`TUNE_STEP_HZ`], al piu' [`TUNE_MAX_STEPS`]) e ridisegna dal segnale
    /// conservato l'immagine in corso o, se non ce n'e', l'ultima finita, anche le righe gia' ricevute. Diversa da zero sostituisce
    /// l'AFC nella lettura dei pixel (l'AFC continua a inseguire il sincronismo per trovare le righe): cosi' i segni dell'istogramma,
    /// spostati della correzione, sono proprio i livelli letti. Ritorna il modo, l'immagine ridisegnata e se e' quella in corso.
    pub fn set_tune(&mut self, steps: i32) -> Option<(SstvMode, RgbImage, bool)> {
        self.tune_hz = steps.clamp(-TUNE_MAX_STEPS, TUNE_MAX_STEPS) as f32 * TUNE_STEP_HZ;
        let tune = self.tune_hz;
        let (rx, live) = match (&mut self.rx, &mut self.last) {
            (Some(rx), _) => (rx, true),
            (None, Some(rx)) => (rx, false),
            (None, None) => return None,
        };
        // come `finish`: solo le righe lette davvero, fino all'ultima; le righe senza segnale (interruzioni) restano nere e il tratto che
        // precede la chiusura non entra nell'immagine
        let groups = rx.spec.groups();
        let done = rx.groups.iter().rposition(Option::is_some).map_or(0, |last| last as u32 + 1).min(rx.next_group.min(groups));
        for g in 0..done {
            if rx.groups[g as usize].is_some() {
                let vals = decode_group(rx, g, tune);
                rx.groups[g as usize] = Some(vals);
            }
        }
        for g in 0..done {
            compose(rx, g);
        }
        let rows = (done * rx.spec.rows_per_group()).min(rx.spec.height);
        let mut image = rx.image.clone();
        if !live {
            image.data.truncate((image.width * rows * 3) as usize);
            image.height = rows;
        }
        Some((rx.spec.mode, image, live))
    }

    pub fn config(&self) -> DecoderConfig {
        self.cfg
    }

    pub fn level_db(&self) -> f32 {
        self.demod.level_db()
    }

    /// Modo e righe complete dell'immagine in corso.
    pub fn current(&self) -> Option<(SstvMode, &RgbImage, u32)> {
        self.rx.as_ref().map(|rx| (rx.spec.mode, &rx.image, (rx.next_group * rx.spec.rows_per_group()).min(rx.spec.height)))
    }

    pub fn sync_quality(&self) -> f32 {
        self.rx.as_ref().map_or(0.0, |rx| if rx.next_group == 0 { 0.0 } else { rx.syncs.len() as f32 / rx.next_group as f32 })
    }

    pub fn offset_hz(&self) -> Option<f32> {
        self.rx.as_ref().map(|rx| rx.offset)
    }

    pub fn is_receiving(&self) -> bool {
        self.rx.is_some()
    }

    /// Butta l'immagine in corso.
    pub fn cancel(&mut self) {
        self.rx = None;
        self.pending = None;
        self.held_call = None;
        self.vis.reset();
        self.sync.reset();
        self.fsk.reset();
    }

    /// Parte subito nel modo dato, senza VIS (la fase della riga si cerca dal primo sincronismo).
    pub fn force_start(&mut self, mode: SstvMode) -> DecoderEvent {
        let offset = self.cfg.offset_hz;
        self.rx = Some(self.new_rx(mode, offset, true));
        self.pending = None;
        DecoderEvent::Started { mode, offset_hz: offset, forced: true, by_sync: false }
    }

    fn new_rx(&self, mode: SstvMode, offset: f32, forced: bool) -> Rx {
        let spec = mode.spec();
        let b0 = spec.group_seconds() * f64::from(RATE) * (1.0 + f64::from(self.cfg.slant_ppm) * 1e-6);
        let a0 = spec.sync_offset() * f64::from(RATE);
        Rx {
            spec,
            buf: Vec::with_capacity((spec.image_seconds() * f64::from(RATE)) as usize + RATE as usize),
            offset,
            b0,
            syncs: Vec::new(),
            fit: (a0, b0),
            next_group: 0,
            groups: vec![None; spec.groups() as usize],
            offsets: vec![None; spec.groups() as usize],
            sync_mag: 0.0,
            retune: None,
            anchor: None,
            origin: offset,
            image: RgbImage { width: spec.width, height: spec.height, data: vec![0; (spec.width * spec.height * 3) as usize] },
            missed: 0,
            seen: 0,
            strength: 1.0,
            steadiness: 1.0,
            guess_from: None,
            quiet: 0,
            phase_known: !forced,
            auto_sync: false,
        }
    }

    /// Audio a 12 kHz in ingresso; ritorna quel che e' successo.
    pub fn push(&mut self, samples: &[f32]) -> Vec<DecoderEvent> {
        let mut events = Vec::new();
        self.meter.push(samples);
        let mut freqs = std::mem::take(&mut self.scratch);
        let mut prods = std::mem::take(&mut self.products);
        freqs.clear();
        prods.clear();
        self.demod.process_full(samples, &mut freqs, Some(&mut prods));
        self.hist.push(&prods);
        let first = self.total;
        self.total += freqs.len() as u64;
        let keep = RATE as usize * HISTORY_S;
        for &p in &prods {
            if self.history.len() == keep {
                self.history.pop_front();
            }
            self.history.push_back(p);
        }
        let lock = self.cfg.lock;
        let hit = self.vis.push(&freqs, first).filter(|h| lock.is_none_or(|m| m == h.mode));
        // senza un'immagine in corso si cerca il modo anche dal periodo delle righe
        let by_sync = if self.rx.is_none() && self.cfg.auto_sync { self.sync.push(&freqs, first, lock) } else { None };
        // squelch chiuso: i rivelatori continuano a lavorare, ma nessuna immagine parte da sola
        let (hit, by_sync) = if self.squelch_closed() { (None, None) } else { (hit, by_sync) };
        let call = self.fsk.push(&freqs);
        if let Some(rx) = &mut self.rx {
            rx.buf.extend_from_slice(&prods);
        }
        self.scratch = freqs;
        self.products = prods;

        if let Some(hit) = hit {
            match &self.rx {
                // il modo agganciato resta: il VIS aspetta di vedere se l'immagine in corso ha davvero smesso
                Some(rx) if !rx.lost_for(NEW_VIS_AFTER_S) => {
                    tracing::debug!("SSTV: VIS di {} durante la ricezione, in attesa", hit.mode.spec().name);
                    self.pending = Some((hit, rx.seen, rx.next_group));
                }
                _ => {
                    if let Some(ev) = self.finish(false) {
                        events.push(ev);
                    }
                    self.start_from_vis(hit, &mut events);
                }
            }
        } else if let Some(found) = by_sync {
            self.start_from_sync(found, &mut events);
        }
        self.advance(&mut events);
        self.check_pending(&mut events);
        // l'FSK ID vale dopo l'immagine (o con l'immagine ormai senza sincronismo), mai in mezzo alle righe
        if let Some(call) = call {
            self.held_call = Some(call);
        }
        if self.held_call.is_some()
            && self.rx.as_ref().is_none_or(|rx| rx.missed >= 4)
            && let Some(call) = self.held_call.take()
        {
            tracing::info!("SSTV: FSK ID {call}");
            events.push(DecoderEvent::FskId(call));
        }
        events
    }

    /// I prodotti in memoria a partire dal campione assoluto `start`, se ci sono ancora.
    fn history_since(&self, start: u64) -> Option<Vec<[f32; 2]>> {
        let hist_start = self.total - self.history.len() as u64;
        (start >= hist_start && start <= self.total).then(|| self.history.iter().skip((start - hist_start) as usize).copied().collect())
    }

    fn start_from_vis(&mut self, hit: VisHit, events: &mut Vec<DecoderEvent>) {
        let spec = hit.mode.spec();
        let start = hit.end_sample + (spec.lead_sync() * f64::from(RATE)).round() as u64;
        let mut rx = self.new_rx(hit.mode, hit.offset_hz, false);
        rx.anchor = Some(hit.offset_hz);
        // i campioni dopo il VIS gia' demodulati vengono dalla memoria
        if let Some(past) = self.history_since(start) {
            rx.buf.extend(past);
        }
        tracing::info!("SSTV: VIS di {} (scarto {:+.0} Hz)", spec.name, hit.offset_hz);
        events.push(DecoderEvent::Started { mode: hit.mode, offset_hz: hit.offset_hz, forced: false, by_sync: false });
        self.begin(rx, hit.offset_hz);
    }

    fn start_from_sync(&mut self, hit: SyncHit, events: &mut Vec<DecoderEvent>) {
        let spec = hit.mode.spec();
        // si parte poco prima dell'inizio della riga del primo sincronismo ancora in memoria; la fase la ritrova la prima riga
        let margin = (0.01 * f64::from(RATE)) as u64;
        let back = (spec.sync_offset() * f64::from(RATE)).round() as u64 + margin;
        let Some(past) = hit.syncs.iter().find_map(|&s| s.checked_sub(back).and_then(|start| self.history_since(start))) else { return };
        let mut rx = self.new_rx(hit.mode, hit.offset_hz, true);
        rx.anchor = Some(hit.offset_hz);
        rx.auto_sync = true;
        rx.buf.extend(past);
        tracing::info!("SSTV: {} riconosciuto dal periodo delle righe, senza VIS (scarto {:+.0} Hz)", spec.name, hit.offset_hz);
        events.push(DecoderEvent::Started { mode: hit.mode, offset_hz: hit.offset_hz, forced: false, by_sync: true });
        self.begin(rx, hit.offset_hz);
    }

    fn begin(&mut self, rx: Rx, offset: f32) {
        self.rx = Some(rx);
        self.last = None;
        self.pending = None;
        self.held_call = None;
        self.sync.reset();
        self.fsk.reset();
        self.fsk.set_offset(offset);
    }

    /// Il VIS rimasto in attesa. Se dopo il VIS l'immagine in corso ritrova il sincronismo (almeno tre righe, almeno meta' delle righe)
    /// era falso. Se invece per [`NEW_VIS_AFTER_S`] secondi le righe hanno il sincronismo al piu' una volta su quattro (qualche colpo
    /// a caso puo' venire dai sincronismi della trasmissione nuova), o l'immagine e' finita, la nuova parte dal punto del VIS, se e'
    /// ancora in memoria.
    fn check_pending(&mut self, events: &mut Vec<DecoderEvent>) {
        let Some((hit, seen_then, groups_then)) = self.pending else { return };
        if self.history_since(hit.end_sample).is_none() {
            self.pending = None;
            return;
        }
        match &self.rx {
            Some(rx) => {
                let found = rx.seen.saturating_sub(seen_then);
                let groups = rx.next_group.saturating_sub(groups_then);
                let seconds = f64::from(groups) * rx.spec.group_seconds();
                if found >= 3 && found * 2 >= groups {
                    tracing::debug!("SSTV: VIS di {} ignorato, l'immagine in corso continua", hit.mode.spec().name);
                    self.pending = None;
                    return;
                }
                if seconds < NEW_VIS_AFTER_S || found * 4 > groups {
                    return;
                }
                self.switch_to(hit, events);
            }
            None => self.switch_to(hit, events),
        }
    }

    /// Chiude l'immagine in corso e apre quella del VIS in attesa.
    fn switch_to(&mut self, hit: VisHit, events: &mut Vec<DecoderEvent>) {
        self.pending = None;
        if let Some(ev) = self.finish(false) {
            events.push(ev);
        }
        self.start_from_vis(hit, events);
        self.advance(events);
    }

    fn advance(&mut self, events: &mut Vec<DecoderEvent>) {
        let tune = self.tune_hz;
        let Some(rx) = &mut self.rx else { return };
        let mut first_row: Option<u32> = None;
        let mut last_row = 0;
        let groups = rx.spec.groups();
        let rate = f64::from(RATE);
        let sync_len = rx.spec.sync * rate;
        let margin = 0.02 * rate;
        while rx.next_group < groups {
            let g = rx.next_group;
            let (a, b) = rx.fit;
            let predicted = a + b * f64::from(g);
            let needed = if rx.phase_known { predicted + b + margin + sync_len } else { b * f64::from(g + 2) + margin };
            if (rx.buf.len() as f64) < needed {
                break;
            }
            measure_sync(rx, g);
            if rx.missed == 0 {
                rx.guess_from = None;
            }
            // senza sincronismo e senza segnale SSTV (la stazione ha smesso, resta il fruscio alzato dal CAG o il silenzio) la riga non si
            // disegna; dopo qualche gruppo cosi' la ricezione si chiude. Solo dopo il primo sincronismo buono: una partenza a mano aspetta
            // il segnale. Un buco di una o due righe (evanescenza) non chiude: le righe restano nere e il conteggio riparte col segnale
            if rx.missed > 0 && rx.sync_mag > 0.0 && !has_sstv_content(rx, g) {
                rx.quiet += 1;
                rx.next_group += 1;
                if rx.quiet_ended() {
                    break;
                }
                continue;
            }
            // un tratto di solo fruscio dopo il quale il segnale e' tornato era un'evanescenza: conta come righe perse
            if rx.quiet > 0 {
                rx.strength *= (1.0 - STRENGTH_ALPHA).powi(rx.quiet.min(64) as i32);
            }
            rx.quiet = 0;
            if let Some(env) = group_steadiness(rx, g) {
                rx.steadiness = (1.0 - STRENGTH_ALPHA) * rx.steadiness + STRENGTH_ALPHA * env;
            }
            let hit = match rx.missed {
                0 if rx.syncs.last().is_some_and(|s| s.0 == f64::from(g)) => 1.0,
                0 => 0.5,
                _ => 0.0,
            };
            rx.strength = (1.0 - STRENGTH_ALPHA) * rx.strength + STRENGTH_ALPHA * hit;
            // senza sincronismo da qualche riga la riga si legge comunque dove la mette il ritmo di riga (retta dei sincronismi buoni, con la
            // deriva misurata), se nella riga c'e' segnale: un impulso coperto da evanescenza o disturbo non lascia la riga nera (#145). Senza
            // segnale (silenzio) la riga resta nera; la posizione avanza comunque con l'orologio, cosi' al ritorno le righe vanno al loro posto
            if rx.missed >= 4 {
                if !has_signal(rx, g) {
                    rx.next_group += 1;
                    if rx.lost_for(rx.max_lost_s()) {
                        break;
                    }
                    continue;
                }
                rx.guess_from.get_or_insert(g);
            }
            if let Some(o) = rx.offsets.get_mut(g as usize) {
                *o = Some(rx.offset);
            }
            let vals = decode_group(rx, g, tune);
            rx.groups[g as usize] = Some(vals);
            let (r0, n) = compose(rx, g);
            first_row = Some(first_row.map_or(r0, |f: u32| f.min(r0)));
            last_row = last_row.max(r0 + n);
            rx.next_group += 1;
            if rx.lost_for(rx.max_lost_s()) {
                break;
            }
        }
        if let Some(first) = first_row {
            events.push(DecoderEvent::Rows { first, count: last_row - first });
        }
        let lost = rx.lost_for(rx.max_lost_s()) || rx.quiet_ended();
        if (rx.next_group >= groups || lost)
            && let Some(ev) = self.finish(true) {
                events.push(ev);
            }
    }

    /// Chiude la ricezione in corso: `Finished` se c'e' abbastanza immagine, altrimenti `Lost`.
    pub fn finish(&mut self, _natural: bool) -> Option<DecoderEvent> {
        let mut rx = self.rx.take()?;
        self.vis.reset();
        self.sync.reset();
        let groups = rx.spec.groups();
        // le righe lette sul ritmo di riga dopo l'ultimo sincronismo non sono state confermate: era la coda senza segnale
        if let Some(from) = rx.guess_from.take() {
            for g in rx.groups.iter_mut().skip(from as usize) {
                *g = None;
            }
        }
        // le righe dopo l'ultima letta davvero (il tratto senza segnale che precede la chiusura) non fanno parte dell'immagine: ne' per la parte
        // minima da salvare, ne' per l'altezza, ne' per dire che e' completa
        let done = rx.groups.iter().rposition(Option::is_some).map_or(0, |last| last as u32 + 1).min(rx.next_group.min(groups));
        let part = done as f32 / groups as f32;
        if part < MIN_SAVE || rx.syncs.len() < 3 {
            tracing::info!("SSTV: ricezione di {} interrotta ({:.0} %)", rx.spec.name, part * 100.0);
            return Some(DecoderEvent::Lost);
        }
        // ridisegno con la retta definitiva dei sincronismi
        // solo le righe lette davvero: quelle senza segnale (interruzioni) restano nere
        for g in 0..done {
            if rx.groups[g as usize].is_some() {
                let vals = decode_group(&rx, g, self.tune_hz);
                rx.groups[g as usize] = Some(vals);
            }
        }
        for g in 0..done {
            compose(&mut rx, g);
        }
        // le righe mai ricevute restano nere: si tagliano
        let rows = (done * rx.spec.rows_per_group()).min(rx.spec.height);
        let mut image = rx.image.clone();
        image.data.truncate((image.width * rows * 3) as usize);
        image.height = rows;
        let sync_quality = rx.syncs.len() as f32 / done.max(1) as f32;
        let clock_ppm = ((rx.fit.1 / (rx.spec.group_seconds() * f64::from(RATE)) - 1.0) * 1e6) as f32;
        tracing::info!("SSTV: immagine {} ricevuta, {} righe, sincronismo {:.0} %, orologio {:+.0} ppm, scarto {:+.0} Hz all'avvio e {:+.0} Hz alla fine", rx.spec.name, rows, sync_quality * 100.0, clock_ppm, rx.origin, rx.offset);
        let event = DecoderEvent::Finished(DecodedImage { mode: rx.spec.mode, image, sync_quality, offset_hz: rx.offset, clock_ppm, complete: done >= groups });
        self.last = Some(rx);
        Some(event)
    }
}

impl Rx {
    /// Dopo quanti secondi senza sincronismo si chiude la ricezione: tanti a meta' immagine (un'interruzione), pochi verso la fine.
    fn max_lost_s(&self) -> f64 {
        // senza VIS e con pochi sincronismi trovati e' quasi certamente un falso riconoscimento sul rumore: si lascia dopo pochi secondi
        if self.auto_sync && self.syncs.len() < UNCONFIRMED_SYNCS {
            return UNCONFIRMED_LOST_S;
        }
        if self.next_group * 10 >= self.spec.groups() * 9 { MAX_LOST_END_S } else { MAX_LOST_S }
    }

    /// Abbastanza gruppi di fila senza sincronismo e senza segnale SSTV: la trasmissione e' finita.
    /// Con un segnale forte che sparisce di colpo la trasmissione e' finita e si chiude subito. Con un segnale gia' debole (sincronismo
    /// visto poco nelle ultime righe) un tratto di solo fruscio e' quasi sempre un'evanescenza: un'immagine agganciata, lontana dalla fine,
    /// aspetta [`WEAK_END_QUIET_S`] secondi che il segnale torni. Lo stesso con un segnale rumoroso (inviluppo poco costante anche con il
    /// sincronismo visto in ogni riga): li' qualche riga piu' sporca scende sotto la soglia del fruscio senza che la stazione abbia smesso.
    fn quiet_ended(&self) -> bool {
        let confirmed = !self.auto_sync || self.syncs.len() >= UNCONFIRMED_SYNCS;
        let far_from_end = self.next_group * 10 < self.spec.groups() * 9;
        let weak = self.strength < WEAK_STRENGTH || self.steadiness < CLEAN_ENVELOPE;
        let need = if confirmed && far_from_end && weak { WEAK_END_QUIET_S } else { END_QUIET_S };
        self.quiet >= END_QUIET_GROUPS && f64::from(self.quiet) * self.spec.group_seconds() >= need
    }

    /// L'immagine e' senza sincronismo da almeno `seconds` secondi.
    fn lost_for(&self, seconds: f64) -> bool {
        self.missed >= 4 && f64::from(self.missed) * self.spec.group_seconds() >= seconds
    }
}

/// Nel tratto del gruppo `g` (posizione prevista dalla retta) c'e' segnale: ampiezza media dei prodotti almeno un decimo (-10 dB) di
/// quella dei sincronismi buoni. Il silenzio di un'interruzione non si disegna.
fn has_signal(rx: &Rx, g: u32) -> bool {
    if rx.sync_mag <= 0.0 {
        return false;
    }
    let (a, b) = rx.fit;
    let start = (a + b * f64::from(g) - rx.spec.sync_offset() * f64::from(RATE)).max(0.0) as usize;
    let end = ((start as f64 + b) as usize).min(rx.buf.len());
    if end <= start {
        return false;
    }
    let mag = rx.buf[start..end].iter().map(|p| p[0].hypot(p[1])).sum::<f32>() / (end - start) as f32;
    mag >= 0.1 * rx.sync_mag
}

/// Campioni di ogni blocco della misura dell'inviluppo (10 ms: l'evanescenza e il CAG sono piu' lenti).
const ENVELOPE_BLOCK: usize = 120;
/// Sotto questa costanza dell'inviluppo il tratto e' fruscio, non un segnale SSTV. Misure sulle prove (Martin 1, Scottie 1, PD 120,
/// Robot 36): segnale pulito 1,00, con rumore a 22 dB 0,99, debole a 10 dB 0,87-0,90; solo fruscio 0,50-0,58 a qualunque volume,
/// silenzio 0.
const MIN_ENVELOPE: f32 = 0.7;
/// Sopra questa costanza media (nelle ultime righe) il segnale e' pulito: se scende di colpo al fruscio la stazione ha smesso. Sotto
/// (segnale rumoroso, 0,70-0,80 nella registrazione di #218) il fruscio e il segnale si distinguono poco riga per riga.
const CLEAN_ENVELOPE: f32 = 0.85;
/// Peso di ogni riga nella media mobile del sincronismo visto (circa le ultime 5 righe).
const STRENGTH_ALPHA: f32 = 0.2;
/// Sotto questa media il segnale e' debole o a tratti: il sincronismo manca in piu' di una riga su sette (un segnale pulito sta a 1).
const WEAK_STRENGTH: f32 = 0.85;
/// Secondi di solo fruscio che chiudono un'immagine agganciata con segnale debole (evanescenza lunga), invece di [`END_QUIET_S`].
const WEAK_END_QUIET_S: f64 = 8.0;
/// Gruppi di fila senza sincronismo e senza segnale SSTV che chiudono la ricezione (la stazione ha smesso)...
const END_QUIET_GROUPS: u32 = 4;
/// ...e almeno questi secondi: nei modi veloci (righe da 150 ms) un buco di evanescenza di qualche riga non chiude l'immagine.
const END_QUIET_S: f64 = 1.0;

/// Costanza dell'inviluppo (0-1) dei prodotti del discriminatore, media sui blocchi da 10 ms: (Σ|p|)² / (n·Σ|p|²). Un segnale SSTV
/// e' modulato in frequenza, ad ampiezza costante (1); il fruscio filtrato ha l'inviluppo di Rayleigh (circa 0,5). Non dipende dal
/// volume: quando la stazione smette il CAG della radio alza il fruscio fino al livello del segnale, ma non lo rende costante.
fn envelope_steadiness(buf: &[[f32; 2]]) -> f32 {
    let (mut acc, mut total) = (0.0f32, 0u32);
    for block in buf.as_chunks::<ENVELOPE_BLOCK>().0 {
        let (s1, s2) = block.iter().fold((0.0f32, 0.0f32), |(a, b), p| {
            let m = p[0].hypot(p[1]);
            (a + m, b + m * m)
        });
        total += 1;
        if s2 > 0.0 && s2.is_finite() {
            acc += s1 * s1 / (s2 * block.len() as f32);
        }
    }
    if total == 0 { 0.0 } else { acc / total as f32 }
}

/// Nel tratto del gruppo `g` (posizione prevista dalla retta) c'e' un segnale SSTV: inviluppo costante come quello di una portante
/// modulata in frequenza. Il fruscio (anche forte) e il silenzio no.
fn has_sstv_content(rx: &Rx, g: u32) -> bool {
    group_steadiness(rx, g).is_some_and(|e| e >= MIN_ENVELOPE)
}

/// Costanza dell'inviluppo nel tratto del gruppo `g` (posizione prevista dalla retta), se il tratto e' gia' in memoria.
fn group_steadiness(rx: &Rx, g: u32) -> Option<f32> {
    let (a, b) = rx.fit;
    let start = (a + b * f64::from(g) - rx.spec.sync_offset() * f64::from(RATE)).max(0.0) as usize;
    let end = ((start as f64 + b) as usize).min(rx.buf.len());
    (end > start).then(|| envelope_steadiness(&rx.buf[start..end]))
}

/// Cerca il sincronismo del gruppo `g` vicino alla posizione prevista e aggiorna la retta.
fn measure_sync(rx: &mut Rx, g: u32) {
    let rate = f64::from(RATE);
    let len = (rx.spec.sync * rate).round().max(1.0) as usize;
    let (a, b) = rx.fit;
    let gf = f64::from(g);
    let (lo, hi) = if rx.phase_known {
        let p = a + b * gf;
        let w = if rx.syncs.len() < 4 { 0.015 * rate } else { 0.006 * rate };
        ((p - w).max(0.0) as usize, (p + w) as usize)
    } else {
        let s = (b * gf).max(0.0) as usize;
        (s, s + b as usize)
    };
    let end = (hi + len + 1).min(rx.buf.len());
    if end <= lo + len {
        rx.missed += 1;
        return;
    }
    let window = &rx.buf[lo..end];
    let (mut score, mut best_at) = sync_score(window, len, rx.offset);
    if score < 0.6 {
        // il tono del sincronismo non e' dove ce lo si aspetta: forse la sintonia si e' spostata (VFO girato, deriva). Si cerca il
        // tratto piu' basso della finestra, lungo quanto il sincronismo, e se e' un sincronismo pulito con il nuovo scarto si riaggancia.
        let strong = |m: f32| rx.sync_mag > 0.0 && m >= 0.4 * rx.sync_mag;
        if let Some(moved) = lowest_run_offset(window, len).filter(|&(o, m)| (o - rx.offset).abs() <= MAX_RETUNE_HZ && (o - rx.origin).abs() <= RETUNE_FROM_START_HZ && o.abs() <= MAX_OFFSET_HZ && strong(m)).map(|(o, _)| o) {
            let (s2, at2) = sync_score(window, len, moved);
            // un sincronismo vero, anche con la sintonia girata, cade dove lo vuole il ritmo di riga: un tratto scuro dell'immagine
            // (nero a 1500 Hz, +300 Hz sopra il sincronismo) in un punto qualsiasi della finestra non deve far saltare la sintonia
            let in_rhythm = !rx.phase_known || rx.syncs.len() < 4 || ((lo + at2) as f64 - (a + b * gf)).abs() <= WEAK_SYNC_WINDOW_S * rate;
            if s2 >= 0.75 && in_rhythm {
                if rx.retune.is_some_and(|r| (r - moved).abs() <= 40.0) {
                    tracing::info!("SSTV: sintonia spostata da {:+.0} a {:+.0} Hz, riagganciato (riga {})", rx.offset, moved, g);
                    rx.offset = moved;
                    rx.anchor = Some(moved);
                    score = s2;
                    best_at = at2;
                } else {
                    // alla fine della trasmissione l'ultimo tratto di riga puo' sembrare un sincronismo spostato: serve una conferma
                    rx.retune = Some(moved);
                }
            } else {
                rx.retune = None;
            }
        } else {
            rx.retune = None;
        }
    }
    if score < 0.6 {
        // sincronismo debole proprio dove lo mette il ritmo di riga: l'immagine c'e' ancora (segnale debole), ma la retta non si tocca. Non
        // con una nuova sintonia in prova (VFO girato): li' conta la conferma del riaggancio
        if rx.retune.is_none() && weak_sync_in_place(rx, g, len) {
            rx.missed = 0;
            rx.seen += 1;
        } else {
            rx.missed += 1;
        }
        return;
    }
    rx.missed = 0;
    rx.seen += 1;
    rx.retune = None;
    let pos = (lo + best_at) as f64;
    let run = &window[best_at..best_at + len];
    let mag = run.iter().map(|p| p[0].hypot(p[1])).sum::<f32>() / len as f32;
    let (sr, si) = run.iter().fold((0.0f32, 0.0f32), |(r, i), p| (r + p[0], i + p[1]));
    let coherence = f64::from(sr.hypot(si) / (mag * len as f32).max(1e-12));
    // AFC: il centro del sincronismo dice dov'e' davvero il 1200 Hz. Solo con un tono pulito e forte quanto il segnale: un
    // sincronismo "trovato" nel fruscio (fine della trasmissione, evanescenza) non deve trascinare la sintonia.
    let clean = coherence >= MIN_COHERENCE && (rx.sync_mag == 0.0 || mag >= 0.4 * rx.sync_mag);
    if clean {
        let l = len as f64;
        // la sintonia si muove solo con un sincronismo BUONO: uno mediocre (somiglianza fra la soglia di accettazione e AFC_MIN_SCORE,
        // tipico del segnale debole o con evanescenza) vale per la posizione della riga ma la sua frequenza e' sporcata da pezzi di
        // riga a 1500 Hz e spinge la sintonia sempre verso l'alto, riga dopo riga, fino al limite (+100 Hz nelle immagini di Luc, #244)
        let steer = score >= AFC_MIN_SCORE;
        if let Some(f) = mean_between(&rx.buf, pos + l * 0.2, pos + l * 0.8).filter(|_| steer) {
            let err = f - SYNC_HZ - rx.offset;
            if err.abs() <= MAX_RETUNE_HZ {
                let gain = if err.abs() > 30.0 { 0.6 } else { AFC_GAIN };
                let (lo, hi) = rx.anchor.map_or((-MAX_OFFSET_HZ, MAX_OFFSET_HZ), |a| ((a - AFC_SPAN_HZ).max(-MAX_OFFSET_HZ), (a + AFC_SPAN_HZ).min(MAX_OFFSET_HZ)));
                rx.offset = (rx.offset + gain * err).clamp(lo, hi);
            }
        }
        rx.sync_mag = if rx.sync_mag == 0.0 { mag } else { 0.9 * rx.sync_mag + 0.1 * mag };
    } else if coherence >= MIN_COHERENCE && rx.phase_known && (pos - (a + b * gf)).abs() <= WEAK_SYNC_WINDOW_S * rate {
        // tono pulito al suo posto ma molto piu' debole: il livello e' sceso (evanescenza, CAG, volume d'ingresso). La misura del livello lo
        // segue piano, altrimenti dopo un calo il segnale vero sembrerebbe silenzio per sempre
        rx.sync_mag = 0.8 * rx.sync_mag + 0.2 * mag;
    }
    if !rx.phase_known {
        rx.phase_known = true;
        rx.fit = (pos - rx.b0 * gf, rx.b0);
    }
    rx.syncs.push((gf, pos));
    refit(rx);
}

/// Tolleranza (secondi) sulla posizione di un sincronismo debole rispetto al ritmo di riga.
const WEAK_SYNC_WINDOW_S: f64 = 0.003;
/// Somiglianza minima di un sincronismo debole. Nel fruscio, alla posizione prevista, si resta sotto (il massimo su tutta la riga sta
/// intorno a 0,2-0,4 e cade lontano dal posto giusto).
const WEAK_SYNC_SCORE: f32 = 0.45;

/// Con un'immagine gia' agganciata (VIS o abbastanza sincronismi) c'e' un sincronismo debole esattamente dove lo vuole la retta: con un
/// segnale debole il rumore abbassa la somiglianza sotto la soglia piena, ma la posizione resta quella giusta riga dopo riga
fn weak_sync_in_place(rx: &Rx, g: u32, len: usize) -> bool {
    if !rx.phase_known || rx.syncs.len() < 3 || (rx.auto_sync && rx.syncs.len() < UNCONFIRMED_SYNCS) {
        return false;
    }
    let rate = f64::from(RATE);
    let p = rx.fit.0 + rx.fit.1 * f64::from(g);
    let w = WEAK_SYNC_WINDOW_S * rate;
    let lo = (p - w).max(0.0) as usize;
    let end = ((p + w) as usize + len + 1).min(rx.buf.len());
    // e nella riga c'e' un segnale SSTV (inviluppo costante): nel fruscio o nel silenzio dopo la fine un punteggio cosi' capita per caso
    end > lo + len && sync_score(&rx.buf[lo..end], len, rx.offset).0 >= WEAK_SYNC_SCORE && has_sstv_content(rx, g)
}

/// Frequenza del sincronismo.
const SYNC_HZ: f32 = 1200.0;
/// Guadagno dell'inseguimento della sintonia per ogni sincronismo (passi piccoli: il rumore di un solo impulso non sposta i colori).
const AFC_GAIN: f32 = 0.25;
/// Somiglianza minima di un sincronismo perche' la sua frequenza muova la sintonia (l'AFC). Sotto, il sincronismo serve solo alla posizione.
const AFC_MIN_SCORE: f32 = 0.8;
/// Spostamento massimo della sintonia accettato fra un sincronismo e il successivo.
const MAX_RETUNE_HZ: f32 = 300.0;
/// Quanto l'AFC puo' allontanarsi dallo scarto misurato all'avvio (Hz): la deriva vera in una immagine e' di poche decine di Hz.
const AFC_SPAN_HZ: f32 = 100.0;
/// Quanto il riaggancio (VFO girato) puo' allontanare la sintonia dallo scarto di partenza: a passi da 300 Hz il limite dell'AFC si aggirava (#244).
const RETUNE_FROM_START_HZ: f32 = 150.0;
/// Scarto massimo di sintonia (come la correzione manuale).
const MAX_OFFSET_HZ: f32 = 400.0;

/// Miglior posizione del sincronismo lungo `len` nella finestra e quanto somiglia a un sincronismo (0-1) con lo scarto `off`.
fn sync_score(window: &[[f32; 2]], len: usize, off: f32) -> (f32, usize) {
    if window.len() < len {
        return (0.0, 0);
    }
    // indicatore morbido: 1 a 1200 Hz, 0 dai 1450 Hz in su (il nero a 1500 Hz non conta)
    let mut prefix = Vec::with_capacity(window.len() + 1);
    prefix.push(0.0f32);
    let mut acc = 0.0;
    for p in window {
        let f = product_to_hz(p[0], p[1]);
        acc += ((1450.0 - (f - off)) / 200.0).clamp(0.0, 1.0);
        prefix.push(acc);
    }
    let (mut best, mut best_at) = (-1.0f32, 0usize);
    for s in 0..=(window.len() - len) {
        let v = prefix[s + len] - prefix[s];
        if v > best {
            best = v;
            best_at = s;
        }
    }
    (best / len as f32, best_at)
}

/// Scarto che porterebbe a 1200 Hz il tratto piu' basso della finestra lungo `len` (media pesata dei prodotti del discriminatore).
/// Ritorna anche l'ampiezza media dei prodotti nel tratto.
fn lowest_run_offset(window: &[[f32; 2]], len: usize) -> Option<(f32, f32)> {
    if window.len() < len || len == 0 {
        return None;
    }
    let mut re = vec![0.0f64; window.len() + 1];
    let mut im = vec![0.0f64; window.len() + 1];
    for (i, p) in window.iter().enumerate() {
        re[i + 1] = re[i] + f64::from(p[0]);
        im[i + 1] = im[i] + f64::from(p[1]);
    }
    let mut mag = vec![0.0f64; window.len() + 1];
    for (i, p) in window.iter().enumerate() {
        mag[i + 1] = mag[i] + f64::from(p[0]).hypot(f64::from(p[1]));
    }
    let (f, s) = (0..=(window.len() - len))
        .map(|s| (product_to_hz((re[s + len] - re[s]) as f32, (im[s + len] - im[s]) as f32), s))
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    // un tono fermo ha i prodotti tutti nella stessa direzione; il rumore no (dopo la fine della trasmissione non si riaggancia al fruscio)
    let sum = (re[s + len] - re[s]).hypot(im[s + len] - im[s]);
    let coherence = sum / (mag[s + len] - mag[s]).max(1e-12);
    let mean_mag = ((mag[s + len] - mag[s]) / len as f64) as f32;
    (coherence >= MIN_COHERENCE).then_some((f - SYNC_HZ, mean_mag))
}

/// Coerenza minima (|somma dei prodotti| / somma dei moduli) del tratto scelto per riagganciare la sintonia.
const MIN_COHERENCE: f64 = 0.85;

/// Retta dei sincronismi ai minimi quadrati, con gli scarti grandi tolti; la pendenza si stima solo con abbastanza punti.
fn refit(rx: &mut Rx) {
    let b0 = rx.b0;
    let fit_once = |pts: &[(f64, f64)]| -> (f64, f64) {
        let n = pts.len() as f64;
        let span = pts.last().map_or(0.0, |l| l.0) - pts.first().map_or(0.0, |f| f.0);
        if pts.len() >= 6 && span >= 8.0 {
            let (sx, sy) = pts.iter().fold((0.0, 0.0), |(x, y), p| (x + p.0, y + p.1));
            let (mx, my) = (sx / n, sy / n);
            let (mut num, mut den) = (0.0, 0.0);
            for p in pts {
                num += (p.0 - mx) * (p.1 - my);
                den += (p.0 - mx) * (p.0 - mx);
            }
            let b = if den > 0.0 { (num / den).clamp(b0 * 0.99, b0 * 1.01) } else { b0 };
            (my - b * mx, b)
        } else {
            let mut d: Vec<f64> = pts.iter().map(|p| p.1 - b0 * p.0).collect();
            d.sort_by(|x, y| x.total_cmp(y));
            (d.get(d.len() / 2).copied().unwrap_or(rx.fit.0), b0)
        }
    };
    let first = fit_once(&rx.syncs);
    let tol = 0.002 * f64::from(RATE);
    let kept: Vec<(f64, f64)> = rx.syncs.iter().copied().filter(|p| (p.1 - (first.0 + first.1 * p.0)).abs() <= tol).collect();
    rx.fit = if kept.len() >= 3 { fit_once(&kept) } else { first };
}

/// I valori dei canali del gruppo `g` letti con la retta attuale; `tune` diversa da zero e' la sintonia scelta a mano.
fn decode_group(rx: &Rx, g: u32, tune: f32) -> GroupVals {
    let spec = rx.spec;
    let rate = f64::from(RATE);
    let (a, b) = rx.fit;
    let scale = b / (spec.group_seconds() * rate);
    let mut t = a + b * f64::from(g) - spec.sync_offset() * rate * scale;
    let w = spec.width as usize;
    let off = if tune != 0.0 { tune } else { rx.offsets.get(g as usize).copied().flatten().unwrap_or(rx.offset) };
    let mut vals = GroupVals::default();
    for seg in spec.segments() {
        let dur = seg.dur * rate * scale;
        match seg.kind {
            SegKind::RobotSep => {
                // 1500 Hz = R-Y, 2300 Hz = B-Y (modeRobot1 di QSSTV legge la media della pausa)
                let f = mean_between(&rx.buf, t + dur * 0.2, t + dur * 0.8).map_or(1900.0, |f| f - off);
                vals.alt_is_u = f > 1900.0;
            }
            SegKind::Scan(chan) => {
                let px = dur / w as f64;
                let mut line = Vec::with_capacity(w);
                for i in 0..w {
                    let s = t + px * i as f64;
                    let f = mean_between(&rx.buf, s, s + px).unwrap_or(1500.0 + off);
                    line.push(hz_to_value(f - off));
                }
                match chan {
                    Chan::R => vals.r = line,
                    Chan::G => vals.g = line,
                    Chan::B => vals.b = line,
                    Chan::Y0 => vals.y0 = line,
                    Chan::Y1 => vals.y1 = line,
                    Chan::V => vals.v = line,
                    Chan::U => vals.u = line,
                    Chan::Alt => vals.v = line,
                }
            }
            SegKind::Tone(_) => {}
        }
        t += dur;
    }
    if spec.family == Family::Robot36 && vals.alt_is_u {
        vals.u = std::mem::take(&mut vals.v);
    }
    vals
}

/// Scrive nell'immagine le righe che il gruppo `g` completa; ritorna (prima riga, quante).
fn compose(rx: &mut Rx, g: u32) -> (u32, u32) {
    let spec = rx.spec;
    let w = spec.width as usize;
    let gray = vec![127.5f32; w];
    let put = |image: &mut RgbImage, row: u32, px: &dyn Fn(usize) -> [u8; 3]| {
        let base = (row * image.width * 3) as usize;
        for x in 0..w {
            let [r, g, b] = px(x);
            if let Some(dst) = image.data.get_mut(base + x * 3..base + x * 3 + 3) {
                dst.copy_from_slice(&[r, g, b]);
            }
        }
    };
    let Some(vals) = rx.groups.get(g as usize).cloned().flatten() else { return (g, 0) };
    let at = |v: &Vec<f32>, x: usize| v.get(x).copied().unwrap_or(127.5);
    match spec.family {
        Family::Martin | Family::Scottie | Family::Wraase => {
            put(&mut rx.image, g, &|x| [to_u8(at(&vals.r, x)), to_u8(at(&vals.g, x)), to_u8(at(&vals.b, x))]);
            (g, 1)
        }
        Family::Robot72 => {
            put(&mut rx.image, g, &|x| yuv_to_rgb(at(&vals.y0, x), at(&vals.v, x), at(&vals.u, x)));
            (g, 1)
        }
        Family::Pd => {
            put(&mut rx.image, 2 * g, &|x| yuv_to_rgb(at(&vals.y0, x), at(&vals.v, x), at(&vals.u, x)));
            put(&mut rx.image, 2 * g + 1, &|x| yuv_to_rgb(at(&vals.y1, x), at(&vals.v, x), at(&vals.u, x)));
            (2 * g, 2)
        }
        Family::Robot36 => {
            // la coppia di righe (pari R-Y, dispari B-Y) condivide la crominanza
            let pair = g & !1;
            let other = rx.groups.get((g ^ 1) as usize).cloned().flatten();
            let pick = |want_u: bool| -> Vec<f32> {
                for cand in [Some(&vals), other.as_ref()].into_iter().flatten() {
                    let v = if want_u { &cand.u } else { &cand.v };
                    if !v.is_empty() {
                        return v.clone();
                    }
                }
                gray.clone()
            };
            let (v, u) = (pick(false), pick(true));
            let mut rows = 0;
            for row in [pair, pair + 1] {
                let src = if row == g { Some(&vals) } else { other.as_ref() };
                if let Some(src) = src {
                    put(&mut rx.image, row, &|x| yuv_to_rgb(at(&src.y0, x), at(&v, x), at(&u, x)));
                    rows += 1;
                }
            }
            (if other.is_some() { pair } else { g }, rows.max(1))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_mean_handles_fractions() {
        // prodotti di ampiezza 1 con angoli che danno 1900 + 100 e 1900 - 100 Hz
        let a = std::f32::consts::TAU * 100.0 / RATE as f32;
        let buf = [[a.cos(), a.sin()], [a.cos(), -a.sin()]];
        assert!((mean_between(&buf, 0.5, 1.5).unwrap_or(0.0) - 1800.0).abs() < 0.5);
        assert!((mean_between(&buf, 0.0, 1.0).unwrap_or(0.0) - 1900.0).abs() < 0.5);
    }

    /// Radio spenta (scheda USB muta o quasi): il fruscio a livelli minimi non deve far partire un'immagine («Ricezione in corso» con la radio spenta).
    #[test]
    fn a_silent_input_does_not_start_an_image() {
        for amplitude in [0.0f32, 1e-6, 1e-5, 1e-4] {
            let mut d = Decoder::new(DecoderConfig::default());
            // rumore deterministico (congruenziale), 60 s a 12 kHz in blocchi da 100 ms
            let mut x: u32 = 12345;
            for _ in 0..600 {
                let block: Vec<f32> = (0..1200)
                    .map(|_| {
                        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        ((x >> 8) as f32 / 8_388_608.0 - 1.0) * amplitude
                    })
                    .collect();
                d.push(&block);
            }
            assert!(!d.is_receiving(), "e' partita un'immagine con rumore di ampiezza {amplitude}");
        }
    }

    /// Martin 1 con rumore deterministico: (partita, livello massimo visto) con lo squelch dato.
    fn starts_with_squelch(squelch: f32) -> (bool, f32) {
        let spec = SstvMode::Martin1.spec();
        let img = RgbImage { width: spec.width, height: spec.height, data: vec![128; (spec.width * spec.height * 3) as usize] };
        let Ok(audio) = crate::encoder::encode(SstvMode::Martin1, &img, RATE) else { panic!("codifica") };
        let mut d = Decoder::new(DecoderConfig { squelch, ..DecoderConfig::default() });
        let mut x: u32 = 4242;
        let mut top = 0.0f32;
        // i primi 15 s bastano per il VIS e per il periodo delle righe
        for chunk in audio[..RATE as usize * 15].chunks(1200) {
            let block: Vec<f32> = chunk
                .iter()
                .map(|s| {
                    x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    s * 0.3 + ((x >> 8) as f32 / 8_388_608.0 - 1.0) * 0.3
                })
                .collect();
            for ev in d.push(&block) {
                if matches!(ev, DecoderEvent::Started { .. }) {
                    return (true, top.max(d.signal()));
                }
            }
            top = top.max(d.signal());
        }
        (false, top)
    }

    #[test]
    fn squelch_spento_non_cambia_nulla_e_soglia_alta_non_fa_partire() {
        let (started, level) = starts_with_squelch(0.0);
        assert!(started, "senza squelch l'immagine deve partire (livello {level})");
        let (started, level) = starts_with_squelch(100.0);
        assert!(!started, "con la soglia a 100 non deve partire (livello massimo {level})");
        assert!(level > 0.0, "il livello del segnale si misura anche con lo squelch chiuso");
        let (started, level) = starts_with_squelch(5.0);
        assert!(started, "con una soglia bassa sotto il segnale parte (livello {level})");
    }

    #[test]
    fn la_partenza_a_mano_ignora_lo_squelch() {
        let mut d = Decoder::new(DecoderConfig { squelch: 100.0, ..DecoderConfig::default() });
        let ev = d.force_start(SstvMode::Martin1);
        assert!(matches!(ev, DecoderEvent::Started { forced: true, .. }));
        assert!(d.is_receiving());
    }
}
