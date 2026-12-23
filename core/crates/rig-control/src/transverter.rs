//! Scostamento di frequenza per i transverter (VHF, UHF, microonde): la radio lavora su una frequenza intermedia (IF, per esempio
//! 144,100 MHz) e il transverter la porta sulla frequenza vera (per esempio 10 368,100 MHz) con il suo oscillatore locale (LO).
//!
//! Un solo punto di conversione, al confine fra la radio e il resto di Aurora (`CatService`): la radio parla IF, Aurora parla frequenza
//! operativa (display, bande, log, ADIF, spot, rapporti). Con l'interruttore spento tutto passa com'e' (identita').
//!
//! Segno: `operativa = LO + IF` (normale) oppure `operativa = LO - IF` (transverter con inversione, spettro rovesciato).

use serde::{Deserialize, Serialize};

use crate::RigError;

/// Quante righe (bande) si possono configurare al massimo.
pub const MAX_BANDS: usize = 16;

/// Oscillatore locale piu' alto accettato (Hz): 300 GHz.
pub const MAX_LO_HZ: u64 = 300_000_000_000;

/// Un transverter: la banda operativa, la banda della radio usata come IF, l'oscillatore locale e il segno.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TransverterBand {
    /// Banda operativa (nome canonico, per esempio `3cm`).
    pub band: String,
    /// Banda della radio usata come frequenza intermedia (per esempio `2m`).
    pub if_band: String,
    /// Oscillatore locale (Hz).
    pub lo_hz: u64,
    /// `true` = transverter con inversione: operativa = LO - IF.
    pub inverted: bool,
}

impl Default for TransverterBand {
    fn default() -> Self {
        TransverterBand { band: String::new(), if_band: "2m".into(), lo_hz: 0, inverted: false }
    }
}

impl TransverterBand {
    /// Dalla frequenza operativa a quella di IF da mandare alla radio.
    pub fn to_if(&self, operating_hz: u64) -> Result<u64, RigError> {
        let if_hz = if self.inverted { self.lo_hz.checked_sub(operating_hz) } else { operating_hz.checked_sub(self.lo_hz) };
        match if_hz {
            Some(hz) if hz > 0 => Ok(hz),
            _ => Err(RigError(format!(
                "transverter {}: {operating_hz} Hz non convertibile in IF con l'oscillatore locale {} Hz (frequenza negativa o nulla)",
                self.band, self.lo_hz
            ))),
        }
    }

    /// Dalla frequenza di IF letta dalla radio a quella operativa.
    pub fn to_operating(&self, if_hz: u64) -> Result<u64, RigError> {
        let op = if self.inverted { self.lo_hz.checked_sub(if_hz) } else { self.lo_hz.checked_add(if_hz) };
        match op {
            Some(hz) if hz > 0 => Ok(hz),
            _ => Err(RigError(format!(
                "transverter {}: IF {if_hz} Hz non convertibile con l'oscillatore locale {} Hz (frequenza negativa, nulla o troppo alta)",
                self.band, self.lo_hz
            ))),
        }
    }
}

/// La sezione «Transverter» delle impostazioni della radio. Spenta di fabbrica.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TransverterConfig {
    pub enabled: bool,
    pub bands: Vec<TransverterBand>,
    /// Il transverter «in uso» scelto a mano (banda operativa, per esempio `3cm`; vuoto = nessuno): la radio resta sulla IF e quel che si legge
    /// si converte subito, senza aspettare che l'operatore scelga una frequenza nella banda del transverter (#197).
    pub use_band: String,
}

impl TransverterConfig {
    /// Controlla le righe; l'errore e' un codice breve che l'interfaccia traduce.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.bands.len() > MAX_BANDS {
            return Err("bad_transverter");
        }
        for (i, b) in self.bands.iter().enumerate() {
            let known = |name: &str| crate::bands::BANDS.iter().any(|(n, _, _)| *n == name);
            if !known(&b.band) || !known(&b.if_band) || b.band == b.if_band {
                return Err("bad_transverter");
            }
            if b.lo_hz == 0 || b.lo_hz > MAX_LO_HZ {
                return Err("bad_transverter");
            }
            if self.bands[..i].iter().any(|o| o.band == b.band) {
                return Err("bad_transverter");
            }
        }
        Ok(())
    }

    /// La riga della banda `band`, se l'interruttore e' acceso.
    pub fn entry(&self, band: &str) -> Option<&TransverterBand> {
        if !self.enabled {
            return None;
        }
        self.bands.iter().find(|b| b.band == band)
    }

    /// Frequenza scelta dall'operatore (operativa) -> frequenza da scrivere alla radio e transverter in uso (`None` = radio diretta).
    /// Con l'interruttore spento, o su una banda senza transverter, la frequenza passa com'e'.
    pub fn outgoing(&self, operating_hz: u64) -> Result<(u64, Option<String>), RigError> {
        let Some(entry) = crate::bands::amateur_band(operating_hz).and_then(|band| self.entry(band)) else {
            return Ok((operating_hz, None));
        };
        let if_hz = entry.to_if(operating_hz)?;
        if crate::bands::amateur_band(if_hz) != Some(entry.if_band.as_str()) {
            return Err(RigError(format!(
                "transverter {}: la IF {if_hz} Hz cade fuori dalla banda {} della radio: controlla l'oscillatore locale e il segno",
                entry.band, entry.if_band
            )));
        }
        Ok((if_hz, Some(entry.band.clone())))
    }

    /// Frequenza letta dalla radio -> frequenza operativa, con il transverter in uso `active`. Se la radio non e' nella banda di IF di quel
    /// transverter (spostata a mano su un'altra banda) la frequenza passa com'e'.
    pub fn incoming(&self, active: Option<&str>, radio_hz: u64) -> Result<u64, RigError> {
        let Some(entry) = active.and_then(|band| self.entry(band)) else {
            return Ok(radio_hz);
        };
        if crate::bands::amateur_band(radio_hz) != Some(entry.if_band.as_str()) {
            return Ok(radio_hz);
        }
        entry.to_operating(radio_hz)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn x3cm(inverted: bool, lo_hz: u64) -> TransverterConfig {
        TransverterConfig { enabled: true, bands: vec![TransverterBand { band: "3cm".into(), if_band: "2m".into(), lo_hz, inverted }], ..Default::default() }
    }

    #[test]
    fn normal_sign_both_ways() {
        let c = x3cm(false, 10_224_000_000);
        assert_eq!(c.outgoing(10_368_100_000).unwrap(), (144_100_000, Some("3cm".into())));
        assert_eq!(c.incoming(Some("3cm"), 144_100_000).unwrap(), 10_368_100_000);
    }

    #[test]
    fn inverted_sign_both_ways() {
        // LO 10 512,2 MHz con inversione: 10 368,1 MHz <-> 144,1 MHz
        let c = x3cm(true, 10_512_200_000);
        assert_eq!(c.outgoing(10_368_100_000).unwrap(), (144_100_000, Some("3cm".into())));
        assert_eq!(c.incoming(Some("3cm"), 144_100_000).unwrap(), 10_368_100_000);
        // con l'inversione la IF sale quando la frequenza operativa scende
        assert_eq!(c.outgoing(10_368_000_000).unwrap().0, 144_200_000);
    }

    #[test]
    fn switched_off_is_identity() {
        let mut c = x3cm(false, 10_224_000_000);
        c.enabled = false;
        assert_eq!(c.outgoing(10_368_100_000).unwrap(), (10_368_100_000, None));
        assert_eq!(c.incoming(Some("3cm"), 144_100_000).unwrap(), 144_100_000);
        let empty = TransverterConfig::default();
        assert_eq!(empty.outgoing(14_074_000).unwrap(), (14_074_000, None));
        assert_eq!(empty.incoming(None, 14_074_000).unwrap(), 14_074_000);
    }

    #[test]
    fn other_bands_and_other_if_pass_through() {
        let c = x3cm(false, 10_224_000_000);
        // una banda senza transverter: la radio va diretta
        assert_eq!(c.outgoing(14_074_000).unwrap(), (14_074_000, None));
        assert_eq!(c.outgoing(144_174_000).unwrap(), (144_174_000, None));
        // radio diretta (nessun transverter in uso) e radio spostata a mano fuori dalla banda di IF
        assert_eq!(c.incoming(None, 144_100_000).unwrap(), 144_100_000);
        assert_eq!(c.incoming(Some("3cm"), 14_074_000).unwrap(), 14_074_000);
    }

    #[test]
    fn limits_give_clear_errors_not_panics() {
        // IF negativa: operativa sotto l'LO
        let c = x3cm(false, 10_400_000_000);
        assert!(c.outgoing(10_368_100_000).is_err());
        // LO sbagliato: la IF finisce fuori dalla banda della radio
        let c = x3cm(false, 10_000_000_000);
        assert!(c.outgoing(10_368_100_000).unwrap_err().0.contains("fuori dalla banda"));
        // inversione con IF piu' alta dell'LO
        let b = TransverterBand { band: "3cm".into(), if_band: "2m".into(), lo_hz: 100, inverted: true };
        assert!(b.to_operating(144_100_000).is_err());
        assert!(b.to_if(10_368_100_000).is_err());
        // somma che trabocca
        let b = TransverterBand { band: "3cm".into(), if_band: "2m".into(), lo_hz: u64::MAX, inverted: false };
        assert!(b.to_operating(1).is_err());
        // zero
        let b = TransverterBand { band: "3cm".into(), if_band: "2m".into(), lo_hz: 144_100_000, inverted: true };
        assert!(b.to_operating(144_100_000).is_err());
    }

    #[test]
    fn validation() {
        assert!(TransverterConfig::default().validate().is_ok());
        assert!(x3cm(false, 10_224_000_000).validate().is_ok());
        assert!(x3cm(false, 0).validate().is_err());
        assert!(x3cm(false, MAX_LO_HZ + 1).validate().is_err());
        let mut c = x3cm(false, 10_224_000_000);
        c.bands[0].band = "3 cm".into();
        assert!(c.validate().is_err());
        let mut c = x3cm(false, 10_224_000_000);
        c.bands.push(c.bands[0].clone());
        assert!(c.validate().is_err());
        let mut c = x3cm(false, 10_224_000_000);
        c.bands[0].if_band = "3cm".into();
        assert!(c.validate().is_err());
    }

    #[test]
    fn old_files_load_switched_off() {
        let c: TransverterConfig = serde_json::from_str("{}").unwrap();
        assert!(!c.enabled && c.bands.is_empty());
    }
}
