//! La CW con una linea (DTR o RTS) di una porta seriale (#250): per le radio con due porte COM virtuali sullo stesso USB (IC-7300 MkII e
//! simili), una per il CAT e l'altra per il tasto. La radio tiene il tasto premuto finche' la linea e' alta (impostazione «USB Keying (CW)»
//! della radio sulla linea scelta). Aurora genera i tempi della CW; qui c'e' solo la porta e il comando della linea.

use serde::{Deserialize, Serialize};

/// Quale linea della porta fa da tasto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyLine {
    #[default]
    Dtr,
    Rts,
}

/// Le impostazioni della CW a linea: la porta e la linea.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CwLineConfig {
    /// La porta (per esempio `COM5`): quella libera dal CAT, mai la stessa di Hamlib.
    pub port: String,
    pub line: KeyLine,
}

/// La linea di tasto aperta: `set(true)` preme il tasto, `set(false)` lo rilascia.
pub trait KeyLink: Send {
    fn set(&mut self, down: bool) -> Result<(), String>;
}

/// Apre la porta con il tasto rilasciato (le due linee basse).
pub fn open(cfg: &CwLineConfig) -> Result<Box<dyn KeyLink>, String> {
    if cfg.port.trim().is_empty() {
        return Err("nessuna porta scelta per la CW a linea".into());
    }
    serial::open(cfg).map(|l| Box::new(l) as Box<dyn KeyLink>)
}

#[cfg(windows)]
mod serial {
    use std::os::windows::io::AsRawHandle;

    use windows::Win32::{
        Devices::Communication::{CLRDTR, CLRRTS, DCB, EscapeCommFunction, GetCommState, SETDTR, SETRTS, SetCommState},
        Foundation::HANDLE,
    };

    use super::{CwLineConfig, KeyLine};

    pub struct LineKey {
        file: std::fs::File,
        line: KeyLine,
        name: String,
    }

    fn handle(f: &std::fs::File) -> HANDLE {
        HANDLE(f.as_raw_handle())
    }

    pub fn open(cfg: &CwLineConfig) -> Result<LineKey, String> {
        let name = cfg.port.trim().trim_start_matches(r"\\.\").to_ascii_uppercase();
        let digits = name.get(3..).unwrap_or("");
        if !(name.starts_with("COM") && !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())) {
            return Err(format!("porta della CW a linea non valida: {:?}", cfg.port));
        }
        let path = format!(r"\\.\{name}");
        let file = crate::busy_port::open_with_diagnosis(&path, || std::fs::OpenOptions::new().read(true).write(true).open(&path), |e| e.to_string())
            .map_err(|(e, diagnosis)| match diagnosis {
                Some(d) => d.message,
                None => format!("porta {name} non apribile: {e}"),
            })?;
        let h = handle(&file);
        let mut dcb = DCB { DCBlength: std::mem::size_of::<DCB>() as u32, ..DCB::default() };
        // SAFETY: la maniglia e' valida finche' vive `file`; `dcb` e' una struttura nostra.
        unsafe { GetCommState(h, &mut dcb) }.map_err(|e| format!("porta {name}: impostazioni non leggibili: {e}"))?;
        // solo fBinary: DTR e RTS spenti dal driver (bit 4-5 e 12-13 a zero) e senza controllo di flusso, cosi' le linee le muoviamo noi
        dcb._bitfield = 0x0001;
        // SAFETY: come sopra.
        unsafe { SetCommState(h, &dcb) }.map_err(|e| format!("porta {name}: impostazioni non scrivibili: {e}"))?;
        let mut key = LineKey { file, line: cfg.line, name };
        // tutte e due le linee basse: nessun tasto premuto per sbaglio
        key.drive(KeyLine::Dtr, false)?;
        key.drive(KeyLine::Rts, false)?;
        Ok(key)
    }

    impl LineKey {
        fn drive(&mut self, line: KeyLine, high: bool) -> Result<(), String> {
            let func = match (line, high) {
                (KeyLine::Dtr, true) => SETDTR,
                (KeyLine::Dtr, false) => CLRDTR,
                (KeyLine::Rts, true) => SETRTS,
                (KeyLine::Rts, false) => CLRRTS,
            };
            // SAFETY: la maniglia e' valida finche' vive `file`.
            unsafe { EscapeCommFunction(handle(&self.file), func) }.map_err(|e| format!("porta {}: linea non comandabile: {e}", self.name))
        }
    }

    impl super::KeyLink for LineKey {
        fn set(&mut self, down: bool) -> Result<(), String> {
            let line = self.line;
            self.drive(line, down)
        }
    }

    impl Drop for LineKey {
        fn drop(&mut self) {
            // il tasto non resta mai premuto
            let _ = self.drive(KeyLine::Dtr, false);
            let _ = self.drive(KeyLine::Rts, false);
        }
    }
}

#[cfg(not(windows))]
mod serial {
    use super::CwLineConfig;

    pub struct LineKey;

    pub fn open(_cfg: &CwLineConfig) -> Result<LineKey, String> {
        Err("la CW con le linee DTR/RTS e' disponibile solo su Windows".into())
    }

    impl super::KeyLink for LineKey {
        fn set(&mut self, _down: bool) -> Result<(), String> {
            Err("la CW con le linee DTR/RTS e' disponibile solo su Windows".into())
        }
    }
}

/// Una linea finta per le prove: ricorda ogni cambio (`true` = tasto premuto).
#[cfg(any(test, feature = "testing"))]
pub mod fake {
    use std::sync::{Arc, Mutex};

    use super::KeyLink;

    #[derive(Clone, Default)]
    pub struct FakeLine {
        pub changes: Arc<Mutex<Vec<(bool, std::time::Instant)>>>,
    }

    impl KeyLink for FakeLine {
        fn set(&mut self, down: bool) -> Result<(), String> {
            self.changes.lock().unwrap_or_else(|p| p.into_inner()).push((down, std::time::Instant::now()));
            Ok(())
        }
    }
}
