//! Il pianificatore: dato un periodo UTC (FT8/FT4, pari o dispari) e un'onda a 12 kHz, accende il PTT poco prima, avvia l'audio
//! al momento giusto, spegne il PTT subito dopo la fine e tiene lo stato osservabile. `halt` ferma tutto subito.
//!
//! Sicurezze: nessuna trasmissione con `allow_tx` falso o senza livello; una sola trasmissione alla volta; limite di durata
//! dell'onda; il PTT si spegne sempre (guardia, panico del thread, scadenza a tempo vero del `watchdog`).

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use crate::{
    WAVE_RATE,
    audio::AudioSink,
    clock::Clock,
    error::TxError,
    level::{MAX_ATTENUATION_TENTHS, attenuation_to_gain, cut_head, prepare_samples},
    lock,
    resample::StreamResampler,
    ptt::{Ptt, PttGuard},
    ptt_release::{ReleaseTiming, ReleaseTracker, StuckHook, StuckInfo, not_released_text},
    slot::{Mode, Parity, choose_slot_delayed},
    watchdog::Watchdog,
};

/// Passo delle attese: e' anche il tempo massimo con cui `halt` viene visto dal thread di trasmissione.
const CHUNK: Duration = Duration::from_millis(10);
/// Trasmissione a flusso: durata massima e quanto si aspetta un pezzo nuovo prima di dare il flusso per fermo (chi lo alimenta si e'
/// bloccato: si spegne invece di restare in trasmissione col silenzio).
const STREAM_MAX: Duration = Duration::from_secs(20 * 60);
const STREAM_STALL: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq)]
pub struct TxConfig {
    /// Interruttore generale: falso = nessuna trasmissione (si controlla a ogni passo, anche durante l'attesa).
    pub allow_tx: bool,
    /// Attenuazione in decimi di dB (come la «Pwr» di JTDX). `None` = livello non impostato: nessuna trasmissione.
    pub attenuation_tenths: Option<u32>,
    /// Quanto prima dell'audio si accende il PTT (50-300 ms di base).
    pub ptt_lead: Duration,
    /// Quanto dopo la fine dell'audio si spegne il PTT.
    pub ptt_tail: Duration,
    /// Anticipo dell'audio per la latenza del dispositivo: l'audio parte a inizio periodo + 0,5 s - anticipo.
    pub latency_advance: Duration,
    /// Ritardo massimo accettato sull'inizio nominale dell'audio, quando si chiede il periodo in corso. `None`: la finestra di JTDX
    /// (`Mode::tx_window`: si puo' partire in qualunque istante dei primi 13,64 s dell'FT8 o 6,04 s dell'FT4 del periodo e si emette la coda dell'onda).
    pub max_late: Option<Duration>,
    /// Durata massima di un'onda (tetto di sicurezza: il limite vero e' il periodo meno il ritardo d'inizio, vedi `schedule`). Era 15 s e bloccava
    /// ogni trasmissione piu' lunga: JT65, JT9 e JT4 (circa 47 s nei periodi da 60 s), Q65-30 e oltre.
    pub max_duration: Duration,
    /// Margine oltre la durata prevista, dopo il quale il `watchdog` spegne il PTT.
    pub watchdog_grace: Duration,
    /// Durata delle rampe di inizio e fine.
    pub fade: Duration,
}

impl Default for TxConfig {
    fn default() -> Self {
        TxConfig {
            allow_tx: false,
            attenuation_tenths: None,
            // come WSJT-X 3.3: l'audio parte `TxDelay` (0,2 s di fabbrica) dopo il PTT e il PTT si spegne 200 ms dopo la fine dell'audio. Con 100 e 50 ms
            // un PTT lento (OmniRig, CAT via rete) mangiava l'inizio del messaggio e la radio tornava in ricezione prima dell'ultima rampa
            ptt_lead: Duration::from_millis(200),
            ptt_tail: Duration::from_millis(200),
            latency_advance: Duration::from_millis(30),
            max_late: None,
            max_duration: Duration::from_secs(300),
            watchdog_grace: Duration::from_secs(2),
            fade: Duration::from_millis(5),
        }
    }
}

impl TxConfig {
    pub fn validate(&self) -> Result<(), TxError> {
        let bad = |what: &str| Err(TxError::InvalidConfig(what.to_string()));
        if self.attenuation_tenths.is_some_and(|t| t > MAX_ATTENUATION_TENTHS) {
            return bad("attenuazione oltre 99,9 dB");
        }
        if self.ptt_lead > Duration::from_millis(1000) {
            return bad("anticipo del PTT oltre 1000 ms");
        }
        if self.ptt_tail > Duration::from_millis(1000) {
            return bad("ritardo di spegnimento del PTT oltre 1000 ms");
        }
        if self.latency_advance > Duration::from_millis(500) {
            return bad("anticipo per la latenza oltre 500 ms");
        }
        if self.max_late.is_some_and(|d| d > Duration::from_secs(15)) {
            return bad("ritardo massimo oltre 15 s");
        }
        if self.max_duration.is_zero() || self.max_duration > Duration::from_secs(300) {
            return bad("durata massima fuori da 0-300 s");
        }
        if self.fade > Duration::from_millis(50) {
            return bad("rampa oltre 50 ms");
        }
        Ok(())
    }
}

/// La richiesta: l'onda a 12 kHz (mono, picco 1,0) e il periodo.
#[derive(Debug, Clone)]
pub struct TxRequest {
    pub wave: Vec<f32>,
    pub mode: Mode,
    pub parity: Parity,
    /// Ritardo dell'inizio dell'audio al posto di quello del modo (UltraFOX: 0,4 s in FT8, `Modulator.cpp:166`).
    pub start_delay: Option<Duration>,
}

/// Quando succedera' cosa (ora UTC come durata dal 1970).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxPlan {
    pub slot_start: Duration,
    pub ptt_on: Duration,
    pub audio_start: Duration,
    pub wave_len: Duration,
    /// Quanto dell'inizio dell'onda e' gia' passato al momento della richiesta (avvio tardivo): chi trasmette parte da li'.
    pub late: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TxState {
    /// Nessuna trasmissione (anche dopo una conclusa normalmente).
    Idle,
    /// Richiesta accettata, in attesa dell'ora (o in preparazione).
    Waiting,
    Transmitting,
    /// L'ultima trasmissione e' stata fermata (`halt`) o e' fallita: vedi [`Transmitter::last_outcome`].
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TxOutcome {
    Completed,
    Halted,
    Failed(String),
}

/// Com'e' andata l'ultima trasmissione, passo per passo: serve alla diagnosi («PTT scattato ma niente RF»).
#[derive(Debug, Clone, PartialEq)]
pub struct TxReport {
    /// Il picco (0-1) dell'onda mandata al dispositivo, dopo livello e rampe.
    pub peak: f32,
    /// L'attenuazione applicata dall'onda, in decimi di dB (0 se il livello lo applica il dispositivo).
    pub attenuation_tenths: u32,
    /// La frequenza di campionamento dell'uscita audio.
    pub rate: u32,
    /// A cosa comanda il PTT (porta, OmniRig...), se lo dice.
    pub ptt_target: Option<String>,
    /// Lo stato di trasmissione letto dalla radio all'inizio dell'audio: `Some(false)` = la radio dice «ricezione» mentre Aurora trasmette.
    pub ptt_readback: Option<bool>,
}

impl TxReport {
    /// Il picco in dBFS (meno infinito se l'onda e' muta).
    pub fn peak_dbfs(&self) -> f32 {
        if self.peak <= 0.0 { f32::NEG_INFINITY } else { 20.0 * self.peak.log10() }
    }

    /// I problemi che si leggono dal rapporto, in parole: vuoto se tutto torna.
    pub fn problems(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.peak < 0.001 {
            out.push("audio praticamente muto verso la radio (livello Pwr o volume di Windows a zero?)");
        }
        if self.ptt_readback == Some(false) {
            out.push("la radio dice di essere in ricezione mentre Aurora trasmette: il PTT non e' stato accettato");
        }
        out
    }
}

struct Status {
    state: TxState,
    outcome: Option<TxOutcome>,
}

type Listener = Arc<dyn Fn(TxState) + Send + Sync>;
/// Chi viene avvisato col rapporto di ogni trasmissione che parte.
pub type ReportHook = Arc<dyn Fn(&TxReport) + Send + Sync>;
type SharedSink = Arc<Mutex<Box<dyn AudioSink>>>;

struct Inner {
    clock: Arc<dyn Clock>,
    ptt: Arc<dyn Ptt>,
    sink: SharedSink,
    /// Il guadagno che il dispositivo applica mentre suona, se lo sa fare: cosi' il cursore Pwr agisce anche a trasmissione in corso.
    live_gain: Option<Arc<AtomicU32>>,
    config: Mutex<TxConfig>,
    status: Mutex<Status>,
    changed: Condvar,
    halt: Arc<AtomicBool>,
    watchdog: Watchdog,
    /// Lo spegnimento del PTT: scala dei tentativi e stato «non spento» (unico per tutti i livelli).
    tracker: Arc<ReleaseTracker>,
    listener: Mutex<Option<Listener>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    /// Un'onda che sostituisce quella in attesa o in corso (ritrasmissione, `m_restart` di JTDX): il thread la prende al primo passo.
    replacement: Mutex<Option<Vec<f32>>>,
    /// La trasmissione a flusso in corso (modi testuali): i pezzi a 12 kHz in attesa e se ne arriveranno altri.
    stream: Mutex<Option<StreamFeed>>,
    /// Trasmissione a flusso: frequenza dell'uscita, per contare in campioni a 12 kHz quelli gia' suonati.
    stream_rate: AtomicU32,
    /// Il rapporto dell'ultima trasmissione.
    report: Mutex<Option<TxReport>>,
    report_hook: Mutex<Option<ReportHook>>,
}

/// I pezzi di una trasmissione a flusso in attesa del thread di trasmissione.
#[derive(Default)]
struct StreamFeed {
    queue: Vec<f32>,
    closed: bool,
}

impl Inner {
    fn set_state(&self, state: TxState) {
        lock(&self.status).state = state;
        self.changed.notify_all();
        self.notify(state);
    }

    fn finish(&self, outcome: TxOutcome) {
        let state = if outcome == TxOutcome::Completed { TxState::Idle } else { TxState::Stopped };
        {
            let mut st = lock(&self.status);
            st.state = state;
            st.outcome = Some(outcome);
        }
        self.changed.notify_all();
        self.notify(state);
    }

    fn notify(&self, state: TxState) {
        let listener = lock(&self.listener).clone();
        if let Some(l) = listener {
            l(state);
        }
    }
}

/// La catena di trasmissione.
pub struct Transmitter {
    inner: Arc<Inner>,
}

struct Job {
    wave: Vec<f32>,
    attenuation_tenths: u32,
    lead: Duration,
    tail: Duration,
    grace: Duration,
    fade: Duration,
    ptt_at: Duration,
    audio_at: Duration,
    /// Trasmissione a flusso: l'onda arriva a pezzi (`Transmitter::append_stream`).
    stream: bool,
}

impl Transmitter {
    /// `clock` e' l'ora UTC, `ptt` il comando di trasmissione (`NoPtt` per il VOX), `sink` l'uscita audio.
    pub fn new(clock: Arc<dyn Clock>, ptt: Arc<dyn Ptt>, sink: Box<dyn AudioSink>, config: TxConfig) -> Result<Transmitter, TxError> {
        config.validate()?;
        let live_gain = sink.live_gain();
        if let (Some(gain), Some(tenths)) = (&live_gain, config.attenuation_tenths) {
            gain.store(attenuation_to_gain(tenths).to_bits(), Ordering::Relaxed);
        }
        let sink: SharedSink = Arc::new(Mutex::new(sink));
        let halt = Arc::new(AtomicBool::new(false));
        let trip_halt = Arc::clone(&halt);
        let trip_clock = Arc::clone(&clock);
        let trip_sink = Arc::clone(&sink);
        // quando scatta il controllo si ferma anche l'audio (senza aspettare il blocco del dispositivo, se e' lui a tenerlo)
        let on_trip = Box::new(move || {
            trip_halt.store(true, Ordering::SeqCst);
            trip_clock.wake();
            if let Ok(mut s) = trip_sink.try_lock() {
                s.stop();
            }
        });
        let tracker = ReleaseTracker::new();
        let watchdog = Watchdog::start(Arc::clone(&ptt), Arc::clone(&tracker), on_trip)?;
        let inner = Inner {
            clock,
            ptt,
            sink,
            live_gain,
            config: Mutex::new(config),
            status: Mutex::new(Status { state: TxState::Idle, outcome: None }),
            changed: Condvar::new(),
            halt,
            watchdog,
            tracker,
            listener: Mutex::new(None),
            worker: Mutex::new(None),
            replacement: Mutex::new(None),
            stream: Mutex::new(None),
            stream_rate: AtomicU32::new(0),
            report: Mutex::new(None),
            report_hook: Mutex::new(None),
        };
        // la catena ricostruita con un PTT rimasto acceso (blocco esterno che non si e' riusciti a spegnere): parte «non spenta», con la scala
        if inner.ptt.is_on() {
            inner.tracker.adopt("PTT della trasmissione precedente non spento");
            inner.watchdog.arm(Instant::now());
        }
        Ok(Transmitter { inner: Arc::new(inner) })
    }

    pub fn config(&self) -> TxConfig {
        lock(&self.inner.config).clone()
    }

    /// Cambia le impostazioni (valgono dalla prossima richiesta; `allow_tx` vale subito).
    pub fn set_config(&self, config: TxConfig) -> Result<(), TxError> {
        config.validate()?;
        if let (Some(gain), Some(tenths)) = (&self.inner.live_gain, config.attenuation_tenths) {
            gain.store(attenuation_to_gain(tenths).to_bits(), Ordering::Relaxed);
        }
        *lock(&self.inner.config) = config;
        Ok(())
    }

    /// Una funzione chiamata a ogni cambio di stato (dal thread che lo cambia: deve essere breve).
    pub fn set_listener(&self, listener: Option<Arc<dyn Fn(TxState) + Send + Sync>>) {
        *lock(&self.inner.listener) = listener;
    }

    pub fn state(&self) -> TxState {
        lock(&self.inner.status).state
    }

    /// Il rapporto passo per passo dell'ultima trasmissione (picco audio, PTT letto dalla radio).
    pub fn last_report(&self) -> Option<TxReport> {
        lock(&self.inner.report).clone()
    }

    /// Chi riceve il rapporto di ogni trasmissione, appena a PTT acceso parte l'audio (l'interfaccia mostra i pallini della catena).
    pub fn set_report_hook(&self, hook: Option<ReportHook>) {
        *lock(&self.inner.report_hook) = hook;
    }

    pub fn last_outcome(&self) -> Option<TxOutcome> {
        lock(&self.inner.status).outcome.clone()
    }

    /// Quante volte il controllo a tempo ha dovuto spegnere il PTT.
    pub fn watchdog_trips(&self) -> u64 {
        self.inner.watchdog.trips()
    }

    /// Chi viene avvisato quando il PTT non si spegne (`Some`) e quando torna spento (`None`).
    pub fn set_stuck_hook(&self, hook: Option<StuckHook>) {
        self.inner.tracker.set_hook(hook);
    }

    /// I tempi dei tentativi di spegnimento (le prove li accorciano).
    pub fn set_release_timing(&self, timing: ReleaseTiming) {
        self.inner.tracker.set_timing(timing);
    }

    /// Il PTT non e' confermato spento: da quando, quanti tentativi, perche'. Finche' c'e', nessuna trasmissione parte.
    pub fn ptt_stuck(&self) -> Option<StuckInfo> {
        self.inner.tracker.info()
    }

    fn ensure_ptt_released(&self) -> Result<(), TxError> {
        // il PTT risulta spento (per esempio dal blocco esterno) ma il tracker non lo sa: lo stato «non spento» cade
        if self.inner.tracker.is_stuck() && !self.inner.ptt.is_on() {
            self.inner.tracker.confirm_off();
            self.inner.watchdog.disarm();
        }
        match self.inner.tracker.info() {
            Some(info) => Err(TxError::PttStuck(info.reason)),
            None => Ok(()),
        }
    }

    /// Il PTT che il pianificatore crede acceso.
    pub fn ptt_is_on(&self) -> bool {
        self.inner.ptt.is_on()
    }

    /// Aspetta (tempo vero, al massimo `timeout`) che non ci sia piu' niente in attesa o in corso.
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let limit = Instant::now() + timeout;
        let mut st = lock(&self.inner.status);
        while matches!(st.state, TxState::Waiting | TxState::Transmitting) {
            let left = limit.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            st = self.inner.changed.wait_timeout(st, left).unwrap_or_else(|p| p.into_inner()).0;
        }
        true
    }

    /// STOP TX: ferma subito l'audio (con una discesa di pochi ms) e fa spegnere il PTT. Non aspetta: vedi [`Transmitter::wait_idle`].
    pub fn halt(&self) {
        // con il PTT non spento STOP TX (e il pulsante «Riprova a spegnere») fa un tentativo subito, senza aspettare i 5 s del controllo
        if self.inner.tracker.is_stuck() {
            if self.inner.ptt.is_on() {
                self.inner.watchdog.kick();
            } else {
                self.inner.tracker.confirm_off();
                self.inner.watchdog.disarm();
            }
        }
        self.inner.halt.store(true, Ordering::SeqCst);
        self.inner.clock.wake();
        if matches!(self.state(), TxState::Waiting | TxState::Transmitting) {
            // se il thread di trasmissione tiene il dispositivo in questo istante, ci pensa lui al giro dopo
            if let Ok(mut s) = self.inner.sink.try_lock() {
                s.stop();
            }
        }
    }

    /// Sostituisce l'onda della trasmissione in attesa o in corso con un'altra (ritrasmissione: la decodifica ha cambiato il messaggio dopo
    /// l'inizio). Il PTT resta com'e': se l'audio sta gia' suonando si ferma con una discesa di pochi ms e riparte dall'istante giusto del
    /// nuovo messaggio, cioe' dalla sua coda. `Err(NotRunning)` se non c'e' niente da sostituire (si chiede allora una trasmissione nuova).
    pub fn replace(&self, wave: Vec<f32>) -> Result<(), TxError> {
        if !matches!(self.state(), TxState::Waiting | TxState::Transmitting) {
            return Err(TxError::NotRunning);
        }
        let cfg = self.config();
        if !cfg.allow_tx {
            return Err(TxError::NotAllowed);
        }
        if wave.is_empty() {
            return Err(TxError::EmptyWave);
        }
        if wave.iter().any(|v| !v.is_finite()) {
            return Err(TxError::InvalidWave);
        }
        let wave_len = Duration::from_secs_f64(wave.len() as f64 / f64::from(WAVE_RATE));
        if wave_len > cfg.max_duration {
            return Err(TxError::TooLong { wave_ms: wave_len.as_millis() as u64, limit_ms: cfg.max_duration.as_millis() as u64 });
        }
        *lock(&self.inner.replacement) = Some(wave);
        self.inner.clock.wake();
        Ok(())
    }

    /// Trasmissione libera, subito e fuori dai periodi FT8/FT4 (SSTV): l'onda a 12 kHz puo' durare fino a `max_len`. Stesse regole di
    /// `schedule` per il permesso, il livello, il PTT, il controllo a tempo e `halt`.
    pub fn start_now(&self, wave: Vec<f32>, max_len: Duration) -> Result<TxPlan, TxError> {
        self.ensure_ptt_released()?;
        if matches!(self.state(), TxState::Waiting | TxState::Transmitting) {
            return Err(TxError::Busy);
        }
        let cfg = self.config();
        cfg.validate()?;
        if !cfg.allow_tx {
            return Err(TxError::NotAllowed);
        }
        let attenuation_tenths = cfg.attenuation_tenths.ok_or(TxError::LevelNotSet)?;
        if wave.is_empty() {
            return Err(TxError::EmptyWave);
        }
        if wave.iter().any(|v| !v.is_finite()) {
            return Err(TxError::InvalidWave);
        }
        let wave_len = Duration::from_secs_f64(wave.len() as f64 / f64::from(WAVE_RATE));
        let limit = max_len.min(Duration::from_secs(600));
        if wave_len > limit {
            return Err(TxError::TooLong { wave_ms: wave_len.as_millis() as u64, limit_ms: limit.as_millis() as u64 });
        }
        let inner = &self.inner;
        let now = inner.clock.now();
        let ptt_at = now;
        let audio_at = now + cfg.ptt_lead;
        {
            let mut st = lock(&inner.status);
            if matches!(st.state, TxState::Waiting | TxState::Transmitting) {
                return Err(TxError::Busy);
            }
            st.state = TxState::Waiting;
            st.outcome = None;
        }
        inner.halt.store(false, Ordering::SeqCst);
        *lock(&inner.replacement) = None;
        if let Some(old) = lock(&inner.worker).take() {
            let _ = old.join();
        }
        let job = Job { wave, attenuation_tenths, lead: cfg.ptt_lead, tail: cfg.ptt_tail, grace: cfg.watchdog_grace, fade: cfg.fade, ptt_at, audio_at, stream: false };
        let worker_inner = Arc::clone(inner);
        match std::thread::Builder::new().name("aurora-tx-free".into()).spawn(move || run_job(&worker_inner, &job)) {
            Ok(handle) => *lock(&inner.worker) = Some(handle),
            Err(e) => {
                inner.finish(TxOutcome::Failed(e.to_string()));
                return Err(TxError::Thread(e.to_string()));
            }
        }
        inner.notify(TxState::Waiting);
        Ok(TxPlan { slot_start: now, ptt_on: ptt_at, audio_start: audio_at, wave_len, late: Duration::ZERO })
    }

    /// Trasmissione a flusso, subito e fuori dai periodi FT8/FT4 (modi testuali scritti dal vivo): `first` e' il primo pezzo dell'onda a
    /// 12 kHz, gli altri arrivano con [`Transmitter::append_stream`] mentre si trasmette e [`Transmitter::close_stream`] dice che non ne
    /// arriveranno altri (la trasmissione finisce quando l'ultimo e' suonato). Le stesse regole di `start_now` per il permesso, il livello,
    /// il PTT e `halt`; il controllo a tempo si rinnova a ogni passo, e se non arriva niente per 10 s (chi alimenta il flusso si e' bloccato)
    /// o si superano 20 minuti la trasmissione si chiude con errore. Serve un'uscita che sappia accodare (`AudioSink::append`).
    pub fn start_stream(&self, first: Vec<f32>) -> Result<TxPlan, TxError> {
        self.ensure_ptt_released()?;
        if matches!(self.state(), TxState::Waiting | TxState::Transmitting) {
            return Err(TxError::Busy);
        }
        let cfg = self.config();
        cfg.validate()?;
        if !cfg.allow_tx {
            return Err(TxError::NotAllowed);
        }
        let attenuation_tenths = cfg.attenuation_tenths.ok_or(TxError::LevelNotSet)?;
        if first.is_empty() {
            return Err(TxError::EmptyWave);
        }
        if first.iter().any(|v| !v.is_finite()) {
            return Err(TxError::InvalidWave);
        }
        let inner = &self.inner;
        let now = inner.clock.now();
        let audio_at = now + cfg.ptt_lead;
        {
            let mut st = lock(&inner.status);
            if matches!(st.state, TxState::Waiting | TxState::Transmitting) {
                return Err(TxError::Busy);
            }
            st.state = TxState::Waiting;
            st.outcome = None;
        }
        inner.halt.store(false, Ordering::SeqCst);
        *lock(&inner.replacement) = None;
        *lock(&inner.stream) = Some(StreamFeed { queue: first, closed: false });
        inner.stream_rate.store(0, Ordering::SeqCst);
        if let Some(old) = lock(&inner.worker).take() {
            let _ = old.join();
        }
        let job = Job { wave: Vec::new(), attenuation_tenths, lead: cfg.ptt_lead, tail: cfg.ptt_tail, grace: cfg.watchdog_grace, fade: cfg.fade, ptt_at: now, audio_at, stream: true };
        let worker_inner = Arc::clone(inner);
        match std::thread::Builder::new().name("aurora-tx-stream".into()).spawn(move || run_job(&worker_inner, &job)) {
            Ok(handle) => *lock(&inner.worker) = Some(handle),
            Err(e) => {
                *lock(&inner.stream) = None;
                inner.finish(TxOutcome::Failed(e.to_string()));
                return Err(TxError::Thread(e.to_string()));
            }
        }
        inner.notify(TxState::Waiting);
        Ok(TxPlan { slot_start: now, ptt_on: now, audio_start: audio_at, wave_len: Duration::ZERO, late: Duration::ZERO })
    }

    /// Un pezzo in piu' della trasmissione a flusso in corso. `Err(NotRunning)` se non c'e' (o e' gia' chiusa).
    pub fn append_stream(&self, wave: &[f32]) -> Result<(), TxError> {
        if wave.iter().any(|v| !v.is_finite()) {
            return Err(TxError::InvalidWave);
        }
        match &mut *lock(&self.inner.stream) {
            Some(feed) if !feed.closed && matches!(self.state(), TxState::Waiting | TxState::Transmitting) => {
                feed.queue.extend_from_slice(wave);
                Ok(())
            }
            _ => Err(TxError::NotRunning),
        }
    }

    /// Non arriveranno altri pezzi: la trasmissione a flusso finisce quando l'ultimo e' suonato.
    pub fn close_stream(&self) {
        if let Some(feed) = &mut *lock(&self.inner.stream) {
            feed.closed = true;
        }
    }

    /// Trasmissione a flusso: quanti campioni (a 12 kHz) dell'onda sono gia' passati al dispositivo. `None` se non c'e' o l'uscita non lo sa.
    pub fn stream_played(&self) -> Option<u64> {
        let rate = u64::from(self.inner.stream_rate.load(Ordering::SeqCst));
        if rate == 0 {
            return None;
        }
        let consumed = lock(&self.inner.sink).consumed()?;
        Some(consumed * u64::from(WAVE_RATE) / rate)
    }

    /// Accetta una trasmissione e la fa partire al momento giusto, in un thread proprio.
    pub fn schedule(&self, request: TxRequest) -> Result<TxPlan, TxError> {
        self.ensure_ptt_released()?;
        let inner = &self.inner;
        // dopo un `halt` il thread ha bisogno di qualche millisecondo per fermarsi: chi riparte subito (ritrasmissione, nuovo doppio clic) lo aspetta
        if self.inner.halt.load(Ordering::SeqCst) && matches!(self.state(), TxState::Waiting | TxState::Transmitting) {
            let _ = self.wait_idle(Duration::from_millis(300));
        }
        if matches!(self.state(), TxState::Waiting | TxState::Transmitting) {
            return Err(TxError::Busy);
        }
        let cfg = self.config();
        cfg.validate()?;
        if !cfg.allow_tx {
            return Err(TxError::NotAllowed);
        }
        let attenuation_tenths = cfg.attenuation_tenths.ok_or(TxError::LevelNotSet)?;
        if request.wave.is_empty() {
            return Err(TxError::EmptyWave);
        }
        if request.wave.iter().any(|v| !v.is_finite()) {
            return Err(TxError::InvalidWave);
        }
        let delay = request.start_delay.unwrap_or_else(|| request.mode.tx_delay());
        let wave_len = Duration::from_secs_f64(request.wave.len() as f64 / f64::from(WAVE_RATE));
        let limit = cfg.max_duration.min(request.mode.slot_len().saturating_sub(delay));
        if wave_len > limit {
            return Err(TxError::TooLong { wave_ms: wave_len.as_millis() as u64, limit_ms: limit.as_millis() as u64 });
        }
        // lo scarto dell'orologio interno resta fermo dal calcolo del periodo fino alla fine della trasmissione
        let hold = aurora_core::clock::TxHold::new();
        let now = inner.clock.now();
        let slot_start = choose_slot_delayed(now, request.mode, request.parity, cfg.max_late, delay)?;
        let audio_at = (slot_start + delay).saturating_sub(cfg.latency_advance);
        let ptt_at = audio_at.saturating_sub(cfg.ptt_lead);
        // avvio tardivo: la parte dell'onda gia' trascorsa non si trasmette; se e' passata tutta non c'e' piu' niente da fare
        let late = now.saturating_sub(audio_at);
        if late >= wave_len {
            return Err(TxError::TooLate { late_ms: now.saturating_sub(slot_start + delay).as_millis() as u64 });
        }

        {
            let mut st = lock(&inner.status);
            if matches!(st.state, TxState::Waiting | TxState::Transmitting) {
                return Err(TxError::Busy);
            }
            st.state = TxState::Waiting;
            st.outcome = None;
        }
        inner.halt.store(false, Ordering::SeqCst);
        *lock(&inner.replacement) = None;
        // il thread della trasmissione precedente e' finito (o sta per finire): lo si raccoglie
        if let Some(old) = lock(&inner.worker).take() {
            let _ = old.join();
        }
        let job = Job {
            wave: request.wave,
            attenuation_tenths,
            lead: cfg.ptt_lead,
            tail: cfg.ptt_tail,
            grace: cfg.watchdog_grace,
            fade: cfg.fade,
            ptt_at,
            audio_at,
            stream: false,
        };
        let worker_inner = Arc::clone(inner);
        match std::thread::Builder::new().name("aurora-tx".into()).spawn(move || {
            let _hold = hold;
            run_job(&worker_inner, &job)
        }) {
            Ok(handle) => *lock(&inner.worker) = Some(handle),
            Err(e) => {
                inner.finish(TxOutcome::Failed(e.to_string()));
                return Err(TxError::Thread(e.to_string()));
            }
        }
        inner.notify(TxState::Waiting);
        Ok(TxPlan { slot_start, ptt_on: ptt_at, audio_start: audio_at, wave_len, late })
    }
}

impl Drop for Transmitter {
    fn drop(&mut self) {
        self.halt();
        if let Some(handle) = lock(&self.inner.worker).take() {
            let _ = handle.join();
        }
        // ultima rete: se per qualche motivo il PTT e' ancora acceso, si spegne qui
        if self.inner.ptt.is_on() {
            // un solo tentativo veloce: chi applica le impostazioni non aspetta la scala (3,7 s con la radio muta); se non basta il resto
            // lo fa il controllo a tempo della catena nuova, che adotta il PTT rimasto acceso (`ReleaseTracker::adopt`)
            let _ = self.inner.ptt.set(false);
        }
    }
}

/// Attende l'ora `target`. `Ok(false)` se e' arrivato `halt`; con `check_allowed` errore se `allow_tx` e' diventato falso. A ogni passo chiama
/// `on_poll` (per prendere un'eventuale onda sostitutiva).
fn wait_until(inner: &Inner, target: Duration, check_allowed: bool, on_poll: &mut dyn FnMut() -> Result<(), TxError>) -> Result<bool, TxError> {
    loop {
        if inner.halt.load(Ordering::SeqCst) {
            return Ok(false);
        }
        if check_allowed && !lock(&inner.config).allow_tx {
            return Err(TxError::NotAllowed);
        }
        on_poll()?;
        let now = inner.clock.now();
        if now >= target {
            return Ok(true);
        }
        inner.clock.sleep((target - now).min(CHUNK));
    }
}

/// Il corpo del thread: esegue, poi chiude sempre in modo sicuro (audio fermo, PTT spento) qualunque sia l'esito.
fn run_job(inner: &Arc<Inner>, job: &Job) {
    // dall'attesa fino all'ultimo campione l'ora di Aurora non cambia (orologio interno corretto): niente salti a meta' messaggio
    let _hold = aurora_core::clock::TxHold::new();
    let result = catch_unwind(AssertUnwindSafe(|| execute(inner, job)));
    let outcome = match result {
        Ok(Ok(outcome)) => outcome,
        Ok(Err(e)) => TxOutcome::Failed(e.to_string()),
        Err(_) => TxOutcome::Failed("panico nel thread di trasmissione".into()),
    };
    if outcome != TxOutcome::Completed {
        lock(&inner.sink).stop();
    }
    let mut outcome = outcome;
    // il PTT che non si spegne ha il suo avviso fisso e il suo riepilogo nel registro: qui niente avviso «ptt_failed» in piu'
    let mut stuck = false;
    if inner.ptt.is_on() {
        // se la guardia ha gia' fatto la scala dei tentativi non si rifa': il controllo a tempo continua da solo
        let released = if inner.tracker.is_stuck() { Err(inner.tracker.last_error().unwrap_or_else(|| TxError::Ptt("nessun tentativo".into()))) } else { inner.tracker.release(&*inner.ptt) };
        match released {
            Ok(()) => inner.watchdog.disarm(),
            Err(e) => {
                stuck = true;
                // l'audio e' fermo in ogni caso: niente modulazione verso la scheda mentre il PTT e' incerto
                lock(&inner.sink).stop();
                inner.watchdog.retry_soon();
                outcome = TxOutcome::Failed(not_released_text(&e));
            }
        }
    } else {
        // spento (anche da un'altra via, come il blocco esterno): niente piu' stato «non spento»
        inner.tracker.confirm_off();
        inner.watchdog.disarm();
    }
    match &outcome {
        TxOutcome::Completed => tracing::info!("trasmissione conclusa"),
        TxOutcome::Halted => tracing::info!("trasmissione fermata"),
        TxOutcome::Failed(why) => {
            tracing::warn!("trasmissione fallita: {why}");
            // senza CAT la ricezione resta intera (anche per chi ascolta soltanto): si avvisa solo che non si puo' trasmettere
            let lower = why.to_lowercase();
            if lower.contains("radio non collegata") || lower.contains("nessuna radio collegata") {
                aurora_core::notice::notice("no_cat", "");
            } else if lower.contains("split non applicato") {
                // «Split: Radio» non applicato (`SPLIT_NOT_APPLIED` di rig-control): PTT non acceso per non emettere sulla frequenza sbagliata
                aurora_core::notice::notice("split_failed", why.clone());
            } else if lower.contains("ptt") && !stuck {
                // il PTT non e' partito (o non si e' spento): lo schermo dice perche', invece di lasciarlo solo nel log
                aurora_core::notice::notice("ptt_failed", why.clone());
            }
        }
    }
    inner.finish(outcome);
}

/// Come la guardia del PTT ferma l'audio se cade con il PTT ancora acceso.
fn stop_audio(inner: &Inner) -> Box<dyn Fn() + Send + Sync> {
    let sink = Arc::clone(&inner.sink);
    Box::new(move || lock(&sink).stop())
}

/// La trasmissione a flusso: ogni pezzo arrivato si ricampiona (con la memoria fra i pezzi: niente salti) e si accoda all'uscita; il
/// controllo a tempo si rinnova a ogni passo. Finisce quando il flusso e' chiuso e l'ultimo pezzo e' suonato.
fn execute_stream(inner: &Inner, job: &Job) -> Result<TxOutcome, TxError> {
    let rate = lock(&inner.sink).sample_rate();
    let mut rs = StreamResampler::new(crate::WAVE_RATE, rate)?;
    if job.attenuation_tenths > MAX_ATTENUATION_TENTHS {
        return Err(TxError::InvalidConfig(format!("attenuazione oltre {MAX_ATTENUATION_TENTHS} decimi di dB")));
    }
    let gain = if inner.live_gain.is_some() { 1.0 } else { attenuation_to_gain(job.attenuation_tenths) };
    let level = |v: Vec<f32>| -> Vec<f32> { v.into_iter().map(|s| (s * gain).clamp(-1.0, 1.0)).collect() };
    // i pezzi arrivati intanto: (campioni, flusso chiuso)
    let take = || -> (Vec<f32>, bool) {
        match &mut *lock(&inner.stream) {
            Some(feed) => (std::mem::take(&mut feed.queue), feed.closed),
            None => (Vec::new(), true),
        }
    };
    let deadline = |extra: Duration| Instant::now() + STREAM_STALL + extra + job.lead + job.tail + job.grace;
    if !wait_until(inner, job.ptt_at, true, &mut || Ok(()))? {
        return Ok(TxOutcome::Halted);
    }
    inner.watchdog.arm(deadline(Duration::ZERO));
    let mut guard = PttGuard::engage(Arc::clone(&inner.ptt), Arc::clone(&inner.tracker))?.with_stop_audio(stop_audio(inner));
    if !wait_until(inner, job.audio_at, true, &mut || Ok(()))? {
        guard.release()?;
        return Ok(TxOutcome::Halted);
    }
    let (first, mut closed) = take();
    let mut samples = level(rs.push(&first));
    let mut flushed = false;
    if closed {
        samples.extend(level(rs.flush()));
        flushed = true;
    }
    // salita all'inizio, come le altre trasmissioni
    let fade_samples = ((job.fade.as_secs_f64() * f64::from(rate)).round() as usize).min(samples.len());
    for (i, s) in samples.iter_mut().take(fade_samples).enumerate() {
        *s *= (0.5 * (1.0 - (std::f64::consts::PI * i as f64 / fade_samples as f64).cos())) as f32;
    }
    inner.stream_rate.store(rate, Ordering::SeqCst);
    lock(&inner.sink).start(samples)?;
    inner.set_state(TxState::Transmitting);
    let started = Instant::now();
    let mut last_feed = Instant::now();
    let halted = loop {
        if inner.halt.load(Ordering::SeqCst) || !lock(&inner.config).allow_tx {
            break true;
        }
        if !flushed {
            let (more, now_closed) = take();
            closed = now_closed;
            if !more.is_empty() {
                last_feed = Instant::now();
                let out = level(rs.push(&more));
                if !out.is_empty() {
                    lock(&inner.sink).append(out)?;
                }
            }
            if closed {
                let out = level(rs.flush());
                if !out.is_empty() {
                    lock(&inner.sink).append(out)?;
                }
                flushed = true;
            } else if last_feed.elapsed() > STREAM_STALL {
                return Err(TxError::Audio("trasmissione a flusso ferma: non arriva piu' audio".into()));
            }
        }
        if started.elapsed() > STREAM_MAX {
            return Err(TxError::Audio("trasmissione a flusso oltre 20 minuti".into()));
        }
        let playing = lock(&inner.sink).is_playing();
        if !playing {
            if lock(&inner.sink).has_failed() {
                return Err(TxError::Audio("uscita audio persa durante la trasmissione".into()));
            }
            // finito l'ultimo pezzo; prima della chiusura e' solo un pezzo in ritardo, si aspetta il seguente
            if flushed {
                break false;
            }
        }
        inner.watchdog.arm(deadline(Duration::ZERO));
        inner.clock.sleep(CHUNK);
    };
    if halted {
        lock(&inner.sink).stop();
        std::thread::sleep(job.fade.max(Duration::from_millis(5)));
    } else {
        wait_until(inner, inner.clock.now() + job.tail, false, &mut || Ok(()))?;
    }
    guard.release()?;
    Ok(if halted { TxOutcome::Halted } else { TxOutcome::Completed })
}

/// Tolleranza in piu' sulla durata di un'onda lunga: l'orologio di una scheda audio (o di un'uscita che ricampiona) puo' andare piu' piano
/// di qualche per mille, e su 2 minuti di Tune o di WSPR i 2 s fissi non bastavano. Il 2% della durata.
fn playback_slack(len: Duration) -> Duration {
    len / 50
}

fn execute(inner: &Inner, job: &Job) -> Result<TxOutcome, TxError> {
    if job.stream {
        let result = execute_stream(inner, job);
        *lock(&inner.stream) = None;
        return result;
    }
    let rate = lock(&inner.sink).sample_rate();
    let fade_samples = (job.fade.as_secs_f64() * f64::from(rate)).round() as usize;
    // con il guadagno dal vivo il livello lo applica il dispositivo (e si puo' cambiare mentre si trasmette): l'onda parte a livello pieno
    let attenuation = if inner.live_gain.is_some() { 0 } else { job.attenuation_tenths };
    let mut samples = prepare_samples(&job.wave, rate, attenuation, job.fade)?;
    let audio_len = Duration::from_secs_f64(samples.len() as f64 / f64::from(rate.max(1)));
    // un'onda sostitutiva (ritrasmissione) prende il posto di quella in attesa
    let take_replacement = |samples: &mut Vec<f32>| -> Result<bool, TxError> {
        match lock(&inner.replacement).take() {
            Some(w) => {
                *samples = prepare_samples(&w, rate, attenuation, job.fade)?;
                Ok(true)
            }
            None => Ok(false),
        }
    };

    if !wait_until(inner, job.ptt_at, true, &mut || take_replacement(&mut samples).map(|_| ()))? {
        return Ok(TxOutcome::Halted);
    }
    // la scadenza si arma prima di accendere: se il comando si blocca, il controllo a tempo scatta lo stesso
    inner.watchdog.arm(Instant::now() + job.lead + audio_len + job.tail + job.grace + playback_slack(audio_len));
    let mut guard = PttGuard::engage(Arc::clone(&inner.ptt), Arc::clone(&inner.tracker))?.with_stop_audio(stop_audio(inner));

    if !wait_until(inner, job.audio_at, true, &mut || take_replacement(&mut samples).map(|_| ()))? {
        guard.release()?;
        return Ok(TxOutcome::Halted);
    }
    // diagnosi: a PTT acceso e prima dell'audio si chiede alla radio se e' davvero in trasmissione; picco e livello dell'onda finiscono nel rapporto
    let report = TxReport {
        peak: samples.iter().fold(0.0f32, |m, v| m.max(v.abs())),
        attenuation_tenths: attenuation,
        rate,
        ptt_target: inner.ptt.target(),
        ptt_readback: inner.ptt.read_state(),
    };
    let problems = report.problems();
    tracing::info!(
        "trasmissione: audio picco {:.1} dBFS a {} Hz, PTT {}{}",
        report.peak_dbfs(),
        report.rate,
        match report.ptt_readback {
            Some(true) => "letto dalla radio: acceso",
            Some(false) => "letto dalla radio: SPENTO",
            None => "non leggibile dalla radio",
        },
        report.ptt_target.as_deref().map(|t| format!(" ({t})")).unwrap_or_default()
    );
    for p in &problems {
        tracing::warn!("trasmissione: {p}");
    }
    let hook = lock(&inner.report_hook).clone();
    if let Some(h) = hook {
        h(&report);
    }
    *lock(&inner.report) = Some(report);
    // Avvio (anche tardivo): si parte dal punto dell'onda che a quest'ora sarebbe gia' arrivato (`Modulator`: `m_ic = (mstr - 500) * 48`)
    let play = |samples: &[f32]| -> Result<Option<Duration>, TxError> {
        // i passi di attesa sono da 10 ms: un avvio con meno di 20 ms di scarto e' in orario e non taglia niente
        let late = inner.clock.now().saturating_sub(job.audio_at);
        let late = if late < CHUNK * 2 { Duration::ZERO } else { late };
        let skip = (late.as_secs_f64() * f64::from(rate)).round() as usize;
        if skip >= samples.len() {
            return Ok(None);
        }
        let tail = if skip == 0 { samples.to_vec() } else { cut_head(samples, skip, fade_samples) };
        let len = Duration::from_secs_f64(tail.len() as f64 / f64::from(rate.max(1)));
        lock(&inner.sink).start(tail)?;
        Ok(Some(len))
    };
    inner.set_state(TxState::Transmitting);
    let Some(mut tail_len) = play(&samples)? else {
        // l'orologio ha superato la fine dell'onda mentre si aspettava il PTT
        guard.release()?;
        return Ok(TxOutcome::Completed);
    };

    let mut started = inner.clock.now();
    let mut limit = tail_len + Duration::from_secs(2) + playback_slack(tail_len);
    let halted = loop {
        if inner.halt.load(Ordering::SeqCst) || !lock(&inner.config).allow_tx {
            break true;
        }
        if take_replacement(&mut samples)? {
            // ritrasmissione: si ferma l'audio con la sua discesa e si riparte con il messaggio nuovo, dal punto giusto, senza toccare il PTT
            lock(&inner.sink).stop();
            std::thread::sleep(job.fade.max(Duration::from_millis(5)));
            match play(&samples)? {
                Some(len) => {
                    tail_len = len;
                    started = inner.clock.now();
                    limit = tail_len + Duration::from_secs(2) + playback_slack(tail_len);
                }
                None => break false,
            }
        }
        if !lock(&inner.sink).is_playing() {
            // un'uscita che si e' persa (scheda USB staccata, TCI che non chiede piu' audio) non e' una trasmissione finita: come `checkStream` di WSJT-X
            // la trasmissione si chiude con errore, invece di dare il messaggio per trasmesso intero
            if lock(&inner.sink).has_failed() {
                return Err(TxError::Audio("uscita audio persa durante la trasmissione".into()));
            }
            break false;
        }
        let elapsed = inner.clock.now().saturating_sub(started);
        if elapsed > limit {
            let failed = lock(&inner.sink).has_failed();
            // con i numeri: il rapporto dice di quanto il dispositivo e' piu' lento del previsto (segnalato dalla 0.11.239 su due PC)
            return Err(TxError::Audio(if failed {
                "uscita audio persa durante la trasmissione".into()
            } else {
                format!("riproduzione oltre la durata prevista ({:.1} s invece di {:.1} s, {rate} Hz)", elapsed.as_secs_f64(), tail_len.as_secs_f64())
            }));
        }
        inner.clock.sleep(CHUNK);
    };

    if halted {
        lock(&inner.sink).stop();
        // la discesa dell'audio avviene sul dispositivo, in tempo vero: si aspetta che finisca prima di togliere il PTT
        std::thread::sleep(job.fade.max(Duration::from_millis(5)));
    } else {
        wait_until(inner, inner.clock.now() + job.tail, false, &mut || Ok(()))?;
    }
    guard.release()?;
    Ok(if halted { TxOutcome::Halted } else { TxOutcome::Completed })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        clock::ManualClock,
        slot::slot_start,
        testing::{Recorder, RecordingPtt, RecordingSink, SinkState, TxEventKind},
    };
    use std::sync::atomic::Ordering::SeqCst;

    const RATE: u32 = 48_000;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Inizio di un periodo FT8 pari.
    fn base() -> Duration {
        slot_start(2_000_000, Mode::Ft8)
    }

    fn tone(seconds: f64) -> Vec<f32> {
        (0..(seconds * 12_000.0) as usize).map(|n| (0.9 * (2.0 * std::f64::consts::PI * 440.0 * n as f64 / 12_000.0).sin()) as f32).collect()
    }

    fn request(seconds: f64) -> TxRequest {
        TxRequest { wave: tone(seconds), mode: Mode::Ft8, parity: Parity::Even, start_delay: None }
    }

    fn config() -> TxConfig {
        TxConfig { allow_tx: true, attenuation_tenths: Some(100), ..TxConfig::default() }
    }

    struct Bench {
        clock: Arc<ManualClock>,
        rec: Arc<Recorder>,
        ptt: Arc<RecordingPtt>,
        sink: Arc<SinkState>,
        tx: Transmitter,
        interlock: Option<Arc<crate::ptt::TxInterlock>>,
    }

    /// Un banco di prova: orologio manuale mezzo secondo prima del periodo pari, PTT e dispositivo finti.
    fn bench_with(config: TxConfig, wrap: impl FnOnce(RecordingSink) -> Box<dyn AudioSink>) -> Bench {
        let clock = Arc::new(ManualClock::new(base() - ms(500)));
        let dyn_clock: Arc<dyn Clock> = clock.clone();
        let rec = Recorder::new(Arc::clone(&dyn_clock));
        let ptt = Arc::new(RecordingPtt::new(Arc::clone(&rec)));
        let (sink, state) = RecordingSink::new(Arc::clone(&rec), Arc::clone(&dyn_clock), RATE);
        let tx = Transmitter::new(dyn_clock, ptt.clone(), wrap(sink), config).expect("trasmettitore");
        Bench { clock, rec, ptt, sink: state, tx, interlock: None }
    }

    fn bench(config: TxConfig) -> Bench {
        let b = bench_with(config, |s| Box::new(s));
        b.tx.set_release_timing(ReleaseTiming::fast());
        b
    }

    /// Come `bench`, ma con il PTT dietro il blocco esterno (`TxInterlock`), che e' la strada vera in Aurora.
    fn bench_locked(config: TxConfig) -> Bench {
        let clock = Arc::new(ManualClock::new(base() - ms(500)));
        let dyn_clock: Arc<dyn Clock> = clock.clone();
        let rec = Recorder::new(Arc::clone(&dyn_clock));
        let ptt = Arc::new(RecordingPtt::new(Arc::clone(&rec)));
        let (sink, state) = RecordingSink::new(Arc::clone(&rec), Arc::clone(&dyn_clock), RATE);
        let interlock = Arc::new(crate::ptt::TxInterlock::new());
        interlock.attach(ptt.clone());
        let tx = Transmitter::new(dyn_clock, interlock.clone(), Box::new(sink), config).expect("trasmettitore");
        tx.set_release_timing(ReleaseTiming::fast());
        Bench { clock, rec, ptt, sink: state, tx, interlock: Some(interlock) }
    }

    fn ptt_ons(b: &Bench) -> usize {
        b.rec.events().iter().filter(|(_, k)| *k == TxEventKind::PttOn).count()
    }

    impl Bench {
        /// Porta avanti l'orologio a passi di 5 ms fino a `target` (senza aspettare nessuno se il thread ha finito).
        fn run_to(&self, target: Duration) {
            while self.clock.now() < target {
                if matches!(self.tx.state(), TxState::Waiting | TxState::Transmitting) {
                    self.clock.advance(ms(5));
                } else {
                    self.clock.advance_nowait(ms(5));
                }
            }
        }
    }

    /// Un dispositivo finto che sa applicare il livello dal vivo, come quello vero.
    struct LiveGainSink {
        inner: RecordingSink,
        gain: Arc<AtomicU32>,
    }

    impl AudioSink for LiveGainSink {
        fn sample_rate(&self) -> u32 {
            self.inner.sample_rate()
        }
        fn start(&mut self, samples: Vec<f32>) -> Result<(), TxError> {
            self.inner.start(samples)
        }
        fn is_playing(&self) -> bool {
            self.inner.is_playing()
        }
        fn stop(&mut self) {
            self.inner.stop()
        }
        fn live_gain(&self) -> Option<Arc<AtomicU32>> {
            Some(Arc::clone(&self.gain))
        }
    }

    #[test]
    fn a_free_transmission_starts_at_once_and_may_be_longer_than_a_slot() {
        let b = bench(config());
        let start = b.clock.now();
        b.tx.start_now(tone(40.0), Duration::from_secs(60)).expect("partita");
        b.run_to(start + ms(400));
        assert_eq!(b.tx.state(), TxState::Transmitting);
        assert!(b.ptt.is_on());
        assert!(matches!(b.tx.start_now(tone(1.0), Duration::from_secs(60)), Err(TxError::Busy)));
        b.tx.halt();
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert!(!b.ptt.is_on());
        // oltre il limite chiesto: rifiutata
        assert!(matches!(b.tx.start_now(tone(5.0), Duration::from_secs(2)), Err(TxError::TooLong { .. })));
    }

    #[test]
    fn a_stream_transmission_plays_every_piece_and_ends_after_closing() {
        let b = bench(config());
        let start = b.clock.now();
        b.tx.start_stream(tone(0.5)).expect("partita");
        b.run_to(start + ms(400));
        assert_eq!(b.tx.state(), TxState::Transmitting);
        assert!(b.ptt.is_on());
        assert!(matches!(b.tx.start_now(tone(1.0), Duration::from_secs(60)), Err(TxError::Busy)));
        // i pezzi arrivano mentre si trasmette: la trasmissione resta aperta finche' non si chiude
        for _ in 0..4 {
            b.tx.append_stream(&tone(0.5)).expect("pezzo");
            b.run_to(b.clock.now() + ms(500));
        }
        b.run_to(b.clock.now() + ms(2000));
        assert_eq!(b.tx.state(), TxState::Transmitting, "senza chiusura resta in trasmissione");
        let played = b.tx.stream_played().expect("campioni suonati");
        assert!(played >= 29_000 && played <= 30_000, "suonati {played} campioni a 12 kHz");
        b.tx.append_stream(&tone(0.5)).expect("pezzo");
        b.tx.close_stream();
        assert!(matches!(b.tx.append_stream(&tone(0.1)), Err(TxError::NotRunning)));
        b.run_to(b.clock.now() + ms(1500));
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert_eq!(b.tx.last_outcome(), Some(TxOutcome::Completed));
        assert!(!b.ptt.is_on());
        // 3 s di onda a 12 kHz, a 48 kHz: tutti i campioni, ricampionati senza salti fra i pezzi
        let n = lock(&b.sink.samples).len();
        assert_eq!(n, 3 * RATE as usize, "campioni {n}");
    }

    #[test]
    fn the_level_follows_the_slider_even_while_transmitting() {
        let gain = Arc::new(AtomicU32::new(1.0f32.to_bits()));
        let shared = Arc::clone(&gain);
        let b = bench_with(config(), move |s| Box::new(LiveGainSink { inner: s, gain: shared }));
        // il livello iniziale della configurazione e' gia' nel dispositivo
        assert!((f32::from_bits(gain.load(Ordering::SeqCst)) - attenuation_to_gain(100)).abs() < 1e-6);
        b.tx.schedule(request(1.0)).expect("pianificata");
        b.run_to(base() + ms(800));
        assert_eq!(b.tx.state(), TxState::Transmitting);
        // l'onda e' consegnata a livello pieno: il livello lo applica il dispositivo
        let peak = lock(&b.sink.samples).iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.85, "picco {peak}");
        // il cursore si muove in trasmissione: il guadagno cambia subito
        let mut louder = config();
        louder.attenuation_tenths = Some(0);
        b.tx.set_config(louder).expect("config");
        assert!((f32::from_bits(gain.load(Ordering::SeqCst)) - 1.0).abs() < 1e-6);
        let mut quieter = config();
        quieter.attenuation_tenths = Some(200);
        b.tx.set_config(quieter).expect("config");
        assert!((f32::from_bits(gain.load(Ordering::SeqCst)) - 0.1).abs() < 1e-6);
        b.tx.halt();
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
    }

    #[test]
    fn nothing_is_sent_unless_allowed_and_levelled() {
        let b = bench(TxConfig::default());
        assert_eq!(b.tx.schedule(request(1.0)), Err(TxError::NotAllowed));
        let mut c = config();
        c.attenuation_tenths = None;
        b.tx.set_config(c).expect("config");
        assert_eq!(b.tx.schedule(request(1.0)), Err(TxError::LevelNotSet));
        b.tx.set_config(config()).expect("config");
        assert_eq!(b.tx.schedule(TxRequest { wave: Vec::new(), mode: Mode::Ft8, parity: Parity::Even, start_delay: None }), Err(TxError::EmptyWave));
        assert_eq!(b.tx.schedule(TxRequest { wave: vec![f32::NAN; 10], mode: Mode::Ft8, parity: Parity::Even, start_delay: None }), Err(TxError::InvalidWave));
        assert!(matches!(b.tx.schedule(request(15.0)), Err(TxError::TooLong { .. })));
        // FT4: anche un'onda da FT8 non entra nei 7,5 s
        assert!(matches!(b.tx.schedule(TxRequest { wave: tone(8.0), mode: Mode::Ft4, parity: Parity::Even, start_delay: None }), Err(TxError::TooLong { .. })));
        assert!(b.rec.events().is_empty());
        assert_eq!(b.tx.state(), TxState::Idle);
        let mut bad = config();
        bad.ptt_lead = Duration::from_secs(5);
        assert!(matches!(b.tx.set_config(bad), Err(TxError::InvalidConfig(_))));
    }

    #[test]
    fn the_report_of_a_transmission_has_the_audio_peak_and_no_problems() {
        let b = bench(config());
        assert!(b.tx.last_report().is_none());
        b.tx.schedule(request(1.0)).expect("pianificata");
        b.run_to(base() + ms(1700));
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        let r = b.tx.last_report().expect("rapporto");
        // onda a 0,9 attenuata di 10 dB: picco circa 0,28
        assert!(r.peak > 0.2 && r.peak < 0.35, "picco {}", r.peak);
        assert_eq!(r.attenuation_tenths, 100);
        assert_eq!(r.rate, RATE);
        assert_eq!(r.ptt_readback, None, "il PTT finto non si legge");
        assert!(r.problems().is_empty(), "problemi: {:?}", r.problems());
    }

    #[test]
    fn a_report_flags_a_silent_wave_and_a_radio_that_says_it_is_receiving() {
        let r = TxReport { peak: 0.0, attenuation_tenths: 0, rate: RATE, ptt_target: None, ptt_readback: Some(false) };
        assert_eq!(r.problems().len(), 2);
        assert_eq!(r.peak_dbfs(), f32::NEG_INFINITY);
        let ok = TxReport { peak: 0.5, attenuation_tenths: 0, rate: RATE, ptt_target: None, ptt_readback: Some(true) };
        assert!(ok.problems().is_empty());
        assert!((ok.peak_dbfs() + 6.02).abs() < 0.05);
    }

    /// UltraFOX (SuperFox di WSJT-X) parte a 0,4 s, non a 0,5 s (`Modulator.cpp:166`); gli altri modi restano come prima.
    #[test]
    fn a_start_delay_in_the_request_replaces_the_one_of_the_mode() {
        let b = bench(config());
        let plan = b.tx.schedule(TxRequest { start_delay: Some(ms(400)), ..request(1.0) }).expect("pianificata");
        assert_eq!(plan.audio_start, base() + ms(370), "0,4 s meno 30 ms di anticipo");
        assert_eq!(plan.ptt_on, base() + ms(170));
    }

    #[test]
    fn it_starts_at_the_right_time_with_ptt_before_and_after() {
        let b = bench(config());
        let plan = b.tx.schedule(request(1.0)).expect("pianificata");
        // periodo pari: inizia fra mezzo secondo, audio a +0,5 s meno 30 ms di anticipo, PTT 200 ms prima
        assert_eq!(plan.slot_start, base());
        assert_eq!(plan.audio_start, base() + ms(470));
        assert_eq!(plan.ptt_on, base() + ms(270));
        assert_eq!(plan.wave_len, Duration::from_secs(1));
        assert_eq!(b.tx.state(), TxState::Waiting);

        b.run_to(base() + ms(200));
        assert!(!b.ptt.is_on(), "PTT acceso troppo presto");
        assert!(b.rec.events().is_empty());

        b.run_to(base() + ms(420));
        assert!(b.ptt.is_on());
        assert_eq!(b.tx.state(), TxState::Waiting, "l'audio non deve essere ancora partito");

        b.run_to(base() + ms(600));
        assert_eq!(b.tx.state(), TxState::Transmitting);
        b.run_to(base() + ms(1700));
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert_eq!(b.tx.state(), TxState::Idle);
        assert_eq!(b.tx.last_outcome(), Some(TxOutcome::Completed));

        let ptt_on = b.rec.time_of(&TxEventKind::PttOn).expect("PTT acceso");
        let audio = b.rec.time_of(&TxEventKind::AudioStart(RATE as usize)).expect("audio partito");
        let ptt_off = b.rec.time_of(&TxEventKind::PttOff).expect("PTT spento");
        // le attese avanzano a passi di 10 ms: il ritardo possibile e' di pochi passi
        let near = |t: Duration, want: Duration| t >= want && t <= want + ms(30);
        assert!(near(ptt_on, plan.ptt_on), "PTT acceso a {ptt_on:?}");
        assert!(near(audio, plan.audio_start), "audio a {audio:?}");
        // l'audio dura 1 s: il PTT si spegne 200 ms dopo
        assert!(near(ptt_off, audio + ms(1200)), "PTT spento a {ptt_off:?}");
        assert!(audio - ptt_on >= ms(195), "il PTT deve precedere l'audio di circa 200 ms");
        assert!(!b.ptt.is_on());
        let kinds: Vec<TxEventKind> = b.rec.events().into_iter().map(|(_, k)| k).collect();
        assert_eq!(kinds, [TxEventKind::PttOn, TxEventKind::AudioStart(RATE as usize), TxEventKind::PttOff]);

        // l'audio e' stato attenuato di 10 dB e ha le rampe
        let samples = b.sink.samples.lock().expect("campioni").clone();
        assert_eq!(samples.len(), RATE as usize);
        assert_eq!(samples[0], 0.0);
        let peak = samples.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 0.9 * 0.316_23).abs() < 0.02, "picco {peak}");
    }

    #[test]
    fn halt_stops_audio_and_ptt_at_once() {
        let b = bench(config());
        b.tx.schedule(request(1.0)).expect("pianificata");
        b.run_to(base() + ms(800));
        assert_eq!(b.tx.state(), TxState::Transmitting);
        b.tx.halt();
        assert!(b.tx.wait_idle(Duration::from_secs(2)), "halt non ha fermato il thread");
        assert_eq!(b.tx.state(), TxState::Stopped);
        assert_eq!(b.tx.last_outcome(), Some(TxOutcome::Halted));
        assert!(!b.ptt.is_on());
        let kinds: Vec<TxEventKind> = b.rec.events().into_iter().map(|(_, k)| k).collect();
        assert_eq!(kinds, [TxEventKind::PttOn, TxEventKind::AudioStart(RATE as usize), TxEventKind::AudioStop, TxEventKind::PttOff]);
        // l'ora e' ferma: tutto e' avvenuto nell'istante dell'halt, ben prima della fine naturale (+1,47 s)
        let off = b.rec.time_of(&TxEventKind::PttOff).expect("PTT spento");
        assert!(off <= base() + ms(810), "{off:?}");
        // e dopo non riparte niente
        b.run_to(base() + ms(2000));
        assert_eq!(b.rec.events().len(), 4);
    }

    #[test]
    fn halt_while_waiting_never_turns_the_ptt_on() {
        let b = bench(config());
        b.tx.schedule(request(1.0)).expect("pianificata");
        b.run_to(base() + ms(200));
        b.tx.halt();
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert_eq!(b.tx.state(), TxState::Stopped);
        assert_eq!(b.tx.last_outcome(), Some(TxOutcome::Halted));
        assert!(b.rec.events().is_empty());
        // dopo uno stop si puo' richiedere di nuovo (periodo dispari successivo)
        let again = b.tx.schedule(TxRequest { wave: tone(1.0), mode: Mode::Ft8, parity: Parity::Odd, start_delay: None }).expect("di nuovo");
        assert_eq!(again.slot_start, base() + Duration::from_secs(15));
    }

    #[test]
    fn two_transmissions_never_overlap() {
        let b = bench(config());
        b.tx.schedule(request(1.0)).expect("prima");
        assert_eq!(b.tx.schedule(request(1.0)), Err(TxError::Busy));
        assert_eq!(b.tx.schedule(TxRequest { wave: tone(1.0), mode: Mode::Ft8, parity: Parity::Odd, start_delay: None }), Err(TxError::Busy));
        b.run_to(base() + ms(600));
        assert_eq!(b.tx.schedule(request(1.0)), Err(TxError::Busy), "nemmeno mentre trasmette");
    }

    #[test]
    fn a_failing_device_turns_the_ptt_off() {
        let b = bench(config());
        b.sink.fail_start.store(true, SeqCst);
        b.tx.schedule(request(1.0)).expect("pianificata");
        b.run_to(base() + ms(600));
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert_eq!(b.tx.state(), TxState::Stopped);
        assert!(matches!(b.tx.last_outcome(), Some(TxOutcome::Failed(_))));
        assert!(!b.ptt.is_on());
        let kinds: Vec<TxEventKind> = b.rec.events().into_iter().map(|(_, k)| k).collect();
        assert_eq!(kinds, [TxEventKind::PttOn, TxEventKind::PttOff]);
    }

    #[test]
    fn a_failing_ptt_prevents_the_audio() {
        let b = bench(config());
        b.ptt.fail_on.store(true, SeqCst);
        b.tx.schedule(request(1.0)).expect("pianificata");
        b.run_to(base() + ms(600));
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert_eq!(b.tx.state(), TxState::Stopped);
        assert!(matches!(b.tx.last_outcome(), Some(TxOutcome::Failed(_))));
        assert!(b.rec.events().is_empty(), "senza PTT non deve partire l'audio");
    }

    /// Un dispositivo che va in panico quando parte l'audio.
    struct PanickySink(RecordingSink);

    impl AudioSink for PanickySink {
        fn sample_rate(&self) -> u32 {
            self.0.sample_rate()
        }
        fn start(&mut self, _samples: Vec<f32>) -> Result<(), TxError> {
            panic!("panico di prova nella riproduzione");
        }
        fn is_playing(&self) -> bool {
            self.0.is_playing()
        }
        fn stop(&mut self) {
            self.0.stop();
        }
    }

    #[test]
    fn a_panic_in_the_playback_thread_turns_the_ptt_off() {
        let b = bench_with(config(), |s| Box::new(PanickySink(s)));
        b.tx.schedule(request(1.0)).expect("pianificata");
        b.run_to(base() + ms(600));
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert_eq!(b.tx.state(), TxState::Stopped);
        match b.tx.last_outcome() {
            Some(TxOutcome::Failed(why)) => assert!(why.contains("panico"), "{why}"),
            other => panic!("esito inatteso: {other:?}"),
        }
        assert!(!b.ptt.is_on());
        let kinds: Vec<TxEventKind> = b.rec.events().into_iter().map(|(_, k)| k).collect();
        assert_eq!(kinds, [TxEventKind::PttOn, TxEventKind::PttOff]);
        // e il trasmettitore e' ancora utilizzabile
        assert!(b.tx.schedule(TxRequest { wave: tone(1.0), mode: Mode::Ft8, parity: Parity::Odd, start_delay: None }).is_ok());
    }

    #[test]
    fn the_watchdog_turns_the_ptt_off_when_the_thread_is_stuck() {
        let mut c = config();
        c.watchdog_grace = ms(100);
        let b = bench(c);
        *b.sink.hang_in_start.lock().expect("attesa") = ms(900);
        // 0,1 s di audio: scadenza a tempo vero = 100 (anticipo) + 100 (audio) + 50 (coda) + 100 (margine) = 350 ms
        b.tx.schedule(request(0.1)).expect("pianificata");
        b.run_to(base() + ms(475));
        let limit = Instant::now() + Duration::from_secs(3);
        while b.ptt.is_on() && Instant::now() < limit {
            std::thread::sleep(ms(10));
        }
        assert!(!b.ptt.is_on(), "il controllo non ha spento il PTT");
        assert!(b.tx.watchdog_trips() >= 1);
        // il thread, quando il dispositivo risponde, vede lo stop e chiude
        assert!(b.tx.wait_idle(Duration::from_secs(3)));
        assert_eq!(b.tx.state(), TxState::Stopped);
        assert!(!b.ptt.is_on());
    }

    #[test]
    fn a_ptt_that_will_not_turn_off_is_retried_by_the_watchdog() {
        let b = bench(config());
        b.ptt.fail_off.store(true, SeqCst);
        b.tx.schedule(request(0.2)).expect("pianificata");
        b.run_to(base() + ms(900));
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert!(matches!(b.tx.last_outcome(), Some(TxOutcome::Failed(_))));
        assert!(b.ptt.is_on(), "il guasto simulato impedisce lo spegnimento");
        // appena il comando torna a funzionare il controllo lo spegne da solo
        b.ptt.fail_off.store(false, SeqCst);
        let limit = Instant::now() + Duration::from_secs(3);
        while b.ptt.is_on() && Instant::now() < limit {
            std::thread::sleep(ms(10));
        }
        assert!(!b.ptt.is_on());
    }

    #[test]
    fn behind_the_interlock_a_ptt_that_will_not_turn_off_is_retried_too() {
        let b = bench_locked(config());
        b.ptt.fail_off.store(true, SeqCst);
        b.tx.schedule(request(0.2)).expect("pianificata");
        b.run_to(base() + ms(900));
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert!(b.tx.ptt_stuck().is_some(), "PTT non spento, e il blocco esterno lo dice");
        assert!(b.ptt.is_on());
        b.ptt.fail_off.store(false, SeqCst);
        let limit = Instant::now() + Duration::from_secs(3);
        while (b.ptt.is_on() || b.tx.ptt_stuck().is_some()) && Instant::now() < limit {
            std::thread::sleep(ms(10));
        }
        assert!(!b.ptt.is_on(), "il controllo a tempo ha rispento il PTT dietro il blocco esterno");
        assert!(b.tx.ptt_stuck().is_none());
    }

    #[test]
    fn dropping_the_transmitter_with_a_mute_radio_does_not_wait_for_the_ladder() {
        // tempi veri: la scala intera sarebbe di 3,7 s
        let b = bench_with(config(), |s| Box::new(s));
        b.ptt.fail_off.store(true, SeqCst);
        b.tx.schedule(request(0.2)).expect("pianificata");
        b.run_to(base() + ms(900));
        assert!(b.tx.wait_idle(Duration::from_secs(8)));
        assert!(b.ptt.is_on());
        let t = Instant::now();
        drop(b.tx);
        assert!(t.elapsed() < ms(300), "il Drop ha aspettato {:?}", t.elapsed());
    }

    #[test]
    fn a_stuck_ptt_blocks_every_new_transmission_until_it_is_confirmed_off() {
        let b = bench_locked(config());
        let told = Arc::new(Mutex::new(Vec::<bool>::new()));
        let seen = Arc::clone(&told);
        b.tx.set_stuck_hook(Some(Arc::new(move |info| lock(&seen).push(info.is_some()))));
        b.ptt.fail_off.store(true, SeqCst);
        b.tx.schedule(request(0.2)).expect("pianificata");
        b.run_to(base() + ms(900));
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert!(matches!(b.tx.last_outcome(), Some(TxOutcome::Failed(why)) if why.contains("PTT non spento")));
        let info = b.tx.ptt_stuck().expect("PTT non spento");
        assert!(info.attempts >= 5, "{info:?}");
        assert_eq!(ptt_ons(&b), 1);
        // niente rientro in trasmissione, ne' libera ne' a periodo, ne' a flusso: il PTT non riceve altri comandi di accensione
        assert!(matches!(b.tx.schedule(TxRequest { wave: tone(1.0), mode: Mode::Ft8, parity: Parity::Odd, start_delay: None }), Err(TxError::PttStuck(_))));
        assert!(matches!(b.tx.start_now(tone(1.0), Duration::from_secs(5)), Err(TxError::PttStuck(_))));
        assert!(matches!(b.tx.start_stream(tone(1.0)), Err(TxError::PttStuck(_))));
        assert_eq!(ptt_ons(&b), 1, "nessuna nuova accensione");
        // l'avviso e' stato dato (almeno una volta) e non e' ancora stato tolto
        assert!(lock(&told).first().copied().unwrap_or(false));
        assert_eq!(lock(&told).last(), Some(&true));
        // la radio risponde di nuovo: il controllo spegne, l'avviso si toglie e si puo' trasmettere
        b.ptt.fail_off.store(false, SeqCst);
        let limit = Instant::now() + Duration::from_secs(3);
        while b.tx.ptt_stuck().is_some() && Instant::now() < limit {
            std::thread::sleep(ms(10));
        }
        assert!(b.tx.ptt_stuck().is_none());
        assert!(!b.ptt.is_on());
        assert_eq!(lock(&told).last(), Some(&false), "avviso tolto");
        assert!(b.tx.schedule(TxRequest { wave: tone(1.0), mode: Mode::Ft8, parity: Parity::Odd, start_delay: None }).is_ok());
    }

    /// Il PTT rimasto acceso, poi spento da un'altra via (un TxInhibit UDP passa dall'interblocco): il tracker non lo sa.
    fn stuck_then_off_behind_the_trackers_back() -> (Bench, Arc<Mutex<Vec<bool>>>) {
        let b = bench_locked(config());
        // niente tentativi del controllo a tempo di mezzo: i tentativi lunghi sarebbero ogni 60 s (prima di ogni trasmissione, senza gare)
        b.tx.set_release_timing(ReleaseTiming { long_step: Duration::from_secs(60), ..ReleaseTiming::fast() });
        let told = Arc::new(Mutex::new(Vec::<bool>::new()));
        let seen = Arc::clone(&told);
        b.tx.set_stuck_hook(Some(Arc::new(move |info| lock(&seen).push(info.is_some()))));
        b.ptt.fail_off.store(true, SeqCst);
        b.tx.schedule(request(0.2)).expect("pianificata");
        b.run_to(base() + ms(900));
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert!(b.tx.ptt_stuck().is_some());
        b.ptt.fail_off.store(false, SeqCst);
        let il = b.interlock.as_ref().expect("interblocco");
        il.command("AMP", 60_000, "prova");
        assert!(!b.ptt.is_on(), "l'interblocco ha spento il PTT");
        assert!(!crate::ptt::Ptt::is_on(&**il));
        (b, told)
    }

    #[test]
    fn a_ptt_turned_off_by_the_interlock_lifts_the_block_at_the_next_request() {
        let (b, told) = stuck_then_off_behind_the_trackers_back();
        assert!(b.tx.ptt_stuck().is_some(), "il tracker non lo sa ancora");
        assert!(b.tx.schedule(TxRequest { wave: tone(1.0), mode: Mode::Ft8, parity: Parity::Odd, start_delay: None }).is_ok(), "non resta bloccata per sempre");
        assert!(b.tx.ptt_stuck().is_none());
        assert_eq!(lock(&told).last(), Some(&false), "avviso tolto");
    }

    #[test]
    fn stop_tx_lifts_the_block_when_the_ptt_is_already_off() {
        let (b, told) = stuck_then_off_behind_the_trackers_back();
        b.tx.halt();
        assert!(b.tx.ptt_stuck().is_none());
        assert_eq!(lock(&told).last(), Some(&false));
    }

    #[test]
    fn a_rebuilt_chain_with_a_stuck_ptt_leaves_no_orphan_alert_and_no_forgotten_ptt() {
        use crate::ptt::{Ptt, TxInterlock};
        let clock = Arc::new(ManualClock::new(base() - ms(500)));
        let dyn_clock: Arc<dyn Clock> = clock.clone();
        let rec = Recorder::new(Arc::clone(&dyn_clock));
        let old_ptt = Arc::new(RecordingPtt::new(Arc::clone(&rec)));
        let interlock = Arc::new(TxInterlock::new());
        interlock.attach(old_ptt.clone());
        interlock.set(true).expect("acceso");
        old_ptt.fail_off.store(true, SeqCst);
        // le impostazioni cambiano: la catena si ricostruisce con un PTT nuovo mentre il vecchio non si spegne
        let new_ptt = Arc::new(RecordingPtt::new(Arc::clone(&rec)));
        interlock.attach(new_ptt.clone());
        assert!(interlock.has_orphan() && interlock.is_on(), "il PTT vecchio non si dimentica");
        let (sink, _state) = RecordingSink::new(Arc::clone(&rec), Arc::clone(&dyn_clock), RATE);
        let tx = Transmitter::new(dyn_clock, interlock.clone(), Box::new(sink), config()).expect("trasmettitore");
        tx.set_release_timing(ReleaseTiming::fast());
        let told = Arc::new(Mutex::new(Vec::<bool>::new()));
        let seen = Arc::clone(&told);
        tx.set_stuck_hook(Some(Arc::new(move |info| lock(&seen).push(info.is_some()))));
        assert!(tx.ptt_stuck().is_some(), "la nuova catena parte con il blocco");
        assert_eq!(lock(&told).as_slice(), [true], "e dice l'avviso subito");
        assert!(matches!(tx.start_now(tone(1.0), Duration::from_secs(5)), Err(TxError::PttStuck(_))));
        // la radio risponde: il controllo a tempo spegne il PTT vecchio e l'avviso si toglie
        old_ptt.fail_off.store(false, SeqCst);
        let limit = Instant::now() + Duration::from_secs(3);
        while tx.ptt_stuck().is_some() && Instant::now() < limit {
            std::thread::sleep(ms(10));
        }
        assert!(tx.ptt_stuck().is_none());
        assert!(!old_ptt.is_on() && !interlock.has_orphan());
        assert_eq!(lock(&told).last(), Some(&false));
    }

    #[test]
    fn stop_tx_asks_for_an_immediate_attempt_while_the_ptt_is_stuck() {
        let b = bench_locked(config());
        // i tentativi lunghi sarebbero ogni 30 s: se STOP TX non ne chiedesse uno subito il test scadrebbe
        b.tx.set_release_timing(ReleaseTiming { long_step: Duration::from_secs(30), ..ReleaseTiming::fast() });
        b.ptt.fail_off.store(true, SeqCst);
        b.tx.schedule(request(0.2)).expect("pianificata");
        b.run_to(base() + ms(900));
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert!(b.tx.ptt_stuck().is_some());
        b.ptt.fail_off.store(false, SeqCst);
        b.tx.halt();
        let limit = Instant::now() + Duration::from_secs(3);
        while b.tx.ptt_stuck().is_some() && Instant::now() < limit {
            std::thread::sleep(ms(10));
        }
        assert!(b.tx.ptt_stuck().is_none(), "STOP TX ha fatto un tentativo subito");
    }

    #[test]
    fn revoking_the_permission_while_waiting_cancels_the_transmission() {
        let b = bench(config());
        b.tx.schedule(request(1.0)).expect("pianificata");
        // prima del PTT (che con l'anticipo di 200 ms si accende a +270 ms)
        b.run_to(base() + ms(200));
        let mut c = b.tx.config();
        c.allow_tx = false;
        b.tx.set_config(c).expect("config");
        b.clock.advance(ms(20));
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert_eq!(b.tx.state(), TxState::Stopped);
        assert_eq!(b.tx.last_outcome(), Some(TxOutcome::Failed(TxError::NotAllowed.to_string())));
        assert!(b.rec.events().is_empty());
    }

    #[test]
    fn revoking_the_permission_while_transmitting_stops_it() {
        let b = bench(config());
        b.tx.schedule(request(1.0)).expect("pianificata");
        b.run_to(base() + ms(800));
        assert_eq!(b.tx.state(), TxState::Transmitting);
        let mut c = b.tx.config();
        c.allow_tx = false;
        b.tx.set_config(c).expect("config");
        b.clock.advance(ms(20));
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert_eq!(b.tx.state(), TxState::Stopped);
        assert!(!b.ptt.is_on());
        assert!(b.rec.time_of(&TxEventKind::AudioStop).is_some());
    }

    /// Il primo evento di inizio audio registrato, con la lunghezza dell'onda consegnata al dispositivo.
    fn audio_starts(b: &Bench) -> Vec<usize> {
        b.rec.events().into_iter().filter_map(|(_, k)| if let TxEventKind::AudioStart(n) = k { Some(n) } else { None }).collect()
    }

    /// Porta avanti l'orologio a passi di 5 ms finche' `done` e' vero (al massimo 2 s di tempo vero).
    fn advance_until(b: &Bench, done: impl Fn(&Bench) -> bool) {
        let limit = Instant::now() + Duration::from_secs(2);
        while !done(b) && Instant::now() < limit {
            b.clock.advance(ms(5));
        }
    }

    /// Avvio tardivo come il `Modulator` di JTDX (`m_ic = (mstr - 500) * 48`): si trasmette la **coda** dell'onda, dal punto in cui sarebbe a quest'ora,
    /// non da capo. Qui 0,7 s dopo l'inizio del periodo: l'audio nominale (0,47 s) e' partito 0,23 s fa e dell'onda da 0,3 s restano 0,07 s.
    #[test]
    fn a_slightly_late_request_transmits_the_tail_of_the_wave() {
        let b = bench(config());
        b.clock.advance_nowait(ms(1200));
        let plan = b.tx.schedule(request(0.3)).expect("pianificata in ritardo");
        assert_eq!(plan.slot_start, base());
        assert!(plan.late >= ms(225) && plan.late <= ms(235), "{:?}", plan.late);
        advance_until(&b, |b| !audio_starts(b).is_empty());
        let started = audio_starts(&b);
        assert_eq!(started.len(), 1, "l'audio in ritardo non e' partito");
        let expected = ((0.3 - 0.23) * f64::from(RATE)) as usize;
        assert!(started[0].abs_diff(expected) < (0.02 * f64::from(RATE)) as usize, "coda di {} campioni, attesi circa {expected}", started[0]);
        // la coda comincia con una rampa (nessun click) e il PTT e' gia' acceso
        let first = b.sink.samples.lock().expect("campioni")[0];
        assert_eq!(first, 0.0);
        let on = b.rec.time_of(&TxEventKind::PttOn).expect("PTT acceso");
        assert!(on <= base() + ms(720), "{on:?}");
        b.tx.halt();
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
    }

    /// Una trasmissione in orario non taglia niente: l'avvio con pochi ms di scarto parte da capo.
    #[test]
    fn an_on_time_request_is_not_cut() {
        let b = bench(config());
        b.tx.schedule(request(1.0)).expect("pianificata");
        b.run_to(base() + ms(700));
        assert_eq!(audio_starts(&b), vec![RATE as usize]);
    }

    /// La finestra di avvio e' la durata del messaggio di JTDX (13,64 s in FT8): a 12 s dall'inizio un'onda da 12,64 s ha ancora 1 s da trasmettere,
    /// oltre la fine dell'onda o la finestra non si parte (`TooLate`), perche' non resterebbe niente.
    #[test]
    fn the_start_window_is_the_message_duration() {
        let b = bench(config());
        b.clock.advance_nowait(ms(12_500));
        let plan = b.tx.schedule(request(12.64)).expect("a 12 s dall'inizio resta 1 s di messaggio");
        assert!(plan.late > Duration::from_secs(11) && plan.late < Duration::from_secs(12));
        advance_until(&b, |b| !audio_starts(b).is_empty());
        let len = audio_starts(&b)[0] as f64 / f64::from(RATE);
        assert!(len > 0.5 && len < 1.5, "coda di {len} s");
        b.tx.halt();
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        // 13,5 s: dell'onda da 12,64 s non resta niente
        b.clock.advance_nowait(ms(1_500));
        let err = b.tx.schedule(request(12.64)).expect_err("niente da trasmettere");
        assert!(matches!(err, TxError::TooLate { .. }), "{err}");
        // oltre i 13,64 s della finestra: troppo tardi anche per un'onda piu' corta
        b.clock.advance_nowait(ms(500));
        let err = b.tx.schedule(request(1.0)).expect_err("fuori finestra");
        assert!(matches!(err, TxError::TooLate { .. }), "{err}");
    }

    /// Un tetto esplicito (`max_late`) restringe la finestra: oltre 1 s dall'inizio nominale dell'audio non si parte.
    #[test]
    fn an_explicit_cap_refuses_late_requests() {
        let mut c = config();
        c.max_late = Some(ms(1000));
        let b = bench(c);
        b.clock.advance_nowait(ms(2000));
        let err = b.tx.schedule(request(0.3)).expect_err("oltre il tetto");
        assert!(matches!(err, TxError::TooLate { .. }), "{err}");
    }

    /// Ritrasmissione (`m_restart`): se il messaggio cambia mentre si aspetta, parte quello nuovo.
    #[test]
    fn a_replacement_before_the_start_changes_the_wave() {
        let b = bench(config());
        b.tx.schedule(request(1.0)).expect("pianificata");
        b.run_to(base() + ms(200));
        b.tx.replace(tone(2.0)).expect("sostituita");
        b.run_to(base() + ms(700));
        assert_eq!(audio_starts(&b), vec![2 * RATE as usize], "e' partita l'onda nuova");
        b.tx.halt();
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        // senza niente in corso non c'e' niente da sostituire
        assert_eq!(b.tx.replace(tone(1.0)), Err(TxError::NotRunning));
    }

    /// Ritrasmissione a meta' trasmissione: l'audio si ferma con la sua discesa e riparte con il messaggio nuovo dalla coda, **senza togliere il PTT**.
    #[test]
    fn a_replacement_while_transmitting_restarts_the_audio_from_the_tail_without_dropping_the_ptt() {
        let b = bench(config());
        b.tx.schedule(request(3.0)).expect("pianificata");
        b.run_to(base() + ms(1500));
        assert_eq!(b.tx.state(), TxState::Transmitting);
        b.tx.replace(tone(3.0)).expect("sostituita");
        advance_until(&b, |b| audio_starts(b).len() >= 2);
        let started = audio_starts(&b);
        assert_eq!(started.len(), 2, "{started:?}");
        assert_eq!(started[0], 3 * RATE as usize);
        // a 1,5 s dall'inizio dell'audio nominale (0,47 s) sono passati circa 1,03 s: restano circa 1,97 s
        let tail = started[1] as f64 / f64::from(RATE);
        assert!(tail > 1.8 && tail < 2.1, "coda di {tail} s");
        assert!(b.ptt.is_on(), "il PTT non si e' mai spento");
        let kinds: Vec<TxEventKind> = b.rec.events().into_iter().map(|(_, k)| k).collect();
        assert_eq!(kinds.iter().filter(|k| **k == TxEventKind::PttOn).count(), 1);
        assert!(!kinds.contains(&TxEventKind::PttOff));
        b.tx.halt();
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert!(!b.ptt.is_on());
    }

    #[test]
    fn the_state_listener_sees_the_transitions() {
        let b = bench(config());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        b.tx.set_listener(Some(Arc::new(move |s| sink.lock().expect("elenco").push(s))));
        b.tx.schedule(request(0.2)).expect("pianificata");
        b.run_to(base() + ms(1000));
        assert!(b.tx.wait_idle(Duration::from_secs(2)));
        assert_eq!(*seen.lock().expect("elenco"), [TxState::Waiting, TxState::Transmitting, TxState::Idle]);
    }

    #[test]
    fn dropping_the_transmitter_while_waiting_leaves_nothing_on() {
        let b = bench(config());
        b.tx.schedule(request(1.0)).expect("pianificata");
        b.run_to(base() + ms(420));
        assert!(b.ptt.is_on());
        let ptt = Arc::clone(&b.ptt);
        drop(b);
        assert!(!ptt.is_on());
    }
}
