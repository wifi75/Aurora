//! Un dispositivo SoapySDR come sorgente IQ di Aurora: lo stesso tratto della chiavetta RTL ([`sdr_rtl::IqSource`]), cosi' il thread di
//! ricezione, la catena, lo stato e la diagnostica restano quelli.
//!
//! Scelte prudenti:
//! - campioni in CF32 (la libreria converte dal formato del dispositivo), letti direttamente nel buffer di `Complex32`;
//! - la frequenza di campionamento deve essere quella chiesta (multipla di 48 kHz, la vuole la catena): se il dispositivo non la accetta si
//!   dice quali ha, senza ricampionare;
//! - il guadagno manuale si tiene dentro i limiti letti dal dispositivo; il bias-T si scrive solo se acceso (impostazione `biastee`);
//! - il campionamento diretto solo con il modulo `rtlsdr` (impostazione `direct_samp`), sotto i 28,8 MHz.

use std::ffi::{c_int, c_longlong, c_void};
use std::ptr;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use sdr_rtl::rtl::HF_LIMIT_HZ;
use sdr_rtl::{Complex32, DeviceEntry, DirectMode, Gain, IqSource, SdrError, SourceFactory, SourceInfo, Tuning};

use crate::ffi::{self, Api, Dev, Range, RX, SetupStream, Strm, cstring};

/// Un dispositivo trovato dalla libreria.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SoapyDevice {
    /// Gli argomenti con cui riaprirlo (per esempio `driver=airspy,serial=...`).
    pub args: String,
    /// Il nome leggibile (`label` della libreria, o il driver).
    pub label: String,
    pub driver: String,
    pub serial: Option<String>,
}

/// Cosa si e' letto dal dispositivo aperto (per la pagina e la diagnostica).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoapyCaps {
    pub driver: String,
    pub label: String,
    pub antennas: Vec<String>,
    pub antenna: Option<String>,
    /// Limiti del guadagno complessivo (dB).
    pub gain_range: Option<(f64, f64)>,
    /// Il dispositivo ha il guadagno automatico.
    pub gain_auto: bool,
    /// Le frequenze di campionamento accettate (minimo, massimo).
    pub rates: Vec<(f64, f64)>,
}

static LAST_CAPS: Mutex<Option<SoapyCaps>> = Mutex::new(None);

/// Quanti dispositivi SoapySDR sono aperti nel processo (al massimo uno: vedi [`LiveSlot`]).
static LIVE: Mutex<u32> = Mutex::new(0);
static LIVE_FREE: Condvar = Condvar::new();
/// Quanto aspetta un'apertura che il dispositivo di prima si chiuda.
pub const OPEN_WAIT: Duration = Duration::from_secs(8);

/// Il posto dell'unico dispositivo SoapySDR aperto (#199). Quando il thread di ricezione non si ferma in tempo lo si lascia andare e ne
/// parte un altro: senza questo posto il nuovo apriva la stessa chiavetta (o la stessa scheda audio) mentre il vecchio la usava ancora
/// dentro il modulo, e SoapySDR non protegge un dispositivo usato da due thread: accesso a memoria liberata, Aurora si chiudeva. Ora il
/// nuovo aspetta che il vecchio abbia chiuso flusso e dispositivo; se non succede entro [`OPEN_WAIT`] l'apertura e' un errore e il thread
/// di ricezione riprova piu' tardi. Il posto si libera nel `Drop` della sorgente, dopo `unmake`.
struct LiveSlot;

impl LiveSlot {
    fn take(wait: Duration) -> Result<LiveSlot, SdrError> {
        let deadline = Instant::now() + wait;
        let mut n = LIVE.lock().unwrap_or_else(|p| p.into_inner());
        while *n > 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                tracing::warn!("SoapySDR: il dispositivo di prima non si e' ancora chiuso, apertura rimandata");
                return Err(SdrError::Other("SoapySDR: il ricevitore di prima non si e' ancora chiuso, si riprova".into()));
            }
            n = LIVE_FREE.wait_timeout(n, left).map(|(g, _)| g).unwrap_or_else(|p| p.into_inner().0);
        }
        *n += 1;
        Ok(LiveSlot)
    }
}

impl Drop for LiveSlot {
    fn drop(&mut self) {
        let mut n = LIVE.lock().unwrap_or_else(|p| p.into_inner());
        *n = n.saturating_sub(1);
        LIVE_FREE.notify_all();
    }
}

/// Vero se un dispositivo SoapySDR e' aperto (per le prove e per non enumerare mentre si riceve).
pub fn device_open() -> bool {
    *LIVE.lock().unwrap_or_else(|p| p.into_inner()) > 0
}

/// Le capacita' dell'ultimo dispositivo aperto.
pub fn last_caps() -> Option<SoapyCaps> {
    LAST_CAPS.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

fn kw<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty())
}

/// Un dispositivo dalle sue chiavi: per riaprirlo bastano driver e numero di serie; senza serie tutte le chiavi tranne il nome.
pub fn device_of(pairs: &[(String, String)]) -> SoapyDevice {
    let driver = kw(pairs, "driver").unwrap_or("?").to_string();
    let serial = kw(pairs, "serial").map(str::to_string);
    let args = match &serial {
        Some(s) => format!("driver={driver},serial={s}"),
        None => pairs.iter().filter(|(k, _)| k != "label").map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(","),
    };
    let label = kw(pairs, "label").or_else(|| kw(pairs, "product")).map_or_else(|| driver.clone(), str::to_string);
    SoapyDevice { args, label, driver, serial }
}

/// Il modulo `audio` di PothosSDR (SoapyAudio) mostra le schede audio come dispositivi: non sono ricevitori SDR.
pub fn is_sound_card(driver: &str) -> bool {
    driver.eq_ignore_ascii_case("audio")
}

/// L'errore quando «il primo trovato» sarebbe solo una scheda audio.
pub const NO_SDR_ONLY_AUDIO: &str = "SoapySDR non vede nessun ricevitore SDR (solo schede audio del modulo audio): controllare che la chiavetta non sia \
     aperta da un altro programma e che il modulo del dispositivo sia installato, poi «Aggiorna elenco»";

/// I dispositivi visti dalla libreria.
pub fn enumerate(api: &Api) -> Result<Vec<SoapyDevice>, SdrError> {
    Ok(api.enumerate().map_err(SdrError::Other)?.iter().map(|p| device_of(p)).collect())
}

/// Come [`enumerate`], nella forma dell'elenco delle chiavette.
pub fn entries(devs: &[SoapyDevice]) -> Vec<DeviceEntry> {
    devs.iter().enumerate().map(|(index, d)| DeviceEntry { index, name: d.label.clone(), serial: d.serial.clone() }).collect()
}

/// Con la libreria vera: caricata se serve.
pub fn list_devices() -> Result<Vec<DeviceEntry>, SdrError> {
    let api = ffi::library().map_err(SdrError::Unsupported)?;
    if device_open() {
        tracing::info!("SoapySDR: elenco dei dispositivi letto con il ricevitore aperto");
    }
    Ok(entries(&enumerate(api)?))
}

/// Il valore di `direct_samp` del modulo rtlsdr: 0 sintonizzatore, 1 ramo I, 2 ramo Q.
pub fn direct_value(center_hz: u64, wanted: DirectMode, v4: bool) -> &'static str {
    if center_hz >= HF_LIMIT_HZ {
        return "0";
    }
    match wanted {
        DirectMode::Off => "0",
        DirectMode::I => "1",
        DirectMode::Q => "2",
        DirectMode::Auto if v4 => "0",
        DirectMode::Auto => "2",
    }
}

pub struct SoapySource {
    api: &'static Api,
    dev: Dev,
    stream: Strm,
    active: bool,
    rate: u32,
    caps: SoapyCaps,
    direct: DirectMode,
    /// L'ultimo `direct_samp` scritto (solo rtlsdr).
    direct_now: Option<&'static str>,
    overflows: u64,
    /// Ultimo campo: si libera dopo flusso e dispositivo (vedi `Drop`).
    slot: Option<LiveSlot>,
}

// SAFETY: i puntatori della libreria si usano da un thread alla volta (il thread di ricezione, che possiede la sorgente); SoapySDR permette di
// usare un dispositivo da un thread diverso da quello che l'ha aperto.
unsafe impl Send for SoapySource {}

fn check(api: &Api, rc: c_int, what: &str) -> Result<(), SdrError> {
    if rc == 0 { Ok(()) } else { Err(SdrError::Other(format!("{what}: {} ({rc})", api.last_error()))) }
}

impl SoapySource {
    /// Apre il dispositivo (`args` vuoto = il primo trovato) e lo imposta. Si chiama dal thread di ricezione: puo' bloccarsi.
    pub fn open(api: &'static Api, args: Option<&str>, antenna: Option<&str>, tuning: &Tuning) -> Result<SoapySource, SdrError> {
        Self::open_waiting(api, args, antenna, tuning, OPEN_WAIT)
    }

    /// Come [`SoapySource::open`], aspettando al massimo `wait` che il dispositivo di prima si chiuda.
    pub fn open_waiting(api: &'static Api, args: Option<&str>, antenna: Option<&str>, tuning: &Tuning, wait: Duration) -> Result<SoapySource, SdrError> {
        let slot = LiveSlot::take(wait)?;
        let want = args.unwrap_or("").trim();
        // l'elenco si legge prima di aprire: un modulo puo' non mostrare un dispositivo gia' in uso
        let found = enumerate(api).ok().and_then(|l| {
            if want.is_empty() {
                // «il primo trovato» non e' mai una scheda audio del modulo `audio` di PothosSDR: un ricevitore vero, se c'e'
                l.into_iter().find(|d| !is_sound_card(&d.driver))
            } else {
                l.into_iter().find(|d| d.args == want || d.serial.as_deref().is_some_and(|s| want.contains(s)))
            }
        });
        let open_args = match (&found, want.is_empty()) {
            (Some(d), true) => d.args.clone(),
            _ => want.to_string(),
        };
        let cargs = cstring(&open_args).map_err(SdrError::InvalidConfig)?;
        tracing::info!("SoapySDR: apertura del dispositivo (driver {})", driver_in(&open_args));
        // SAFETY: testo valido; il dispositivo si libera con unmake (Drop)
        let dev = unsafe { (api.make_str)(cargs.as_ptr()) };
        if dev.is_null() {
            let e = api.last_error();
            tracing::info!("SoapySDR: dispositivo non aperto: {e}");
            return Err(if e.to_ascii_lowercase().contains("no match") { SdrError::NotFound } else { SdrError::Other(e) });
        }
        let mut src = SoapySource { api, dev, stream: ptr::null_mut(), active: false, rate: tuning.sample_rate, caps: SoapyCaps::default(), direct: tuning.direct, direct_now: None, overflows: 0, slot: Some(slot) };
        // il driver dal dispositivo aperto se la libreria lo dice (le chiavi dei moduli possono essere maiuscole: «RTLSDR»)
        src.caps.driver = api
            .driver_key(dev)
            .map(|k| k.to_ascii_lowercase())
            .or_else(|| found.as_ref().map(|d| d.driver.clone()))
            .unwrap_or_else(|| driver_in(args.unwrap_or("")));
        if want.is_empty() && is_sound_card(&src.caps.driver) {
            // la libreria ha dato solo una scheda audio (i 2,4 MHz di campionamento non li regge): si richiude (Drop) e si dice perche'
            return Err(SdrError::Unsupported(NO_SDR_ONLY_AUDIO.into()));
        }
        src.caps.label = found.map_or_else(|| src.caps.driver.clone(), |d| d.label);
        src.read_caps();
        src.set_rate(tuning.sample_rate)?;
        if let Some(a) = antenna.filter(|a| !a.is_empty()) {
            if !src.caps.antennas.iter().any(|x| x == a) {
                return Err(SdrError::InvalidConfig(format!("antenna {a:?} non presente (il dispositivo ha: {})", src.caps.antennas.join(", "))));
            }
            let ca = cstring(a).map_err(SdrError::InvalidConfig)?;
            // SAFETY: dispositivo aperto, testo valido
            check(api, unsafe { (api.set_antenna)(dev, RX, 0, ca.as_ptr()) }, "antenna")?;
            src.caps.antenna = Some(a.to_string());
        }
        *LAST_CAPS.lock().unwrap_or_else(|p| p.into_inner()) = Some(src.caps.clone());
        if let Err(e) = src.set_gain(tuning.gain) {
            tracing::info!("SoapySDR: guadagno non impostato: {e}");
        }
        if tuning.ppm != 0
            && let Err(e) = src.set_ppm(tuning.ppm)
        {
            tracing::info!("SoapySDR: correzione ppm non impostata: {e}");
        }
        if tuning.bias_tee {
            src.set_bias_tee(true)?;
        }
        src.set_center(tuning.center_hz)?;
        src.start_stream()?;
        tracing::info!("SoapySDR: {} ({}) aperto, flusso CF32 attivo a {} campioni/s", src.caps.label, src.caps.driver, src.rate);
        Ok(src)
    }

    fn read_caps(&mut self) {
        let (api, dev) = (self.api, self.dev);
        let mut n = 0usize;
        // SAFETY: dispositivo aperto; la lista si libera con SoapySDRStrings_clear
        let list = unsafe { (api.list_antennas)(dev, RX, 0, &mut n) };
        self.caps.antennas = api.take_strings(list, n);
        // SAFETY: dispositivo aperto
        let g: Range = unsafe { (api.get_gain_range)(dev, RX, 0) };
        self.caps.gain_range = (g.maximum > g.minimum && g.minimum.is_finite() && g.maximum.is_finite()).then_some((g.minimum, g.maximum));
        // SAFETY: dispositivo aperto
        self.caps.gain_auto = unsafe { (api.has_gain_mode)(dev, RX, 0) };
        if let Some(f) = api.get_sample_rate_range {
            let mut n = 0usize;
            // SAFETY: dispositivo aperto; la memoria si libera con SoapySDR_free
            let p = unsafe { f(dev, RX, 0, &mut n) };
            if !p.is_null() {
                // SAFETY: `p` ha `n` elementi
                self.caps.rates = (0..n).map(|i| unsafe { *p.add(i) }).map(|r| (r.minimum, r.maximum)).collect();
                api.free_mem(p.cast());
            }
        }
    }

    fn set_rate(&mut self, rate: u32) -> Result<(), SdrError> {
        let (api, dev) = (self.api, self.dev);
        // SAFETY: dispositivo aperto
        let rc = unsafe { (api.set_sample_rate)(dev, RX, 0, f64::from(rate)) };
        // SAFETY: dispositivo aperto
        let got = unsafe { (api.get_sample_rate)(dev, RX, 0) };
        if rc != 0 || (got - f64::from(rate)).abs() > 1.0 {
            let list = self.caps.rates.iter().map(|&(a, b)| if (a - b).abs() < 1.0 { format!("{:.3}", a / 1e6) } else { format!("{:.3}-{:.3}", a / 1e6, b / 1e6) }).collect::<Vec<_>>().join(", ");
            return Err(SdrError::Unsupported(format!(
                "il dispositivo non accetta {:.3} Msps (ha dato {:.3}); frequenze del dispositivo in Msps: {}. Aurora vuole un multiplo di 48 kHz",
                f64::from(rate) / 1e6,
                got / 1e6,
                if list.is_empty() { "?".into() } else { list }
            )));
        }
        Ok(())
    }

    fn start_stream(&mut self) -> Result<(), SdrError> {
        let (api, dev) = (self.api, self.dev);
        let fmt = cstring("CF32").map_err(SdrError::Other)?;
        let chans = [0usize];
        let stream = match api.setup_stream {
            // SAFETY: dispositivo aperto, un canale, nessun argomento
            SetupStream::V08(f) => unsafe { f(dev, RX, fmt.as_ptr(), chans.as_ptr(), 1, ptr::null()) },
            SetupStream::V07(f) => {
                let mut s: Strm = ptr::null_mut();
                // SAFETY: come sopra
                let rc = unsafe { f(dev, &mut s, RX, fmt.as_ptr(), chans.as_ptr(), 1, ptr::null()) };
                if rc != 0 { ptr::null_mut() } else { s }
            }
        };
        if stream.is_null() {
            return Err(SdrError::Other(format!("flusso CF32 non aperto: {}", api.last_error())));
        }
        self.stream = stream;
        tracing::info!("SoapySDR: flusso CF32 aperto, avvio");
        // SAFETY: flusso appena aperto
        check(api, unsafe { (api.activate_stream)(dev, stream, 0, 0, 0) }, "avvio del flusso")?;
        self.active = true;
        Ok(())
    }

    fn rtl(&self) -> bool {
        self.caps.driver == "rtlsdr"
    }

    fn v4(&self) -> bool {
        self.caps.label.to_ascii_lowercase().contains("v4")
    }

    fn write_setting(&self, key: &str, value: &str) -> Result<(), SdrError> {
        let f = self.api.write_setting.ok_or_else(|| SdrError::Unsupported("impostazioni del dispositivo (SoapySDR vecchia)".into()))?;
        let (k, v) = (cstring(key).map_err(SdrError::Other)?, cstring(value).map_err(SdrError::Other)?);
        // SAFETY: dispositivo aperto, testi validi
        check(self.api, unsafe { f(self.dev, k.as_ptr(), v.as_ptr()) }, key)
    }
}

fn driver_in(args: &str) -> String {
    args.split(',').find_map(|p| p.trim().strip_prefix("driver=")).unwrap_or("?").to_string()
}

impl IqSource for SoapySource {
    fn info(&self) -> SourceInfo {
        SourceInfo {
            name: format!("{} (SoapySDR {})", self.caps.label, self.caps.driver),
            direct_sampling: self.rtl() && self.direct_now.is_some_and(|d| d != "0"),
            hf_upconverter: false,
        }
    }

    fn sample_rate(&self) -> u32 {
        self.rate
    }

    fn read(&mut self, out: &mut [Complex32], timeout: Duration) -> Result<usize, SdrError> {
        if self.stream.is_null() || out.is_empty() {
            return Err(SdrError::Disconnected);
        }
        let buffs = [out.as_mut_ptr().cast::<c_void>()];
        let (mut flags, mut time): (c_int, c_longlong) = (0, 0);
        let us = timeout.as_micros().min(1_000_000) as std::ffi::c_long;
        // SAFETY: `Complex32` e' `repr(C)` (due f32), come CF32; il buffer ha `out.len()` elementi
        let rc = unsafe { (self.api.read_stream)(self.dev, self.stream, buffs.as_ptr(), out.len(), &mut flags, &mut time, us) };
        match rc {
            n if n > 0 => Ok((n as usize).min(out.len())),
            0 | ffi::TIMEOUT => Ok(0),
            ffi::OVERFLOW => {
                self.overflows += 1;
                Ok(0)
            }
            code => Err(SdrError::Other(format!("lettura SoapySDR: {} ({code})", ffi::error_name(code)))),
        }
    }

    fn set_center(&mut self, hz: u64) -> Result<(), SdrError> {
        if self.rtl() {
            let want = direct_value(hz, self.direct, self.v4());
            if self.direct_now != Some(want) {
                match self.write_setting("direct_samp", want) {
                    Ok(()) => self.direct_now = Some(want),
                    Err(e) => tracing::info!("SoapySDR: direct_samp non impostato: {e}"),
                }
            }
        }
        // SAFETY: dispositivo aperto, nessun argomento
        check(self.api, unsafe { (self.api.set_frequency)(self.dev, RX, 0, hz as f64, ptr::null()) }, "frequenza")
    }

    fn set_gain(&mut self, gain: Gain) -> Result<(), SdrError> {
        let (api, dev) = (self.api, self.dev);
        match gain {
            Gain::Auto if self.caps.gain_auto => {
                // SAFETY: dispositivo aperto
                check(api, unsafe { (api.set_gain_mode)(dev, RX, 0, true) }, "guadagno automatico")
            }
            Gain::Auto => Err(SdrError::Unsupported("guadagno automatico assente su questo dispositivo".into())),
            Gain::Manual(db) => {
                if self.caps.gain_auto {
                    // SAFETY: dispositivo aperto
                    check(api, unsafe { (api.set_gain_mode)(dev, RX, 0, false) }, "guadagno manuale")?;
                }
                let db = if db.is_finite() { f64::from(db) } else { 0.0 };
                let db = self.caps.gain_range.map_or(db, |(lo, hi)| db.clamp(lo, hi));
                // SAFETY: dispositivo aperto
                check(api, unsafe { (api.set_gain)(dev, RX, 0, db) }, "guadagno")
            }
        }
    }

    fn set_ppm(&mut self, ppm: i32) -> Result<(), SdrError> {
        let f = self.api.set_frequency_correction.ok_or_else(|| SdrError::Unsupported("correzione ppm (SoapySDR vecchia)".into()))?;
        // SAFETY: dispositivo aperto
        check(self.api, unsafe { f(self.dev, RX, 0, f64::from(ppm.clamp(-1000, 1000))) }, "correzione ppm")
    }

    fn set_bias_tee(&mut self, on: bool) -> Result<(), SdrError> {
        self.write_setting("biastee", if on { "true" } else { "false" })
    }

    fn dropped(&self) -> u64 {
        self.overflows
    }

    fn close(self: Box<Self>) {
        // Drop chiude flusso e dispositivo; il bias-T si spegne prima se c'e'
        let _ = self.write_setting("biastee", "false");
    }
}

impl Drop for SoapySource {
    fn drop(&mut self) {
        let (api, dev) = (self.api, self.dev);
        tracing::info!("SoapySDR: chiusura (flusso {}, dispositivo {})", if self.stream.is_null() { "assente" } else { "aperto" }, if dev.is_null() { "assente" } else { "aperto" });
        if !self.stream.is_null() {
            // SAFETY: flusso aperto su questo dispositivo, chiuso una volta sola
            unsafe {
                if self.active {
                    (api.deactivate_stream)(dev, self.stream, 0, 0);
                }
                (api.close_stream)(dev, self.stream);
            }
            self.stream = ptr::null_mut();
        }
        if !dev.is_null() {
            // SAFETY: dispositivo aperto da make, liberato una volta sola
            unsafe { (api.unmake)(dev) };
            self.dev = ptr::null_mut();
        }
        tracing::info!("SoapySDR: dispositivo chiuso");
        // il posto si libera solo ora, a dispositivo chiuso: un'altra apertura puo' partire
        self.slot = None;
    }
}

/// Apre un dispositivo SoapySDR (dal thread di ricezione). `api` vuota = la libreria vera, caricata qui se serve.
pub struct SoapyFactory {
    pub api: Option<&'static Api>,
    pub args: Option<String>,
    pub antenna: Option<String>,
}

impl SourceFactory for SoapyFactory {
    fn open(&mut self, tuning: &Tuning) -> Result<Box<dyn IqSource>, SdrError> {
        let api = match self.api {
            Some(a) => a,
            None => ffi::library().map_err(SdrError::Unsupported)?,
        };
        SoapySource::open(api, self.args.as_deref(), self.antenna.as_deref(), tuning).map(|s| Box::new(s) as Box<dyn IqSource>)
    }
}

/// Lo stato della libreria per la pagina e la diagnostica, senza caricarla.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibraryState {
    pub loaded: bool,
    pub version: Option<String>,
    pub abi: Option<String>,
    pub error: Option<String>,
}

pub fn library_state() -> LibraryState {
    match ffi::loaded() {
        Some(api) => LibraryState { loaded: true, version: Some(api.version()), abi: Some(api.abi_version()), error: None },
        None => LibraryState { loaded: false, version: None, abi: None, error: ffi::load_error() },
    }
}
