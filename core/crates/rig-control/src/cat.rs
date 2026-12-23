//! Il servizio CAT di Aurora: tiene la configurazione e i profili (`radio.json`), collega e scollega la radio e fa da `Rig` verso il resto del
//! programma. Il backend e' Hamlib (tramite `rigctld`), OmniRig, TCI (le SDR, su WebSocket), FT-991(A) Link (UDP) oppure Cat4OM (WebSocket, radio divisa con Log4OM). La connessione non parte mai da sola, salvo `auto_connect` o la scelta
//! di avvio (`AURORA_RIG`): caricare un profilo non collega nulla (il profilo cancellava in silenzio le scelte fatte dopo, in Decodium).

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use serde::Serialize;

use crate::{
    cat4om::Cat4omRig,
    cat_config::{friendly_error, Backend, RadioFile, RadioStore, RigConfig, RigProfile, StoreError},
    hamlib::{list_models, locate_rigctld, rigctl_beside, Rigctld, RigModel},
    hamlib_rig::{HamlibRig, Link, LinkState, RigStatus, Timing},
    ft991link::Ft991Rig,
    hrd::HrdRig,
    tci::{RxAudioFn, TciRig, TxAudioFn},
    watchdog::Restarts,
    Rig, RigError, WindowsRig,
};

/// Apre la connessione verso la radio per una configurazione (nel sistema vero lancia `rigctld`).
pub type LinkFactory = Arc<dyn Fn(&RigConfig) -> Result<Link, RigError> + Send + Sync>;
type ModelsFn = Arc<dyn Fn() -> Result<Vec<RigModel>, RigError> + Send + Sync>;
type Locator = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;
type TimingFn = Arc<dyn Fn(&RigConfig) -> Timing + Send + Sync>;

/// Perche' il modo di uno spot non si e' scritto (#175): la frequenza resta comunque cambiata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpotModeError {
    /// Il collegamento scelto non ha il comando del modo (FT-991(A) Link, Ham Radio Deluxe).
    Unsupported,
    /// Nessuna radio collegata (o nessun CAT scelto).
    NotConnected(String),
    /// La radio o il programma di controllo non hanno accettato il modo.
    Failed(String),
}

/// Le parti sostituibili del servizio: nel programma sono quelle di sistema, nelle prove sono finte.
#[derive(Clone)]
pub struct CatParts {
    factory: LinkFactory,
    locate: Locator,
    models: ModelsFn,
    timing: TimingFn,
    /// Prima pausa prima di ricollegare quando il thread della radio muore per un panic (poi raddoppia, vedi `watchdog::Restarts`).
    restart_pause: Duration,
}

impl CatParts {
    /// `rigctld` vero, cercato come in `hamlib::locate_rigctld`.
    pub fn system() -> CatParts {
        let factory: LinkFactory = Arc::new(|config: &RigConfig| {
            let exe = locate_rigctld().ok_or_else(|| RigError("rigctld non trovato".into()))?;
            let rigctld = config.to_rigctld(&exe)?;
            // «Accendi»: una volta per avvio di Aurora, prima di Hamlib, il comando di accensione direttamente sulla porta
            static WOKE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if config.power_on && !WOKE.swap(true, std::sync::atomic::Ordering::SeqCst) {
                crate::wake::wake(config);
            }
            Rigctld::start(&rigctld).map(Link::from_daemon)
        });
        let models: ModelsFn = Arc::new(|| {
            let rigctld = locate_rigctld().ok_or_else(|| RigError("rigctld non trovato".into()))?;
            // senza rigctl (installazione interrotta) l'elenco lo da' anche rigctld con lo stesso `-l`: la radio non "sparisce" dalla pagina
            match rigctl_beside(&rigctld) {
                Some(rigctl) => list_models(&rigctl).or_else(|_| list_models(&rigctld)),
                None => list_models(&rigctld),
            }
        });
        CatParts { factory, locate: Arc::new(locate_rigctld), models, timing: Arc::new(Timing::standard), restart_pause: Duration::from_secs(1) }
    }

    /// Per le prove: il modo di aprire il collegamento, l'elenco dei modelli e le attese scelti da chi prova.
    pub fn custom(factory: LinkFactory, rigctld: Option<PathBuf>, models: Vec<RigModel>, timing: Timing) -> CatParts {
        CatParts {
            factory,
            locate: Arc::new(move || rigctld.clone()),
            models: Arc::new(move || Ok(models.clone())),
            timing: Arc::new(move |_| timing.clone()),
            restart_pause: Duration::from_secs(1),
        }
    }

    /// Per le prove: la prima pausa prima di ricollegare dopo un panic del thread della radio.
    pub fn with_restart_pause(mut self, pause: Duration) -> CatParts {
        self.restart_pause = pause;
        self
    }
}

/// Il thread della radio morto per un panic: ripartenza in attesa o tentativi finiti.
#[derive(Debug)]
struct Crash {
    restarts: Restarts,
    /// Quando ricollegare e quale tentativo e'.
    pending: Option<(Instant, usize)>,
    gave_up: bool,
}

/// Un errore con un codice breve (per l'interfaccia) e il testo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatError {
    pub code: &'static str,
    pub message: String,
}

impl std::fmt::Display for CatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl From<StoreError> for CatError {
    fn from(e: StoreError) -> CatError {
        let message = match &e {
            StoreError::Write(w) => w.clone(),
            other => other.code().to_string(),
        };
        CatError { code: e.code(), message }
    }
}

/// Lo stato del collegamento, per l'interfaccia.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CatStatus {
    pub backend: Backend,
    pub state: LinkState,
    pub message: String,
    /// `rigctld` trovato: senza, Hamlib non puo' collegare.
    pub rigctld_found: bool,
    /// OmniRig installato su questo PC (solo Windows): senza, la scelta OmniRig non puo' funzionare.
    pub omnirig_found: bool,
    /// Lettura dettagliata della radio (Hamlib): frequenza, modo, PTT, split, guasti.
    pub rig: Option<RigStatus>,
    /// Dove collegare gli altri programmi (indirizzo e porta di `rigctld`), se la condivisione e' accesa e la radio e' collegata con Hamlib.
    pub share: Option<ShareInfo>,
    /// Con Cat4OM: gestione, porta Control scoperta (o scritta), gruppo, radio e ruolo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cat4om: Option<crate::cat4om::Cat4omEndpoint>,
}

impl CatStatus {
    fn with_crash(mut self, crash: &Crash) -> CatStatus {
        if let Some((at, n)) = crash.pending {
            let left = at.saturating_duration_since(Instant::now()).as_secs_f64().ceil();
            self.state = LinkState::Reconnecting;
            self.message = format!("Il collegamento con la radio si e' fermato per un errore interno: nuovo tentativo ({n} di {}) fra {left:.0} s", crate::watchdog::MAX_RESTARTS);
        } else if crash.gave_up {
            self.state = LinkState::Error;
            self.message = "Il collegamento con la radio si e' fermato troppe volte per un errore interno: ricollegare a mano".into();
        }
        self
    }
}

/// L'indirizzo a cui un altro programma si collega a `rigctld` (modello «Hamlib NET rigctl»).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShareInfo {
    pub host: String,
    pub port: u16,
}

/// Tutto per la schermata: stato, configurazione e profili.
#[derive(Debug, Clone, Serialize)]
pub struct CatSnapshot {
    pub status: CatStatus,
    pub config: RigConfig,
    pub profiles: Vec<RigProfile>,
    pub active_profile: Option<String>,
}

/// Lo Split DX acceso con un doppio clic su uno spot del cluster («UP 5», «QSX 14.030»...): la ricezione resta sulla frequenza dello spot
/// e la trasmissione va sull'altro VFO. Indipendente dallo split di FT8 (XIT) scelto nelle Impostazioni.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DxSplit {
    pub rx_hz: u64,
    pub tx_hz: u64,
}

/// Distanza massima fra ricezione e trasmissione dello Split DX: oltre non e' uno split di pile-up ma un errore (o un'altra banda).
pub const DX_SPLIT_MAX_HZ: u64 = 500_000;

/// Inizio dell'errore di [`CatService::prepare_tx_split`] con «Split: Radio»: il PTT non si accende. Il programma lo riconosce da qui
/// (avviso `split_failed`, vedi `tx-native` `scheduler.rs`): non cambiarlo senza cambiare anche quello.
pub const SPLIT_NOT_APPLIED: &str = "split non applicato, trasmissione annullata";

pub struct CatService {
    store: RadioStore,
    parts: CatParts,
    current: Mutex<Option<Arc<HamlibRig>>>,
    omni: Arc<Mutex<(LinkState, String)>>,
    /// Ricontrollo dello stato di OmniRig (come il timer «offline» di `OmniRigTransceiver.cpp`): l'ultimo e se ce n'e' uno in corso.
    omni_check: Arc<Mutex<(Option<std::time::Instant>, bool)>>,
    tci: Mutex<Option<Arc<TciRig>>>,
    /// La FT-991/FT-991A collegata attraverso FT-991(A) Link (UDP).
    ft991: Mutex<Option<Arc<Ft991Rig>>>,
    /// La radio comandata attraverso Cat4OM (Control Port del gruppo, insieme a Log4OM).
    cat4om: Mutex<Option<Arc<Cat4omRig>>>,
    /// La radio comandata attraverso Ham Radio Deluxe (TCP).
    hrd: Mutex<Option<Arc<HrdRig>>>,
    /// L'audio TCI chiesto dalla scheda Audio (ricezione, trasmissione): si da' a ogni radio TCI collegata, anche dopo un cambio.
    tci_hooks: Mutex<(Option<RxAudioFn>, Option<TxAudioFn>)>,
    /// L'audio in rete di Cat4OM chiesto dalla scheda Audio (ricezione, trasmissione): come per TCI, vale anche per la radio collegata dopo.
    cat4om_hooks: Mutex<(Option<RxAudioFn>, Option<TxAudioFn>)>,
    models: Mutex<Option<Vec<RigModel>>>,
    /// Lo Split DX acceso adesso (vedi [`DxSplit`]).
    dx_split: Mutex<Option<DxSplit>>,
    /// Ripartenza dopo un panic del thread della radio (vedi `watchdog`).
    crash: Mutex<Crash>,
    /// Collegamento chiesto dall'utente non ancora riuscito: al primo «collegata» si accende `auto_connect` (una volta sola).
    offer_pending: AtomicBool,
    /// La frequenza e il modo che la radio aveva quando Aurora l'ha trovata (prima di spostarla): alla chiusura si rimettono, se la casella e' accesa.
    original: Mutex<Option<(u64, Option<String>)>>,
    /// Aurora e' in CW (pagina dei modi testuali in CW, WinKeyer): vale «Modo per il CW» (richiesta #129). Si da' anche alla radio collegata dopo.
    cw_active: AtomicBool,
}

/// Lo split che vale per OmniRig: quello scelto se il sistema di controllo e' OmniRig, altrimenti nessuno (cosi' il distacco di un altro CAT
/// non tocca OmniRig).
fn omnirig_split(config: &RigConfig) -> crate::cat_config::SplitMode {
    if config.backend == Backend::Omnirig { config.split } else { crate::cat_config::SplitMode::None }
}

/// «Modo scritto nella radio» per OmniRig: quello scelto se il sistema di controllo e' OmniRig, altrimenti «Non cambiare» (richiesta #129).
fn set_omnirig_modes(config: &RigConfig) {
    use crate::cat_config::CatMode;
    if config.backend == Backend::Omnirig {
        crate::omnirig::set_cat_modes(config.cat_mode, config.cw_mode, config.fm_auto);
    } else {
        crate::omnirig::set_cat_modes(CatMode::None, CatMode::None, false);
    }
}

impl CatService {
    /// Apre il servizio con il file `radio.json` indicato (se manca si parte dai valori di base).
    pub fn open(path: &Path) -> Arc<CatService> {
        crate::extras::set_power_file(path);
        CatService::with_parts(path, CatParts::system())
    }

    pub fn with_parts(path: &Path, parts: CatParts) -> Arc<CatService> {
        let store = RadioStore::open(path);
        crate::omnirig::set_rig(store.config().omnirig_rig);
        crate::omnirig::set_split_mode(omnirig_split(&store.config()));
        set_omnirig_modes(&store.config());
        let restarts = Restarts::new(parts.restart_pause);
        let tick = (parts.restart_pause / 2).clamp(Duration::from_millis(10), Duration::from_millis(500));
        let service = Arc::new(CatService {
            store,
            parts,
            current: Mutex::new(None),
            original: Mutex::new(None),
            omni: Arc::new(Mutex::new((LinkState::Disconnected, String::new()))),
            omni_check: Arc::new(Mutex::new((None, false))),
            tci: Mutex::new(None),
            ft991: Mutex::new(None),
            cat4om: Mutex::new(None),
            hrd: Mutex::new(None),
            tci_hooks: Mutex::new((None, None)),
            cat4om_hooks: Mutex::new((None, None)),
            models: Mutex::new(None),
            dx_split: Mutex::new(None),
            crash: Mutex::new(Crash { restarts, pending: None, gave_up: false }),
            offer_pending: AtomicBool::new(false),
            cw_active: AtomicBool::new(false),
        });
        // il guardiano: se il thread della radio muore per un panic lo si vede qui e si ricollega (finisce con il servizio)
        let weak: Weak<CatService> = Arc::downgrade(&service);
        let spawned = std::thread::Builder::new().name("aurora-cat-watchdog".into()).spawn(move || {
            loop {
                std::thread::sleep(tick);
                let Some(service) = weak.upgrade() else { break };
                service.watch(Instant::now());
            }
        });
        if let Err(e) = spawned {
            tracing::warn!("CAT: guardiano del collegamento non avviato: {e}");
        }
        service
    }

    fn crash(&self) -> std::sync::MutexGuard<'_, Crash> {
        self.crash.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Il thread di una radio collegata e' morto per un panic? Sistema e testo del panic.
    fn dead_worker(&self) -> Option<(Backend, String)> {
        if let Some(p) = self.current().and_then(|r| r.worker_panic()) {
            return Some((Backend::Hamlib, p));
        }
        if let Some(p) = self.tci_rig().and_then(|r| r.worker_panic()) {
            return Some((Backend::Tci, p));
        }
        if let Some(p) = self.ft991_rig().and_then(|r| r.worker_panic()) {
            return Some((Backend::Ft991link, p));
        }
        if let Some(p) = self.cat4om_rig().and_then(|r| r.worker_panic()) {
            return Some((Backend::Cat4om, p));
        }
        self.hrd_rig().and_then(|r| r.worker_panic()).map(|p| (Backend::Hrd, p))
    }

    /// Un giro del guardiano: ricollega se e' l'ora, altrimenti guarda se il thread della radio e' morto.
    fn watch(&self, now: Instant) {
        let due = {
            let mut c = self.crash();
            match c.pending {
                Some((at, n)) if now >= at => {
                    c.pending = None;
                    Some(n)
                }
                _ => None,
            }
        };
        if let Some(n) = due {
            tracing::warn!("CAT: nuovo collegamento con la radio (tentativo {n} di {}) dopo l'errore interno", crate::watchdog::MAX_RESTARTS);
            if let Err(e) = self.connect_inner() {
                tracing::warn!("CAT: nuovo collegamento non riuscito: {}", e.message);
            }
            return;
        }
        let Some((backend, reason)) = self.dead_worker() else { return };
        // PTT spento (se si puo') e radio liberata subito, prima della pausa
        self.detach(true);
        let mut c = self.crash();
        match c.restarts.next(now) {
            Some((pause, n)) => {
                c.pending = Some((now + pause, n));
                tracing::warn!("CAT: il thread del collegamento con la radio ({backend:?}) si e' fermato per un errore interno ({reason}): riconnessione fra {:.1} s", pause.as_secs_f64());
            }
            None => {
                c.gave_up = true;
                tracing::error!(
                    "CAT: il thread del collegamento con la radio ({backend:?}) si e' fermato per un errore interno ({reason}) per la {}a volta in {} minuti: riconnessione sospesa, ricollegare a mano",
                    crate::watchdog::MAX_RESTARTS + 1,
                    crate::watchdog::WINDOW.as_secs() / 60
                );
            }
        }
    }

    /// Prende il backend dalla scelta di avvio (`AURORA_RIG`) senza salvarla.
    pub fn adopt_backend(&self, backend: Backend) {
        self.store.adopt_backend(backend);
    }

    pub fn config(&self) -> RigConfig {
        self.store.config()
    }

    pub fn backend(&self) -> Backend {
        self.store.config().backend
    }

    fn current(&self) -> Option<Arc<HamlibRig>> {
        self.current.lock().ok().and_then(|c| c.clone())
    }

    pub fn status(&self) -> CatStatus {
        let config = self.store.config();
        let rigctld_found = (self.parts.locate)().is_some();
        let omnirig_found = crate::omnirig::installed();
        // una sola costruzione per tutti i sistemi: stato e messaggio dalla lettura della radio (scollegato se non c'e'), o quelli dati (OmniRig)
        let make = |backend: Backend, link: Option<(LinkState, String)>, rig: Option<RigStatus>, share: Option<ShareInfo>, cat4om: Option<crate::cat4om::Cat4omEndpoint>| {
            let (state, message) = link.or_else(|| rig.as_ref().map(|r| (r.state, r.message.clone()))).unwrap_or((LinkState::Disconnected, String::new()));
            CatStatus { backend, state, message, rigctld_found, omnirig_found, rig, share, cat4om }
        };
        let status = match config.backend {
            Backend::Hamlib => {
                let rig = self.current().map(|r| r.status());
                let connected = rig.as_ref().is_some_and(|r| r.state == LinkState::Connected);
                let share = (config.share_enabled && connected).then(|| ShareInfo { host: "127.0.0.1".into(), port: config.share_port });
                make(Backend::Hamlib, None, rig, share, None)
            }
            Backend::Omnirig => {
                self.recheck_omni();
                let link = self.omni.lock().map(|o| o.clone()).unwrap_or((LinkState::Disconnected, String::new()));
                make(Backend::Omnirig, Some(link), None, None, None)
            }
            Backend::Tci => make(Backend::Tci, None, self.tci_rig().map(|r| r.status()), None, None),
            Backend::Ft991link => make(Backend::Ft991link, None, self.ft991_rig().map(|r| r.status()), None, None),
            Backend::Cat4om => {
                let rig = self.cat4om_rig();
                make(Backend::Cat4om, None, rig.as_ref().map(|r| r.status()), None, rig.map(|r| r.endpoint()))
            }
            Backend::Hrd => make(Backend::Hrd, None, self.hrd_rig().map(|r| r.status()), None, None),
            Backend::None => make(Backend::None, None, None, None, None),
        };
        let status = status.with_crash(&self.crash());
        if status.state == LinkState::Connected && self.offer_pending.swap(false, Ordering::SeqCst) {
            match self.store.offer_auto_connect() {
                Ok(true) => tracing::info!("primo collegamento riuscito: acceso il collegamento automatico all'avvio"),
                Ok(false) => {}
                Err(e) => tracing::warn!("collegamento automatico non salvato: {e:?}"),
            }
        }
        status
    }

    pub fn snapshot(&self) -> CatSnapshot {
        let file: RadioFile = self.store.snapshot();
        CatSnapshot { status: self.status(), config: file.config, profiles: file.profiles, active_profile: file.active_profile }
    }

    /// `true` se c'e' qualcosa da riavviare quando cambia la configurazione (collegata, in collegamento o in errore).
    fn is_active(&self) -> bool {
        self.crash().pending.is_some()
            || self.current().is_some() || self.tci_rig().is_some() || self.ft991_rig().is_some() || self.cat4om_rig().is_some() || self.hrd_rig().is_some() || self.omni.lock().is_ok_and(|o| o.0 != LinkState::Disconnected)
    }

    /// Collega la radio con la configurazione salvata. Per Hamlib ritorna subito (il collegamento prosegue in un thread e lo stato lo racconta);
    /// per OmniRig controlla che risponda (puo' volerci qualche secondo).
    pub fn connect(&self) -> Result<CatStatus, CatError> {
        // chiesto dall'utente: al primo collegamento riuscito si accende `auto_connect` (una volta sola, vedi `offer_auto_connect`)
        if !self.store.config().auto_connect_offered {
            self.offer_pending.store(true, Ordering::SeqCst);
        }
        self.connect_fresh()
    }

    /// Come `connect`, ma senza proporre `auto_connect` (avvio del programma).
    fn connect_fresh(&self) -> Result<CatStatus, CatError> {
        // a mano (o all'avvio) si riparte da zero anche con i tentativi dopo un panic
        {
            let mut c = self.crash();
            c.restarts.reset();
            c.pending = None;
            c.gave_up = false;
        }
        self.connect_inner()
    }

    fn connect_inner(&self) -> Result<CatStatus, CatError> {
        let config = self.store.config();
        // ricollegando OmniRig l'oggetto aperto si tiene (si toglie solo lo split messo da Aurora): lasciarlo e ricrearlo subito chiuderebbe e
        // riaprirebbe OmniRig con la sua finestra
        self.detach(config.backend != Backend::Omnirig);
        crate::omnirig::set_split_mode(omnirig_split(&config));
        set_omnirig_modes(&config);
        match config.backend {
            Backend::Hamlib => {
                let Some(exe) = (self.parts.locate)() else {
                    return Err(CatError { code: "rigctld_missing", message: friendly_error("rigctld non trovato") });
                };
                // si controlla subito che i valori bastino a lanciare rigctld (modello scelto, porta valida)
                config.to_rigctld(&exe).map_err(|e| CatError { code: "bad_config", message: e.0 })?;
                let factory = Arc::clone(&self.parts.factory);
                let cfg = config.clone();
                let connector: Arc<dyn Fn() -> Result<Link, RigError> + Send + Sync> = Arc::new(move || factory(&cfg));
                let timing = (self.parts.timing)(&config);
                let rig = Arc::new(HamlibRig::start(config, connector, timing));
                if let Ok(mut slot) = self.current.lock() {
                    *slot = Some(rig);
                }
            }
            Backend::Omnirig => {
                self.set_omni(LinkState::Connecting, "Collegamento a OmniRig");
                match WindowsRig.frequency() {
                    Ok(_) => {
                        self.set_omni(LinkState::Connected, "");
                        // l'oggetto del PTT pronto prima della prima trasmissione (il PTT non aspetta mai una creazione lunga)
                        crate::omnirig::warm_up_ptt_in_background();
                    }
                    Err(e) => self.set_omni(LinkState::Error, &crate::busy_port::friendly_error(&e.0)),
                }
            }
            Backend::Tci => {
                let rig = Arc::new(TciRig::from_config(&config));
                // i flussi audio scelti nella scheda Audio valgono anche per la radio appena collegata
                let (rx, tx) = self.tci_hooks.lock().map(|h| h.clone()).unwrap_or_default();
                rig.set_tx_audio(tx);
                rig.set_rx_audio(rx);
                if let Ok(mut slot) = self.tci.lock() {
                    *slot = Some(rig);
                }
            }
            Backend::Ft991link => {
                // il collegamento prosegue nel suo thread: lo stato dice se FT-991(A) Link risponde
                let rig = Arc::new(Ft991Rig::from_config(&config));
                if let Ok(mut slot) = self.ft991.lock() {
                    *slot = Some(rig);
                }
            }
            Backend::Cat4om => {
                // il collegamento prosegue nel suo thread (con ricollegamento): lo stato dice se Cat4OM risponde e se la radio e' collegata
                let rig = Arc::new(Cat4omRig::from_config(&config));
                // l'audio in rete scelto nella scheda Audio vale anche per la radio appena collegata
                let (rx, tx) = self.cat4om_hooks.lock().map(|h| h.clone()).unwrap_or_default();
                rig.set_tx_audio(tx);
                rig.set_rx_audio(rx);
                if let Ok(mut slot) = self.cat4om.lock() {
                    *slot = Some(rig);
                }
            }
            Backend::Hrd => {
                // il collegamento prosegue nel suo thread (con ricollegamento): lo stato dice se HRD risponde
                let rig = Arc::new(HrdRig::from_config(&config));
                if let Ok(mut slot) = self.hrd.lock() {
                    *slot = Some(rig);
                }
            }
            Backend::None => {}
        }
        // la radio appena collegata sa gia' se Aurora e' in CW (il modo lo scrive lei al collegamento o al primo cambio di frequenza)
        if self.cw_active.load(Ordering::SeqCst) {
            self.forward_cw_active(true);
        }
        Ok(self.status())
    }

    /// Aurora entra in CW (`true`: pagina dei modi testuali in CW, WinKeyer) o ne esce. Con «Modo per il CW» scelto la radio passa subito al
    /// suo modo (e torna a quello dei modi digitali all'uscita); con «Non cambiare» (di fabbrica) non succede niente di nuovo. Vale anche per
    /// OmniRig (`Rig.Mode`, se OmniRig lo rende scrivibile per la radio).
    pub fn set_cw_active(&self, on: bool) {
        if self.cw_active.swap(on, Ordering::SeqCst) != on {
            tracing::debug!("CAT: Aurora {} in CW", if on { "entra" } else { "esce" });
            self.forward_cw_active(on);
        }
    }

    /// Se Aurora e' in CW adesso (vedi [`CatService::set_cw_active`]).
    pub fn cw_active(&self) -> bool {
        self.cw_active.load(Ordering::SeqCst)
    }

    /// «Passando a un modo digitale, metti la radio in USB dati» (richiesta #173, spenta di fabbrica): da chiamare SOLO quando Aurora ha appena
    /// cambiato modo verso `aurora_mode` (non all'avvio, non alla chiusura, non al cambio di banda). Con Hamlib e TCI; con gli altri collegamenti
    /// (OmniRig non riporta il modo, FT-991(A) Link, Cat4OM, HRD) per ora niente. Mai in trasmissione; gli errori del CAT finiscono nel registro
    /// e non fermano il cambio di modo.
    pub fn switch_to_data_mode(&self, aurora_mode: &str) {
        if !self.config().data_mode_on_digital || self.transmitting() {
            return;
        }
        match self.backend() {
            Backend::Hamlib => {
                if let Some(rig) = self.current() {
                    match rig.switch_to_data_mode(aurora_mode) {
                        Some(mode) => tracing::debug!("modo {aurora_mode}: radio in {mode}"),
                        None => tracing::debug!("modo {aurora_mode}: modo della radio non cambiato"),
                    }
                }
            }
            Backend::Tci => {
                if let Some(rig) = self.tci_rig()
                    && let Err(e) = rig.switch_to_data_mode(aurora_mode)
                {
                    tracing::warn!("modo {aurora_mode}: USB dati non scritto via TCI: {e}");
                }
            }
            other => tracing::debug!("modo {aurora_mode}: USB dati automatico non disponibile con {other:?}"),
        }
    }

    fn forward_cw_active(&self, on: bool) {
        if let Some(rig) = self.current() {
            rig.set_cw_active(on);
        }
        if let Some(rig) = self.tci_rig() {
            rig.set_cw_active(on);
        }
        if let Some(rig) = self.ft991_rig() {
            rig.set_cw_active(on);
        }
        if let Some(rig) = self.cat4om_rig() {
            rig.set_cw_active(on);
        }
        if let Some(rig) = self.hrd_rig() {
            rig.set_cw_active(on);
        }
        // OmniRig: scrive solo se scelto come sistema di controllo e gia' collegato
        crate::omnirig::set_cw_active(on);
    }

    /// Con OmniRig scelto e collegato (o in errore), al massimo ogni 10 s rilegge la radio in un thread a parte: se si spegne l'interfaccia lo dice, se
    /// torna si ricollega da sola. Prima lo stato si fissava al collegamento e restava «collegata» anche a radio spenta.
    fn recheck_omni(&self) {
        let state = self.omni.lock().map(|o| o.0).unwrap_or(LinkState::Disconnected);
        if state == LinkState::Disconnected || state == LinkState::Connecting {
            return;
        }
        {
            let Ok(mut c) = self.omni_check.lock() else { return };
            if c.1 || c.0.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(10)) {
                return;
            }
            *c = (Some(std::time::Instant::now()), true);
        }
        let (omni, check) = (Arc::clone(&self.omni), Arc::clone(&self.omni_check));
        let _ = std::thread::Builder::new().name("aurora-omnirig-check".into()).spawn(move || {
            let result = WindowsRig.frequency();
            if let Ok(mut o) = omni.lock()
                && o.0 != LinkState::Disconnected
            {
                *o = match result {
                    Ok(_) => (LinkState::Connected, String::new()),
                    Err(e) => (LinkState::Error, crate::busy_port::friendly_error(&e.0)),
                };
            }
            if let Ok(mut c) = check.lock() {
                c.1 = false;
            }
        });
    }

    fn set_omni(&self, state: LinkState, message: &str) {
        if let Ok(mut o) = self.omni.lock() {
            *o = (state, message.to_string());
        }
    }

    /// Scollega: il PTT si spegne, lo split vero si toglie e `rigctld` si ferma (la porta seriale si libera).
    pub fn disconnect(&self) -> CatStatus {
        self.offer_pending.store(false, Ordering::SeqCst);
        {
            let mut c = self.crash();
            c.pending = None;
            c.gave_up = false;
        }
        self.detach(true);
        self.status()
    }

    /// Stacca tutte le radio; `release_omnirig` falso tiene aperto l'oggetto OmniRig (togliendo solo lo split messo da Aurora).
    /// Lo Split DX lo spegne ogni radio alla chiusura (lo split acceso da Aurora si toglie).
    fn detach(&self, release_omnirig: bool) {
        self.forget_dx_split();
        let rig = self.current.lock().ok().and_then(|mut c| c.take());
        if let Some(rig) = rig {
            rig.shutdown();
        }
        let tci = self.tci.lock().ok().and_then(|mut c| c.take());
        if let Some(tci) = tci {
            tci.shutdown();
        }
        let ft991 = self.ft991.lock().ok().and_then(|mut c| c.take());
        if let Some(ft991) = ft991 {
            ft991.shutdown();
        }
        let cat4om = self.cat4om.lock().ok().and_then(|mut c| c.take());
        if let Some(cat4om) = cat4om {
            cat4om.shutdown();
        }
        let hrd = self.hrd.lock().ok().and_then(|mut c| c.take());
        if let Some(hrd) = hrd {
            hrd.shutdown();
        }
        // l'oggetto OmniRig tenuto aperto si lascia: OmniRig puo' chiudersi e liberare la porta (passaggio a Hamlib, distacco)
        if release_omnirig {
            crate::omnirig::release();
        } else {
            crate::omnirig::reset_split();
        }
        self.set_omni(LinkState::Disconnected, "");
    }

    /// Salva la configurazione e la applica: se la radio era collegata (o in errore) la ricollega con i valori nuovi.
    pub fn apply_config(&self, config: RigConfig) -> Result<CatStatus, CatError> {
        let (rig, split) = (config.omnirig_rig, omnirig_split(&config));
        set_omnirig_modes(&config);
        self.store.set_config(config)?;
        crate::omnirig::set_rig(rig);
        crate::omnirig::set_split_mode(split);
        if self.is_active() { self.connect() } else { Ok(self.status()) }
    }

    pub fn save_profile(&self, name: &str) -> Result<CatSnapshot, CatError> {
        self.store.save_profile(name)?;
        Ok(self.snapshot())
    }

    /// Carica un profilo: scollega tutto e non collega nulla (si collega a mano).
    pub fn load_profile(&self, name: &str) -> Result<CatSnapshot, CatError> {
        self.store.load_profile(name)?;
        self.disconnect();
        Ok(self.snapshot())
    }

    pub fn new_profile(&self, name: Option<&str>) -> Result<CatSnapshot, CatError> {
        self.store.new_profile(name)?;
        self.disconnect();
        Ok(self.snapshot())
    }

    pub fn delete_profile(&self, name: &str) -> Result<CatSnapshot, CatError> {
        self.store.delete_profile(name)?;
        Ok(self.snapshot())
    }

    /// I modelli di Hamlib (si leggono una volta da `rigctl -l`).
    pub fn models(&self) -> Result<Vec<RigModel>, CatError> {
        if let Some(cached) = self.models.lock().ok().and_then(|m| m.clone()) {
            return Ok(cached);
        }
        let list = (self.parts.models)().map_err(|e| CatError { code: "rigctld_missing", message: friendly_error(&e.0) })?;
        if let Ok(mut slot) = self.models.lock() {
            *slot = Some(list.clone());
        }
        Ok(list)
    }

    /// Avvio del programma: collega se la scelta salvata lo chiede (`auto_connect`) o se l'ha imposto `AURORA_RIG` (`forced`).
    pub fn start_up(&self, forced: bool) -> Option<CatStatus> {
        if forced || self.store.config().auto_connect {
            return self.connect_fresh().map_err(|e| tracing::warn!("CAT non collegato all'avvio: {e}")).ok();
        }
        None
    }

    /// La radio Hamlib collegata, per le funzioni che servono la radio vera (PTT, modo, split).
    pub fn hamlib(&self) -> Result<Arc<HamlibRig>, RigError> {
        self.current().ok_or_else(|| RigError("nessuna radio collegata: scegli il CAT in Impostazioni › Stazione › Radio e premi Collega".into()))
    }

    fn tci_rig(&self) -> Option<Arc<TciRig>> {
        self.tci.lock().ok().and_then(|c| c.clone())
    }

    /// «Al clic su uno spot imposta anche il modo della radio» (#175) con i collegamenti che non sono Hamlib: Cat4OM (`setMode` col nome che la
    /// radio dichiara), TCI (`modulation:`) e OmniRig (`Mode`, se scrivibile per la radio). Ognuno salta la scrittura se la radio e' gia' in
    /// quel modo e rifiuta in trasmissione. Gli altri collegamenti non hanno il comando: [`SpotModeError::Unsupported`].
    pub fn set_spot_radio_mode(&self, mode: &str) -> Result<(), SpotModeError> {
        let failed = |e: RigError| SpotModeError::Failed(e.0);
        match self.backend() {
            Backend::Cat4om => self.cat4om().map_err(|e| SpotModeError::NotConnected(e.0))?.set_spot_radio_mode(mode).map_err(failed),
            Backend::Tci => self.tci().map_err(|e| SpotModeError::NotConnected(e.0))?.set_spot_radio_mode(mode).map_err(failed),
            Backend::Omnirig => crate::omnirig::set_spot_radio_mode(mode).map_err(failed),
            Backend::Hamlib => self.hamlib().map_err(|e| SpotModeError::NotConnected(e.0))?.set_radio_mode(mode).map_err(failed),
            Backend::None => Err(SpotModeError::NotConnected("nessun CAT scelto".into())),
            Backend::Ft991link | Backend::Hrd => Err(SpotModeError::Unsupported),
        }
    }

    /// La radio TCI collegata (PTT, ganci dell'audio).
    pub fn tci(&self) -> Result<Arc<TciRig>, RigError> {
        self.tci_rig().ok_or_else(|| RigError("nessuna radio TCI collegata: scegli TCI in Impostazioni › Stazione › Radio e premi Collega".into()))
    }

    fn ft991_rig(&self) -> Option<Arc<Ft991Rig>> {
        self.ft991.lock().ok().and_then(|c| c.clone())
    }

    /// La FT-991/FT-991A collegata con FT-991(A) Link (PTT, split simulato).
    pub fn ft991(&self) -> Result<Arc<Ft991Rig>, RigError> {
        self.ft991_rig().ok_or_else(|| RigError("nessuna radio FT-991(A) Link collegata: scegli FT-991(A) Link in Impostazioni › Stazione › Radio e premi Collega".into()))
    }

    fn cat4om_rig(&self) -> Option<Arc<Cat4omRig>> {
        self.cat4om.lock().ok().and_then(|c| c.clone())
    }

    /// La radio collegata attraverso Cat4OM (PTT, split).
    pub fn cat4om(&self) -> Result<Arc<Cat4omRig>, RigError> {
        self.cat4om_rig().ok_or_else(|| RigError("nessuna radio Cat4OM collegata: scegli Cat4OM in Impostazioni › Stazione › Radio e premi Collega".into()))
    }

    fn hrd_rig(&self) -> Option<Arc<HrdRig>> {
        self.hrd.lock().ok().and_then(|c| c.clone())
    }

    /// La radio collegata attraverso Ham Radio Deluxe (PTT, split).
    pub fn hrd(&self) -> Result<Arc<HrdRig>, RigError> {
        self.hrd_rig().ok_or_else(|| RigError("nessuna radio Ham Radio Deluxe collegata: scegli Ham Radio Deluxe in Impostazioni › Stazione › Radio e premi Collega".into()))
    }

    /// L'audio ricevuto via TCI va a `hook` (`None` = flusso fermato), anche per le radio TCI collegate dopo.
    pub fn set_tci_rx_audio(&self, hook: Option<RxAudioFn>) {
        if let Ok(mut h) = self.tci_hooks.lock() {
            h.0 = hook.clone();
        }
        if let Some(rig) = self.tci_rig() {
            rig.set_rx_audio(hook);
        }
    }

    /// L'audio da trasmettere via TCI viene da `hook` (`None` = la SDR usa la sua sorgente audio).
    pub fn set_tci_tx_audio(&self, hook: Option<TxAudioFn>) {
        if let Ok(mut h) = self.tci_hooks.lock() {
            h.1 = hook.clone();
        }
        if let Some(rig) = self.tci_rig() {
            rig.set_tx_audio(hook);
        }
    }

    /// Toglie l'audio TCI di ricezione solo se e' ancora `hook` (un ingresso nuovo puo' averlo gia' sostituito).
    pub fn release_tci_rx_audio(&self, hook: &RxAudioFn) {
        let mine = self.tci_hooks.lock().is_ok_and(|h| h.0.as_ref().is_some_and(|c| Arc::ptr_eq(c, hook)));
        if mine {
            self.set_tci_rx_audio(None);
        }
    }

    /// Come [`CatService::release_tci_rx_audio`] per l'audio da trasmettere.
    pub fn release_tci_tx_audio(&self, hook: &TxAudioFn) {
        let mine = self.tci_hooks.lock().is_ok_and(|h| h.1.as_ref().is_some_and(|c| Arc::ptr_eq(c, hook)));
        if mine {
            self.set_tci_tx_audio(None);
        }
    }

    /// L'audio ricevuto in rete da Cat4OM va a `hook` (`None` = stream chiuso), anche per la radio Cat4OM collegata dopo.
    pub fn set_cat4om_rx_audio(&self, hook: Option<RxAudioFn>) {
        if let Ok(mut h) = self.cat4om_hooks.lock() {
            h.0 = hook.clone();
        }
        if let Some(rig) = self.cat4om_rig() {
            rig.set_rx_audio(hook);
        }
    }

    /// L'audio da trasmettere in rete con Cat4OM viene da `hook` (`None` = stream chiuso: la radio usa la sua sorgente audio).
    pub fn set_cat4om_tx_audio(&self, hook: Option<TxAudioFn>) {
        if let Ok(mut h) = self.cat4om_hooks.lock() {
            h.1 = hook.clone();
        }
        if let Some(rig) = self.cat4om_rig() {
            rig.set_tx_audio(hook);
        }
    }

    /// Toglie l'audio di ricezione di Cat4OM solo se e' ancora `hook` (un ingresso nuovo puo' averlo gia' sostituito).
    pub fn release_cat4om_rx_audio(&self, hook: &RxAudioFn) {
        let mine = self.cat4om_hooks.lock().is_ok_and(|h| h.0.as_ref().is_some_and(|c| Arc::ptr_eq(c, hook)));
        if mine {
            self.set_cat4om_rx_audio(None);
        }
    }

    /// Come [`CatService::release_cat4om_rx_audio`] per l'audio da trasmettere.
    pub fn release_cat4om_tx_audio(&self, hook: &TxAudioFn) {
        let mine = self.cat4om_hooks.lock().is_ok_and(|h| h.1.as_ref().is_some_and(|c| Arc::ptr_eq(c, hook)));
        if mine {
            self.set_cat4om_tx_audio(None);
        }
    }

    /// La portante di accordo della SDR TCI e' accesa (TUNE): il suo spegnimento si accetta anche se la SDR dice di trasmettere.
    pub fn tci_tuning(&self) -> bool {
        self.backend() == Backend::Tci && self.tci_rig().is_some_and(|r| r.tuning())
    }

    /// La radio sta trasmettendo (Hamlib, TCI, FT-991(A) Link o Cat4OM).
    pub fn transmitting(&self) -> bool {
        self.current().is_some_and(|r| r.transmitting())
            || self.tci_rig().is_some_and(|r| r.transmitting())
            || self.ft991_rig().is_some_and(|r| r.transmitting())
            || self.cat4om_rig().is_some_and(|r| r.transmitting())
            || self.hrd_rig().is_some_and(|r| r.transmitting())
    }

    /// `true` se c'e' una radio che risponde ai comandi (Hamlib collegata, oppure OmniRig scelto).
    pub fn is_usable(&self) -> bool {
        match self.backend() {
            Backend::Hamlib => self.current().is_some_and(|r| r.status().state == LinkState::Connected),
            Backend::Omnirig => self.omni.lock().is_ok_and(|o| o.0 == LinkState::Connected),
            Backend::Tci => self.tci_rig().is_some_and(|r| r.status().state == LinkState::Connected),
            Backend::Ft991link => self.ft991_rig().is_some_and(|r| r.status().state == LinkState::Connected),
            Backend::Cat4om => self.cat4om_rig().is_some_and(|r| r.status().state == LinkState::Connected),
            Backend::Hrd => self.hrd_rig().is_some_and(|r| r.status().state == LinkState::Connected),
            Backend::None => false,
        }
    }

    /// Si ricorda dov'era la radio quando Aurora l'ha trovata: solo la prima volta (poi Aurora la sposta). `hz` e' la frequenza operativa
    /// (quella di [`Rig::frequency`]); si ricorda quella della radio (IF con il transverter), perche' alla chiusura si riscrive direttamente.
    pub fn remember_original(&self, hz: u64, mode: Option<String>) {
        if hz == 0 {
            return;
        }
        let hz = match self.transverter_active() {
            Some(_) => self.config().transverter.outgoing(hz).map_or(hz, |(radio, _)| radio),
            None => hz,
        };
        if let Ok(mut original) = self.original.lock()
            && original.is_none()
        {
            *original = Some((hz, mode));
        }
    }

    /// «Alla chiusura riporta la radio com'era prima di aprire Aurora» (Hamlib): frequenza e modo di prima, se non sta trasmettendo.
    fn restore_original_if_chosen(&self) {
        // la potenza RF che Aurora ha cambiato all'avvio (quella ricordata) si rimette SEMPRE, anche con la scelta della frequenza spenta: e' una
        // cosa che ha fatto Aurora, non l'operatore, e la radio non deve restare a mezza potenza dopo aver usato Aurora (FT-2000: serviva spegnerla)
        if let Some(rig) = self.current()
            && !rig.transmitting()
            && rig.status().state == LinkState::Connected
        {
            rig.restore_original_power();
        }
        if !self.config().restore_on_exit {
            return;
        }
        let Some((hz, mode)) = self.original.lock().ok().and_then(|o| o.clone()) else { return };
        let Some(rig) = self.current() else { return };
        if rig.transmitting() || rig.status().state != LinkState::Connected {
            return;
        }
        match rig.set_frequency(hz) {
            Ok(()) => tracing::info!("chiusura: radio riportata sulla frequenza di prima, {hz} Hz"),
            Err(e) => tracing::warn!("chiusura: frequenza di prima non impostata: {e}"),
        }
        if let Some(mode) = mode {
            match rig.set_radio_mode(&mode) {
                Ok(()) => tracing::info!("chiusura: radio riportata nel modo di prima, {mode}"),
                Err(e) => tracing::warn!("chiusura: modo di prima non impostato: {e}"),
            }
        }
    }

    /// Chiusura del programma: la radio torna com'era (se scelto), il PTT si spegne, con «Spegni» la radio si spegne, e la radio si libera.
    pub fn shutdown(&self) {
        self.restore_original_if_chosen();
        if let Some(rig) = self.current() {
            rig.power_off_if_chosen();
        }
        if let Some(rig) = self.tci_rig() {
            rig.power_off_if_chosen();
        }
        if let Some(rig) = self.ft991_rig() {
            rig.power_off_if_chosen();
        }
        if let Some(rig) = self.cat4om_rig() {
            rig.power_off_if_chosen();
        }
        self.disconnect();
    }
}

impl Drop for CatService {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Lo Split DX del cluster.
impl CatService {
    /// Lo Split DX acceso, se c'e'.
    pub fn dx_split(&self) -> Option<DxSplit> {
        self.dx_split.lock().ok().and_then(|d| *d)
    }

    fn forget_dx_split(&self) {
        if let Ok(mut d) = self.dx_split.lock() {
            *d = None;
        }
    }

    /// Accende lo Split DX: ricezione (VFO A) su `rx_hz`, trasmissione (VFO B) su `tx_hz`, split della radio acceso. Le due frequenze stanno
    /// nella stessa banda dei radioamatori e a non piu' di [`DX_SPLIT_MAX_HZ`]. Mai in trasmissione. FT-991(A) Link comanda solo il VFO A e
    /// non lo sa fare; con Cat4OM serve una radio che dichiari lo split.
    pub fn set_dx_split(&self, rx_hz: u64, tx_hz: u64) -> Result<DxSplit, RigError> {
        let band = crate::bands::amateur_band(rx_hz);
        if band.is_none() || band != crate::bands::amateur_band(tx_hz) {
            return Err(RigError(format!("split fuori dalla banda: ricezione {rx_hz} Hz, trasmissione {tx_hz} Hz")));
        }
        if rx_hz == tx_hz || rx_hz.abs_diff(tx_hz) > DX_SPLIT_MAX_HZ {
            return Err(RigError(format!("split non valido: ricezione {rx_hz} Hz, trasmissione {tx_hz} Hz")));
        }
        if self.transmitting() {
            return Err(RigError("la radio sta trasmettendo: split rifiutato".into()));
        }
        // le due frequenze sono operative: alla radio vanno quelle di IF (stessa banda, quindi stesso transverter)
        let transverter = self.config().transverter;
        let (rx_radio, active) = transverter.outgoing(rx_hz)?;
        let (tx_radio, _) = transverter.outgoing(tx_hz)?;
        let previous = self.dx_split();
        let done = match self.backend() {
            Backend::Hamlib => self.hamlib()?.set_dx_split(rx_radio, tx_radio),
            Backend::Tci => self.tci()?.set_dx_split(rx_radio, tx_radio),
            Backend::Cat4om => self.cat4om()?.set_dx_split(rx_radio, tx_radio),
            Backend::Hrd => self.hrd()?.set_dx_split(rx_radio, tx_radio),
            Backend::Omnirig => crate::omnirig::set_dx_split(rx_radio, tx_radio),
            Backend::Ft991link => Err(RigError("FT-991(A) Link comanda solo il VFO A: lo split DX non e' supportato".into())),
            Backend::None => Err(RigError("nessuna radio: sistema di controllo «Nessuno»".into())),
        };
        // la ricezione puo' essere gia' cambiata anche se lo split non si e' acceso: lo stato dice solo cio' che e' vero. Se l'accensione
        // fallisce e la radio non ha potuto spegnere lo split (anche quello dello spot di prima), resta segnato: «Split DX: spegni» deve
        // restare possibile e lo split di FT8 non deve toccare il VFO B
        let state = match &done {
            Ok(()) => Some(DxSplit { rx_hz, tx_hz }),
            Err(_) if self.backend_dx_split_active() => previous.or(Some(DxSplit { rx_hz, tx_hz })),
            Err(_) => None,
        };
        if let Ok(mut d) = self.dx_split.lock() {
            *d = state;
        }
        if done.is_ok() {
            self.note_transverter(active);
        }
        done.map(|()| DxSplit { rx_hz, tx_hz })
    }

    /// Spegne lo Split DX (pulsante «Split DX: spegni», ritorno a un modo del motore, cambio di frequenza). `Ok(false)` se non era acceso.
    pub fn clear_dx_split(&self) -> Result<bool, RigError> {
        if self.dx_split().is_none() {
            return Ok(false);
        }
        // come l'accensione, mai a portante accesa: la trasmissione salterebbe sulla frequenza di ricezione (quella del DX)
        if self.transmitting() {
            return Err(RigError("la radio sta trasmettendo: split non spento".into()));
        }
        let done = match self.backend() {
            Backend::Hamlib => self.hamlib().and_then(|r| r.clear_dx_split()),
            Backend::Tci => self.tci().and_then(|r| r.clear_dx_split()),
            Backend::Cat4om => self.cat4om().and_then(|r| r.clear_dx_split()),
            Backend::Hrd => self.hrd().and_then(|r| r.clear_dx_split()),
            Backend::Omnirig => crate::omnirig::clear_dx_split(),
            Backend::Ft991link | Backend::None => Ok(()),
        };
        done?;
        self.forget_dx_split();
        Ok(true)
    }

    /// Prima di una trasmissione libera (PSK, RTTY, CW, SSTV): lo split scelto per FT8 non vale in quei modi. L'onda non e' spostata
    /// dell'XIT, quindi con lo split vero o simulato di FT8 uscirebbe fuori frequenza, e la radio resterebbe in split sul VFO B senza che
    /// l'operatore l'abbia chiesto. Lo Split DX di uno spot («UP 5»), che in quei modi l'operatore ha chiesto, resta acceso.
    pub fn release_tx_split(&self) -> Result<(), RigError> {
        match self.backend() {
            Backend::Hamlib => self.hamlib()?.release_tx_split(),
            Backend::Tci => self.tci()?.release_tx_split(),
            Backend::Cat4om => self.cat4om()?.release_tx_split(),
            Backend::Hrd => {
                self.hrd()?.release_tx_split();
                Ok(())
            }
            Backend::Ft991link => {
                self.ft991()?.release_tx_split();
                Ok(())
            }
            Backend::Omnirig => crate::omnirig::release_tx_split(),
            Backend::None => Ok(()),
        }
    }

    /// «Spegni split» (pulsante del display): la radio torna in simplex qualunque cosa avesse acceso lo split (Split DX di uno spot, split
    /// di FT8, la radio stessa o un altro programma). Mai in trasmissione.
    pub fn force_split_off(&self) -> Result<(), RigError> {
        if self.transmitting() {
            return Err(RigError("la radio sta trasmettendo: split non spento".into()));
        }
        let done = match self.backend() {
            Backend::Hamlib => self.hamlib()?.force_split_off(),
            Backend::Tci => {
                let r = self.tci()?;
                r.clear_dx_split()?;
                r.release_tx_split()
            }
            Backend::Cat4om => {
                let r = self.cat4om()?;
                r.clear_dx_split()?;
                r.release_tx_split()
            }
            Backend::Hrd => {
                let r = self.hrd()?;
                r.clear_dx_split()?;
                r.release_tx_split();
                Ok(())
            }
            Backend::Omnirig => crate::omnirig::clear_dx_split().and_then(|()| crate::omnirig::release_tx_split()),
            Backend::Ft991link => {
                self.ft991()?.release_tx_split();
                Ok(())
            }
            Backend::None => Ok(()),
        };
        done?;
        self.forget_dx_split();
        Ok(())
    }

    /// «Accendi split» (pulsante SPLIT del display, solo su clic): la radio va in split come prima di una trasmissione del motore con
    /// «Split: Radio», cioe' VFO di trasmissione sulla frequenza di ricezione piu' `audio_hz` (con la stessa correzione dell'XIT) e split
    /// acceso per ultimo. La frequenza e il modo di ricezione non cambiano. Mai in trasmissione, mai sopra lo Split DX di uno spot (che ha gia'
    /// il suo VFO di trasmissione), e solo con «Split: Radio»: con «Simulato» la radio resta in simplex per scelta e con «Nessuno» non c'e'.
    pub fn split_on(&self, audio_hz: u32) -> Result<(), RigError> {
        if self.transmitting() {
            return Err(RigError("la radio sta trasmettendo: split non acceso".into()));
        }
        if self.dx_split().is_some() {
            return Err(RigError("Split DX acceso: split non acceso".into()));
        }
        match self.config().split {
            crate::cat_config::SplitMode::Rig => {}
            crate::cat_config::SplitMode::Emulate => return Err(RigError("con «Split: Simulato» la radio resta in simplex: accensione dello split non supportata".into())),
            crate::cat_config::SplitMode::None => return Err(RigError("split «Nessuno» nelle impostazioni: accensione dello split non supportata".into())),
        }
        if audio_hz == 0 {
            return Err(RigError(format!("split non valido: frequenza audio di trasmissione {audio_hz} Hz")));
        }
        match self.backend() {
            Backend::Hamlib => {
                let r = self.hamlib()?;
                r.set_tx_audio_frequency(audio_hz)?;
                // senza la frequenza di ricezione letta (radio appena collegata) `apply_split` non fa nulla: lo si dice, invece di un «fatto» falso
                if r.status().split != Some(true) {
                    return Err(RigError("la radio non e' entrata in split: frequenza di ricezione non ancora letta, riprova tra un attimo".into()));
                }
                Ok(())
            }
            Backend::Tci => self.tci()?.set_tx_audio_frequency(audio_hz),
            Backend::Cat4om => self.cat4om()?.set_tx_audio_frequency(audio_hz),
            Backend::Hrd => self.hrd()?.set_tx_audio_frequency(audio_hz),
            Backend::Omnirig => crate::omnirig::set_tx_audio_frequency(audio_hz),
            Backend::Ft991link => Err(RigError("FT-991(A) Link comanda solo il VFO A: lo split non e' supportato".into())),
            Backend::None => Err(RigError("nessuna radio: sistema di controllo «Nessuno»".into())),
        }
    }

    /// Prima del PTT di una trasmissione del motore: la frequenza audio dell'onda al CAT (con «Split: Radio» sposta il VFO di trasmissione,
    /// con «Simulato» la ricorda per il PTT). Con «Split: Radio» un errore vuol dire che il VFO di trasmissione non e' dove deve essere: il
    /// tono e' gia' spostato dell'XIT e la radio emetterebbe sulla frequenza sbagliata, quindi chi chiama non deve accendere il PTT. Con
    /// Hamlib si controlla anche che la radio risulti davvero in split (senza frequenza di ricezione letta `apply_split` non fa nulla). Con
    /// «Simulato» o «Nessuno» l'esito resta quello di prima: un errore e' solo un avviso nel registro, `Ok`.
    pub fn prepare_tx_split(&self, audio_hz: u32) -> Result<(), RigError> {
        if audio_hz == 0 {
            return Ok(());
        }
        let result = match self.backend() {
            Backend::Hamlib => self.hamlib().and_then(|r| {
                r.set_tx_audio_frequency(audio_hz)?;
                if self.config().split == crate::cat_config::SplitMode::Rig && self.dx_split().is_none() && r.status().split != Some(true) {
                    return Err(RigError("la radio non risulta in split: frequenza di ricezione non ancora letta".into()));
                }
                Ok(())
            }),
            Backend::Tci => self.tci().and_then(|r| r.set_tx_audio_frequency(audio_hz)),
            Backend::Ft991link => self.ft991().and_then(|r| r.set_tx_audio_frequency(audio_hz)),
            Backend::Cat4om => self.cat4om().and_then(|r| r.set_tx_audio_frequency(audio_hz)),
            Backend::Hrd => self.hrd().and_then(|r| r.set_tx_audio_frequency(audio_hz)),
            Backend::Omnirig => crate::omnirig::set_tx_audio_frequency(audio_hz),
            Backend::None => Ok(()),
        };
        match result {
            Err(e) if self.config().split == crate::cat_config::SplitMode::Rig => Err(RigError(format!("{SPLIT_NOT_APPLIED}: {}", e.0))),
            Err(e) => {
                tracing::warn!("split: frequenza di trasmissione non passata alla radio: {e}");
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    /// Il sistema CAT ha ancora lo Split DX acceso (o non e' riuscito a spegnerlo).
    fn backend_dx_split_active(&self) -> bool {
        match self.backend() {
            Backend::Hamlib => self.hamlib().is_ok_and(|r| r.dx_split_active()),
            Backend::Tci => self.tci().is_ok_and(|r| r.dx_split_active()),
            Backend::Cat4om => self.cat4om().is_ok_and(|r| r.dx_split_active()),
            Backend::Hrd => self.hrd().is_ok_and(|r| r.dx_split_active()),
            Backend::Omnirig => crate::omnirig::dx_split_active(),
            Backend::Ft991link | Backend::None => false,
        }
    }
}

/// Il transverter: l'unico punto in cui la frequenza della radio (IF) diventa quella operativa e viceversa (vedi `transverter`).
impl CatService {
    /// Il transverter in uso (banda operativa), se l'interruttore e' acceso e la banda ha ancora la sua riga; `None` = radio diretta.
    /// Quello scelto dalle scritture, o in mancanza quello fissato a mano nelle impostazioni (`use_band`).
    pub fn transverter_active(&self) -> Option<String> {
        let config = self.config();
        let usable = |band: &String| config.transverter.entry(band).is_some();
        self.store.transverter_active().filter(usable).or_else(|| Some(config.transverter.use_band.clone()).filter(usable))
    }

    /// La frequenza come la legge la radio (IF con il transverter), senza conversione.
    pub fn radio_frequency(&self) -> Result<u64, RigError> {
        match self.backend() {
            Backend::Hamlib => self.hamlib()?.frequency(),
            Backend::Tci => self.tci()?.frequency(),
            Backend::Ft991link => self.ft991()?.frequency(),
            Backend::Cat4om => self.cat4om()?.frequency(),
            Backend::Hrd => self.hrd()?.frequency(),
            Backend::Omnirig => WindowsRig.frequency(),
            Backend::None => Err(RigError("nessuna radio: sistema di controllo «Nessuno»".into())),
        }
    }

    /// Si ricorda il transverter in uso dopo una scrittura riuscita (salvato solo se cambia).
    fn note_transverter(&self, active: Option<String>) {
        if let Err(e) = self.store.set_transverter_active(active) {
            tracing::warn!("transverter in uso non salvato: {e:?}");
        }
    }
}

/// Le chiamate del programma alla radio passano dal backend scelto. Con OmniRig tutto va a OmniRig (anche i comandi del motore JTDX);
/// con Hamlib solo frequenza e lettura, dalla radio collegata.
impl CatService {
    /// Manda alla radio una stringa CAT cosi' com'e', se il sistema di controllo e' Hamlib. Con gli altri («TCI», FT-991 diretto, OmniRig) non c'e' un modo
    /// uguale per tutti e si risponde che non e' supportato.
    pub fn send_raw_cat(&self, text: &str) -> Result<(), RigError> {
        match self.backend() {
            Backend::Hamlib => self.hamlib()?.send_raw_cat(text),
            Backend::None => Err(RigError("nessuna radio: sistema di controllo «Nessuno»".into())),
            _ => Err(RigError("i comandi CAT diretti funzionano solo con Hamlib".into())),
        }
    }
}

impl Rig for CatService {
    /// Cambio di frequenza; lo Split DX acceso finisce qui (spot senza «UP», cambio di banda, frequenza scritta a mano).
    fn set_frequency(&self, hz: u64) -> Result<(), RigError> {
        // `hz` e' la frequenza operativa; alla radio va quella di IF se la banda ha un transverter (identita' con l'interruttore spento).
        // Prima di tutto, cosi' una frequenza non convertibile non spegne nemmeno lo Split DX
        let (radio_hz, active) = self.config().transverter.outgoing(hz)?;
        // se lo Split DX non si spegne il cambio di frequenza non parte: con TCI e Cat4OM la radio resterebbe in split con il VFO B sulla
        // frequenza del DX (anche su un'altra banda) mentre Aurora lo direbbe spento. Lo stato resta acceso e l'errore arriva a chi ha chiesto
        if let Err(e) = self.clear_dx_split() {
            tracing::warn!("split DX non spento prima del cambio di frequenza: {e}");
            return Err(RigError(format!("split DX non spento, frequenza non cambiata: {}", e.0)));
        }
        let done = match self.backend() {
            Backend::Hamlib => self.hamlib()?.set_frequency(radio_hz),
            Backend::Tci => self.tci()?.set_frequency(radio_hz),
            Backend::Ft991link => self.ft991()?.set_frequency(radio_hz),
            Backend::Cat4om => self.cat4om()?.set_frequency(radio_hz),
            Backend::Hrd => self.hrd()?.set_frequency(radio_hz),
            Backend::Omnirig => WindowsRig.set_frequency(radio_hz),
            Backend::None => Err(RigError("nessuna radio: sistema di controllo «Nessuno»".into())),
        };
        if done.is_ok() {
            self.note_transverter(active);
        }
        done
    }

    /// La frequenza operativa: quella letta dalla radio, convertita con il transverter in uso (identita' senza transverter).
    fn frequency(&self) -> Result<u64, RigError> {
        let radio_hz = self.radio_frequency()?;
        self.config().transverter.incoming(self.transverter_active().as_deref(), radio_hz)
    }

    fn meters(&self) -> Result<crate::meters::Meters, RigError> {
        match self.backend() {
            Backend::Hamlib => self.hamlib()?.meters(),
            Backend::Tci => self.tci()?.meters(),
            Backend::Ft991link => self.ft991()?.meters(),
            Backend::Cat4om => self.cat4om()?.meters(),
            Backend::Hrd => self.hrd()?.meters(),
            Backend::Omnirig => Err(RigError("misuratori non disponibili con OmniRig".into())),
            Backend::None => Err(RigError("nessuna radio: sistema di controllo «Nessuno»".into())),
        }
    }

    fn set_rx_frequency(&self, hz: u32) -> Result<(), RigError> {
        match self.backend() {
            Backend::Hamlib => self.hamlib()?.set_rx_frequency(hz),
            Backend::Tci => self.tci()?.set_rx_frequency(hz),
            Backend::Ft991link => self.ft991()?.set_rx_frequency(hz),
            Backend::Cat4om => self.cat4om()?.set_rx_frequency(hz),
            Backend::Hrd => self.hrd()?.set_rx_frequency(hz),
            Backend::Omnirig => WindowsRig.set_rx_frequency(hz),
            Backend::None => Err(RigError("nessuna radio: sistema di controllo «Nessuno»".into())),
        }
    }

    fn output_attenuation(&self) -> Result<u32, RigError> {
        match self.backend() {
            Backend::Hamlib => self.hamlib()?.output_attenuation(),
            Backend::Tci => self.tci()?.output_attenuation(),
            Backend::Ft991link => self.ft991()?.output_attenuation(),
            Backend::Cat4om => self.cat4om()?.output_attenuation(),
            Backend::Hrd => self.hrd()?.output_attenuation(),
            Backend::Omnirig => WindowsRig.output_attenuation(),
            Backend::None => Err(RigError("nessuna radio: sistema di controllo «Nessuno»".into())),
        }
    }

    fn set_output_attenuation(&self, tenths: u32) -> Result<(), RigError> {
        match self.backend() {
            Backend::Hamlib => self.hamlib()?.set_output_attenuation(tenths),
            Backend::Tci => self.tci()?.set_output_attenuation(tenths),
            Backend::Ft991link => self.ft991()?.set_output_attenuation(tenths),
            Backend::Cat4om => self.cat4om()?.set_output_attenuation(tenths),
            Backend::Hrd => self.hrd()?.set_output_attenuation(tenths),
            Backend::Omnirig => WindowsRig.set_output_attenuation(tenths),
            Backend::None => Err(RigError("nessuna radio: sistema di controllo «Nessuno»".into())),
        }
    }

    fn set_mode(&self, mode: &str) -> Result<(), RigError> {
        match self.backend() {
            Backend::Hamlib => self.hamlib()?.set_mode(mode),
            Backend::Tci => self.tci()?.set_mode(mode),
            Backend::Ft991link => self.ft991()?.set_mode(mode),
            Backend::Cat4om => self.cat4om()?.set_mode(mode),
            Backend::Hrd => self.hrd()?.set_mode(mode),
            Backend::Omnirig => WindowsRig.set_mode(mode),
            Backend::None => Err(RigError("nessuna radio: sistema di controllo «Nessuno»".into())),
        }
    }

    fn set_extra(&self, item: crate::extras::ExtraItem) -> Result<(), RigError> {
        match self.backend() {
            Backend::Hamlib => self.hamlib()?.set_extra(item),
            // PWR − / + e TUNE dei display: `drive` e `tune` della SDR
            Backend::Tci => self.tci()?.set_extra(item),
            Backend::Ft991link => Err(RigError("comando non supportato da FT-991(A) Link".into())),
            Backend::Cat4om => Err(RigError("comando non supportato da Cat4OM".into())),
            Backend::Hrd => Err(RigError("comando non supportato da Ham Radio Deluxe".into())),
            Backend::Omnirig => WindowsRig.set_extra(item),
            Backend::None => Err(RigError("nessuna radio: sistema di controllo «Nessuno»".into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::atomic::{AtomicU32, Ordering}, time::Duration};

    use super::*;
    use crate::{cat_config::Handshake, fake_rigctld::FakeRigctld};

    fn timing() -> Timing {
        Timing {
            poll: Duration::from_millis(30),
            tx_poll_min: Duration::from_millis(10),
            quick_reads: [Duration::from_millis(10), Duration::from_millis(20)],
            startup_block: Duration::from_millis(100),
            ptt_pause: Duration::from_millis(5),
            qsy_check: Duration::from_millis(20),
            reconnect_step: Duration::from_millis(40),
            reconnect_cap: Duration::from_millis(200),
            max_reconnects: 3,
            tolerate: 3,
            tolerate_io: 8,
            freq_fast: Duration::ZERO,
            freq_idle: Duration::ZERO,
            freq_active_for: Duration::ZERO,
        }
    }

    fn models() -> Vec<RigModel> {
        vec![RigModel { id: 1029, manufacturer: "Yaesu".into(), model: "FT-2000".into(), status: "Stable".into() }]
    }

    fn path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aurora-cat-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("radio.json")
    }

    struct Rig4Test {
        service: Arc<CatService>,
        fake: Arc<FakeRigctld>,
        opened: Arc<AtomicU32>,
        seen_baud: Arc<Mutex<Vec<u32>>>,
    }

    fn service(name: &str, rigctld: Option<PathBuf>) -> Rig4Test {
        let fake = Arc::new(FakeRigctld::start(14_074_000));
        let opened = Arc::new(AtomicU32::new(0));
        let seen_baud = Arc::new(Mutex::new(Vec::new()));
        let (f, o, b) = (Arc::clone(&fake), Arc::clone(&opened), Arc::clone(&seen_baud));
        let factory: LinkFactory = Arc::new(move |config: &RigConfig| {
            o.fetch_add(1, Ordering::SeqCst);
            if let Ok(mut v) = b.lock() {
                v.push(config.baud);
            }
            f.client(Duration::from_millis(500)).map(Link::from_client)
        });
        let service = CatService::with_parts(&path(name), CatParts::custom(factory, rigctld, models(), timing()));
        Rig4Test { service, fake, opened, seen_baud }
    }

    fn ft2000() -> RigConfig {
        RigConfig { model: 1029, rig_name: "Yaesu FT-2000".into(), port: "COM3".into(), baud: 38400, data_bits: 8, stop_bits: 2, handshake: Handshake::Hardware, ..RigConfig::default() }
    }

    fn wait_state(service: &CatService, state: LinkState) -> CatStatus {
        let until = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let s = service.status();
            if s.state == state || std::time::Instant::now() >= until {
                return s;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn it_starts_disconnected_and_never_connects_by_itself() {
        let t = service("idle", Some("rigctld.exe".into()));
        let s = t.service.status();
        assert_eq!((s.state, s.backend, s.rigctld_found), (LinkState::Disconnected, Backend::Hamlib, true));
        assert_eq!(t.opened.load(Ordering::SeqCst), 0);
        assert!(t.service.start_up(false).is_none(), "senza auto_connect all'avvio non si collega");
        assert_eq!(t.opened.load(Ordering::SeqCst), 0);
        assert!(t.service.frequency().is_err());
        assert!(!t.service.is_usable());
    }

    #[test]
    fn connect_needs_a_model_and_rigctld() {
        let t = service("needs", Some("rigctld.exe".into()));
        let e = t.service.connect().expect_err("senza modello");
        assert_eq!(e.code, "bad_config");
        let t = service("missing", None);
        t.service.apply_config(ft2000()).expect("salva");
        let e = t.service.connect().expect_err("manca rigctld");
        assert_eq!(e.code, "rigctld_missing");
        assert!(e.message.contains("AURORA_RIGCTLD"));
        assert!(!t.service.status().rigctld_found);
        assert!(t.service.models().is_ok(), "con le parti finte l'elenco c'e'");
    }

    #[test]
    fn it_connects_reads_commands_and_disconnects_with_the_ptt_off() {
        let t = service("flow", Some("rigctld.exe".into()));
        t.service.apply_config(ft2000()).expect("salva");
        assert_eq!(t.service.status().state, LinkState::Disconnected, "salvare non collega");
        let s = t.service.connect().expect("collega");
        assert!(matches!(s.state, LinkState::Connecting | LinkState::Connected));
        let s = wait_state(&t.service, LinkState::Connected);
        assert_eq!(s.rig.as_ref().and_then(|r| r.frequency_hz), Some(14_074_000));
        assert!(t.service.is_usable());
        assert_eq!(t.service.frequency().expect("frequenza"), 14_074_000);
        t.service.set_frequency(7_074_000).expect("QSY");
        assert_eq!(t.fake.frequency(), 7_074_000);
        // le funzioni del motore JTDX non esistono con Hamlib
        assert!(t.service.set_rx_frequency(1500).is_err() && t.service.controls().is_err());
        std::thread::sleep(Duration::from_millis(150));
        t.service.hamlib().expect("radio").set_ptt(true).expect("PTT");
        assert!(t.fake.ptt());
        let s = t.service.disconnect();
        assert_eq!(s.state, LinkState::Disconnected);
        assert!(!t.fake.ptt(), "scollegando il PTT si spegne");
        assert!(t.service.frequency().is_err());
    }

    #[test]
    fn transverter_converts_at_the_cat_boundary_and_off_is_identity() {
        use crate::transverter::{TransverterBand, TransverterConfig};
        let t = service("xvtr", Some("rigctld.exe".into()));
        let lo = TransverterConfig { enabled: true, bands: vec![TransverterBand { band: "3cm".into(), if_band: "2m".into(), lo_hz: 10_224_000_000, inverted: false }], ..Default::default() };
        t.service.apply_config(RigConfig { transverter: lo.clone(), ..ft2000() }).expect("salva");
        t.service.connect().expect("collega");
        wait_state(&t.service, LinkState::Connected);
        // collegata su 14,074 MHz: nessun transverter in uso, si legge e basta
        assert_eq!(t.service.frequency().expect("frequenza"), 14_074_000);
        assert_eq!(t.service.transverter_active(), None);
        // l'operatore sceglie 10 368,100 MHz: alla radio va la IF 144,100 MHz, Aurora legge la frequenza operativa
        t.service.set_frequency(10_368_100_000).expect("QSY 3 cm");
        assert_eq!(t.fake.frequency(), 144_100_000);
        assert_eq!(t.service.transverter_active().as_deref(), Some("3cm"));
        assert_eq!(t.service.frequency().expect("frequenza"), 10_368_100_000);
        assert_eq!(t.service.radio_frequency().expect("IF"), 144_100_000);
        // frequenza non convertibile: errore chiaro, la radio non si muove
        assert!(t.service.set_frequency(10_100_000_000).is_err());
        assert_eq!(t.fake.frequency(), 144_100_000);
        // spento: la stessa scelta passa com'e' (prova di non regressione)
        t.service.apply_config(RigConfig { transverter: TransverterConfig { enabled: false, ..lo }, ..ft2000() }).expect("salva");
        wait_state(&t.service, LinkState::Connected);
        assert_eq!(t.service.frequency().expect("frequenza"), 144_100_000);
        t.service.set_frequency(7_074_000).expect("QSY");
        assert_eq!(t.fake.frequency(), 7_074_000);
        assert_eq!(t.service.frequency().expect("frequenza"), 7_074_000);
        t.service.disconnect();
    }

    #[test]
    fn transverter_chosen_by_hand_converts_what_the_radio_reads() {
        use crate::transverter::{TransverterBand, TransverterConfig};
        let t = service("xvtr-use", Some("rigctld.exe".into()));
        let lo = TransverterConfig {
            enabled: true,
            bands: vec![TransverterBand { band: "3cm".into(), if_band: "2m".into(), lo_hz: 10_224_000_000, inverted: false }],
            use_band: "3cm".into(),
        };
        t.service.apply_config(RigConfig { transverter: lo, ..ft2000() }).expect("salva");
        t.service.connect().expect("collega");
        wait_state(&t.service, LinkState::Connected);
        // la radio e' sulla IF 144,174 MHz, scritta senza passare da una frequenza della banda 3 cm: con il transverter scelto a mano si legge convertita
        t.service.set_frequency(144_174_000).expect("QSY 2 m");
        assert_eq!(t.fake.frequency(), 144_174_000);
        assert_eq!(t.service.transverter_active().as_deref(), Some("3cm"));
        assert_eq!(t.service.frequency().expect("frequenza"), 10_368_174_000);
        t.service.disconnect();
    }

    #[test]
    fn transverter_original_frequency_is_remembered_as_if() {
        use crate::transverter::{TransverterBand, TransverterConfig};
        let t = service("xvtr-orig", Some("rigctld.exe".into()));
        let lo = TransverterConfig { enabled: true, bands: vec![TransverterBand { band: "3cm".into(), if_band: "2m".into(), lo_hz: 10_224_000_000, inverted: false }], ..Default::default() };
        t.service.apply_config(RigConfig { transverter: lo, restore_on_exit: true, ..ft2000() }).expect("salva");
        t.service.connect().expect("collega");
        wait_state(&t.service, LinkState::Connected);
        t.service.set_frequency(10_368_100_000).expect("QSY 3 cm");
        // trovata su 10 368,100 MHz (operativa): alla chiusura si riscrive la IF, non 10 GHz alla radio
        t.service.remember_original(10_368_100_000, None);
        t.service.set_frequency(10_368_200_000).expect("QSY");
        assert_eq!(t.fake.frequency(), 144_200_000);
        std::thread::sleep(Duration::from_millis(150));
        t.service.shutdown();
        assert_eq!(t.fake.frequency(), 144_100_000);
    }

    #[test]
    fn changing_the_config_reconnects_only_if_it_was_active() {
        let t = service("apply", Some("rigctld.exe".into()));
        t.service.apply_config(ft2000()).expect("salva");
        assert_eq!(t.opened.load(Ordering::SeqCst), 0, "radio non collegata: salvare non la collega");
        t.service.connect().expect("collega");
        wait_state(&t.service, LinkState::Connected);
        t.service.apply_config(RigConfig { baud: 19200, ..ft2000() }).expect("applica");
        wait_state(&t.service, LinkState::Connected);
        assert_eq!(t.opened.load(Ordering::SeqCst), 2);
        assert_eq!(*t.seen_baud.lock().expect("baud"), vec![38400, 19200]);
        let e = t.service.apply_config(RigConfig { baud: 5, ..ft2000() }).expect_err("baud non valido");
        assert_eq!(e.code, "bad_baud");
        assert_eq!(t.service.config().baud, 19200, "un valore non valido non si salva");
    }

    #[test]
    fn loading_a_profile_disconnects_and_does_not_connect() {
        let t = service("profile", Some("rigctld.exe".into()));
        t.service.apply_config(ft2000()).expect("salva");
        t.service.save_profile("FT-2000 casa").expect("profilo");
        t.service.connect().expect("collega");
        wait_state(&t.service, LinkState::Connected);
        let snap = t.service.load_profile("FT-2000 casa").expect("carica");
        assert_eq!(snap.status.state, LinkState::Disconnected);
        assert_eq!(snap.active_profile.as_deref(), Some("FT-2000 casa"));
        assert_eq!(t.opened.load(Ordering::SeqCst), 1, "il profilo caricato non ricollega");
        assert!(!t.fake.ptt());
        let snap = t.service.new_profile(None).expect("nuovo");
        assert_eq!(snap.profiles.len(), 2);
        assert_eq!(snap.config.model, 0);
        let snap = t.service.delete_profile("FT-2000 casa").expect("elimina");
        assert_eq!(snap.profiles.len(), 1);
        assert_eq!(t.service.load_profile("non c'e'").expect_err("manca").code, "no_such_profile");
    }

    #[test]
    fn a_failing_radio_leaves_a_readable_error_and_connect_tries_again() {
        let t = service("error", Some("rigctld.exe".into()));
        t.service.apply_config(ft2000()).expect("salva");
        t.fake.fail_with(-5);
        t.service.connect().expect("parte");
        let s = wait_state(&t.service, LinkState::Error);
        assert!(s.message.contains("non risponde"), "{}", s.message);
        t.fake.fail_with(0);
        t.service.connect().expect("riprova");
        assert_eq!(wait_state(&t.service, LinkState::Connected).state, LinkState::Connected);
    }

    fn wait_split(service: &CatService, on: bool) -> bool {
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < until {
            if service.status().rig.and_then(|r| r.split) == Some(on) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn the_split_button_turns_the_split_on_and_off_without_touching_the_rx() {
        let t = service("split-on", Some("rigctld.exe".into()));
        t.service.apply_config(RigConfig { split: crate::cat_config::SplitMode::Rig, ..ft2000() }).expect("salva");
        t.service.connect().expect("collega");
        wait_state(&t.service, LinkState::Connected);
        t.fake.clear_commands();
        t.service.split_on(1500).expect("split acceso");
        assert!(t.fake.split(), "la radio e' in split");
        assert_eq!(t.fake.frequency(), 14_074_000, "la ricezione non cambia");
        let cmds = t.fake.commands();
        assert!(cmds.iter().any(|c| c.starts_with("I ")), "VFO di trasmissione spostato: {cmds:?}");
        assert!(!cmds.iter().any(|c| c.starts_with("F ") || c.starts_with("M ")), "ne' frequenza ne' modo di ricezione: {cmds:?}");
        assert_eq!(cmds.iter().filter(|c| c.starts_with("S 1")).last().map(String::as_str), Some("S 1 VFOB"));
        assert!(wait_split(&t.service, true), "lo stato dice split acceso");
        t.service.force_split_off().expect("split spento");
        assert!(!t.fake.split(), "simplex");
        assert!(wait_split(&t.service, false), "lo stato dice simplex");
    }

    #[test]
    fn the_split_button_refuses_without_split_rig_with_the_dx_split_or_without_a_radio() {
        let t = service("split-no", Some("rigctld.exe".into()));
        let e = t.service.split_on(1500).expect_err("split «Nessuno»");
        assert!(e.0.contains("non supportata"), "{}", e.0);
        t.service.apply_config(RigConfig { split: crate::cat_config::SplitMode::Emulate, ..ft2000() }).expect("salva");
        let e = t.service.split_on(1500).expect_err("simulato");
        assert!(e.0.contains("Simulato"), "{}", e.0);
        t.service.apply_config(RigConfig { split: crate::cat_config::SplitMode::Rig, ..ft2000() }).expect("salva");
        assert!(t.service.split_on(1500).is_err(), "radio non collegata");
        t.service.connect().expect("collega");
        wait_state(&t.service, LinkState::Connected);
        t.service.set_dx_split(14_025_000, 14_030_000).expect("split DX");
        let e = t.service.split_on(1500).expect_err("sopra lo Split DX");
        assert!(e.0.contains("Split DX"), "{}", e.0);
        assert_eq!(t.service.dx_split().map(|d| d.tx_hz), Some(14_030_000), "lo Split DX resta com'era");
    }

    #[test]
    fn a_radio_that_refuses_the_split_gives_an_error_not_a_panic() {
        let t = service("split-fail", Some("rigctld.exe".into()));
        t.service.apply_config(RigConfig { split: crate::cat_config::SplitMode::Rig, ..ft2000() }).expect("salva");
        t.service.connect().expect("collega");
        wait_state(&t.service, LinkState::Connected);
        t.fake.fail_split_with(-11);
        assert!(t.service.split_on(1500).is_err(), "la radio rifiuta lo split");
        assert!(!t.fake.split());
    }

    /// Come il PTT del CAT di Aurora (`CatPtt` in `aurora/src/lib.rs`): split per la trasmissione, poi il PTT solo se lo split e' a posto.
    fn key_like_aurora(service: &CatService, audio_hz: u32) -> Result<(), RigError> {
        service.prepare_tx_split(audio_hz)?;
        // il PTT resta bloccato per un attimo dopo il collegamento: qui interessa solo lo split
        let until = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            match service.hamlib()?.set_ptt(true) {
                Err(e) if e.0.contains("bloccato") && std::time::Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
                other => return other,
            }
        }
    }

    /// «Split: Radio» e la radio che rifiuta lo split: il PTT non parte e l'errore lo dice; con lo split riuscito parte.
    #[test]
    fn with_split_rig_a_refused_split_keeps_the_ptt_off() {
        let t = service("split-ptt", Some("rigctld.exe".into()));
        t.service.apply_config(RigConfig { split: crate::cat_config::SplitMode::Rig, ..ft2000() }).expect("salva");
        t.service.connect().expect("collega");
        wait_state(&t.service, LinkState::Connected);
        assert!(wait_dial(&t.service), "frequenza di ricezione letta");
        t.fake.fail_split_with(-9);
        let e = key_like_aurora(&t.service, 1500).expect_err("split rifiutato");
        assert!(e.0.starts_with(SPLIT_NOT_APPLIED), "{}", e.0);
        assert!(!t.fake.ptt(), "nessun PTT sulla frequenza sbagliata");
        assert!(!t.fake.commands().iter().any(|c| c == "T 1"), "il PTT non e' stato chiesto");
        // il periodo dopo si riprova: radio a posto, il PTT parte
        t.fake.fail_split_with(0);
        key_like_aurora(&t.service, 1500).expect("split riuscito");
        assert!(t.fake.split() && t.fake.ptt());
        t.service.hamlib().and_then(|r| r.set_ptt(false)).expect("PTT spento");
    }

    /// Senza split sulla radio («Nessuno», «Simulato») nulla cambia: anche con la radio che rifiuta lo split il PTT parte.
    #[test]
    fn without_split_rig_the_ptt_is_keyed_as_before() {
        for mode in [crate::cat_config::SplitMode::None, crate::cat_config::SplitMode::Emulate] {
            let t = service("split-none", Some("rigctld.exe".into()));
            t.service.apply_config(RigConfig { split: mode, ..ft2000() }).expect("salva");
            t.service.connect().expect("collega");
            wait_state(&t.service, LinkState::Connected);
            t.fake.fail_split_with(-9);
            key_like_aurora(&t.service, 1500).expect("PTT come prima");
            assert!(t.fake.ptt() && !t.fake.split(), "{mode:?}");
            t.service.hamlib().and_then(|r| r.set_ptt(false)).expect("PTT spento");
        }
    }

    fn wait_dial(service: &CatService) -> bool {
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < until {
            if service.status().rig.and_then(|r| r.frequency_hz).is_some_and(|f| f > 0) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    /// Un collegamento finto che va in panic le prime `panics` volte (`u32::MAX`: sempre), poi parla con il finto rigctld.
    fn panicking_service(name: &str, panics: u32) -> (Arc<CatService>, Arc<AtomicU32>, Arc<FakeRigctld>) {
        let fake = Arc::new(FakeRigctld::start(14_074_000));
        let opened = Arc::new(AtomicU32::new(0));
        let (f, o) = (Arc::clone(&fake), Arc::clone(&opened));
        let factory: LinkFactory = Arc::new(move |_: &RigConfig| {
            if o.fetch_add(1, Ordering::SeqCst) < panics {
                panic!("collegamento finto rotto");
            }
            f.client(Duration::from_millis(500)).map(Link::from_client)
        });
        let parts = CatParts::custom(factory, Some("rigctld.exe".into()), models(), timing()).with_restart_pause(Duration::from_millis(30));
        let service = CatService::with_parts(&path(name), parts);
        service.apply_config(ft2000()).expect("salva");
        (service, opened, fake)
    }

    #[test]
    fn a_cat_thread_that_panics_is_restarted_and_the_page_says_reconnecting() {
        let (service, opened, _fake) = panicking_service("panic-restart", 2);
        service.connect().expect("parte");
        let s = wait_state(&service, LinkState::Reconnecting);
        assert_eq!(s.state, LinkState::Reconnecting, "fra un panic e il tentativo dopo la pagina dice «riconnessione»");
        assert!(s.message.contains("errore interno"), "{}", s.message);
        let s = wait_state(&service, LinkState::Connected);
        assert_eq!(s.state, LinkState::Connected, "{}", s.message);
        assert_eq!(opened.load(Ordering::SeqCst), 3, "due panic, poi il terzo collegamento riesce");
        assert_eq!(service.frequency().expect("frequenza"), 14_074_000);
    }

    #[test]
    fn a_cat_thread_that_keeps_panicking_stops_after_the_close_attempts() {
        let (service, opened, _fake) = panicking_service("panic-limit", u32::MAX);
        service.connect().expect("parte");
        let until = std::time::Instant::now() + Duration::from_secs(10);
        let mut s = service.status();
        while s.state != LinkState::Error && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
            s = service.status();
        }
        assert_eq!(s.state, LinkState::Error);
        assert!(s.message.contains("ricollegare a mano"), "{}", s.message);
        let tries = opened.load(Ordering::SeqCst);
        assert_eq!(tries, crate::watchdog::MAX_RESTARTS as u32 + 1, "il primo collegamento e i tentativi ravvicinati, poi basta");
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(opened.load(Ordering::SeqCst), tries, "dopo il limite non riprova da solo");
        // ricollegando a mano si riparte da capo
        service.connect().expect("a mano");
        assert_eq!(wait_state(&service, LinkState::Reconnecting).state, LinkState::Reconnecting);
        service.disconnect();
        assert_eq!(service.status().state, LinkState::Disconnected, "scollegando non resta in attesa di ricollegare");
    }

    #[test]
    fn auto_connect_and_the_forced_start_connect_at_startup() {
        let t = service("auto", Some("rigctld.exe".into()));
        t.service.apply_config(RigConfig { auto_connect: true, ..ft2000() }).expect("salva");
        assert!(t.service.start_up(false).is_some());
        assert_eq!(wait_state(&t.service, LinkState::Connected).state, LinkState::Connected);
        let t = service("forced", Some("rigctld.exe".into()));
        t.service.apply_config(ft2000()).expect("salva");
        assert!(t.service.start_up(true).is_some());
        assert_eq!(wait_state(&t.service, LinkState::Connected).state, LinkState::Connected);
    }

    #[test]
    fn the_first_user_connection_turns_auto_connect_on_once() {
        let t = service("offer", Some("rigctld.exe".into()));
        t.service.apply_config(ft2000()).expect("salva");
        assert!(!t.service.config().auto_connect);
        t.service.connect().expect("collega");
        assert_eq!(wait_state(&t.service, LinkState::Connected).state, LinkState::Connected);
        let c = t.service.config();
        assert!(c.auto_connect && c.auto_connect_offered, "il primo collegamento la accende e segna l'indicatore");
        // l'utente la spegne (anche con una schermata che porta l'indicatore vecchio): resta spenta
        t.service.apply_config(RigConfig { auto_connect: false, auto_connect_offered: false, ..t.service.config() }).expect("salva");
        assert!(!t.service.config().auto_connect && t.service.config().auto_connect_offered);
        t.service.disconnect();
        t.service.connect().expect("ricollega");
        assert_eq!(wait_state(&t.service, LinkState::Connected).state, LinkState::Connected);
        assert!(!t.service.config().auto_connect, "dopo che l'utente l'ha spenta non si riaccende");
    }

    #[test]
    fn the_forced_startup_does_not_turn_auto_connect_on() {
        let t = service("offer-start", Some("rigctld.exe".into()));
        t.service.apply_config(ft2000()).expect("salva");
        assert!(t.service.start_up(true).is_some());
        assert_eq!(wait_state(&t.service, LinkState::Connected).state, LinkState::Connected);
        assert!(!t.service.config().auto_connect, "l'avvio forzato non e' una scelta dell'utente");
    }

    #[test]
    fn the_service_snapshot_carries_state_config_and_profiles() {
        let t = service("snap", Some("rigctld.exe".into()));
        t.service.apply_config(ft2000()).expect("salva");
        t.service.save_profile("uno").expect("profilo");
        let snap = t.service.snapshot();
        assert_eq!((snap.config.model, snap.profiles.len()), (1029, 1));
        let json = serde_json::to_value(&snap).expect("json");
        assert_eq!(json["status"]["state"], "disconnected");
        assert_eq!(json["config"]["backend"], "hamlib");
        assert_eq!(json["config"]["handshake"], "hardware");
    }
}
