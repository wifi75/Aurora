//! Una SoapySDR finta, fatta di funzioni Rust con le stesse firme C: serve alle prove (nessuna libreria ne' dispositivo veri).
//!
//! Simula un dispositivo configurabile ([`FakeConfig`]): driver, frequenze di campionamento, antenne, guadagno, cosa ritorna la lettura.
//! Registra le chiamate ([`calls`]) e conta aperture e chiusure, cosi' le prove vedono anche che tutto si libera.

use std::ffi::{CString, c_char, c_int, c_long, c_longlong, c_void};
use std::ptr;
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::ffi::{self, Api, Dev, Kwargs, Range, SetupStream, Strm};

/// Cosa ritorna la lettura.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FakeRead {
    /// Un tono complesso.
    Tone,
    Timeout,
    Overflow,
    /// Un errore del flusso (dispositivo staccato).
    StreamError,
}

#[derive(Clone, Debug)]
pub struct FakeConfig {
    /// Dispositivi visti dall'elenco (chiavi e valori).
    pub devices: Vec<Vec<(String, String)>>,
    /// Frequenze accettate (minimo, massimo).
    pub rates: Vec<(f64, f64)>,
    pub antennas: Vec<String>,
    pub gain: (f64, f64),
    pub gain_auto: bool,
    pub read: FakeRead,
    pub abi: &'static str,
    /// Il driver detto dal dispositivo aperto (`getDriverKey`); `None` = funzione assente.
    pub driver_key: Option<&'static str>,
    /// L'elenco non mostra i dispositivi gia' aperti (come alcuni moduli).
    pub hide_when_open: bool,
}

impl Default for FakeConfig {
    fn default() -> Self {
        FakeConfig {
            devices: vec![vec![("driver".into(), "rtlsdr".into()), ("label".into(), "Generic RTL2832U :: 00000001".into()), ("serial".into(), "00000001".into())]],
            rates: vec![(250_000.0, 3_200_000.0)],
            antennas: vec!["RX".into()],
            gain: (0.0, 49.6),
            gain_auto: true,
            read: FakeRead::Tone,
            abi: "0.8-3",
            driver_key: None,
            hide_when_open: false,
        }
    }
}

#[derive(Default)]
struct State {
    config: Option<FakeConfig>,
    calls: Vec<String>,
    open_devices: i32,
    open_streams: i32,
    rate: f64,
    phase: f32,
    last_error: Option<CString>,
}

static STATE: Mutex<State> = Mutex::new(State { config: None, calls: Vec::new(), open_devices: 0, open_streams: 0, rate: 0.0, phase: 0.0, last_error: None });
/// Le prove che usano la finta si mettono in fila (lo stato e' uno solo).
static TURN: Mutex<()> = Mutex::new(());

fn st() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|p| p.into_inner())
}

fn log(s: String) {
    st().calls.push(s);
}

fn config() -> FakeConfig {
    st().config.clone().unwrap_or_default()
}

fn fail(msg: &str) {
    st().last_error = CString::new(msg).ok();
}

/// Prepara la finta con questa configurazione; il guardiano tiene la fila finche' la prova non finisce.
pub fn install(config: FakeConfig) -> MutexGuard<'static, ()> {
    let turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
    *st() = State { config: Some(config), ..State::default() };
    turn
}

/// Le chiamate fatte finora.
pub fn calls() -> Vec<String> {
    st().calls.clone()
}

/// Dispositivi e flussi ancora aperti.
pub fn open_counts() -> (i32, i32) {
    let s = st();
    (s.open_devices, s.open_streams)
}

const DEV: usize = 0xD0;
const STREAM: usize = 0x5E;

fn cs(s: &str) -> *mut c_char {
    CString::new(s).map_or(ptr::null_mut(), CString::into_raw)
}

/// SAFETY dei richiamati: chi chiama e' `SoapySource`, che passa puntatori validi come per la libreria vera.
unsafe fn from_c(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

static VERSION: &[u8] = b"0.8.1-fake\0";
static ABI_08: &[u8] = b"0.8-3\0";
static ABI_07: &[u8] = b"0.7\0";
static NO_ERROR: &[u8] = b"\0";

extern "C" fn api_version() -> *const c_char {
    VERSION.as_ptr().cast()
}
extern "C" fn abi_version() -> *const c_char {
    if config().abi.starts_with("0.7") { ABI_07.as_ptr().cast() } else { ABI_08.as_ptr().cast() }
}
extern "C" fn last_error() -> *const c_char {
    // il testo resta valido finche' non arriva un altro errore, come nella libreria
    st().last_error.as_ref().map_or(NO_ERROR.as_ptr().cast(), |c| c.as_ptr())
}
extern "C" fn enumerate_str(_args: *const c_char, len: *mut usize) -> *mut Kwargs {
    let c = config();
    let devs = if c.hide_when_open && st().open_devices > 0 { Vec::new() } else { c.devices };
    let list: Vec<Kwargs> = devs
        .iter()
        .map(|d| {
            let keys: Box<[*mut c_char]> = d.iter().map(|(k, _)| cs(k)).collect();
            let vals: Box<[*mut c_char]> = d.iter().map(|(_, v)| cs(v)).collect();
            Kwargs { size: d.len(), keys: Box::into_raw(keys).cast(), vals: Box::into_raw(vals).cast() }
        })
        .collect();
    // SAFETY: `len` valido
    unsafe { *len = list.len() };
    if list.is_empty() {
        return ptr::null_mut();
    }
    Box::into_raw(list.into_boxed_slice()).cast()
}
extern "C" fn kwargs_list_clear(list: *mut Kwargs, len: usize) {
    log("kwargs_list_clear".into());
    // SAFETY: memoria creata da `enumerate_str` con questa lunghezza
    unsafe {
        let list = Box::from_raw(ptr::slice_from_raw_parts_mut(list, len));
        for kw in list.iter() {
            for arr in [kw.keys, kw.vals] {
                let arr = Box::from_raw(ptr::slice_from_raw_parts_mut(arr, kw.size));
                for &p in arr.iter() {
                    drop(CString::from_raw(p));
                }
            }
        }
    }
}
extern "C" fn strings_clear(list: *mut *mut *mut c_char, len: usize) {
    log("strings_clear".into());
    // SAFETY: memoria creata da `list_antennas` con questa lunghezza
    unsafe {
        let arr = Box::from_raw(ptr::slice_from_raw_parts_mut(*list, len));
        for &p in arr.iter() {
            drop(CString::from_raw(p));
        }
        *list = ptr::null_mut();
    }
}
extern "C" fn make_str(args: *const c_char) -> Dev {
    // SAFETY: testo valido
    let args = unsafe { from_c(args) };
    log(format!("make {args}"));
    let c = config();
    let ok = c.devices.iter().any(|d| args.is_empty() || args.split(',').all(|p| d.iter().any(|(k, v)| format!("{k}={v}") == p.trim())));
    if !ok {
        fail("SoapySDR::Device::make() no match");
        return ptr::null_mut();
    }
    st().open_devices += 1;
    DEV as Dev
}
extern "C" fn driver_key(_d: Dev) -> *mut c_char {
    // il testo resta alla finta (`free` della finta non lo libera): poche byte, solo nelle prove
    config().driver_key.map_or(ptr::null_mut(), cs)
}
extern "C" fn unmake(_d: Dev) -> c_int {
    log("unmake".into());
    st().open_devices -= 1;
    0
}
extern "C" fn set_sample_rate(_d: Dev, _dir: c_int, _ch: usize, rate: f64) -> c_int {
    log(format!("rate {rate}"));
    let c = config();
    // un dispositivo a frequenze fisse si mette sulla prima (come fanno i moduli: il valore riletto dice cosa ha preso)
    let taken = if c.rates.iter().any(|&(a, b)| (a..=b).contains(&rate)) { rate } else { c.rates.first().map_or(0.0, |r| r.0) };
    st().rate = taken;
    0
}
extern "C" fn get_sample_rate(_d: Dev, _dir: c_int, _ch: usize) -> f64 {
    st().rate
}
/// Le liste date da `rate_range`, tenute finche' non arriva `SoapySDR_free` (che le toglie).
static RANGES: Mutex<Vec<(usize, Vec<Range>)>> = Mutex::new(Vec::new());
extern "C" fn rate_range(_d: Dev, _dir: c_int, _ch: usize, len: *mut usize) -> *mut Range {
    let mut v: Vec<Range> = config().rates.iter().map(|&(a, b)| Range { minimum: a, maximum: b, step: 0.0 }).collect();
    // SAFETY: `len` valido
    unsafe { *len = v.len() };
    let p = v.as_mut_ptr();
    RANGES.lock().unwrap_or_else(|e| e.into_inner()).push((p as usize, v));
    p
}
/// Quante liste di frequenze non sono state liberate.
pub fn ranges_pending() -> usize {
    RANGES.lock().unwrap_or_else(|e| e.into_inner()).len()
}
extern "C" fn free_range(p: *mut c_void) {
    log("free".into());
    RANGES.lock().unwrap_or_else(|e| e.into_inner()).retain(|(q, _)| *q != p as usize);
}
extern "C" fn set_frequency(_d: Dev, _dir: c_int, _ch: usize, hz: f64, _a: *const Kwargs) -> c_int {
    log(format!("freq {hz}"));
    0
}
extern "C" fn set_corr(_d: Dev, _dir: c_int, _ch: usize, ppm: f64) -> c_int {
    log(format!("ppm {ppm}"));
    0
}
extern "C" fn has_gain_mode(_d: Dev, _dir: c_int, _ch: usize) -> bool {
    config().gain_auto
}
extern "C" fn set_gain_mode(_d: Dev, _dir: c_int, _ch: usize, auto: bool) -> c_int {
    log(format!("agc {auto}"));
    0
}
extern "C" fn set_gain(_d: Dev, _dir: c_int, _ch: usize, db: f64) -> c_int {
    log(format!("gain {db}"));
    0
}
extern "C" fn gain_range(_d: Dev, _dir: c_int, _ch: usize) -> Range {
    let (a, b) = config().gain;
    Range { minimum: a, maximum: b, step: 0.0 }
}
extern "C" fn list_antennas(_d: Dev, _dir: c_int, _ch: usize, len: *mut usize) -> *mut *mut c_char {
    let a = config().antennas;
    // SAFETY: `len` valido
    unsafe { *len = a.len() };
    let arr: Box<[*mut c_char]> = a.iter().map(|s| cs(s)).collect();
    Box::into_raw(arr).cast()
}
extern "C" fn set_antenna(_d: Dev, _dir: c_int, _ch: usize, name: *const c_char) -> c_int {
    // SAFETY: testo valido
    log(format!("antenna {}", unsafe { from_c(name) }));
    0
}
extern "C" fn write_setting(_d: Dev, k: *const c_char, v: *const c_char) -> c_int {
    // SAFETY: testi validi
    log(format!("setting {}={}", unsafe { from_c(k) }, unsafe { from_c(v) }));
    0
}
extern "C" fn setup_08(_d: Dev, _dir: c_int, fmt: *const c_char, _c: *const usize, _n: usize, _a: *const Kwargs) -> Strm {
    // SAFETY: testo valido
    log(format!("setup08 {}", unsafe { from_c(fmt) }));
    st().open_streams += 1;
    STREAM as Strm
}
extern "C" fn setup_07(_d: Dev, out: *mut Strm, _dir: c_int, fmt: *const c_char, _c: *const usize, _n: usize, _a: *const Kwargs) -> c_int {
    // SAFETY: testo valido, `out` valido
    log(format!("setup07 {}", unsafe { from_c(fmt) }));
    st().open_streams += 1;
    unsafe { *out = STREAM as Strm };
    0
}
extern "C" fn close_stream(_d: Dev, _s: Strm) -> c_int {
    log("close_stream".into());
    st().open_streams -= 1;
    0
}
extern "C" fn activate(_d: Dev, _s: Strm, _f: c_int, _t: c_longlong, _n: usize) -> c_int {
    log("activate".into());
    0
}
extern "C" fn deactivate(_d: Dev, _s: Strm, _f: c_int, _t: c_longlong) -> c_int {
    log("deactivate".into());
    0
}
extern "C" fn read_stream(_d: Dev, _s: Strm, buffs: *const *mut c_void, n: usize, _f: *mut c_int, _t: *mut c_longlong, _us: c_long) -> c_int {
    match config().read {
        FakeRead::Timeout => ffi::TIMEOUT,
        FakeRead::Overflow => ffi::OVERFLOW,
        FakeRead::StreamError => ffi::STREAM_ERROR,
        FakeRead::Tone => {
            let n = n.min(4096);
            // SAFETY: un buffer CF32 di almeno `n` campioni
            let out = unsafe { std::slice::from_raw_parts_mut((*buffs).cast::<f32>(), n * 2) };
            let mut s = st();
            for k in 0..n {
                s.phase = (s.phase + 0.05) % std::f32::consts::TAU;
                out[2 * k] = 0.5 * s.phase.cos();
                out[2 * k + 1] = 0.5 * s.phase.sin();
            }
            n as c_int
        }
    }
}

/// Le funzioni finte nella forma di [`Api`] (con l'ABI della configurazione installata al primo uso: 0.8 o 0.7).
pub fn api(abi_07: bool) -> &'static Api {
    static A08: OnceLock<Api> = OnceLock::new();
    static A07: OnceLock<Api> = OnceLock::new();
    let make = |setup_stream| Api {
        api_version,
        abi_version,
        lib_version: Some(api_version),
        last_error,
        free: Some(free_range),
        enumerate_str,
        kwargs_list_clear,
        strings_clear,
        make_str,
        unmake,
        get_driver_key: Some(driver_key),
        set_sample_rate,
        get_sample_rate,
        get_sample_rate_range: Some(rate_range),
        set_frequency,
        set_frequency_correction: Some(set_corr),
        has_gain_mode,
        set_gain_mode,
        set_gain,
        get_gain_range: gain_range,
        list_antennas,
        set_antenna,
        write_setting: Some(write_setting),
        setup_stream,
        close_stream,
        activate_stream: activate,
        deactivate_stream: deactivate,
        read_stream,
        list_search_paths: None,
        list_modules: None,
        get_loader_result: None,
        kwargs_clear: None,
    };
    if abi_07 { A07.get_or_init(|| make(SetupStream::V07(setup_07))) } else { A08.get_or_init(|| make(SetupStream::V08(setup_08))) }
}
