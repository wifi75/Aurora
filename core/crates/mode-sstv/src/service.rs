//! Il servizio SSTV: riceve una copia dell'audio d'ingresso (solo quando l'ascolto e' acceso: l'FT8 non se ne accorge), decodifica in un
//! thread suo, salva le immagini, e trasmette un'immagine con la catena di trasmissione di Aurora (audio d'uscita e PTT).
//! Impostazioni in `sstv.json`, immagini in `sstv/` (o nella cartella scelta).

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel},
    },
    time::{Duration, Instant},
};

use aurora_core::SstvEvent;
use base64::Engine as _;
use mode_dsstv::tuning::{SPECTRUM_STEP_HZ, SpectrumMeter};
use serde::{Deserialize, Serialize};

use crate::{
    Decoder, DecoderConfig, DecoderEvent, RATE, RgbImage, SstvError, SstvMode,
    digital::{Bandwidth, DIGITAL_HEIGHT, DIGITAL_MODE_ID, DIGITAL_WIDTH, DigitalBackend, DigitalEncoder, DigitalEvent, DigitalSettings, Interleave, PendingDigital, Protection, Qam, Robustness, SstvFamily},
    encoder::encode_with_id,
    image_io::{decode_image, encode_png, fit_cover},
    resample::Resampler,
    store::{EntryExtra, ImageEntry, ImageStore},
};

/// La catena di trasmissione vista dall'SSTV (la fornisce il programma: `tx-native` con il PTT scelto).
pub trait SstvTxPort: Send + Sync {
    /// Trasmette subito l'onda (12 kHz, mono, picco 1), fuori dai periodi FT8.
    fn start(&self, wave: Vec<f32>) -> Result<(), String>;
    fn halt(&self);
    fn is_busy(&self) -> bool;
}

pub type Emitter = Arc<dyn Fn(SstvEvent) + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SstvSettings {
    /// Modo proposto in trasmissione.
    pub default_mode: SstvMode,
    /// Salva da sola ogni immagine ricevuta.
    pub auto_save: bool,
    /// Salva anche le immagini trasmesse (cronologia).
    pub save_tx: bool,
    /// Ascolto acceso all'avvio di Aurora.
    pub auto_receive: bool,
    /// Solo questo modo in ricezione.
    pub lock_mode: Option<SstvMode>,
    /// Cartella delle immagini ricevute (vuota: la cartella `history` dentro la cartella di Aurora).
    pub folder: String,
    /// Cartella da cui si prendono le foto da trasmettere (vuota: nessuna).
    pub tx_folder: String,
    /// Correzione della sintonia in ricezione (Hz).
    pub rx_offset_hz: f32,
    /// Spostamento dei toni in trasmissione (Hz).
    pub tx_offset_hz: f32,
    /// Correzione dell'orologio di chi trasmette (ppm, l'inclinazione si corregge comunque da sola).
    pub slant_ppm: f32,
    /// Alla fine di ogni trasmissione il nominativo della stazione in FSK (FSK ID, formato di MMSSTV).
    pub fsk_id: bool,
    /// Senza VIS il modo si riconosce dal periodo delle righe (come il modo automatico di MMSSTV).
    pub auto_sync: bool,
    /// Squelch della ricezione analogica (0..100, 0 = spento): sotto la soglia nessuna immagine parte da sola.
    pub squelch: f32,
    /// Pulsanti del tono di accesso al ripetitore nella pagina SSTV (il tono parte solo con quei pulsanti, mai da solo).
    pub repeater_tone: bool,
    /// Frequenza del tono di accesso (Hz).
    pub repeater_tone_hz: f32,
    /// Durata del tono di accesso (secondi).
    pub repeater_tone_s: f32,
    /// Analogico o digitale (HamDRM): si sceglie a mano, HamDRM non ha VIS.
    pub family: SstvFamily,
    /// Robustezza e banda della trasmissione digitale.
    pub digital: DigitalSettings,
}

impl Default for SstvSettings {
    fn default() -> Self {
        SstvSettings {
            default_mode: SstvMode::Martin1,
            auto_save: true,
            save_tx: true,
            auto_receive: false,
            lock_mode: None,
            folder: String::new(),
            tx_folder: String::new(),
            rx_offset_hz: 0.0,
            tx_offset_hz: 0.0,
            slant_ppm: 0.0,
            fsk_id: true,
            auto_sync: true,
            squelch: 0.0,
            repeater_tone: false,
            repeater_tone_hz: crate::repeater::DEFAULT_HZ,
            repeater_tone_s: crate::repeater::DEFAULT_SECONDS,
            family: SstvFamily::Analog,
            digital: DigitalSettings::default(),
        }
    }
}

impl SstvSettings {
    fn validate(&self) -> Result<(), SstvError> {
        if !self.rx_offset_hz.is_finite() || self.rx_offset_hz.abs() > 200.0 || !self.tx_offset_hz.is_finite() || self.tx_offset_hz.abs() > 200.0 {
            return Err(SstvError::BadImage("correzione della sintonia oltre 200 Hz".into()));
        }
        if !self.slant_ppm.is_finite() || self.slant_ppm.abs() > 5000.0 {
            return Err(SstvError::BadImage("correzione dell'orologio oltre 5000 ppm".into()));
        }
        if !self.squelch.is_finite() || !(0.0..=100.0).contains(&self.squelch) {
            return Err(SstvError::BadImage("soglia dello squelch tra 0 e 100".into()));
        }
        crate::repeater::check(self.repeater_tone_hz, self.repeater_tone_s)
    }

    fn decoder(&self) -> DecoderConfig {
        DecoderConfig { lock: self.lock_mode, offset_hz: self.rx_offset_hz, slant_ppm: self.slant_ppm, auto_sync: self.auto_sync, squelch: self.squelch }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct RxStatus {
    pub listening: bool,
    pub receiving: bool,
    pub mode: Option<SstvMode>,
    pub width: u32,
    pub height: u32,
    pub rows: u32,
    pub sync: f32,
    pub offset_hz: f32,
    pub level_db: f32,
    /// Livello del segnale per lo squelch (0..100: 0 solo rumore, 100 almeno 20 dB sopra il rumore).
    pub signal: f32,
    /// L'ultima immagine salvata.
    pub last_image: Option<String>,
    /// Come e' partita l'immagine in corso o l'ultima: `vis`, `sync` (dal periodo delle righe, senza VIS) o `forced` (a mano).
    pub source: Option<String>,
    /// L'ultimo nominativo letto dall'FSK ID.
    pub last_call: Option<String>,
    /// Correzione di sintonia a mano (Hz, passi da 6,25; 0 = AFC).
    pub tune_hz: f32,
    /// Istogramma dei livelli degli ultimi secondi (256 cassetti da 6,25 Hz, 1900 Hz = 128, valori 0-40).
    pub hist: Vec<u8>,
    /// Ricezione digitale (solo con la famiglia digitale): aggancio, avanzamento e qualita'.
    pub digital: Option<DigitalRx>,
}

/// Lo stato della ricezione digitale per l'interfaccia.
#[derive(Clone, Debug, Default, Serialize)]
pub struct DigitalRx {
    /// Segnale agganciato (FAC letto).
    pub locked: bool,
    pub robustness: Option<Robustness>,
    pub bandwidth: Option<Bandwidth>,
    /// Modulazione, interleaver e protezione del MSC letti dal FAC.
    pub qam: Option<Qam>,
    pub interleave: Option<Interleave>,
    pub protection: Option<Protection>,
    /// Spie del sincronismo: FAC e MSC con CRC giusto nell'ultima supertrama / trama (tempo e trama sono `locked`).
    pub fac_ok: bool,
    pub msc_ok: bool,
    /// Segmenti del file ricevuti e attesi (0 se non ancora noti).
    pub received: u32,
    pub total: u32,
    /// Segmenti noti: il totale, o il piu' alto visto + 1 finche' il totale non e' arrivato.
    pub known: u32,
    /// Qualita' 0..1.
    pub quality: f32,
    /// Nominativo letto dal FAC.
    pub call: Option<String>,
    /// Segmenti mancanti del file in arrivo (o di quello rimasto incompleto).
    pub missing: u32,
    /// I primi segmenti mancanti fra i noti (al massimo [`MISSING_SHOWN`]), per la griglia dell'interfaccia.
    pub missing_list: Vec<u32>,
    /// File rimasto incompleto: c'e' un BSR pronto da mandare (`POST /sstv/tx?mode=hamdrm&bsr=true`).
    pub bsr_ready: bool,
}

/// Quanti segmenti mancanti si mostrano per nome.
pub const MISSING_SHOWN: usize = 512;

#[derive(Clone, Debug, Default, Serialize)]
pub struct TxStatus {
    /// `idle`, `sending`, `done`, `aborted`, `error`.
    pub state: String,
    pub mode: Option<SstvMode>,
    pub progress: f32,
    pub elapsed_s: f32,
    pub total_s: f32,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Snapshot {
    pub rx: RxStatus,
    pub tx: TxStatus,
    pub settings: SstvSettings,
    pub folder: String,
    pub can_transmit: bool,
    pub modes: Vec<crate::ModeInfo>,
    /// Il ricevitore digitale riceve davvero (con l'implementazione provvisoria no).
    pub digital_rx_available: bool,
    /// Il trasmettitore digitale e' pronto.
    pub digital_tx_available: bool,
    /// Byte massimi dell'immagine compressa con le impostazioni digitali attuali (solo in digitale, se il trasmettitore lo sa).
    pub digital_capacity_bytes: Option<u32>,
    /// Tempo massimo di una trasmissione digitale d'immagine, in secondi.
    pub digital_max_seconds: Option<f32>,
}

enum Msg {
    Audio(u32, Vec<f32>),
    Force(SstvMode),
    Cancel,
    Config(DecoderConfig),
    Family(SstvFamily),
    Tune(i32),
}

struct Inner {
    settings_path: PathBuf,
    data_dir: PathBuf,
    settings: Mutex<SstvSettings>,
    listening: AtomicBool,
    tx_active: AtomicBool,
    tx_abort: AtomicBool,
    queue: SyncSender<Msg>,
    rx: Mutex<RxStatus>,
    current: Mutex<Option<RgbImage>>,
    tx: Mutex<TxStatus>,
    port: Mutex<Option<Arc<dyn SstvTxPort>>>,
    emit: Mutex<Option<Emitter>>,
    store: Mutex<ImageStore>,
    /// Ricevitore digitale (provvisorio finche' il programma non installa l'adattatore di `mode-dsstv`). Lo tiene solo il thread di
    /// ricezione mentre calcola: `snapshot()` e la trasmissione usano i campi qui sotto.
    digital: Mutex<Box<dyn DigitalBackend>>,
    /// Il ricevitore digitale riceve davvero (copia di `rx_available`, letta senza aspettare il ricevitore).
    digital_rx: AtomicBool,
    /// Il trasmettitore digitale, preso con un lock breve e usato senza lock.
    digital_encoder: Mutex<Option<Arc<dyn DigitalEncoder>>>,
    /// Il BSR dell'ultimo file digitale rimasto incompleto.
    digital_bsr: Mutex<Option<String>>,
    /// Ultimo calcolo dei byte massimi (impostazioni, risultato): si rifa' solo quando le impostazioni cambiano.
    digital_capacity: Mutex<Option<(DigitalSettings, Option<u32>)>>,
    /// Le pagine SSTV aperte (finestra principale, staccata, telefono): lasciata l'ultima, l'ascolto si spegne.
    users: aurora_core::users::PageUsers,
    /// La vista «Pulita» in diretta (thread suo, lavora solo se qualche pagina l'ha accesa).
    clean: crate::clean_live::CleanHub,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// La cartella `history` dentro la cartella di Aurora (dove sta il programma); se non si puo' scrivere li' (per esempio un avvio da sviluppo) resta
/// `sstv` nella cartella dei dati. Con `AURORA_INSTALL_DIR` si sceglie un'altra cartella di Aurora.
fn install_dir() -> Option<PathBuf> {
    std::env::var_os("AURORA_INSTALL_DIR").map(PathBuf::from).or_else(|| std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)))
}

/// Le foto di esempio che l'installatore mette accanto al programma (cartella `demo-sstv/esempi`; fino alla 1.6.34 si chiamava `foto`, nome che
/// la «Protezione ransomware» di Avast considerava una cartella protetta e fermava l'aggiornamento: se resta una vecchia installazione, vale ancora).
fn demo_photos() -> Option<PathBuf> {
    let base = install_dir()?.join("demo-sstv");
    ["esempi", "foto"].iter().map(|n| base.join(n)).find(|d| d.is_dir())
}

/// Al primo avvio, con la cronologia vuota, mette qualche immagine «ricevuta» di esempio (da `demo-sstv/ricevute`), cosi' la pagina non parte vuota.
/// Un segno nella cartella evita di rifarlo quando l'operatore le cancella.
fn seed_demo(store: &mut ImageStore, history: &Path) {
    let marker = history.join(".demo");
    if marker.exists() || !store.list().is_empty() {
        return;
    }
    let Some(dir) = install_dir().map(|d| d.join("demo-sstv").join("ricevute")) else { return };
    let Some(list) = std::fs::read(dir.join("demo.json")).ok().and_then(|b| serde_json::from_slice::<Vec<serde_json::Value>>(&b).ok()) else { return };
    let now = crate::store::now_ms();
    for item in list {
        let (Some(file), Some(mode)) = (item["file"].as_str(), item["mode"].as_str().and_then(SstvMode::from_id)) else { continue };
        let Some(img) = std::fs::read(dir.join(file)).ok().and_then(|b| decode_image(&b).ok()) else { continue };
        let ago = item["minutes_ago"].as_u64().unwrap_or(0) * 60_000;
        let extra = EntryExtra { sync_quality: item["sync_quality"].as_f64().map(|q| q as f32), complete: true, call: item["call"].as_str().map(str::to_string), ..EntryExtra::default() };
        let _ = store.add_at("rx", mode.id(), &img, extra, now.saturating_sub(ago));
    }
    let _ = std::fs::create_dir_all(history);
    let _ = std::fs::write(marker, b"demo");
}

fn default_history(data_dir: &Path) -> PathBuf {
    let install = install_dir();
    if let Some(dir) = install.map(|d| d.join("history"))
        && std::fs::create_dir_all(&dir).is_ok()
    {
        // prova di scrittura: sotto Program Files una cartella creata da un altro utente puo' non essere scrivibile
        let probe = dir.join(".scrittura");
        if std::fs::write(&probe, b"ok").is_ok() {
            let _ = std::fs::remove_file(&probe);
            return dir;
        }
    }
    data_dir.join("sstv")
}

fn folder_of(data_dir: &Path, s: &SstvSettings) -> PathBuf {
    if s.folder.trim().is_empty() { default_history(data_dir) } else { PathBuf::from(s.folder.trim()) }
}

/// Le immagini gia' salvate nella vecchia cartella dei dati passano (copiate) nella cartella `history` la prima volta che questa e' vuota.
fn migrate_old_images(data_dir: &Path, target: &Path) {
    let old = data_dir.join("sstv");
    if old == target || !old.join("index.json").is_file() || target.join("index.json").is_file() {
        return;
    }
    if std::fs::create_dir_all(target).is_err() {
        return;
    }
    if let Ok(read) = std::fs::read_dir(&old) {
        for e in read.flatten() {
            let from = e.path();
            if from.is_file() && let Some(name) = from.file_name() {
                let _ = std::fs::copy(&from, target.join(name));
            }
        }
    }
}

/// Le estensioni delle foto che si possono trasmettere.
const PHOTO_EXT: [&str; 6] = ["jpg", "jpeg", "png", "webp", "gif", "bmp"];
const PHOTO_MAX_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Clone, Debug, Serialize)]
pub struct TxPhoto {
    pub name: String,
    pub size: u64,
}

fn photo_ext(name: &str) -> Option<String> {
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    PHOTO_EXT.contains(&ext.as_str()).then_some(ext)
}

impl Inner {
    fn emit(&self, ev: SstvEvent) {
        let emitter = lock(&self.emit).clone();
        if let Some(e) = emitter {
            e(ev);
        }
    }

    fn rx_status_event(&self) {
        let st = lock(&self.rx).clone();
        self.emit(SstvEvent {
            kind: "rx_status".into(),
            listening: Some(st.listening),
            state: Some(if st.receiving { "receiving" } else { "idle" }.into()),
            mode: st.mode.map(|m| m.id().to_string()),
            sync: Some(st.sync),
            level_db: Some(st.level_db),
            signal: Some(st.signal),
            offset_hz: Some(st.offset_hz),
            tune_hz: Some(st.tune_hz),
            ..SstvEvent::default()
        });
    }

    /// Mette il nominativo letto dall'FSK ID a un'immagine dell'archivio (se non ne ha gia' uno scritto a mano).
    fn tag_image(&self, id: &str, call: &str) -> bool {
        match lock(&self.store).set_call(id, call, false) {
            Ok(changed) => changed,
            Err(e) => {
                tracing::debug!("SSTV: nominativo non messo all'immagine {id}: {e}");
                false
            }
        }
    }

    fn stop_rx(&self) {
        self.listening.store(false, Ordering::Relaxed);
        lock(&self.rx).listening = false;
        let _ = self.queue.send(Msg::Cancel);
        self.rx_status_event();
    }

    /// Nessuna pagina SSTV aperta: l'ascolto si spegne (niente piu' audio ne' CPU), salvo «Ascolto acceso all'avvio di Aurora».
    /// Una trasmissione in corso continua: spegnere l'ascolto non la tocca.
    fn page_left(&self) {
        if self.listening.load(Ordering::Relaxed) && !lock(&self.settings).auto_receive {
            tracing::info!("SSTV: nessuna pagina aperta, ascolto spento");
            self.stop_rx();
        }
    }

    fn tx_event(&self) {
        let st = lock(&self.tx).clone();
        self.emit(SstvEvent { kind: "tx".into(), state: Some(st.state), mode: st.mode.map(|m| m.id().to_string()), progress: Some(st.progress), message: st.message, ..SstvEvent::default() });
    }
}

/// Il servizio (uno per programma).
pub struct SstvService {
    inner: Arc<Inner>,
}

impl SstvService {
    /// Legge `sstv.json` dalla cartella dei dati e accende il thread di ricezione.
    pub fn open(data_dir: &Path) -> SstvService {
        let settings_path = data_dir.join("sstv.json");
        let settings: SstvSettings = std::fs::read(&settings_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let (queue, rx) = sync_channel::<Msg>(128);
        let history = folder_of(data_dir, &settings);
        if settings.folder.trim().is_empty() {
            migrate_old_images(data_dir, &history);
        }
        let mut store = ImageStore::open(&history);
        seed_demo(&mut store, &history);
        let inner = Arc::new(Inner {
            settings_path,
            data_dir: data_dir.to_path_buf(),
            listening: AtomicBool::new(settings.auto_receive),
            settings: Mutex::new(settings.clone()),
            tx_active: AtomicBool::new(false),
            tx_abort: AtomicBool::new(false),
            queue,
            rx: Mutex::new(RxStatus { listening: settings.auto_receive, ..RxStatus::default() }),
            current: Mutex::new(None),
            tx: Mutex::new(TxStatus { state: "idle".into(), ..TxStatus::default() }),
            port: Mutex::new(None),
            emit: Mutex::new(None),
            store: Mutex::new(store),
            digital: Mutex::new(Box::new(PendingDigital)),
            digital_rx: AtomicBool::new(false),
            digital_encoder: Mutex::new(None),
            digital_bsr: Mutex::new(None),
            digital_capacity: Mutex::new(None),
            users: aurora_core::users::PageUsers::new(aurora_core::users::PAGE_TTL),
            clean: crate::clean_live::CleanHub::default(),
        });
        let worker = Arc::clone(&inner);
        let cfg = settings.decoder();
        let family = settings.family;
        if let Err(e) = std::thread::Builder::new().name("aurora-sstv".into()).spawn(move || rx_loop(&worker, rx, cfg, family)) {
            tracing::error!("SSTV: thread di ricezione non avviato: {e}");
        }
        let cleaner = Arc::clone(&inner);
        if let Err(e) = std::thread::Builder::new().name("aurora-sstv-clean".into()).spawn(move || crate::clean_live::run(&cleaner.clean, &|ev| cleaner.emit(ev))) {
            tracing::error!("SSTV: thread della pulizia non avviato: {e}");
        }
        SstvService { inner }
    }

    pub fn set_emitter(&self, emitter: Emitter) {
        *lock(&self.inner.emit) = Some(emitter);
    }

    pub fn set_tx_port(&self, port: Arc<dyn SstvTxPort>) {
        *lock(&self.inner.port) = Some(port);
    }

    /// Sostituisce il ricevitore e trasmettitore digitale (all'avvio: quello provvisorio non riceve e non trasmette).
    pub fn set_digital_backend(&self, backend: Box<dyn DigitalBackend>) {
        self.inner.digital_rx.store(backend.rx_available(), Ordering::SeqCst);
        *lock(&self.inner.digital_encoder) = backend.encoder();
        *lock(&self.inner.digital) = backend;
    }

    /// Una copia dell'audio d'ingresso (frequenza della scheda). Con l'ascolto spento non costa niente.
    pub fn feed(&self, rate: u32, samples: &[f32]) {
        if !self.inner.listening.load(Ordering::Relaxed) || self.inner.tx_active.load(Ordering::Relaxed) {
            return;
        }
        // coda piena (PC molto carico): si perde un blocco piuttosto che fermare l'audio dell'FT8
        if let Err(TrySendError::Full(_)) = self.inner.queue.try_send(Msg::Audio(rate, samples.to_vec())) {
            tracing::debug!("SSTV: blocco audio perso");
        }
    }

    pub fn is_listening(&self) -> bool {
        self.inner.listening.load(Ordering::Relaxed)
    }

    pub fn snapshot(&self) -> Snapshot {
        let settings = lock(&self.inner.settings).clone();
        // mai il mutex del ricevitore digitale: il thread di ricezione lo tiene mentre calcola
        let digital_rx_available = self.inner.digital_rx.load(Ordering::SeqCst);
        let encoder = lock(&self.inner.digital_encoder).clone();
        let digital_tx_available = encoder.is_some();
        let (digital_capacity_bytes, digital_max_seconds) = match encoder.filter(|_| settings.family == SstvFamily::Digital) {
            Some(enc) => {
                let cached = *lock(&self.inner.digital_capacity);
                let bytes = match cached {
                    Some((s, b)) if s == settings.digital => b,
                    _ => {
                        let b = enc.capacity_bytes(settings.digital);
                        *lock(&self.inner.digital_capacity) = Some((settings.digital, b));
                        b
                    }
                };
                (bytes, enc.max_seconds())
            }
            None => (None, None),
        };
        Snapshot {
            rx: lock(&self.inner.rx).clone(),
            tx: lock(&self.inner.tx).clone(),
            folder: lock(&self.inner.store).dir().display().to_string(),
            settings,
            can_transmit: lock(&self.inner.port).is_some(),
            modes: crate::mode_infos(),
            digital_rx_available,
            digital_tx_available,
            digital_capacity_bytes,
            digital_max_seconds,
        }
    }

    pub fn settings(&self) -> SstvSettings {
        lock(&self.inner.settings).clone()
    }

    /// La cartella delle foto da trasmettere: quella scelta nelle impostazioni; se e' vuota, le foto di esempio dell'installatore (se ci sono).
    pub fn tx_folder_in_use(&self) -> String {
        let chosen = lock(&self.inner.settings).tx_folder.trim().to_string();
        if chosen.is_empty() { demo_photos().map(|p| p.display().to_string()).unwrap_or_default() } else { chosen }
    }

    /// Cancella delle foto dalla cartella da cui si trasmette (solo i nomi di file immagine, senza percorsi). Restituisce quante ne ha cancellate.
    pub fn tx_delete(&self, names: &[String]) -> Result<usize, SstvError> {
        let folder = self.tx_folder_in_use();
        if folder.is_empty() {
            return Err(SstvError::NotFound);
        }
        let mut done = 0;
        for name in names {
            let ok_name = !name.is_empty() && !name.contains(['/', '\\', ':']) && !name.starts_with('.') && name.len() <= 200 && photo_ext(name).is_some();
            if ok_name && std::fs::remove_file(Path::new(&folder).join(name)).is_ok() {
                done += 1;
            }
        }
        Ok(done)
    }

    /// Cancella piu' immagini dell'archivio in una volta. Restituisce quante ne ha cancellate.
    pub fn delete_images(&self, ids: &[String]) -> usize {
        let mut store = lock(&self.inner.store);
        ids.iter().filter(|id| store.delete(id).is_ok()).count()
    }

    /// Le foto della cartella da cui si trasmette (senza cartelle dentro), per nome, al massimo 500.
    pub fn tx_photos(&self) -> Result<Vec<TxPhoto>, SstvError> {
        let folder = self.tx_folder_in_use();
        if folder.is_empty() {
            return Err(SstvError::BadImage("nessuna cartella scelta per le foto da trasmettere".into()));
        }
        let read = std::fs::read_dir(&folder).map_err(|_| SstvError::BadImage("cartella delle foto non trovata".into()))?;
        let mut out: Vec<TxPhoto> = read
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let meta = e.metadata().ok()?;
                (meta.is_file() && photo_ext(&name).is_some() && meta.len() <= PHOTO_MAX_BYTES).then_some(TxPhoto { name, size: meta.len() })
            })
            .collect();
        out.sort_by_key(|a| a.name.to_lowercase());
        out.truncate(500);
        Ok(out)
    }

    /// Una foto della cartella da cui si trasmette: solo il nome del file (niente percorsi), le estensioni delle immagini e al massimo 20 MB.
    pub fn tx_photo(&self, name: &str) -> Result<(Vec<u8>, &'static str), SstvError> {
        let folder = self.tx_folder_in_use();
        let ok_name = !name.is_empty() && !name.contains(['/', '\\', ':']) && !name.starts_with('.') && name.len() <= 200;
        let ext = photo_ext(name).filter(|_| ok_name && !folder.is_empty()).ok_or(SstvError::NotFound)?;
        let path = Path::new(&folder).join(name);
        let meta = std::fs::metadata(&path).map_err(|_| SstvError::NotFound)?;
        if !meta.is_file() || meta.len() > PHOTO_MAX_BYTES {
            return Err(SstvError::NotFound);
        }
        let mime = match ext.as_str() {
            "jpg" | "jpeg" => "image/jpeg",
            "png" => "image/png",
            "webp" => "image/webp",
            "gif" => "image/gif",
            _ => "image/bmp",
        };
        std::fs::read(&path).map(|b| (b, mime)).map_err(|_| SstvError::NotFound)
    }

    pub fn apply_settings(&self, s: SstvSettings) -> Result<(), SstvError> {
        s.validate()?;
        let json = serde_json::to_vec_pretty(&s).map_err(|e| SstvError::Io(e.to_string()))?;
        std::fs::write(&self.inner.settings_path, json).map_err(|e| SstvError::Io(e.to_string()))?;
        let folder = folder_of(&self.inner.data_dir, &s);
        {
            let mut store = lock(&self.inner.store);
            if store.dir() != folder {
                *store = ImageStore::open(&folder);
            }
        }
        let _ = self.inner.queue.send(Msg::Config(s.decoder()));
        let _ = self.inner.queue.send(Msg::Family(s.family));
        *lock(&self.inner.settings) = s;
        Ok(())
    }

    pub fn start_rx(&self) {
        self.inner.listening.store(true, Ordering::Relaxed);
        lock(&self.inner.rx).listening = true;
        self.inner.rx_status_event();
    }

    pub fn stop_rx(&self) {
        self.inner.stop_rx();
    }

    /// Un battito della pagina SSTV `id` (aperta in una finestra o sul telefono): finche' qualcuna batte, l'ascolto non si spegne da solo.
    pub fn hold_rx(&self, id: &str) {
        self.inner.users.hold(id);
    }

    /// La pagina `id` e' stata lasciata: se era l'ultima l'ascolto si spegne, salvo «Ascolto acceso all'avvio» (la trasmissione no).
    pub fn release_rx(&self, id: &str) {
        if self.inner.users.release(id) {
            self.inner.page_left();
        }
    }

    /// Ricezione subito nel modo dato, senza aspettare il VIS (immagine gia' cominciata).
    pub fn force_rx(&self, mode: SstvMode) {
        // in digitale non c'e' un modo analogico da forzare
        if lock(&self.inner.settings).family == SstvFamily::Digital {
            return;
        }
        self.start_rx();
        let _ = self.inner.queue.send(Msg::Force(mode));
    }

    /// Correzione di sintonia a mano in passi da 6,25 Hz (da -32 a +32): l'immagine in corso, o l'ultima finita, si ridisegna subito.
    /// Ritorna la correzione in Hz.
    pub fn set_tune(&self, steps: i32) -> f32 {
        let steps = steps.clamp(-crate::decoder::TUNE_MAX_STEPS, crate::decoder::TUNE_MAX_STEPS);
        let hz = steps as f32 * crate::decoder::TUNE_STEP_HZ;
        lock(&self.inner.rx).tune_hz = hz;
        let _ = self.inner.queue.send(Msg::Tune(steps));
        hz
    }

    /// Butta l'immagine in arrivo.
    pub fn cancel_rx(&self) {
        let _ = self.inner.queue.send(Msg::Cancel);
    }

    /// L'immagine in arrivo (o l'ultima finita) in PNG.
    pub fn current_png(&self) -> Option<Vec<u8>> {
        lock(&self.inner.current).as_ref().and_then(|img| encode_png(img).ok())
    }

    /// L'immagine in arrivo (o l'ultima finita) pulita dal rumore, in PNG: come [`SstvService::image_clean_png`].
    pub fn current_clean_png(&self, order: u32, smooth: f32) -> Option<Vec<u8>> {
        let img = lock(&self.inner.current).clone()?;
        encode_png(&crate::denoise::denoise(&img, order, smooth)).ok()
    }

    /// La pagina `id` ha la vista «Pulita» accesa (`on`, battito ogni 5 s) con ordine e levigatezza dati, o l'ha spenta. Solo finche'
    /// qualche pagina la tiene accesa il motore pulisce l'immagine in arrivo, riga per riga, e manda `rx_clean_rows`; a una pagina nuova
    /// o con regolazioni nuove si rimanda tutta l'immagine corrente pulita.
    pub fn clean_live(&self, id: &str, order: u32, smooth: f32, on: bool) {
        if !on {
            self.inner.clean.unsubscribe(id);
            return;
        }
        if self.inner.clean.subscribe(id, order, smooth) {
            let Some(img) = lock(&self.inner.current).clone() else { return };
            let (rows, mode) = {
                let st = lock(&self.inner.rx);
                let rows = if st.receiving && st.digital.is_none() { st.rows as usize } else { img.height as usize };
                (rows, st.mode.map(|m| m.id().to_string()))
            };
            self.inner.clean.push(img, rows, mode, 0, true);
        }
    }

    pub fn images(&self) -> Vec<ImageEntry> {
        lock(&self.inner.store).list()
    }

    pub fn image_png(&self, id: &str) -> Result<Vec<u8>, SstvError> {
        lock(&self.inner.store).png(id)
    }

    /// L'immagine dell'archivio pulita dal rumore (l'originale resta com'e'): `order` 1..6, `smooth` 0,05..2. Non si salva nulla: chi chiede decide cosa farne.
    pub fn image_clean_png(&self, id: &str, order: u32, smooth: f32) -> Result<Vec<u8>, SstvError> {
        let original = decode_image(&self.image_png(id)?)?;
        encode_png(&crate::denoise::denoise(&original, order, smooth))
    }

    pub fn delete_image(&self, id: &str) -> Result<(), SstvError> {
        lock(&self.inner.store).delete(id)
    }

    /// Trasmette un'immagine (PNG o JPEG, portata alla risoluzione del modo se serve). `call`: il corrispondente, per la cronologia;
    /// `station`: il nominativo della stazione, mandato in FSK dopo l'immagine se l'FSK ID e' acceso.
    /// Con `access_tone` (pulsante «Tono + immagine») prima dell'immagine va il tono di accesso al ripetitore delle impostazioni; vale
    /// solo con l'opzione accesa, altrimenti la richiesta si rifiuta.
    pub fn transmit(&self, mode: SstvMode, bytes: &[u8], call: Option<String>, station: Option<&str>, access_tone: bool) -> Result<TxStatus, SstvError> {
        let port = self.free_port()?;
        let spec = mode.spec();
        let img = fit_cover(&decode_image(bytes)?, spec.width, spec.height);
        let settings = self.settings();
        let fsk_id = station.filter(|_| settings.fsk_id).and_then(crate::fskid::clean_call);
        let mut wave = encode_with_id(mode, &img, RATE, settings.tx_offset_hz, fsk_id.as_deref())?;
        if access_tone {
            if !settings.repeater_tone {
                return Err(SstvError::BadImage("tono di accesso al ripetitore spento nelle impostazioni".into()));
            }
            wave = crate::repeater::with_access_tone(settings.repeater_tone_hz, settings.repeater_tone_s, RATE, &wave)?;
        }
        let total = self.start_wave(&port, wave, Some(mode))?;
        tracing::info!(
            "SSTV: trasmissione {} ({total:.0} s){}{}",
            spec.name,
            if access_tone { format!(", tono di accesso {:.0} Hz per {} s", settings.repeater_tone_hz, settings.repeater_tone_s) } else { String::new() },
            fsk_id.as_deref().map(|c| format!(", FSK ID {c}")).unwrap_or_default()
        );
        if settings.save_tx
            && let Err(e) = lock(&self.inner.store).add("tx", mode.id(), &img, EntryExtra { complete: true, call, ..EntryExtra::default() })
        {
            tracing::warn!("SSTV: immagine trasmessa non salvata: {e}");
        }
        Ok(lock(&self.inner.tx).clone())
    }

    /// Trasmette il solo tono di accesso al ripetitore (pulsante «Solo tono»), con frequenza e durata delle impostazioni. Rifiutato con
    /// l'opzione spenta. Stessa catena, stesso PTT e stesso Stop delle immagini; nulla va nella cronologia.
    pub fn transmit_tone(&self) -> Result<TxStatus, SstvError> {
        let settings = self.settings();
        if !settings.repeater_tone {
            return Err(SstvError::BadImage("tono di accesso al ripetitore spento nelle impostazioni".into()));
        }
        let port = self.free_port()?;
        let wave = crate::repeater::access_tone(settings.repeater_tone_hz, settings.repeater_tone_s, RATE)?;
        self.start_wave(&port, wave, None)?;
        tracing::info!("SSTV: tono di accesso {:.0} Hz per {} s", settings.repeater_tone_hz, settings.repeater_tone_s);
        Ok(lock(&self.inner.tx).clone())
    }

    /// Trasmette un'immagine in SSTV digitale (HamDRM) con robustezza e banda delle impostazioni. Il nominativo della stazione
    /// viaggia nel FAC (niente FSK ID); niente tono di accesso. Rifiutata finche' il trasmettitore digitale non e' pronto.
    pub fn transmit_digital(&self, bytes: &[u8], call: Option<String>, station: Option<&str>) -> Result<TxStatus, SstvError> {
        let encoder = lock(&self.inner.digital_encoder).clone().ok_or(SstvError::DigitalUnavailable)?;
        let port = self.free_port()?;
        let img = fit_cover(&decode_image(bytes)?, DIGITAL_WIDTH, DIGITAL_HEIGHT);
        let settings = self.settings();
        let station = station.and_then(crate::fskid::clean_call).unwrap_or_default();
        // la codifica (JPEG2000 e onda) dura anche qualche secondo: senza lock
        let wave = encoder.encode(&img, settings.digital, &station).map_err(SstvError::Tx)?;
        let total = self.start_wave(&port, wave, None)?;
        tracing::info!("SSTV: trasmissione digitale {:?} {:?} ({total:.0} s)", settings.digital.robustness, settings.digital.bandwidth);
        if settings.save_tx
            && let Err(e) = lock(&self.inner.store).add("tx", DIGITAL_MODE_ID, &img, EntryExtra { complete: true, call, ..EntryExtra::default() })
        {
            tracing::warn!("SSTV: immagine trasmessa non salvata: {e}");
        }
        Ok(lock(&self.inner.tx).clone())
    }

    /// Manda al corrispondente il BSR (richiesta dei segmenti mancanti) dell'ultimo file digitale rimasto incompleto: un piccolo file
    /// `bsr.bin` con le impostazioni digitali e il nominativo nel FAC. Niente cronologia. Rifiutata se non c'e' un BSR pronto.
    pub fn transmit_digital_bsr(&self, station: Option<&str>) -> Result<TxStatus, SstvError> {
        let encoder = lock(&self.inner.digital_encoder).clone().ok_or(SstvError::DigitalUnavailable)?;
        let text = lock(&self.inner.digital_bsr).clone().ok_or_else(|| SstvError::BadImage("nessun BSR pronto: nessun file digitale incompleto".into()))?;
        let port = self.free_port()?;
        let settings = self.settings();
        let station = station.and_then(crate::fskid::clean_call).unwrap_or_default();
        let wave = encoder.encode_file("bsr.bin", text.as_bytes(), settings.digital, &station).map_err(SstvError::Tx)?;
        let total = self.start_wave(&port, wave, None)?;
        tracing::info!("SSTV: BSR digitale trasmesso ({total:.0} s)");
        Ok(lock(&self.inner.tx).clone())
    }

    /// La catena di trasmissione, se c'e' e non sta gia' trasmettendo.
    fn free_port(&self) -> Result<Arc<dyn SstvTxPort>, SstvError> {
        let port = lock(&self.inner.port).clone().ok_or(SstvError::NoTransmitter)?;
        if self.inner.tx_active.load(Ordering::SeqCst) || port.is_busy() {
            return Err(SstvError::Busy);
        }
        Ok(port)
    }

    /// Manda l'onda alla catena, segna lo stato «sending» e avvia il controllo della fine. Ritorna la durata in secondi.
    fn start_wave(&self, port: &Arc<dyn SstvTxPort>, wave: Vec<f32>, mode: Option<SstvMode>) -> Result<f32, SstvError> {
        let total = wave.len() as f32 / RATE as f32;
        // copia per lo spettro dell'audio trasmesso (solo lettura: la catena riceve l'onda originale)
        let for_spectrum = wave.clone();
        self.inner.tx_active.store(true, Ordering::SeqCst);
        self.inner.tx_abort.store(false, Ordering::SeqCst);
        // la propria trasmissione non si decodifica
        let _ = self.inner.queue.send(Msg::Cancel);
        if let Err(e) = port.start(wave) {
            self.inner.tx_active.store(false, Ordering::SeqCst);
            return Err(SstvError::Tx(e));
        }
        *lock(&self.inner.tx) = TxStatus { state: "sending".into(), mode, progress: 0.0, elapsed_s: 0.0, total_s: total, message: None };
        self.inner.tx_event();
        let inner = Arc::clone(&self.inner);
        let port = Arc::clone(port);
        let spawned = std::thread::Builder::new().name("aurora-sstv-tx".into()).spawn(move || tx_monitor(&inner, &port, total));
        if let Err(e) = spawned {
            tracing::error!("SSTV: controllo della trasmissione non avviato: {e}");
        }
        let inner = Arc::clone(&self.inner);
        if let Err(e) = std::thread::Builder::new().name("aurora-sstv-txspec".into()).spawn(move || tx_spectrum(&inner, &for_spectrum)) {
            tracing::warn!("SSTV: spettro della trasmissione non avviato: {e}");
        }
        Ok(total)
    }

    /// Ferma la trasmissione SSTV in corso (audio e PTT).
    pub fn abort_tx(&self) {
        if !self.inner.tx_active.load(Ordering::SeqCst) {
            return;
        }
        self.inner.tx_abort.store(true, Ordering::SeqCst);
        if let Some(port) = lock(&self.inner.port).clone() {
            port.halt();
        }
    }
}

/// Lo spettro dell'audio che sta partendo (`tx_spec`, ogni 0,05 s finche' si trasmette): stesso calcolo della sintonia digitale in
/// ricezione, fatto sui campioni dell'onda al ritmo dell'orologio. Non tocca la catena di trasmissione ne' il PTT.
fn tx_spectrum(inner: &Arc<Inner>, wave: &[f32]) {
    const STEP: usize = RATE as usize / 20;
    let mut meter = SpectrumMeter::with_avg(RATE, 0.6);
    let started = Instant::now();
    let mut done = 0usize;
    while inner.tx_active.load(Ordering::SeqCst) && done < wave.len() {
        std::thread::sleep(Duration::from_millis(50));
        let due = ((started.elapsed().as_secs_f64() * f64::from(RATE)) as usize).min(wave.len());
        // un blocco da 0,05 s alla volta: se il sistema ritarda si recupera senza saltare
        let end = (done + STEP).min(due).max(done);
        if end == done {
            continue;
        }
        meter.push(&wave[done..end]);
        done = end;
        if !meter.is_silent() && inner.tx_active.load(Ordering::SeqCst) {
            inner.emit(SstvEvent { kind: "tx_spec".into(), spectrum: Some(meter.levels()), spectrum_step_hz: Some(SPECTRUM_STEP_HZ as f32), ..SstvEvent::default() });
        }
    }
}

fn tx_monitor(inner: &Arc<Inner>, port: &Arc<dyn SstvTxPort>, total: f32) {
    let started = Instant::now();
    let mut last_emit = Instant::now();
    let state = loop {
        std::thread::sleep(Duration::from_millis(200));
        let elapsed = started.elapsed().as_secs_f32();
        if inner.tx_abort.load(Ordering::SeqCst) {
            break "aborted";
        }
        // la catena puo' impiegare qualche centinaio di ms per partire (PTT): «finito» vale solo dopo il primo secondo
        if elapsed > 1.5 && !port.is_busy() {
            break if elapsed + 2.0 >= total { "done" } else { "error" };
        }
        {
            let mut tx = lock(&inner.tx);
            tx.elapsed_s = elapsed;
            tx.progress = (elapsed / total.max(0.1)).min(1.0);
        }
        if last_emit.elapsed() >= Duration::from_millis(500) {
            last_emit = Instant::now();
            inner.tx_event();
        }
    };
    {
        let mut tx = lock(&inner.tx);
        tx.state = state.into();
        if state == "done" {
            tx.progress = 1.0;
        }
        if state == "error" {
            tx.message = Some("trasmissione interrotta dalla catena di trasmissione (PTT, audio o un'altra trasmissione)".into());
        }
    }
    inner.tx_active.store(false, Ordering::SeqCst);
    inner.tx_abort.store(false, Ordering::SeqCst);
    tracing::info!("SSTV: trasmissione finita ({state})");
    inner.tx_event();
}

fn rows_event(mode: &str, img: &RgbImage, first: u32, count: u32) -> SstvEvent {
    let row_bytes = (img.width * 3) as usize;
    let from = first as usize * row_bytes;
    let to = ((first + count) as usize * row_bytes).min(img.data.len());
    SstvEvent {
        kind: "rx_rows".into(),
        mode: Some(mode.to_string()),
        width: Some(img.width),
        height: Some(img.height),
        first_row: Some(first),
        rows: Some(count),
        rgb: Some(base64::engine::general_purpose::STANDARD.encode(&img.data[from.min(to)..to])),
        ..SstvEvent::default()
    }
}

/// Quanto dopo la fine di un'immagine un FSK ID le appartiene ancora (l'FSK ID segue subito l'immagine e dura un paio di secondi).
const FSK_ID_WINDOW: Duration = Duration::from_secs(20);

/// Il ricordo del thread di ricezione: l'ultima immagine salvata e un FSK ID letto prima che l'immagine si chiudesse.
#[derive(Default)]
struct RxMemory {
    last_saved: Option<(String, Instant)>,
    early_call: Option<(String, Instant)>,
}

/// Ogni quanto lo stato (con l'istogramma dei livelli) va all'interfaccia mentre si ascolta.
const STATUS_EVERY: Duration = Duration::from_millis(400);
/// L'istogramma della sintonia parte da solo, piu' spesso dello stato (e' leggero: 256 byte), e solo se e' cambiato.
const HIST_EVERY: Duration = Duration::from_millis(40);

fn rx_loop(inner: &Arc<Inner>, queue: Receiver<Msg>, cfg: DecoderConfig, family: SstvFamily) {
    let mut decoder = Decoder::new(cfg);
    let mut family = family;
    let mut digital_level_db = -120.0f32;
    let mut memory = RxMemory::default();
    let mut resampler: Option<Resampler> = None;
    let mut audio = Vec::new();
    let mut last_status = Instant::now();
    let mut last_users = Instant::now();
    let mut last_hist = Instant::now();
    let mut last_hist_sent: Vec<u8> = Vec::new();
    loop {
        let msg = match queue.recv_timeout(Duration::from_millis(500)) {
            Ok(m) => Some(m),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let mut events = Vec::new();
        match msg {
            Some(Msg::Audio(rate, samples)) => {
                let r = match &mut resampler {
                    Some(r) if r.in_rate() == rate => r,
                    slot => slot.insert(Resampler::new(rate)),
                };
                audio.clear();
                r.process(&samples, &mut audio);
                if family == SstvFamily::Digital {
                    digital_level_db = level_db_of(&audio).unwrap_or(digital_level_db);
                    let evs = lock(&inner.digital).push(&audio);
                    for ev in evs {
                        handle_digital(inner, ev);
                    }
                } else {
                    events = decoder.push(&audio);
                }
            }
            Some(Msg::Force(mode)) => {
                decoder.cancel();
                events.push(decoder.force_start(mode));
            }
            Some(Msg::Cancel) => {
                if decoder.is_receiving() {
                    decoder.cancel();
                    events.push(DecoderEvent::Lost);
                }
                if family == SstvFamily::Digital {
                    lock(&inner.digital).reset();
                    digital_lost(inner);
                }
            }
            Some(Msg::Config(c)) => decoder.set_config(c),
            Some(Msg::Family(f)) if f != family => {
                // cambio di famiglia: l'immagine in corso si butta e il ricevitore digitale riparte da capo
                if decoder.is_receiving() {
                    decoder.cancel();
                    events.push(DecoderEvent::Lost);
                }
                lock(&inner.digital).reset();
                family = f;
                let mut st = lock(&inner.rx);
                st.receiving = false;
                st.digital = (f == SstvFamily::Digital).then(DigitalRx::default);
            }
            Some(Msg::Family(_)) => {}
            Some(Msg::Tune(steps)) => {
                if let Some((mode, img, live)) = decoder.set_tune(steps) {
                    *lock(&inner.current) = Some(img.clone());
                    inner.emit(rows_event(mode.id(), &img, 0, img.height));
                    if inner.clean.active() {
                        let rows = if live { decoder.current().map_or(img.height as usize, |(_, _, r)| r as usize) } else { img.height as usize };
                        inner.clean.push(img.clone(), rows, Some(mode.id().to_string()), 0, true);
                    }
                }
                lock(&inner.rx).tune_hz = decoder.tune_hz();
                last_status = Instant::now().checked_sub(STATUS_EVERY).unwrap_or_else(Instant::now);
            }
            None => {}
        }
        for ev in events {
            handle(inner, &decoder, &mut memory, ev);
        }
        // le pagine sparite senza salutare (finestra chiusa, rete caduta) escono da sole
        if last_users.elapsed() >= Duration::from_secs(1) {
            last_users = Instant::now();
            if inner.users.expire() {
                inner.page_left();
            }
        }
        // lo stato va all'interfaccia solo con l'ascolto acceso: prima partiva un evento ogni 0,7 s verso ogni client anche in FT8
        if last_status.elapsed() >= STATUS_EVERY && inner.listening.load(Ordering::Relaxed) {
            last_status = Instant::now();
            if family == SstvFamily::Digital {
                let mut st = lock(&inner.rx);
                st.level_db = digital_level_db;
                st.digital.get_or_insert_with(DigitalRx::default);
            } else {
                let mut st = lock(&inner.rx);
                st.level_db = decoder.level_db();
                st.signal = decoder.signal();
                st.receiving = decoder.is_receiving();
                st.sync = decoder.sync_quality();
                st.tune_hz = decoder.tune_hz();
                if let Some(off) = decoder.offset_hz() {
                    st.offset_hz = off;
                }
            }
            inner.rx_status_event();
        }
        if family == SstvFamily::Analog && last_hist.elapsed() >= HIST_EVERY && inner.listening.load(Ordering::Relaxed) {
            last_hist = Instant::now();
            let hist = decoder.histogram();
            if hist != last_hist_sent {
                lock(&inner.rx).hist.clone_from(&hist);
                inner.emit(SstvEvent { kind: "rx_hist".into(), hist: Some(hist.clone()), ..SstvEvent::default() });
                last_hist_sent = hist;
            }
        }
    }
}

/// Livello di un blocco in dB sul fondo scala, `None` se vuoto.
fn level_db_of(samples: &[f32]) -> Option<f32> {
    let finite: Vec<f32> = samples.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.is_empty() {
        return None;
    }
    let power = finite.iter().map(|v| v * v).sum::<f32>() / finite.len() as f32;
    Some((10.0 * power.max(1e-12).log10()).max(-120.0))
}

/// Segnale digitale perso (o ricezione annullata): lo stato torna da capo.
fn digital_lost(inner: &Arc<Inner>) {
    let was = {
        let mut st = lock(&inner.rx);
        let was = st.receiving;
        st.receiving = false;
        if let Some(d) = st.digital.as_mut() {
            *d = DigitalRx::default();
        }
        was
    };
    if was {
        inner.emit(SstvEvent { kind: "rx_lost".into(), ..SstvEvent::default() });
    }
}

/// Gli eventi del ricevitore digitale: l'immagine finita entra nella stessa cronologia dell'analogico (modo `hamdrm`).
fn handle_digital(inner: &Arc<Inner>, ev: DigitalEvent) {
    match ev {
        DigitalEvent::Locked { signal, call } => {
            // un nuovo aggancio: il BSR del file precedente non vale piu'
            *lock(&inner.digital_bsr) = None;
            {
                let mut st = lock(&inner.rx);
                st.receiving = true;
                st.mode = None;
                st.source = Some("digital".into());
                st.digital = Some(DigitalRx {
                    locked: true,
                    robustness: Some(signal.robustness),
                    bandwidth: Some(signal.bandwidth),
                    qam: Some(signal.qam),
                    interleave: Some(signal.interleave),
                    protection: Some(signal.protection),
                    fac_ok: true,
                    call,
                    ..DigitalRx::default()
                });
            }
            inner.rx_status_event();
        }
        DigitalEvent::Sync { fac, msc } => {
            let mut st = lock(&inner.rx);
            let d = st.digital.get_or_insert_with(DigitalRx::default);
            d.fac_ok = fac;
            d.msc_ok = msc;
        }
        DigitalEvent::Progress { received, total, known, missing, missing_list, quality } => {
            let q = if quality.is_finite() { quality.clamp(0.0, 1.0) } else { 0.0 };
            let mut st = lock(&inner.rx);
            st.sync = q;
            let d = st.digital.get_or_insert_with(DigitalRx::default);
            d.received = received;
            d.total = total;
            d.known = known.max(total);
            d.missing = missing;
            d.missing_list = missing_list.into_iter().take(MISSING_SHOWN).collect();
            d.quality = q;
        }
        DigitalEvent::Incomplete { missing, total, bsr } => {
            tracing::info!("SSTV: file digitale incompleto, {} segmenti mancanti su {total}", missing.len());
            *lock(&inner.digital_bsr) = Some(bsr);
            {
                let mut st = lock(&inner.rx);
                let d = st.digital.get_or_insert_with(DigitalRx::default);
                d.missing = u32::try_from(missing.len()).unwrap_or(u32::MAX);
                d.missing_list = missing.iter().copied().take(MISSING_SHOWN).collect();
                d.total = total;
                d.known = d.known.max(total);
                d.bsr_ready = true;
            }
            inner.rx_status_event();
        }
        DigitalEvent::Finished { image, call, quality, complete } => {
            let q = if quality.is_finite() { quality.clamp(0.0, 1.0) } else { 0.0 };
            let call = call.filter(|c| !c.trim().is_empty());
            *lock(&inner.current) = Some(image.clone());
            let auto_save = lock(&inner.settings).auto_save;
            let saved = if auto_save {
                let extra = EntryExtra { sync_quality: Some(q), complete, call: call.clone(), ..EntryExtra::default() };
                match lock(&inner.store).add("rx", DIGITAL_MODE_ID, &image, extra) {
                    Ok(e) => Some(e.id),
                    Err(e) => {
                        tracing::warn!("SSTV: immagine digitale non salvata: {e}");
                        None
                    }
                }
            } else {
                None
            };
            {
                let mut st = lock(&inner.rx);
                st.receiving = false;
                st.width = image.width;
                st.height = image.height;
                st.rows = image.height;
                st.sync = q;
                if call.is_some() {
                    st.last_call.clone_from(&call);
                }
                if saved.is_some() {
                    st.last_image.clone_from(&saved);
                }
                if let Some(d) = st.digital.as_mut() {
                    d.quality = q;
                    d.locked = false;
                }
            }
            inner.emit(SstvEvent { kind: "rx_start".into(), mode: Some(DIGITAL_MODE_ID.into()), width: Some(image.width), height: Some(image.height), message: Some("digital".into()), ..SstvEvent::default() });
            inner.emit(rows_event(DIGITAL_MODE_ID, &image, 0, image.height));
            inner.clean.reset();
            if inner.clean.active() {
                inner.clean.push(image.clone(), image.height as usize, Some(DIGITAL_MODE_ID.into()), 0, true);
            }
            inner.emit(SstvEvent { kind: "rx_done".into(), mode: Some(DIGITAL_MODE_ID.into()), image_id: saved, sync: Some(q), width: Some(image.width), height: Some(image.height), call, ..SstvEvent::default() });
        }
        DigitalEvent::Lost => digital_lost(inner),
        DigitalEvent::Spectrum { levels, step_hz, pilots_hz, offset_hz } => {
            if inner.listening.load(Ordering::Relaxed) {
                inner.emit(SstvEvent {
                    kind: "rx_dspec".into(),
                    spectrum: Some(levels),
                    spectrum_step_hz: Some(step_hz),
                    pilots_hz: Some(pilots_hz),
                    offset_hz: offset_hz.filter(|v| v.is_finite()),
                    ..SstvEvent::default()
                });
            }
        }
    }
}

fn handle(inner: &Arc<Inner>, decoder: &Decoder, memory: &mut RxMemory, ev: DecoderEvent) {
    match ev {
        DecoderEvent::Started { mode, offset_hz, forced, by_sync } => {
            let source = if forced { "forced" } else if by_sync { "sync" } else { "vis" };
            let spec = mode.spec();
            {
                let mut st = lock(&inner.rx);
                st.receiving = true;
                st.mode = Some(mode);
                st.width = spec.width;
                st.height = spec.height;
                st.rows = 0;
                st.offset_hz = offset_hz;
                st.sync = 0.0;
                st.source = Some(source.into());
                st.last_call = None;
            }
            memory.early_call = None;
            *lock(&inner.current) = Some(RgbImage { width: spec.width, height: spec.height, data: vec![0; (spec.width * spec.height * 3) as usize] });
            inner.clean.reset();
            inner.emit(SstvEvent {
                kind: "rx_start".into(),
                mode: Some(mode.id().into()),
                width: Some(spec.width),
                height: Some(spec.height),
                offset_hz: Some(offset_hz),
                message: Some(source.to_string()),
                ..SstvEvent::default()
            });
        }
        DecoderEvent::Rows { first, count } => {
            if let Some((mode, img, rows)) = decoder.current() {
                *lock(&inner.current) = Some(img.clone());
                {
                    let mut st = lock(&inner.rx);
                    st.rows = rows;
                    st.sync = decoder.sync_quality();
                }
                inner.emit(rows_event(mode.id(), img, first, count));
                // la vista «Pulita» in diretta: solo se qualche pagina l'ha accesa (altrimenti nessuna copia e nessun calcolo)
                if inner.clean.active() {
                    inner.clean.push(img.clone(), rows as usize, Some(mode.id().to_string()), first as usize, false);
                }
            }
        }
        DecoderEvent::Finished(done) => {
            *lock(&inner.current) = Some(done.image.clone());
            let auto_save = lock(&inner.settings).auto_save;
            // un FSK ID letto mentre l'immagine aspettava di chiudersi (righe senza sincronismo in coda) e' il suo
            let call = memory.early_call.take().filter(|(_, at)| at.elapsed() < FSK_ID_WINDOW).map(|(c, _)| c);
            let saved = if auto_save {
                match lock(&inner.store).add("rx", done.mode.id(), &done.image, EntryExtra { sync_quality: Some(done.sync_quality), offset_hz: Some(done.offset_hz), clock_ppm: Some(done.clock_ppm), complete: done.complete, call: call.clone() }) {
                    Ok(e) => Some(e.id),
                    Err(e) => {
                        tracing::warn!("SSTV: immagine non salvata: {e}");
                        None
                    }
                }
            } else {
                None
            };
            {
                let mut st = lock(&inner.rx);
                st.receiving = false;
                st.rows = done.image.height;
                st.sync = done.sync_quality;
                if saved.is_some() {
                    st.last_image = saved.clone();
                }
            }
            memory.last_saved = saved.clone().map(|id| (id, Instant::now()));
            // l'immagine finita e' ridisegnata con l'inclinazione corretta: si rimanda tutta
            inner.emit(rows_event(done.mode.id(), &done.image, 0, done.image.height));
            // la pulita finale: tutta l'immagine (raddrizzata) in una passata, uguale a quella dell'archivio
            if inner.clean.active() {
                inner.clean.push(done.image.clone(), done.image.height as usize, Some(done.mode.id().to_string()), 0, true);
            }
            inner.emit(SstvEvent { kind: "rx_done".into(), mode: Some(done.mode.id().into()), image_id: saved, sync: Some(done.sync_quality), height: Some(done.image.height), width: Some(done.image.width), call, ..SstvEvent::default() });
        }
        DecoderEvent::FskId(call) => {
            lock(&inner.rx).last_call = Some(call.clone());
            // l'immagine appena finita prende il nominativo; se ce n'e' ancora una aperta, lo prende lei quando si chiude
            let recent = memory.last_saved.as_ref().filter(|(_, at)| at.elapsed() < FSK_ID_WINDOW).map(|(id, _)| id.clone());
            let image_id = if decoder.is_receiving() {
                memory.early_call = Some((call.clone(), Instant::now()));
                None
            } else {
                recent.filter(|id| inner.tag_image(id, &call))
            };
            inner.emit(SstvEvent { kind: "rx_fskid".into(), call: Some(call), image_id, ..SstvEvent::default() });
        }
        DecoderEvent::Lost => {
            lock(&inner.rx).receiving = false;
            inner.emit(SstvEvent { kind: "rx_lost".into(), ..SstvEvent::default() });
        }
    }
}

#[cfg(test)]
mod cartelle_tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aurora-sstv-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("cartella di prova");
        dir
    }

    /// Due pagine SSTV aperte: chiudendone una l'ascolto resta, chiudendo l'ultima si spegne (salvo «Ascolto acceso all'avvio»).
    #[test]
    fn l_ascolto_si_spegne_solo_quando_esce_l_ultima_pagina() {
        let data = temp("pagine");
        let svc = SstvService::open(&data);
        svc.hold_rx("principale");
        svc.hold_rx("telefono");
        svc.start_rx();
        svc.release_rx("telefono");
        assert!(svc.is_listening(), "la finestra principale e' ancora aperta");
        svc.release_rx("principale");
        assert!(!svc.is_listening(), "nessuna pagina: ascolto spento");
        let s = SstvSettings { auto_receive: true, ..svc.settings() };
        svc.apply_settings(s).expect("impostazioni");
        svc.hold_rx("principale");
        svc.start_rx();
        svc.release_rx("principale");
        let _ = std::fs::remove_dir_all(&data);
        assert!(svc.is_listening(), "«Ascolto acceso all'avvio»: resta acceso");
    }

    #[test]
    fn il_nominativo_dell_fsk_id_finisce_nell_immagine_salvata() {
        let data = temp("fskid");
        let svc = SstvService::open(&data);
        let mut s = svc.settings();
        s.folder = data.join("immagini").display().to_string();
        svc.apply_settings(s).expect("impostazioni");
        svc.start_rx();
        let spec = SstvMode::Robot36.spec();
        let img = RgbImage { width: spec.width, height: spec.height, data: (0..spec.width * spec.height * 3).map(|i| (i % 251) as u8).collect() };
        let mut audio = vec![0.0f32; RATE as usize / 2];
        audio.extend(encode_with_id(SstvMode::Robot36, &img, RATE, 0.0, Some("IU3ABC")).expect("codifica"));
        audio.extend(vec![0.0f32; RATE as usize * 2]);
        for chunk in audio.chunks(8192) {
            svc.feed(RATE, chunk);
        }
        let started = Instant::now();
        let mut tagged = None;
        while started.elapsed() < Duration::from_secs(60) && tagged.is_none() {
            std::thread::sleep(Duration::from_millis(100));
            tagged = svc.images().into_iter().find(|e| e.direction == "rx").and_then(|e| e.call);
        }
        assert_eq!(tagged.as_deref(), Some("IU3ABC"));
        assert_eq!(svc.snapshot().rx.last_call.as_deref(), Some("IU3ABC"));
        assert_eq!(svc.snapshot().rx.source.as_deref(), Some("vis"));
        let _ = std::fs::remove_dir_all(&data);
    }

    /// Un campione non finito (NaN) prima dell'immagine non deve bloccare il decodificatore (verificato: si riprende da solo, a differenza dei
    /// ricevitori dei modi testuali).
    #[test]
    fn un_campione_nan_non_blocca_la_ricezione() {
        let data = temp("nan");
        let svc = SstvService::open(&data);
        let mut s = svc.settings();
        s.folder = data.join("immagini").display().to_string();
        svc.apply_settings(s).expect("impostazioni");
        svc.start_rx();
        let spec = SstvMode::Robot36.spec();
        let img = RgbImage { width: spec.width, height: spec.height, data: (0..spec.width * spec.height * 3).map(|i| (i % 251) as u8).collect() };
        let mut audio = vec![0.0f32; RATE as usize / 2];
        audio[100] = f32::NAN;
        audio[200] = f32::NEG_INFINITY;
        audio.extend(encode_with_id(SstvMode::Robot36, &img, RATE, 0.0, None).expect("codifica"));
        audio.extend(vec![0.0f32; RATE as usize * 2]);
        for chunk in audio.chunks(8192) {
            svc.feed(RATE, chunk);
        }
        let started = Instant::now();
        let mut got = false;
        while started.elapsed() < Duration::from_secs(60) && !got {
            std::thread::sleep(Duration::from_millis(100));
            got = svc.images().into_iter().any(|e| e.direction == "rx");
        }
        let _ = std::fs::remove_dir_all(&data);
        assert!(got, "nessuna immagine ricevuta");
    }

    #[test]
    fn le_estensioni_delle_foto() {
        assert_eq!(photo_ext("a.JPG").as_deref(), Some("jpg"));
        assert_eq!(photo_ext("b.png").as_deref(), Some("png"));
        assert!(photo_ext("c.txt").is_none());
        assert!(photo_ext("senza_estensione").is_none());
    }

    #[test]
    fn le_vecchie_immagini_passano_nella_cartella_history_una_volta() {
        let data = temp("dati");
        let old = data.join("sstv");
        std::fs::create_dir_all(&old).expect("vecchia");
        std::fs::write(old.join("index.json"), "[]").expect("indice");
        std::fs::write(old.join("uno.png"), b"png").expect("immagine");
        let target = temp("history");
        migrate_old_images(&data, &target);
        assert!(target.join("index.json").is_file() && target.join("uno.png").is_file());
        // la seconda volta non copia di nuovo sopra quello che c'e' gia'
        std::fs::write(target.join("uno.png"), b"nuovo").expect("modifica");
        migrate_old_images(&data, &target);
        assert_eq!(std::fs::read(target.join("uno.png")).expect("lettura"), b"nuovo");
        let _ = std::fs::remove_dir_all(&data);
        let _ = std::fs::remove_dir_all(&target);
    }

    #[test]
    fn le_foto_da_trasmettere_si_leggono_solo_dalla_cartella_scelta() {
        let data = temp("dati2");
        let photos = temp("foto");
        std::fs::write(photos.join("mare.jpg"), b"jpg").expect("foto");
        std::fs::write(photos.join("note.txt"), b"testo").expect("testo");
        let svc = SstvService::open(&data);
        let mut s = svc.settings();
        s.tx_folder = photos.display().to_string();
        svc.apply_settings(s).expect("impostazioni");
        let list = svc.tx_photos().expect("elenco");
        assert_eq!(list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["mare.jpg"]);
        assert_eq!(svc.tx_photo("mare.jpg").expect("foto").1, "image/jpeg");
        // niente percorsi, niente file che non sono immagini
        assert!(svc.tx_photo(r"..\mare.jpg").is_err());
        assert!(svc.tx_photo("../mare.jpg").is_err());
        assert!(svc.tx_photo("note.txt").is_err());
        let _ = std::fs::remove_dir_all(&data);
        let _ = std::fs::remove_dir_all(&photos);
    }

    /// Catena di trasmissione finta: tiene l'onda e resta «occupata» per il tempo dato.
    #[derive(Default)]
    struct FakePort {
        wave: Mutex<Vec<f32>>,
        busy_until: Mutex<Option<Instant>>,
        halted: AtomicBool,
    }

    impl SstvTxPort for FakePort {
        fn start(&self, wave: Vec<f32>) -> Result<(), String> {
            let secs = wave.len() as f64 / f64::from(RATE);
            *lock(&self.wave) = wave;
            *lock(&self.busy_until) = Some(Instant::now() + Duration::from_secs_f64(secs));
            Ok(())
        }
        fn halt(&self) {
            self.halted.store(true, Ordering::SeqCst);
            *lock(&self.busy_until) = None;
        }
        fn is_busy(&self) -> bool {
            lock(&self.busy_until).is_some_and(|t| Instant::now() < t)
        }
    }

    fn png_of(mode: SstvMode) -> Vec<u8> {
        let spec = mode.spec();
        let img = RgbImage { width: spec.width, height: spec.height, data: (0..spec.width * spec.height * 3).map(|i| (i % 253) as u8).collect() };
        encode_png(&img).expect("png")
    }

    fn wait_end(svc: &SstvService) -> String {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(20) {
            let state = svc.snapshot().tx.state;
            if state != "sending" {
                return state;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        "sending".into()
    }

    #[test]
    fn il_tono_di_accesso_parte_solo_con_l_opzione_accesa() {
        let data = temp("tono-spento");
        let svc = SstvService::open(&data);
        let port = Arc::new(FakePort::default());
        svc.set_tx_port(port.clone());
        assert!(!svc.settings().repeater_tone, "di fabbrica spento");
        assert!(svc.transmit_tone().is_err());
        assert!(svc.transmit(SstvMode::Robot36, &png_of(SstvMode::Robot36), None, None, true).is_err());
        assert!(lock(&port.wave).is_empty(), "nulla deve partire");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn la_trasmissione_manda_lo_spettro_dell_audio_che_parte_e_poi_smette() {
        let data = temp("tx-spec");
        let svc = SstvService::open(&data);
        let port = Arc::new(FakePort::default());
        svc.set_tx_port(port.clone());
        let seen: Arc<Mutex<Vec<SstvEvent>>> = Arc::default();
        let sink = Arc::clone(&seen);
        svc.set_emitter(Arc::new(move |ev: SstvEvent| lock(&sink).push(ev)));
        let s = SstvSettings { repeater_tone: true, repeater_tone_hz: 1750.0, repeater_tone_s: 2.0, ..svc.settings() };
        svc.apply_settings(s).expect("impostazioni");
        svc.transmit_tone().expect("partito");
        let find = || lock(&seen).iter().filter(|e| e.kind == "tx_spec").cloned().collect::<Vec<_>>();
        let started = Instant::now();
        while find().len() < 3 && started.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let evs = find();
        assert!(evs.len() >= 3, "uno spettro ogni 0,1 s");
        let ev = &evs[evs.len() - 1];
        let levels = ev.spectrum.as_ref().expect("spettro");
        assert_eq!(levels.len(), 256);
        assert_eq!(ev.spectrum_step_hz, Some(11.71875));
        // il tono a 1750 Hz e' il cassetto piu' alto (1750 / 11,72 = 149)
        let max = levels.iter().copied().max().unwrap_or(0);
        assert_eq!(max, 255, "il tono satura la scala");
        assert_eq!(levels[149], 255);
        assert!(levels[40] < 128 && levels[230] < 128, "lontano dal tono resta basso");
        wait_end(&svc);
        std::thread::sleep(Duration::from_millis(400));
        let n = find().len();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(find().len(), n, "a fine trasmissione lo spettro si ferma");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn tono_e_immagine_il_tono_precede_l_immagine_intatta() {
        let data = temp("tono-immagine");
        let svc = SstvService::open(&data);
        let port = Arc::new(FakePort::default());
        svc.set_tx_port(port.clone());
        let s = SstvSettings { repeater_tone: true, repeater_tone_hz: 1750.0, repeater_tone_s: 0.5, save_tx: false, fsk_id: false, ..svc.settings() };
        svc.apply_settings(s).expect("impostazioni");
        let status = svc.transmit(SstvMode::Robot36, &png_of(SstvMode::Robot36), None, None, true).expect("partita");
        let wave = lock(&port.wave).clone();
        let tone = crate::repeater::access_tone(1750.0, 0.5, RATE).expect("tono");
        let gap = (crate::repeater::GAP_SECONDS * f64::from(RATE)).round() as usize;
        let spec = SstvMode::Robot36.spec();
        let img = fit_cover(&decode_image(&png_of(SstvMode::Robot36)).expect("immagine"), spec.width, spec.height);
        let image = encode_with_id(SstvMode::Robot36, &img, RATE, 0.0, None).expect("codifica");
        assert_eq!(wave.len(), tone.len() + gap + image.len());
        assert_eq!(&wave[..tone.len()], tone.as_slice());
        assert_eq!(&wave[tone.len() + gap..], image.as_slice());
        // la durata comprende il tono: altrimenti la fine verrebbe presa per un errore
        assert!((status.total_s - wave.len() as f32 / RATE as f32).abs() < 1e-3);
        svc.abort_tx();
        assert!(port.halted.load(Ordering::SeqCst));
        assert_eq!(wait_end(&svc), "aborted");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn solo_tono_finisce_bene_e_si_ferma_con_stop() {
        let data = temp("solo-tono");
        let svc = SstvService::open(&data);
        let port = Arc::new(FakePort::default());
        svc.set_tx_port(port.clone());
        let s = SstvSettings { repeater_tone: true, repeater_tone_hz: 1000.0, repeater_tone_s: 0.5, ..svc.settings() };
        svc.apply_settings(s).expect("impostazioni");
        let status = svc.transmit_tone().expect("partito");
        assert_eq!(status.state, "sending");
        assert_eq!(status.mode, None);
        assert_eq!(lock(&port.wave).len(), RATE as usize / 2);
        // mentre trasmette un secondo comando si rifiuta
        assert_eq!(svc.transmit_tone().unwrap_err(), SstvError::Busy);
        assert_eq!(wait_end(&svc), "done");
        assert!(svc.images().iter().all(|e| e.direction != "tx"), "il tono non va nella cronologia");
        let s = SstvSettings { repeater_tone_s: 3.0, ..svc.settings() };
        svc.apply_settings(s).expect("impostazioni");
        svc.transmit_tone().expect("partito");
        svc.abort_tx();
        assert_eq!(wait_end(&svc), "aborted");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn frequenza_e_durata_del_tono_fuori_intervallo_si_rifiutano() {
        let data = temp("tono-limiti");
        let svc = SstvService::open(&data);
        for (hz, s) in [(150.0, 3.0), (3500.0, 3.0), (1750.0, 0.2), (1750.0, 12.0)] {
            let bad = SstvSettings { repeater_tone: true, repeater_tone_hz: hz, repeater_tone_s: s, ..svc.settings() };
            assert!(svc.apply_settings(bad).is_err(), "{hz} Hz {s} s");
        }
        assert_eq!(svc.settings().repeater_tone_hz, 1750.0);
        assert_eq!(svc.settings().repeater_tone_s, 3.0);
        // un file scritto a mano con valori assurdi non fa partire un tono lungo
        let port = Arc::new(FakePort::default());
        svc.set_tx_port(port.clone());
        *lock(&svc.inner.settings) = SstvSettings { repeater_tone: true, repeater_tone_s: 600.0, ..svc.settings() };
        assert!(svc.transmit_tone().is_err());
        assert!(lock(&port.wave).is_empty());
        let _ = std::fs::remove_dir_all(&data);
    }
}

#[cfg(test)]
mod digitale_tests {
    use super::*;
    use crate::digital::{Bandwidth, DigitalSignal, Robustness};

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aurora-sstv-dig-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("cartella di prova");
        dir
    }

    /// Ricevitore finto: al primo blocco aggancia, al secondo da' l'immagine. Trasmette un'onda corta.
    struct FakeDigital {
        blocks: usize,
        tx: bool,
    }

    impl DigitalBackend for FakeDigital {
        fn rx_available(&self) -> bool {
            true
        }
        fn encoder(&self) -> Option<Arc<dyn DigitalEncoder>> {
            self.tx.then(|| Arc::new(FakeEncoder) as Arc<dyn DigitalEncoder>)
        }
        fn reset(&mut self) {
            self.blocks = 0;
        }
        fn push(&mut self, _samples: &[f32]) -> Vec<DigitalEvent> {
            self.blocks += 1;
            match self.blocks {
                1 => vec![
                    DigitalEvent::Locked {
                        signal: DigitalSignal { robustness: Robustness::B, bandwidth: Bandwidth::Wide, qam: Qam::Qam64, interleave: Interleave::Long, protection: Protection::Normal },
                        call: Some("IU3ABC".into()),
                    },
                    DigitalEvent::Sync { fac: true, msc: true },
                    DigitalEvent::Progress { received: 3, total: 10, known: 10, missing: 7, missing_list: vec![3, 4, 5, 6, 7, 8, 9], quality: 0.8 },
                ],
                2 => vec![DigitalEvent::Finished { image: RgbImage { width: 4, height: 3, data: vec![200; 36] }, call: Some("IU3ABC".into()), quality: 0.9, complete: true }],
                3 => vec![DigitalEvent::Lost, DigitalEvent::Incomplete { missing: vec![4, 5], total: 10, bsr: "1\nH_OK\n100\n4\n5\n-99\n".into() }],
                _ => Vec::new(),
            }
        }
    }

    struct FakeEncoder;
    impl DigitalEncoder for FakeEncoder {
        fn encode(&self, _image: &RgbImage, _s: DigitalSettings, _call: &str) -> Result<Vec<f32>, String> {
            Ok(vec![0.0; RATE as usize * 2])
        }
        fn encode_file(&self, name: &str, _data: &[u8], _s: DigitalSettings, _call: &str) -> Result<Vec<f32>, String> {
            assert_eq!(name, "bsr.bin");
            Ok(vec![0.0; RATE as usize])
        }
    }

    /// Il servizio con la cronologia nella cartella di prova (di fabbrica starebbe accanto all'eseguibile, comune a tutte le prove).
    fn open(data: &Path) -> SstvService {
        let svc = SstvService::open(data);
        let s = SstvSettings { folder: data.join("immagini").display().to_string(), ..svc.settings() };
        svc.apply_settings(s).expect("cartella");
        svc
    }

    struct NullPort;
    impl SstvTxPort for NullPort {
        fn start(&self, _wave: Vec<f32>) -> Result<(), String> {
            Ok(())
        }
        fn halt(&self) {}
        fn is_busy(&self) -> bool {
            false
        }
    }

    fn png() -> Vec<u8> {
        encode_png(&RgbImage { width: 8, height: 6, data: vec![90; 8 * 6 * 3] }).expect("png")
    }

    #[test]
    fn un_vecchio_sstv_json_senza_famiglia_resta_analogico() {
        let data = temp("vecchio");
        std::fs::write(data.join("sstv.json"), r#"{"default_mode":"R36","fsk_id":false}"#).expect("scrittura");
        let svc = open(&data);
        let s = svc.settings();
        assert_eq!(s.family, SstvFamily::Analog);
        assert_eq!(s.default_mode, SstvMode::Robot36);
        assert!(!s.fsk_id);
        let snap = svc.snapshot();
        assert!(!snap.digital_rx_available && !snap.digital_tx_available, "provvisorio");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn la_famiglia_digitale_si_salva_e_si_rilegge() {
        let data = temp("salva");
        let svc = open(&data);
        let s = SstvSettings { family: SstvFamily::Digital, digital: DigitalSettings { robustness: Robustness::E, bandwidth: Bandwidth::Narrow, qam: Qam::Qam4, rs: crate::digital::ReedSolomon::Rs4, ..DigitalSettings::default() }, ..svc.settings() };
        svc.apply_settings(s.clone()).expect("impostazioni");
        drop(svc);
        let again = open(&data);
        assert_eq!(again.settings().family, SstvFamily::Digital);
        assert_eq!(again.settings().digital, s.digital);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn con_il_provvisorio_la_trasmissione_digitale_si_rifiuta() {
        let data = temp("rifiuto");
        let svc = open(&data);
        svc.set_tx_port(Arc::new(NullPort));
        let e = svc.transmit_digital(&png(), None, Some("IU3ABC")).expect_err("rifiutata");
        assert_eq!(e.code(), "digital_unavailable");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn l_immagine_digitale_ricevuta_entra_nella_cronologia() {
        let data = temp("ricevuta");
        let svc = open(&data);
        svc.set_digital_backend(Box::new(FakeDigital { blocks: 0, tx: false }));
        let s = SstvSettings { family: SstvFamily::Digital, ..svc.settings() };
        svc.apply_settings(s).expect("impostazioni");
        svc.start_rx();
        svc.feed(RATE, &[0.01; 1200]);
        svc.feed(RATE, &[0.01; 1200]);
        let started = Instant::now();
        while svc.images().iter().all(|e| e.direction != "rx" || e.mode != DIGITAL_MODE_ID) && started.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let entry = svc.images().into_iter().find(|e| e.mode == DIGITAL_MODE_ID).expect("immagine digitale in cronologia");
        assert_eq!((entry.width, entry.height), (4, 3));
        assert_eq!(entry.call.as_deref(), Some("IU3ABC"));
        assert!(svc.snapshot().digital_rx_available);
        // fine della trasmissione con segmenti mancanti: BSR pronto e segmenti nello stato
        svc.feed(RATE, &[0.01; 1200]);
        let started = Instant::now();
        while !svc.snapshot().rx.digital.is_some_and(|d| d.bsr_ready) && started.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let d = svc.snapshot().rx.digital.expect("stato digitale");
        assert!(d.bsr_ready);
        assert_eq!((d.missing, d.missing_list.clone()), (2, vec![4, 5]));
        let _ = std::fs::remove_dir_all(&data);
    }

    /// Ricevitore che manda solo lo spettro della sintonia.
    struct SpectrumOnly;
    impl DigitalBackend for SpectrumOnly {
        fn rx_available(&self) -> bool {
            true
        }
        fn encoder(&self) -> Option<Arc<dyn DigitalEncoder>> {
            None
        }
        fn reset(&mut self) {}
        fn push(&mut self, _samples: &[f32]) -> Vec<DigitalEvent> {
            vec![DigitalEvent::Spectrum { levels: vec![7; 256], step_hz: 11.71875, pilots_hz: vec![725.0, 1475.0, 1850.0], offset_hz: Some(f32::NAN) }]
        }
    }

    #[test]
    fn lo_spettro_digitale_arriva_all_interfaccia_solo_in_ascolto() {
        let data = temp("spettro");
        let svc = open(&data);
        let seen: Arc<Mutex<Vec<SstvEvent>>> = Arc::default();
        let sink = Arc::clone(&seen);
        svc.set_emitter(Arc::new(move |ev: SstvEvent| lock(&sink).push(ev)));
        svc.set_digital_backend(Box::new(SpectrumOnly));
        let s = SstvSettings { family: SstvFamily::Digital, ..svc.settings() };
        svc.apply_settings(s).expect("impostazioni");
        svc.start_rx();
        svc.feed(RATE, &[0.01; 1200]);
        let started = Instant::now();
        let find = || lock(&seen).iter().find(|e| e.kind == "rx_dspec").cloned();
        while find().is_none() && started.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let ev = find().expect("rx_dspec");
        assert_eq!(ev.spectrum.as_ref().map(Vec::len), Some(256));
        assert_eq!(ev.pilots_hz, Some(vec![725.0, 1475.0, 1850.0]));
        assert_eq!(ev.spectrum_step_hz, Some(11.71875));
        assert_eq!(ev.offset_hz, None, "un errore non finito non parte");
        let _ = std::fs::remove_dir_all(&data);
    }

    /// Ricevitore che si ferma dentro `push` finche' la prova non lo libera: un calcolo lungo.
    struct Parked {
        entered: std::sync::mpsc::Sender<()>,
        gate: std::sync::mpsc::Receiver<()>,
    }

    impl DigitalBackend for Parked {
        fn rx_available(&self) -> bool {
            true
        }
        fn encoder(&self) -> Option<Arc<dyn DigitalEncoder>> {
            Some(Arc::new(FakeEncoder))
        }
        fn reset(&mut self) {}
        fn push(&mut self, _samples: &[f32]) -> Vec<DigitalEvent> {
            let _ = self.entered.send(());
            let _ = self.gate.recv_timeout(Duration::from_secs(10));
            Vec::new()
        }
    }

    #[test]
    fn lo_stato_non_aspetta_il_calcolo_del_ricevitore_digitale() {
        let data = temp("parcheggio");
        let svc = open(&data);
        let (entered_tx, entered) = std::sync::mpsc::channel();
        let (release, gate) = std::sync::mpsc::channel();
        svc.set_digital_backend(Box::new(Parked { entered: entered_tx, gate }));
        let s = SstvSettings { family: SstvFamily::Digital, ..svc.settings() };
        svc.apply_settings(s).expect("impostazioni");
        svc.start_rx();
        svc.feed(RATE, &[0.01; 1200]);
        entered.recv_timeout(Duration::from_secs(5)).expect("il ricevitore sta calcolando");
        let t = Instant::now();
        let snap = svc.snapshot();
        assert!(t.elapsed() < Duration::from_millis(100), "snapshot bloccato {:?}", t.elapsed());
        assert!(snap.digital_rx_available && snap.digital_tx_available);
        let _ = release.send(());
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn la_trasmissione_digitale_va_in_cronologia_col_modo_hamdrm() {
        let data = temp("trasmessa");
        let svc = open(&data);
        svc.set_tx_port(Arc::new(NullPort));
        svc.set_digital_backend(Box::new(FakeDigital { blocks: 0, tx: true }));
        // nessun file incompleto: niente BSR da mandare
        assert!(svc.transmit_digital_bsr(Some("IU3ABC")).is_err());
        let status = svc.transmit_digital(&png(), Some("IU3ABC".into()), Some("IU3ABC")).expect("partita");
        assert_eq!(status.state, "sending");
        let tx = svc.images().into_iter().find(|e| e.direction == "tx" && e.mode == DIGITAL_MODE_ID).expect("in cronologia");
        assert_eq!((tx.width, tx.height), (DIGITAL_WIDTH, DIGITAL_HEIGHT));
        svc.abort_tx();
        let _ = std::fs::remove_dir_all(&data);
    }
}
