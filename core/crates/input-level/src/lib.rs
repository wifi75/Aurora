//! Livello dell'ingresso audio. JTDX non ha un controllo dell'ingresso e un ingresso saturo rovina i decode, cosi' qui si
//! regola il volume di registrazione di Windows del dispositivo, a mano o con la regolazione automatica (AUTO): scende subito
//! se il segnale satura, sale piano se resta debole. Mai durante la trasmissione e mai su un ingresso muto.
//!
//! Le regole sono scritte da zero a partire dalle idee del confronto con Decodium (`docs/confronto-decodium.md`).

mod auto;

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use audio_spectrum::InputEndpoint;
use aurora_core::{AudioLevel, Event};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

pub use auto::AutoGain;

#[derive(Debug, PartialEq, Eq)]
pub enum InputLevelError {
    /// La percentuale non e' tra 0 e 100.
    BadValue,
    /// Il dispositivo non risponde o non si lascia regolare.
    Device(String),
}

impl std::fmt::Display for InputLevelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InputLevelError::BadValue => write!(f, "il volume deve essere tra 0 e 100"),
            InputLevelError::Device(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for InputLevelError {}

/// Cio' che si sa fare con il volume di un ingresso: lo e' Windows, nelle prove un finto.
pub trait VolumeControl: Send + Sync {
    fn name(&self) -> String;
    fn volume(&self) -> Result<f32, String>;
    fn set_volume(&self, value: f32) -> Result<(), String>;
}

impl VolumeControl for InputEndpoint {
    fn name(&self) -> String {
        InputEndpoint::name(self).to_string()
    }

    fn volume(&self) -> Result<f32, String> {
        InputEndpoint::volume(self).map_err(|e| e.to_string())
    }

    fn set_volume(&self, value: f32) -> Result<(), String> {
        InputEndpoint::set_volume(self, value).map_err(|e| e.to_string())
    }
}

/// Lo stato che l'interfaccia mostra.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InputStatus {
    pub device: String,
    /// Volume di registrazione di Windows, 0-100.
    pub volume_pct: u8,
    pub auto: bool,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Saved {
    auto: bool,
}

struct State {
    auto: bool,
    gain: AutoGain,
    transmitting: bool,
}

pub struct InputLevelService {
    /// Il dispositivo regolato: segue l'ingresso scelto nella scheda Audio (`set_control`).
    control: Mutex<Arc<dyn VolumeControl>>,
    path: PathBuf,
    state: Mutex<State>,
    /// Un modo con segnale continuo (SSTV) e' in ascolto: la regolazione automatica sta ferma, come in trasmissione.
    held: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn to_pct(volume: f32) -> u8 {
    (audio_spectrum::clamp_unit(volume) * 100.0).round() as u8
}

impl InputLevelService {
    /// Apre il servizio sul dispositivo dato; la scelta AUTO si ricorda in `path`.
    pub fn open(control: Arc<dyn VolumeControl>, path: &Path) -> Arc<InputLevelService> {
        let saved: Saved = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Arc::new(InputLevelService { control: Mutex::new(control), path: path.to_path_buf(), state: Mutex::new(State { auto: saved.auto, gain: AutoGain::new(), transmitting: false }), held: AtomicBool::new(false) })
    }

    fn control(&self) -> Arc<dyn VolumeControl> {
        Arc::clone(&lock(&self.control))
    }

    /// Da ora il volume regolato e' quello di un altro dispositivo (l'ingresso e' stato cambiato dalla scheda Audio). La regolazione automatica riparte da capo.
    pub fn set_control(&self, control: Arc<dyn VolumeControl>) {
        *lock(&self.control) = control;
        lock(&self.state).gain = AutoGain::new();
    }

    pub fn status(&self) -> Result<InputStatus, InputLevelError> {
        let volume = self.control().volume().map_err(InputLevelError::Device)?;
        Ok(InputStatus { device: self.control().name(), volume_pct: to_pct(volume), auto: lock(&self.state).auto })
    }

    /// Imposta il volume a mano (0-100): da quel momento la regolazione automatica e' spenta, come in Decodium.
    pub fn set_volume_pct(&self, pct: f64) -> Result<(), InputLevelError> {
        if !pct.is_finite() || !(0.0..=100.0).contains(&pct) {
            return Err(InputLevelError::BadValue);
        }
        self.control().set_volume((pct / 100.0) as f32).map_err(InputLevelError::Device)?;
        self.set_auto(false);
        Ok(())
    }

    pub fn set_auto(&self, on: bool) {
        {
            let mut state = lock(&self.state);
            if state.auto != on {
                state.gain = AutoGain::new();
            }
            state.auto = on;
        }
        if let Err(e) = std::fs::write(&self.path, serde_json::to_string(&Saved { auto: on }).unwrap_or_default()) {
            tracing::warn!("scelta AUTO del livello di ingresso non salvata: {e}");
        }
    }

    /// Una misura dell'audio: con AUTO acceso puo' cambiare il volume. Restituisce il nuovo volume (0-1) se l'ha cambiato.
    pub fn on_level(&self, level: &AudioLevel, now_ms: u64) -> Option<f32> {
        if self.held.load(Ordering::Relaxed) {
            return None;
        }
        let transmitting = {
            let state = lock(&self.state);
            if !state.auto {
                return None;
            }
            state.transmitting
        };
        let volume = self.control().volume().ok()?;
        let wanted = lock(&self.state).gain.on_level(level, volume, now_ms, transmitting)?;
        match self.control().set_volume(wanted) {
            Ok(()) => {
                tracing::info!("livello di ingresso: volume di registrazione {} % -> {} %", to_pct(volume), to_pct(wanted));
                Some(wanted)
            }
            Err(e) => {
                tracing::warn!("regolazione automatica del livello non riuscita: {e}");
                None
            }
        }
    }

    /// Con l'ascolto SSTV acceso il volume non si tocca: l'immagine dura minuti e ogni scalino cambia il livello a meta' riga
    /// (rapporto #218: oltre nove cambi al minuto durante la ricezione, e ogni interruzione veniva subito dopo uno scalino).
    pub fn set_held(&self, on: bool) {
        self.held.store(on, Ordering::Relaxed);
    }

    pub fn set_transmitting(&self, on: bool) {
        lock(&self.state).transmitting = on;
    }

    /// Ascolta le misure e lo stato della stazione e applica la regolazione automatica.
    pub fn spawn_auto(self: &Arc<Self>, mut events: broadcast::Receiver<Event>) {
        let service = Arc::clone(self);
        tokio::spawn(async move {
            let start = Instant::now();
            let mut lag = aurora_core::lag::LagWatch::new("regolazione del livello d'ingresso");
            loop {
                match events.recv().await {
                    Ok(Event::AudioLevel(level)) => {
                        let now_ms = start.elapsed().as_millis() as u64;
                        let service = Arc::clone(&service);
                        // la chiamata a Windows e' bloccante
                        let _ = tokio::task::spawn_blocking(move || service.on_level(&level, now_ms)).await;
                    }
                    Ok(Event::Status(status)) => service.set_transmitting(status.transmitting),
                    Ok(_) => {}
                    Err(broadcast::error::RecvError::Lagged(n)) => lag.lost(n),
                    Err(broadcast::error::RecvError::Closed) => return,
                }
            }
        });
    }
}

#[cfg(test)]
mod tests;
