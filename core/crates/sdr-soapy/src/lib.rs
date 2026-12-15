//! Ricevitore SDR di Aurora, seconda via: SoapySDR (in prova, spenta di fabbrica).
//!
//! Accanto al pilota Rust delle chiavette RTL (`sdr-rtl`), che resta la via di base, Aurora puo' usare la libreria SoapySDR gia'
//! installata sul computer (PothosSDR su Windows, i pacchetti della distribuzione su Linux, Homebrew su macOS) e i suoi moduli: Airspy,
//! HackRF, SDRplay, LimeSDR, PlutoSDR e le RTL con librtlsdr.
//!
//! - [`ffi`]: le funzioni C, caricate a runtime con `libloading`: la compilazione non dipende da SoapySDR, chi non la usa non installa nulla;
//! - [`source`]: il dispositivo come [`sdr_rtl::IqSource`], cosi' thread di ricezione, catena e stato restano quelli;
//! - [`fake`]: una libreria finta per le prove.
//!
//! SoapySDR e' di Josh Blum e dei contributori (Boost Software License 1.0).

pub mod fake;
pub mod ffi;
pub mod source;

pub use source::{LibraryState, SoapyCaps, SoapyDevice, SoapyFactory, SoapySource, enumerate, last_caps, library_state, list_devices};

/// Il nome della via, per lo stato e i rapporti.
pub const DRIVER: &str = "SoapySDR";

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sdr_rtl::{Complex32, DirectMode, Gain, IqSource, SdrError, SourceFactory, Tuning};

    use super::fake::{self, FakeConfig, FakeRead};
    use super::*;

    #[test]
    fn cartelle_della_libreria_e_radice() {
        let (dir, root) = ffi::library_dirs(r"C:\Program Files\PothosSDR\bin\SoapySDR.dll").unwrap();
        assert_eq!(dir, r"C:\Program Files\PothosSDR\bin");
        assert_eq!(root.as_deref(), Some(r"C:\Program Files\PothosSDR"));
        let (dir, root) = ffi::library_dirs(r"D:\sdr\SoapySDR.dll").unwrap();
        assert_eq!(dir, r"D:\sdr");
        assert_eq!(root, None);
        assert_eq!(ffi::library_dirs("/usr/lib/BIN/libSoapySDR.so").unwrap().1.as_deref(), Some("/usr/lib"));
        assert!(ffi::library_dirs("SoapySDR.dll").is_none());
    }

    #[test]
    fn path_con_la_cartella_in_fondo_una_volta() {
        let bin = r"C:\Program Files\PothosSDR\bin";
        assert_eq!(ffi::path_with_dir(r"C:\Windows;C:\x", bin).as_deref(), Some(r"C:\Windows;C:\x;C:\Program Files\PothosSDR\bin"));
        assert_eq!(ffi::path_with_dir(r"C:\Windows;", bin).as_deref(), Some(r"C:\Windows;C:\Program Files\PothosSDR\bin"));
        assert_eq!(ffi::path_with_dir("", bin).as_deref(), Some(bin));
        assert_eq!(ffi::path_with_dir(r"C:\Windows;c:\program files\pothossdr\BIN\", bin), None);
    }

    fn tuning(center_hz: u64) -> Tuning {
        Tuning { center_hz, ..Tuning::default() }
    }

    #[test]
    fn a_missing_library_is_a_clear_error_not_a_panic() {
        let e = ffi::load_from(&["Z:/non/esiste/SoapySDR.dll".to_string(), "libSoapySDR-che-non-esiste.so".to_string()]).err().unwrap_or_default();
        assert!(e.contains("non trovata") && !e.contains("Z:/non/esiste"), "nessun percorso nel testo (va nel rapporto): {e}");
        assert!(e.contains(ffi::install_hint()), "dice cosa installare: {e}");
        let mut f = SoapyFactory { api: None, args: None, antenna: None };
        // senza SoapySDR installata (la macchina di sviluppo) l'apertura da' un errore, mai un arresto
        if ffi::loaded().is_none() && ffi::library().is_err() {
            assert!(matches!(f.open(&tuning(14_074_000)), Err(SdrError::Unsupported(_))));
            assert!(!library_state().loaded && library_state().error.is_some());
        }
    }

    #[test]
    fn abi_versions_pick_the_right_setup_stream() {
        assert_eq!(ffi::abi_family("0.8"), Some(true));
        assert_eq!(ffi::abi_family("0.8-3"), Some(true));
        assert_eq!(ffi::abi_family("0.9"), Some(true));
        assert_eq!(ffi::abi_family("0.7"), Some(false));
        assert_eq!(ffi::abi_family("0.6"), None);
        assert_eq!(ffi::abi_family(""), None);
    }

    #[test]
    fn enumeration_gives_label_driver_serial_and_reopen_args() {
        let mut cfg = FakeConfig::default();
        cfg.devices.push(vec![("driver".into(), "airspy".into()), ("label".into(), "AirSpy One".into())]);
        let _turn = fake::install(cfg);
        let devs = enumerate(fake::api(false)).unwrap_or_default();
        assert_eq!(devs.len(), 2);
        assert_eq!(devs[0], SoapyDevice { args: "driver=rtlsdr,serial=00000001".into(), label: "Generic RTL2832U :: 00000001".into(), driver: "rtlsdr".into(), serial: Some("00000001".into()) });
        assert_eq!(devs[1].args, "driver=airspy", "senza serie: tutte le chiavi tranne il nome");
        assert!(fake::calls().iter().any(|c| c == "kwargs_list_clear"), "la lista si libera");
        let e = source::entries(&devs);
        assert_eq!((e[1].index, e[1].name.as_str(), e[1].serial.clone()), (1, "AirSpy One", None));
    }

    #[test]
    fn the_stream_reads_cf32_and_everything_is_released() {
        let _turn = fake::install(FakeConfig::default());
        let api = fake::api(false);
        let mut f = SoapyFactory { api: Some(api), args: Some("driver=rtlsdr,serial=00000001".into()), antenna: Some("RX".into()) };
        let mut src = f.open(&Tuning { gain: Gain::Manual(80.0), ppm: 3, ..tuning(7_074_000) }).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(src.sample_rate(), 2_400_000);
        let mut buf = vec![Complex32::new(0.0, 0.0); 1024];
        let n = src.read(&mut buf, Duration::from_millis(100)).unwrap_or(0);
        assert_eq!(n, 1024);
        assert!(buf.iter().all(|c| (c.norm() - 0.5).abs() < 1e-3), "il tono arriva intero");
        let info = src.info();
        assert!(info.name.contains("SoapySDR rtlsdr") && info.direct_sampling, "{info:?}");
        src.set_center(144_300_000).unwrap_or_else(|e| panic!("{e}"));
        assert!(!src.info().direct_sampling, "sopra i 28,8 MHz il sintonizzatore");
        src.set_gain(Gain::Auto).unwrap_or_else(|e| panic!("{e}"));
        src.close();
        let calls = fake::calls();
        for want in ["setup08 CF32", "activate", "antenna RX", "gain 49.6", "ppm 3", "setting direct_samp=2", "setting direct_samp=0", "agc true", "deactivate", "close_stream", "unmake"] {
            assert!(calls.iter().any(|c| c == want), "manca {want}: {calls:?}");
        }
        assert_eq!(fake::open_counts(), (0, 0), "flusso e dispositivo chiusi");
        assert_eq!(fake::ranges_pending(), 0, "le frequenze lette si liberano");
        let caps = last_caps().unwrap_or_default();
        assert_eq!((caps.antennas, caps.gain_range, caps.gain_auto), (vec!["RX".to_string()], Some((0.0, 49.6)), true));
    }

    #[test]
    fn abi_07_uses_the_old_setup_stream() {
        let _turn = fake::install(FakeConfig { abi: "0.7", ..FakeConfig::default() });
        let src = SoapySource::open(fake::api(true), None, None, &tuning(14_074_000));
        assert!(src.is_ok());
        drop(src);
        assert!(fake::calls().iter().any(|c| c == "setup07 CF32"));
        assert_eq!(fake::open_counts(), (0, 0));
    }

    #[test]
    fn a_rate_the_device_refuses_says_which_ones_it_has() {
        let cfg = FakeConfig { devices: vec![vec![("driver".into(), "airspy".into())]], rates: vec![(2_500_000.0, 2_500_000.0), (10_000_000.0, 10_000_000.0)], ..FakeConfig::default() };
        let _turn = fake::install(cfg);
        match SoapySource::open(fake::api(false), None, None, &tuning(14_074_000)) {
            Err(SdrError::Unsupported(m)) => assert!(m.contains("2.500") && m.contains("10.000"), "{m}"),
            other => panic!("atteso un rifiuto: {:?}", other.map(|_| ())),
        }
        assert_eq!(fake::open_counts(), (0, 0), "il dispositivo si richiude anche dopo un errore");
    }

    #[test]
    fn missing_device_antenna_and_read_errors() {
        let _turn = fake::install(FakeConfig::default());
        let api = fake::api(false);
        assert!(matches!(SoapySource::open(api, Some("driver=hackrf"), None, &tuning(14_074_000)), Err(SdrError::NotFound)));
        assert!(matches!(SoapySource::open(api, None, Some("LNAW"), &tuning(14_074_000)), Err(SdrError::InvalidConfig(_))));
        assert_eq!(fake::open_counts(), (0, 0));
        let _ = DirectMode::Auto;
    }

    #[test]
    fn timeouts_and_overflows_are_not_errors_but_a_stream_error_is() {
        let mut buf = vec![Complex32::new(0.0, 0.0); 256];
        for (read, want) in [(FakeRead::Timeout, Some(0)), (FakeRead::Overflow, Some(0)), (FakeRead::StreamError, None)] {
            let _turn = fake::install(FakeConfig { read, ..FakeConfig::default() });
            let mut src = SoapySource::open(fake::api(false), None, None, &tuning(50_313_000)).unwrap_or_else(|e| panic!("{e}"));
            let got = src.read(&mut buf, Duration::from_millis(10));
            assert_eq!(got.as_ref().ok().copied(), want, "{read:?}: {got:?}");
            if read == FakeRead::Overflow {
                assert_eq!(src.dropped(), 1);
            }
        }
    }

    /// «Il primo trovato» con un modulo che nasconde i dispositivi aperti: il driver si sa lo stesso e sulle HF parte il campionamento diretto.
    #[test]
    fn the_driver_is_known_even_if_the_open_device_leaves_the_list() {
        for key in [Some("RTLSDR"), None] {
            let _turn = fake::install(FakeConfig { hide_when_open: true, driver_key: key, ..FakeConfig::default() });
            let src = SoapySource::open(fake::api(false), None, None, &tuning(7_074_000)).unwrap_or_else(|e| panic!("{e}"));
            assert!(src.info().direct_sampling, "{key:?}: {:?}", src.info());
            drop(src);
            assert!(fake::calls().iter().any(|c| c == "setting direct_samp=2"), "{key:?}");
        }
    }

    /// #191: con PothosSDR il modulo `audio` mostra le schede audio; «il primo trovato» non le prende mai.
    #[test]
    fn the_first_found_is_never_a_sound_card() {
        let audio = vec![("driver".into(), "audio".into()), ("label".into(), "Default Device".into())];
        let mut cfg = FakeConfig::default();
        cfg.devices.insert(0, audio.clone());
        let _turn = fake::install(cfg);
        let src = SoapySource::open(fake::api(false), None, None, &tuning(7_074_000)).unwrap_or_else(|e| panic!("{e}"));
        assert!(src.info().name.contains("rtlsdr"), "{:?}", src.info());
        drop(src);
        assert!(fake::calls().iter().any(|c| c == "make driver=rtlsdr,serial=00000001"), "{:?}", fake::calls());
        drop(_turn);
        let _turn = fake::install(FakeConfig { devices: vec![audio], driver_key: Some("audio"), ..FakeConfig::default() });
        match SoapySource::open(fake::api(false), None, None, &tuning(7_074_000)) {
            Err(SdrError::Unsupported(m)) => assert!(m.contains("schede audio"), "{m}"),
            other => panic!("atteso un rifiuto: {:?}", other.map(|_| ())),
        }
        assert_eq!(fake::open_counts(), (0, 0), "la scheda audio aperta si richiude");
        // chiesta per nome si apre lo stesso
        assert!(SoapySource::open(fake::api(false), Some("driver=audio"), None, &tuning(7_074_000)).is_ok());
    }

    /// #199: un secondo ricevitore non apre il dispositivo finche' il primo (thread lasciato andare) non l'ha chiuso.
    #[test]
    fn a_second_open_waits_for_the_first_to_close() {
        let _turn = fake::install(FakeConfig::default());
        let api = fake::api(false);
        let first = SoapySource::open(api, None, None, &tuning(7_074_000)).unwrap_or_else(|e| panic!("{e}"));
        assert!(source::device_open());
        // il primo resta aperto: il secondo aspetta e poi rinuncia, senza toccare la libreria
        let before = fake::calls().len();
        assert!(matches!(SoapySource::open_waiting(api, None, None, &tuning(7_074_000), Duration::from_millis(50)), Err(SdrError::Other(_))));
        assert_eq!(fake::calls().len(), before, "nessuna chiamata alla libreria mentre l'altro e' aperto");
        assert_eq!(fake::open_counts(), (1, 1));
        // chiuso il primo da un altro thread, il secondo parte e trova tutto gia' chiuso
        let closer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(first);
        });
        let second = SoapySource::open_waiting(api, None, None, &tuning(7_074_000), Duration::from_secs(5)).unwrap_or_else(|e| panic!("{e}"));
        let _ = closer.join();
        let calls = fake::calls();
        let unmake = calls.iter().position(|c| c == "unmake").unwrap_or(usize::MAX);
        let make2 = calls.iter().rposition(|c| c.starts_with("make ")).unwrap_or(0);
        assert!(unmake < make2, "il secondo make viene dopo l'unmake del primo: {calls:?}");
        drop(second);
        assert!(!source::device_open());
        assert_eq!(fake::open_counts(), (0, 0));
    }

    #[test]
    fn direct_sampling_values() {
        assert_eq!(source::direct_value(7_000_000, DirectMode::Auto, false), "2");
        assert_eq!(source::direct_value(7_000_000, DirectMode::Auto, true), "0");
        assert_eq!(source::direct_value(7_000_000, DirectMode::I, false), "1");
        assert_eq!(source::direct_value(7_000_000, DirectMode::Off, false), "0");
        assert_eq!(source::direct_value(29_000_000, DirectMode::Q, false), "0");
    }
}
