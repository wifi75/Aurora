//! SSTV digitale (HamDRM) nella stessa pagina dell'analogico, come in QSSTV: il modo si sceglie a mano (HamDRM non ha VIS).
//!
//! Il servizio non conosce il crate `mode-dsstv`: parla con un [`DigitalBackend`] che riceve e trasmette immagini intere (il
//! trasporto MOT, il JPEG2000 e il Reed-Solomon restano dietro il tratto). Finche' il ricevitore a flusso e il trasmettitore di
//! immagini non sono installati si usa [`PendingDigital`], che non riceve nulla e rifiuta la trasmissione.
//!
//! Contratto sull'audio: **12 kHz in ingresso e 12 kHz in uscita**, mono, picco 1 (come il resto del servizio e [`crate::SstvTxPort`]).
//! L'adattatore vero (crate `sstv-hamdrm`) converte: `mode-dsstv` trasmette a 48 kHz e il suo ricevitore parte dall'audio a 48 kHz.
//!
//! Blocchi: `push` lavora sul thread di ricezione del servizio (il solo che tiene il mutex del ricevitore); la codifica passa da un
//! [`DigitalEncoder`] a parte, preso con un lock breve e usato senza lock, cosi' `snapshot()` e la ricezione non aspettano mai la
//! compressione JPEG2000 ne' il calcolo dell'onda.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::RgbImage;

/// Id del modo digitale nella cronologia e nella richiesta di trasmissione.
pub const DIGITAL_MODE_ID: &str = "hamdrm";

/// Famiglia della pagina SSTV: analogico (VIS, Martin, Scottie...) o digitale (HamDRM).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SstvFamily {
    #[default]
    Analog,
    Digital,
}

/// Robustezza HamDRM: A (piu' veloce), B (normale), E (piu' robusta, per il DX).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Robustness {
    A,
    #[default]
    B,
    E,
}

/// Banda occupata: stretta (~2,3 kHz, SO_0) o larga (~2,5 kHz, SO_1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bandwidth {
    Narrow,
    #[default]
    Wide,
}

/// Impostazioni della trasmissione digitale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DigitalSettings {
    pub robustness: Robustness,
    pub bandwidth: Bandwidth,
}

/// Quello che il ricevitore digitale racconta al servizio.
#[derive(Clone, Debug, PartialEq)]
pub enum DigitalEvent {
    /// Segnale agganciato: robustezza e banda lette dal FAC, nominativo se gia' noto.
    Locked { robustness: Robustness, bandwidth: Bandwidth, call: Option<String> },
    /// Avanzamento del file in arrivo: segmenti ricevuti su quelli attesi (0 se non ancora noti), mancanti, qualita' 0..1.
    Progress { received: u32, total: u32, missing: u32, quality: f32 },
    /// Immagine finita: `complete` falso per la parte ricevuta di un file rimasto a meta'.
    Finished { image: RgbImage, call: Option<String>, quality: f32, complete: bool },
    /// File rimasto incompleto a fine trasmissione: segmenti mancanti (indici) e testo del BSR da mandare al corrispondente.
    Incomplete { missing: Vec<u32>, total: u32, bsr: String },
    /// Segnale perso prima della fine.
    Lost,
}

/// Il trasmettitore digitale: puo' lavorare a lungo (secondi), percio' si usa fuori da ogni lock del servizio. Audio a 12 kHz.
pub trait DigitalEncoder: Send + Sync {
    /// L'onda di un'immagine con le impostazioni e il nominativo (che viaggia nel FAC).
    fn encode(&self, image: &RgbImage, settings: DigitalSettings, call: &str) -> Result<Vec<f32>, String>;
    /// L'onda di un file qualunque (per esempio il BSR `bsr.bin`).
    fn encode_file(&self, name: &str, data: &[u8], settings: DigitalSettings, call: &str) -> Result<Vec<f32>, String>;
}

/// Il ricevitore e il trasmettitore digitale visti dal servizio. Audio a 12 kHz (vedi il modulo).
pub trait DigitalBackend: Send {
    /// `true` se riceve davvero (l'implementazione provvisoria risponde `false`).
    fn rx_available(&self) -> bool;
    /// Il trasmettitore, se c'e' (`None` = non sa trasmettere).
    fn encoder(&self) -> Option<Arc<dyn DigitalEncoder>>;
    /// Dimentica tutto (cambio di famiglia, annullamento, propria trasmissione).
    fn reset(&mut self);
    /// Un blocco di audio a 12 kHz; restituisce gli eventi nati da questo blocco.
    fn push(&mut self, samples: &[f32]) -> Vec<DigitalEvent>;
}

/// Implementazione provvisoria: non riceve nulla e non trasmette. Il programma installa l'adattatore di `mode-dsstv` (crate
/// `sstv-hamdrm`); questa resta per le prove e per chi usa il servizio da solo.
#[derive(Default)]
pub struct PendingDigital;

impl DigitalBackend for PendingDigital {
    fn rx_available(&self) -> bool {
        false
    }

    fn encoder(&self) -> Option<Arc<dyn DigitalEncoder>> {
        None
    }

    fn reset(&mut self) {}

    fn push(&mut self, _samples: &[f32]) -> Vec<DigitalEvent> {
        Vec::new()
    }
}

/// Misure dell'immagine trasmessa in digitale (come EasyPal e QSSTV propongono di solito: 320x240).
pub const DIGITAL_WIDTH: u32 = 320;
pub const DIGITAL_HEIGHT: u32 = 240;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_impostazioni_si_leggono_e_si_scrivono_in_minuscolo() {
        let s = DigitalSettings { robustness: Robustness::E, bandwidth: Bandwidth::Narrow };
        let j = serde_json::to_string(&s).expect("json");
        assert_eq!(j, r#"{"robustness":"E","bandwidth":"narrow"}"#);
        assert_eq!(serde_json::to_string(&SstvFamily::Digital).expect("json"), r#""digital""#);
        let back: DigitalSettings = serde_json::from_str("{}").expect("vuoto");
        assert_eq!(back, DigitalSettings::default());
    }

    #[test]
    fn il_provvisorio_non_riceve_e_non_trasmette() {
        let mut p = PendingDigital;
        assert!(!p.rx_available() && p.encoder().is_none());
        assert!(p.push(&[0.1; 1200]).is_empty());
    }
}
