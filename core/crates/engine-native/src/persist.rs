//! Lo stato dei pulsanti e dei livelli si ricorda tra un avvio e l'altro: tutto cio' che si imposta resta impostato al riavvio
//! (`controls.json` nella cartella dei dati). Non si ricordano Monitora (parte sempre acceso) e Abilita Tx (parte sempre spento, scelta del proprietario del 2026-11-30).

use std::{io::Write, path::Path};

use crate::rig::SavedControls;

/// Gli interruttori da rimandare alla sequenza all'avvio, come se si fossero appena premuti. «AutoTX» acceso resta fuori: premerlo vuol dire
/// trasmettere (accende Abilita Tx e fa partire subito la sequenza, scelta del proprietario), e all'avvio non deve partire nessuna trasmissione
/// che l'operatore non ha chiesto (#136: Aurora chiamava CQ da sola a ogni apertura anche con Abilita Tx spento). Il suo stato acceso e' gia'
/// quello di fabbrica e il motore lo legge dagli interruttori; spento si rimanda, perche' non trasmette.
pub fn replayable_switches(switches: &std::collections::BTreeMap<String, bool>) -> Vec<(String, bool)> {
    switches.iter().filter(|(id, on)| !(id.as_str() == "auto_tx" && **on)).map(|(id, on)| (id.clone(), *on)).collect()
}

/// Legge lo stato salvato; un file assente o rovinato non e' un errore (si riparte dai valori di fabbrica).
pub fn load(path: &Path) -> Option<SavedControls> {
    let raw = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str::<SavedControls>(&raw) {
        Ok(saved) if saved.version == SavedControls::VERSION => Some(saved),
        Ok(_) => None,
        Err(e) => {
            tracing::warn!("{} non leggibile, si riparte dai valori di fabbrica: {e}", path.display());
            None
        }
    }
}

/// Scrive lo stato in modo atomico (file temporaneo e rinomina): un'interruzione non lascia un file a meta'.
pub fn save(path: &Path, saved: &SavedControls) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(saved).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

/// Il file del seme OTP del Fox, a parte da `controls.json`: e' un segreto (il campo `seed` si toglie dal pacchetto per l'assistenza).
pub const FOX_OTP_FILE: &str = "fox-otp.json";

/// La verifica OTP della Fox come si ricorda tra un avvio e l'altro (`OTPSeed` e `OTPinterval` che WSJT-X tiene nelle impostazioni).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FoxOtpFile {
    /// Seme TOTP di 16 caratteri base32; `None` = verifica spenta.
    #[serde(default)]
    pub seed: Option<String>,
    /// Ogni quanti periodi il Fox classico manda `CALL.123456`.
    #[serde(default = "one")]
    pub interval: u32,
}

fn one() -> u32 {
    1
}

/// Legge il seme OTP salvato; file assente o rovinato = verifica spenta.
pub fn load_fox_otp(path: &Path) -> Option<FoxOtpFile> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).map_err(|e| tracing::warn!("{} non leggibile: {e}", path.display())).ok()
}

/// Scrive il seme OTP (atomico come `save`).
pub fn save_fox_otp(path: &Path, otp: &FoxOtpFile) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(otp).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    #[test]
    fn all_avvio_autotx_acceso_non_si_rimanda_ma_spento_si() {
        let mut all = std::collections::BTreeMap::new();
        all.insert("auto_tx".to_string(), true);
        all.insert("autoseq".to_string(), true);
        all.insert("swl".to_string(), false);
        let v = replayable_switches(&all);
        assert!(!v.iter().any(|(id, _)| id == "auto_tx"), "AutoTX acceso non si rimanda: farebbe trasmettere all'avvio");
        assert!(v.contains(&("autoseq".to_string(), true)) && v.contains(&("swl".to_string(), false)));
        all.insert("auto_tx".to_string(), false);
        assert!(replayable_switches(&all).contains(&("auto_tx".to_string(), false)), "AutoTX spento si rimanda (non trasmette)");
    }

    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("aurora-persist-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("cartella");
        dir.join("controls.json")
    }

    #[test]
    fn what_is_saved_is_read_back() {
        let path = temp("roundtrip");
        let mut saved = SavedControls { version: SavedControls::VERSION, rx_df: 1138, tx_df: 1749, attenuation: 100, ..SavedControls::default() };
        saved.switches.insert("skip_tx1".into(), true);
        saved.levels.insert("20mFT8".into(), 150);
        save(&path, &saved).expect("scrive");
        assert_eq!(load(&path), Some(saved));
    }

    #[test]
    fn the_fox_otp_seed_is_read_back() {
        let path = temp("fox-otp").with_file_name(FOX_OTP_FILE);
        let otp = FoxOtpFile { seed: Some("JBSWY3DPEHPK3PXP".into()), interval: 3 };
        save_fox_otp(&path, &otp).expect("scrive");
        assert_eq!(load_fox_otp(&path), Some(otp));
        std::fs::write(&path, "{}").expect("scrive");
        assert_eq!(load_fox_otp(&path), Some(FoxOtpFile { seed: None, interval: 1 }));
    }

    #[test]
    fn a_missing_or_broken_file_means_factory_values() {
        let path = temp("broken");
        assert_eq!(load(&path), None);
        std::fs::write(&path, "{ non json").expect("scrive");
        assert_eq!(load(&path), None);
        std::fs::write(&path, r#"{"version":999}"#).expect("scrive");
        assert_eq!(load(&path), None, "una versione sconosciuta non si applica");
    }
}
