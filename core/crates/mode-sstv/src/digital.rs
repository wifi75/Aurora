//! SSTV digitale (HamDRM) nella stessa pagina dell'analogico, come in QSSTV: il modo si sceglie a mano (HamDRM non ha VIS).
//!
//! Il servizio non conosce il crate `mode-dsstv`: parla con un [`DigitalBackend`] che riceve e trasmette immagini intere (il
//! trasporto MOT, il JPEG2000 e il Reed-Solomon restano dietro il tratto). Finche' il ricevitore a flusso e il trasmettitore di
//! immagini di `mode-dsstv` non sono pronti si usa [`PendingDigital`], che non riceve nulla e rifiuta la trasmissione.
//!
//! Contratto sull'audio: **12 kHz in ingresso e 12 kHz in uscita**, mono, picco 1 (come il resto del servizio e [`crate::SstvTxPort`]).
//! L'adattatore vero dovra' convertire: `mode-dsstv` trasmette a 48 kHz e il suo ricevitore parte dall'audio a 48 kHz.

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
    /// Avanzamento del file in arrivo: segmenti ricevuti su quelli attesi (0 se non ancora noti), qualita' 0..1.
    Progress { received: u32, total: u32, quality: f32 },
    /// Immagine completa.
    Finished { image: RgbImage, call: Option<String>, quality: f32 },
    /// Segnale perso prima della fine.
    Lost,
}

/// Il ricevitore e il trasmettitore digitale visti dal servizio. Audio a 12 kHz (vedi il modulo).
pub trait DigitalBackend: Send {
    /// `true` se riceve davvero (l'implementazione provvisoria risponde `false`).
    fn rx_available(&self) -> bool;
    /// `true` se sa trasmettere.
    fn tx_available(&self) -> bool;
    /// Dimentica tutto (cambio di famiglia, annullamento, propria trasmissione).
    fn reset(&mut self);
    /// Un blocco di audio a 12 kHz; restituisce gli eventi nati da questo blocco.
    fn push(&mut self, samples: &[f32]) -> Vec<DigitalEvent>;
    /// L'onda a 12 kHz di un'immagine con le impostazioni e il nominativo (che viaggia nel FAC).
    fn encode(&self, image: &RgbImage, settings: DigitalSettings, call: &str) -> Result<Vec<f32>, String>;
}

/// Implementazione provvisoria: non riceve nulla e non trasmette. **Da sostituire** con l'adattatore di `mode-dsstv` quando ci
/// saranno il ricevitore a flusso e il trasmettitore di immagini (MOT, JPEG2000).
#[derive(Default)]
pub struct PendingDigital;

impl DigitalBackend for PendingDigital {
    fn rx_available(&self) -> bool {
        false
    }

    fn tx_available(&self) -> bool {
        false
    }

    fn reset(&mut self) {}

    fn push(&mut self, _samples: &[f32]) -> Vec<DigitalEvent> {
        Vec::new()
    }

    fn encode(&self, _image: &RgbImage, _settings: DigitalSettings, _call: &str) -> Result<Vec<f32>, String> {
        Err("trasmettitore digitale non ancora disponibile".into())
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
        assert!(!p.rx_available() && !p.tx_available());
        assert!(p.push(&[0.1; 1200]).is_empty());
        let img = RgbImage { width: 2, height: 2, data: vec![0; 12] };
        assert!(p.encode(&img, DigitalSettings::default(), "IU3ABC").is_err());
    }
}
