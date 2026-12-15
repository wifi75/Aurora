//! Lo strato sulle funzioni C di SoapySDR, caricate a runtime.
//!
//! Le firme sono quelle delle intestazioni ufficiali (`SoapySDR/Device.h`, `Types.h`, `Errors.h`, `Version.h`). L'unica che cambia tra le
//! versioni e' `SoapySDRDevice_setupStream`: nell'ABI 0.7 scrive il flusso in un parametro e ritorna un codice, dalla 0.8 ritorna il flusso.
//! Si legge l'ABI con `SoapySDR_getABIVersion` e si sceglie la firma; un'ABI sconosciuta e' un errore chiaro, la funzione non si chiama.
//!
//! Le funzioni stanno in una struttura di puntatori ([`Api`]): in uso vengono dalla libreria, nelle prove da funzioni Rust ([`crate::fake`]),
//! cosi' tutto il resto si prova senza SoapySDR installata.

use std::ffi::{CStr, CString, c_char, c_int, c_long, c_longlong, c_void};
use std::sync::Mutex;

/// Direzione di ricezione (`SOAPY_SDR_RX`).
pub const RX: c_int = 1;
/// Codici di `readStream` (`Errors.h`).
pub const TIMEOUT: c_int = -1;
pub const STREAM_ERROR: c_int = -2;
pub const CORRUPTION: c_int = -3;
pub const OVERFLOW: c_int = -4;
pub const NOT_SUPPORTED: c_int = -5;
pub const TIME_ERROR: c_int = -6;
pub const UNDERFLOW: c_int = -7;

/// Il nome di un codice d'errore di `readStream`.
pub fn error_name(code: c_int) -> &'static str {
    match code {
        TIMEOUT => "TIMEOUT",
        STREAM_ERROR => "STREAM_ERROR",
        CORRUPTION => "CORRUPTION",
        OVERFLOW => "OVERFLOW",
        NOT_SUPPORTED => "NOT_SUPPORTED",
        TIME_ERROR => "TIME_ERROR",
        UNDERFLOW => "UNDERFLOW",
        _ => "?",
    }
}

#[repr(C)]
pub struct Kwargs {
    pub size: usize,
    pub keys: *mut *mut c_char,
    pub vals: *mut *mut c_char,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub minimum: f64,
    pub maximum: f64,
    pub step: f64,
}

/// Dispositivo e flusso: puntatori opachi della libreria.
pub type Dev = *mut c_void;
pub type Strm = *mut c_void;

pub type SetupStream08 = unsafe extern "C" fn(Dev, c_int, *const c_char, *const usize, usize, *const Kwargs) -> Strm;
pub type SetupStream07 = unsafe extern "C" fn(Dev, *mut Strm, c_int, *const c_char, *const usize, usize, *const Kwargs) -> c_int;

/// `setupStream` nella forma dell'ABI letta.
#[derive(Clone, Copy)]
pub enum SetupStream {
    V07(SetupStream07),
    V08(SetupStream08),
}

/// Le funzioni usate. Le facoltative (`Option`) mancano nelle versioni vecchie: senza, la voce e' «non supportata».
#[derive(Clone, Copy)]
pub struct Api {
    pub api_version: unsafe extern "C" fn() -> *const c_char,
    pub abi_version: unsafe extern "C" fn() -> *const c_char,
    pub lib_version: Option<unsafe extern "C" fn() -> *const c_char>,
    pub last_error: unsafe extern "C" fn() -> *const c_char,
    pub free: Option<unsafe extern "C" fn(*mut c_void)>,
    pub enumerate_str: unsafe extern "C" fn(*const c_char, *mut usize) -> *mut Kwargs,
    pub kwargs_list_clear: unsafe extern "C" fn(*mut Kwargs, usize),
    pub strings_clear: unsafe extern "C" fn(*mut *mut *mut c_char, usize),
    pub make_str: unsafe extern "C" fn(*const c_char) -> Dev,
    pub unmake: unsafe extern "C" fn(Dev) -> c_int,
    /// Il driver del dispositivo aperto (`SoapySDRDevice_getDriverKey`, testo da liberare con `SoapySDR_free`).
    pub get_driver_key: Option<unsafe extern "C" fn(Dev) -> *mut c_char>,
    pub set_sample_rate: unsafe extern "C" fn(Dev, c_int, usize, f64) -> c_int,
    pub get_sample_rate: unsafe extern "C" fn(Dev, c_int, usize) -> f64,
    pub get_sample_rate_range: Option<unsafe extern "C" fn(Dev, c_int, usize, *mut usize) -> *mut Range>,
    pub set_frequency: unsafe extern "C" fn(Dev, c_int, usize, f64, *const Kwargs) -> c_int,
    pub set_frequency_correction: Option<unsafe extern "C" fn(Dev, c_int, usize, f64) -> c_int>,
    pub has_gain_mode: unsafe extern "C" fn(Dev, c_int, usize) -> bool,
    pub set_gain_mode: unsafe extern "C" fn(Dev, c_int, usize, bool) -> c_int,
    pub set_gain: unsafe extern "C" fn(Dev, c_int, usize, f64) -> c_int,
    pub get_gain_range: unsafe extern "C" fn(Dev, c_int, usize) -> Range,
    pub list_antennas: unsafe extern "C" fn(Dev, c_int, usize, *mut usize) -> *mut *mut c_char,
    pub set_antenna: unsafe extern "C" fn(Dev, c_int, usize, *const c_char) -> c_int,
    pub write_setting: Option<unsafe extern "C" fn(Dev, *const c_char, *const c_char) -> c_int>,
    pub setup_stream: SetupStream,
    pub close_stream: unsafe extern "C" fn(Dev, Strm) -> c_int,
    pub activate_stream: unsafe extern "C" fn(Dev, Strm, c_int, c_longlong, usize) -> c_int,
    pub deactivate_stream: unsafe extern "C" fn(Dev, Strm, c_int, c_longlong) -> c_int,
    pub read_stream: unsafe extern "C" fn(Dev, Strm, *const *mut c_void, usize, *mut c_int, *mut c_longlong, c_long) -> c_int,
    /// Diagnostica dei moduli (`SoapySDR/Modules.h`): cartelle cercate, moduli trovati, esito del caricamento di ciascuno.
    pub list_search_paths: Option<unsafe extern "C" fn(*mut usize) -> *mut *mut c_char>,
    pub list_modules: Option<unsafe extern "C" fn(*mut usize) -> *mut *mut c_char>,
    pub get_loader_result: Option<unsafe extern "C" fn(*const c_char) -> Kwargs>,
    pub kwargs_clear: Option<unsafe extern "C" fn(*mut Kwargs)>,
}

/// I moduli della libreria, per la diagnostica. I percorsi sono quelli della libreria: chi li mette in un rapporto li rende anonimi.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModulesReport {
    pub search_paths: Vec<String>,
    /// Per ogni modulo il percorso e l'esito per driver (`(driver, errore)`, errore vuoto = caricato).
    pub modules: Vec<(String, Vec<(String, String)>)>,
}

/// Un testo C della libreria (`None` se nullo).
pub(crate) fn text(p: *const c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    // SAFETY: la libreria ritorna stringhe terminate da zero, valide almeno fino alla prossima chiamata sullo stesso thread
    Some(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

pub(crate) fn cstring(s: &str) -> Result<CString, String> {
    CString::new(s).map_err(|_| format!("testo con un carattere nullo: {s:?}"))
}

impl Api {
    pub fn api_version(&self) -> String {
        // SAFETY: funzione senza argomenti della libreria caricata
        text(unsafe { (self.api_version)() }).unwrap_or_default()
    }

    pub fn abi_version(&self) -> String {
        // SAFETY: come sopra
        text(unsafe { (self.abi_version)() }).unwrap_or_default()
    }

    /// La versione della libreria (per esempio «0.8.1-...»), o quella dell'API se la funzione manca.
    pub fn version(&self) -> String {
        match self.lib_version {
            // SAFETY: come sopra
            Some(f) => text(unsafe { f() }).unwrap_or_default(),
            None => self.api_version(),
        }
    }

    pub fn last_error(&self) -> String {
        // SAFETY: come sopra
        text(unsafe { (self.last_error)() }).filter(|s| !s.is_empty()).unwrap_or_else(|| "errore sconosciuto di SoapySDR".into())
    }

    /// Libera una memoria data dalla libreria. Senza `SoapySDR_free` (ABI 0.7) la si lascia: sono pochi byte e liberarla con un altro
    /// allocatore sarebbe peggio.
    pub(crate) fn free_mem(&self, p: *mut c_void) {
        if let (Some(f), false) = (self.free, p.is_null()) {
            // SAFETY: memoria allocata dalla libreria e non ancora liberata
            unsafe { f(p) }
        }
    }

    /// Il driver del dispositivo aperto, se la libreria lo dice.
    pub(crate) fn driver_key(&self, dev: Dev) -> Option<String> {
        let f = self.get_driver_key?;
        // SAFETY: dispositivo aperto; il testo e' della libreria e si libera con SoapySDR_free
        let p = unsafe { f(dev) };
        let s = text(p);
        self.free_mem(p.cast());
        s.filter(|s| !s.is_empty())
    }

    /// I dispositivi trovati, come elenchi di chiavi e valori.
    pub fn enumerate(&self) -> Result<Vec<Vec<(String, String)>>, String> {
        let empty = cstring("")?;
        let mut len = 0usize;
        // SAFETY: argomenti validi; il risultato si libera con SoapySDRKwargsList_clear
        let list = unsafe { (self.enumerate_str)(empty.as_ptr(), &mut len) };
        if list.is_null() {
            return if len == 0 { Ok(Vec::new()) } else { Err(self.last_error()) };
        }
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            // SAFETY: `list` ha `len` elementi, ognuno con `size` chiavi e valori
            let kw = unsafe { &*list.add(i) };
            out.push(kwargs_pairs(kw));
        }
        // SAFETY: la lista viene dalla libreria con questa lunghezza
        unsafe { (self.kwargs_list_clear)(list, len) };
        Ok(out)
    }

    /// Cartelle cercate e moduli trovati con il loro esito (`None` se la libreria non ha queste funzioni). Non apre dispositivi.
    pub fn modules(&self) -> Option<ModulesReport> {
        let (paths_f, mods_f) = (self.list_search_paths?, self.list_modules?);
        let mut len = 0usize;
        // SAFETY: `len` valido; la lista si libera con SoapySDRStrings_clear
        let search_paths = self.take_strings(unsafe { paths_f(&mut len) }, len);
        let mut len = 0usize;
        // SAFETY: come sopra
        let paths = self.take_strings(unsafe { mods_f(&mut len) }, len);
        let modules = paths
            .into_iter()
            .map(|p| {
                let res = match (self.get_loader_result, cstring(&p)) {
                    (Some(f), Ok(c)) => {
                        // SAFETY: percorso valido; il risultato si libera con SoapySDRKwargs_clear
                        let mut kw = unsafe { f(c.as_ptr()) };
                        let pairs = kwargs_pairs(&kw);
                        if let Some(clear) = self.kwargs_clear {
                            // SAFETY: kwargs della libreria, liberati una volta
                            unsafe { clear(&mut kw) };
                        }
                        pairs
                    }
                    _ => Vec::new(),
                };
                (p, res)
            })
            .collect();
        Some(ModulesReport { search_paths, modules })
    }

    /// Una lista di testi della libreria, poi liberata.
    pub(crate) fn take_strings(&self, list: *mut *mut c_char, len: usize) -> Vec<String> {
        if list.is_null() {
            return Vec::new();
        }
        // SAFETY: `list` ha `len` testi
        let out = (0..len).filter_map(|i| text(unsafe { *list.add(i) })).collect();
        let mut list = list;
        // SAFETY: la lista viene dalla libreria con questa lunghezza
        unsafe { (self.strings_clear)(&mut list, len) };
        out
    }
}

fn kwargs_pairs(kw: &Kwargs) -> Vec<(String, String)> {
    if kw.keys.is_null() || kw.vals.is_null() {
        return Vec::new();
    }
    (0..kw.size)
        // SAFETY: `keys` e `vals` hanno `size` elementi
        .filter_map(|i| Some((text(unsafe { *kw.keys.add(i) })?, text(unsafe { *kw.vals.add(i) }).unwrap_or_default())))
        .collect()
}

/// L'ABI letta: quale `setupStream` usare. `None` = sconosciuta (non si usa).
pub fn abi_family(abi: &str) -> Option<bool> {
    let mut parts = abi.trim().split(['.', '-']);
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next()?.parse().ok()?;
    match (major, minor) {
        (0, 7) => Some(false),
        (0, m) if m >= 8 => Some(true),
        _ => None,
    }
}

/// I nomi della libreria da provare, nell'ordine: la variabile `AURORA_SOAPYSDR` (percorso esatto), poi i percorsi d'installazione noti,
/// poi il nome nudo (cercato dal sistema).
pub fn candidates() -> Vec<String> {
    let mut c = Vec::new();
    if let Ok(p) = std::env::var("AURORA_SOAPYSDR")
        && !p.trim().is_empty()
    {
        c.push(p.trim().to_string());
    }
    #[cfg(windows)]
    {
        if let Ok(root) = std::env::var("SOAPY_SDR_ROOT")
            && !root.trim().is_empty()
        {
            c.push(format!("{}\\bin\\SoapySDR.dll", root.trim().trim_end_matches('\\')));
        }
        for base in ["ProgramFiles", "ProgramW6432"] {
            if let Ok(pf) = std::env::var(base) {
                c.push(format!("{pf}\\PothosSDR\\bin\\SoapySDR.dll"));
            }
        }
        c.push("SoapySDR.dll".into());
    }
    #[cfg(target_os = "macos")]
    {
        for dir in ["/opt/homebrew/lib", "/usr/local/lib", "/opt/local/lib"] {
            c.push(format!("{dir}/libSoapySDR.dylib"));
        }
        c.push("libSoapySDR.dylib".into());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for name in ["libSoapySDR.so.0.8-3", "libSoapySDR.so.0.8", "libSoapySDR.so.0.7", "libSoapySDR.so"] {
            c.push(name.into());
        }
    }
    c.dedup();
    c
}

/// Cosa installare, per sistema (in italiano: e' il testo grezzo del motore, l'interfaccia ha il suo tradotto).
pub fn install_hint() -> &'static str {
    if cfg!(windows) {
        "installare PothosSDR (contiene SoapySDR e i moduli di RTL-SDR, Airspy, HackRF, LimeSDR, PlutoSDR...) oppure indicare il percorso di SoapySDR.dll nella variabile AURORA_SOAPYSDR"
    } else if cfg!(target_os = "macos") {
        "installare SoapySDR con Homebrew (brew install soapysdr) e i moduli dei dispositivi (soapyrtlsdr, soapyairspy, soapyhackrf...)"
    } else {
        "installare il pacchetto di SoapySDR della distribuzione (per esempio libsoapysdr0.8) e i moduli dei dispositivi (soapysdr0.8-module-rtlsdr, -airspy, -hackrf...)"
    }
}

/// Apre la libreria in `path` (su Windows con un percorso completo le sue dipendenze si cercano nella sua cartella).
fn open_library(path: &str) -> Result<libloading::Library, String> {
    #[cfg(windows)]
    {
        if path.contains(['\\', '/']) {
            if !std::path::Path::new(path).is_file() {
                return Err("file assente".into());
            }
            // SAFETY: si carica SoapySDR; i suoi inizializzatori sono quelli della libreria scelta dall'utente
            return unsafe { libloading::os::windows::Library::load_with_flags(path, libloading::os::windows::LOAD_WITH_ALTERED_SEARCH_PATH) }
                .map(libloading::Library::from)
                .map_err(|e| e.to_string());
        }
    }
    // SAFETY: come sopra
    unsafe { libloading::Library::new(path) }.map_err(|e| e.to_string())
}

/// Cartella della libreria e radice dell'installazione (il genitore di `bin`) per un percorso completo di SoapySDR; `None` per un nome
/// nudo (cercato dal sistema: la sua cartella e' gia' nel percorso di ricerca). Pura, per le prove.
pub fn library_dirs(path: &str) -> Option<(String, Option<String>)> {
    let path = path.trim();
    let cut = path.rfind(['\\', '/'])?;
    let dir = path[..cut].trim_end_matches(['\\', '/']);
    if dir.is_empty() {
        return None;
    }
    let root = dir.rfind(['\\', '/']).and_then(|i| {
        let (parent, last) = (&dir[..i], &dir[i + 1..]);
        (last.eq_ignore_ascii_case("bin") && !parent.is_empty()).then(|| parent.to_string())
    });
    Some((dir.to_string(), root))
}

/// `PATH` con `dir` aggiunta in fondo, `None` se c'e' gia' (confronto senza maiuscole e barra finale, come su Windows).
pub fn path_with_dir(path: &str, dir: &str) -> Option<String> {
    let norm = |s: &str| s.trim().trim_end_matches(['\\', '/']).to_ascii_lowercase();
    let want = norm(dir);
    if want.is_empty() || path.split(';').any(|p| norm(p) == want) {
        return None;
    }
    let base = path.trim_end_matches(';');
    Some(if base.is_empty() { dir.to_string() } else { format!("{base};{dir}") })
}

/// Su Windows i moduli di SoapySDR (`lib\SoapySDR\modules0.8\rtlsdrSupport.dll`, `plutoSdrSupport.dll`...) dipendono da DLL che stanno
/// in `PothosSDR\bin` (rtlsdr.dll, libusb-1.0.dll, libiio.dll...). SoapySDR li carica con il percorso di ricerca normale del processo,
/// che non contiene `bin` se PothosSDR non e' nel PATH: il caricamento fallisce e SoapySDR salta il modulo, resta solo `audio` (#191, #199).
/// Prima della prima enumerazione (che carica i moduli) si aggiunge quindi la cartella della libreria in fondo al PATH del processo e si
/// imposta `SOAPY_SDR_ROOT` se manca. Scelto il PATH invece di `SetDllDirectoryW` (un solo posto per tutto il processo, lo sovrascrive
/// chiunque) e di `SetDefaultDllDirectories` (toglie il PATH dalla ricerca di ogni DLL del processo): aggiungere in fondo non cambia
/// nessuna DLL gia' trovata altrove ed e' cio' che fa l'installatore di PothosSDR con l'opzione del PATH. Nessuna chiamata esplicita a
/// `SoapySDR_loadModules`: i moduli si caricano alla prima enumerazione, che viene dopo.
#[cfg(windows)]
fn prepare_module_search(path: &str) {
    let Some((dir, root)) = library_dirs(path) else {
        return;
    };
    let current = std::env::var("PATH").unwrap_or_default();
    if let Some(new) = path_with_dir(&current, &dir) {
        // SAFETY: su Windows le variabili d'ambiente del processo sono protette dal sistema e da std; si scrive una volta, al caricamento
        unsafe { std::env::set_var("PATH", new) };
        tracing::info!("SoapySDR: cartella della libreria aggiunta in fondo al PATH del processo per le dipendenze dei moduli");
    }
    if let Some(root) = root
        && std::env::var("SOAPY_SDR_ROOT").map(|v| v.trim().is_empty()).unwrap_or(true)
    {
        // SAFETY: come sopra
        unsafe { std::env::set_var("SOAPY_SDR_ROOT", root) };
        tracing::info!("SoapySDR: SOAPY_SDR_ROOT impostata sulla radice dell'installazione");
    }
}

macro_rules! sym {
    ($lib:expr, $name:literal) => {{
        // SAFETY: il tipo e' quello dell'intestazione ufficiale; la libreria non si scarica mai (vedi `load_from`)
        let s = unsafe { $lib.get(concat!($name, "\0").as_bytes()) }.map_err(|e| format!("{}: {e}", $name))?;
        *s
    }};
}

macro_rules! opt_sym {
    ($lib:expr, $name:literal) => {{
        // SAFETY: come in `sym!`
        unsafe { $lib.get(concat!($name, "\0").as_bytes()) }.ok().map(|s| *s)
    }};
}

/// Carica la libreria dal primo candidato che si apre e ne legge le funzioni. La libreria non si scarica piu' (scaricarla con i moduli dei
/// dispositivi caricati fa cadere il programma all'uscita).
pub fn load_from(candidates: &[String]) -> Result<&'static Api, String> {
    let mut tried = Vec::new();
    for path in candidates {
        let lib = match open_library(path) {
            Ok(l) => l,
            Err(e) => {
                tried.push(format!("{path} ({e})"));
                continue;
            }
        };
        let api = match read_api(&lib) {
            Ok(a) => a,
            Err(e) => {
                // il percorso resta nel registro (puo' contenere il nome dell'utente), lo stato e il rapporto hanno solo il motivo
                tracing::info!("SoapySDR in {path}: funzione mancante {e}");
                return Err(format!("libreria SoapySDR trovata ma non utilizzabile: funzione mancante {e}"));
            }
        };
        std::mem::forget(lib);
        #[cfg(windows)]
        prepare_module_search(path);
        return Ok(Box::leak(Box::new(api)));
    }
    tracing::info!("SoapySDR non trovata, provati: {}", tried.join("; "));
    Err(format!("libreria SoapySDR non trovata: {}", install_hint()))
}

fn read_api(lib: &libloading::Library) -> Result<Api, String> {
    let abi_version: unsafe extern "C" fn() -> *const c_char = sym!(lib, "SoapySDR_getABIVersion");
    // SAFETY: funzione senza argomenti
    let abi = text(unsafe { abi_version() }).unwrap_or_default();
    let setup_stream = match abi_family(&abi) {
        Some(true) => SetupStream::V08(sym!(lib, "SoapySDRDevice_setupStream")),
        Some(false) => SetupStream::V07(sym!(lib, "SoapySDRDevice_setupStream")),
        None => return Err(format!("(ABI {abi:?} non supportata: servono le versioni 0.7 o 0.8 e successive)")),
    };
    Ok(Api {
        api_version: sym!(lib, "SoapySDR_getAPIVersion"),
        abi_version,
        lib_version: opt_sym!(lib, "SoapySDR_getLibVersion"),
        last_error: sym!(lib, "SoapySDRDevice_lastError"),
        free: opt_sym!(lib, "SoapySDR_free"),
        enumerate_str: sym!(lib, "SoapySDRDevice_enumerateStrArgs"),
        kwargs_list_clear: sym!(lib, "SoapySDRKwargsList_clear"),
        strings_clear: sym!(lib, "SoapySDRStrings_clear"),
        make_str: sym!(lib, "SoapySDRDevice_makeStrArgs"),
        unmake: sym!(lib, "SoapySDRDevice_unmake"),
        get_driver_key: opt_sym!(lib, "SoapySDRDevice_getDriverKey"),
        set_sample_rate: sym!(lib, "SoapySDRDevice_setSampleRate"),
        get_sample_rate: sym!(lib, "SoapySDRDevice_getSampleRate"),
        get_sample_rate_range: opt_sym!(lib, "SoapySDRDevice_getSampleRateRange"),
        set_frequency: sym!(lib, "SoapySDRDevice_setFrequency"),
        set_frequency_correction: opt_sym!(lib, "SoapySDRDevice_setFrequencyCorrection"),
        has_gain_mode: sym!(lib, "SoapySDRDevice_hasGainMode"),
        set_gain_mode: sym!(lib, "SoapySDRDevice_setGainMode"),
        set_gain: sym!(lib, "SoapySDRDevice_setGain"),
        get_gain_range: sym!(lib, "SoapySDRDevice_getGainRange"),
        list_antennas: sym!(lib, "SoapySDRDevice_listAntennas"),
        set_antenna: sym!(lib, "SoapySDRDevice_setAntenna"),
        write_setting: opt_sym!(lib, "SoapySDRDevice_writeSetting"),
        setup_stream,
        close_stream: sym!(lib, "SoapySDRDevice_closeStream"),
        activate_stream: sym!(lib, "SoapySDRDevice_activateStream"),
        deactivate_stream: sym!(lib, "SoapySDRDevice_deactivateStream"),
        read_stream: sym!(lib, "SoapySDRDevice_readStream"),
        list_search_paths: opt_sym!(lib, "SoapySDR_listSearchPaths"),
        list_modules: opt_sym!(lib, "SoapySDR_listModules"),
        get_loader_result: opt_sym!(lib, "SoapySDR_getLoaderResult"),
        kwargs_clear: opt_sym!(lib, "SoapySDRKwargs_clear"),
    })
}

/// La libreria caricata (una volta riuscita resta) e l'ultimo errore di caricamento.
static LOADED: Mutex<Option<&'static Api>> = Mutex::new(None);
static LOAD_ERROR: Mutex<Option<String>> = Mutex::new(None);

/// La libreria, caricandola se serve. Un errore non si ricorda come definitivo: dopo aver installato PothosSDR basta «Aggiorna elenco».
/// Si chiama solo dal thread dell'elenco o da quello di ricezione, mai dallo stato della pagina.
pub fn library() -> Result<&'static Api, String> {
    let mut loaded = LOADED.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(api) = *loaded {
        return Ok(api);
    }
    let r = load_from(&candidates());
    let mut err = LOAD_ERROR.lock().unwrap_or_else(|p| p.into_inner());
    match r {
        Ok(api) => {
            *loaded = Some(api);
            *err = None;
            tracing::info!("SoapySDR {} caricata (ABI {})", api.version(), api.abi_version());
            if let Some(m) = api.modules() {
                let each: Vec<String> = m
                    .modules
                    .iter()
                    .map(|(p, r)| {
                        let r: Vec<String> = r.iter().map(|(k, e)| if e.is_empty() { k.clone() } else { format!("{k}: {e}") }).collect();
                        format!("{p} [{}]", r.join(", "))
                    })
                    .collect();
                tracing::info!("SoapySDR: cartelle dei moduli {:?}; moduli {}: {}", m.search_paths, m.modules.len(), each.join("; "));
            }
            Ok(api)
        }
        Err(e) => {
            *err = Some(e.clone());
            Err(e)
        }
    }
}

/// La libreria se gia' caricata, senza provarci (per lo stato).
pub fn loaded() -> Option<&'static Api> {
    *LOADED.lock().unwrap_or_else(|p| p.into_inner())
}

/// L'ultimo errore di caricamento, se l'ultimo tentativo e' fallito.
pub fn load_error() -> Option<String> {
    LOAD_ERROR.lock().unwrap_or_else(|p| p.into_inner()).clone()
}
