//! Configurazione del CAT e profili salvati: il file `radio.json` nella cartella dei dati. Niente segreti ne' nominativi: solo
//! scelte tecniche (modello, porta, velocita', PTT). Schema e regole nell'analisi `docs/analisi-decodium-cat.md`.

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};

use crate::{hamlib::RigctldConfig, RigError};

/// Come si comanda la radio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    /// Hamlib tramite `rigctld`: oltre 300 modelli.
    #[default]
    Hamlib,
    /// OmniRig (Windows), il percorso storico di Aurora.
    Omnirig,
    /// TCI (Expert Electronics) su WebSocket: SunSDR/ExpertSDR, ANAN con Thetis e le altre SDR che lo parlano.
    Tci,
    /// FT-991(A) Link: il programma che tiene la porta COM delle Yaesu FT-991/FT-991A e riceve i comandi CAT su UDP.
    Ft991link,
    /// Cat4OM (Log4OM): client nativo del Control Port, la radio si divide con Log4OM e gli altri programmi collegati.
    Cat4om,
    /// Ham Radio Deluxe (HRD Rig Control): server TCP di HRD, dialetti v5 e v4.
    Hrd,
    /// Nessuna radio comandata: la frequenza si cambia a mano (le bande muovono solo quella di Aurora).
    None,
}

/// I collegamenti che sanno scrivere il modo di uno spot del DX Cluster (#175): Hamlib, Cat4OM, TCI e OmniRig. FT-991(A) Link e Ham Radio
/// Deluxe no (l'interfaccia nasconde l'opzione).
pub fn writes_spot_radio_mode(backend: Backend) -> bool {
    matches!(backend, Backend::Hamlib | Backend::Cat4om | Backend::Tci | Backend::Omnirig)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Handshake {
    /// Quello predefinito del modello.
    #[default]
    Default,
    None,
    Xonxoff,
    Hardware,
}

/// Metodo del PTT: via CAT, linee DTR o RTS di una porta, oppure VOX (nessun comando).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PttMethod {
    #[default]
    Cat,
    Dtr,
    Rts,
    Vox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitMode {
    /// La radio resta in simplex.
    #[default]
    None,
    /// Split vero della radio (VFO di trasmissione spostato).
    Rig,
    /// Simplex con la frequenza spostata solo durante la trasmissione.
    Emulate,
}

/// Il modo che Aurora scrive nella radio a ogni cambio di frequenza (richiesta #129: come «Mode» di WSJT-X e JTDX). I nomi salvati di
/// `none`, `usb` e `data` sono quelli di sempre: i file vecchi si leggono uguali.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CatMode {
    /// Non si tocca il modo scelto sulla radio.
    #[default]
    #[serde(rename = "none")]
    None,
    #[serde(rename = "usb")]
    Usb,
    /// USB dati (`PKTUSB` per Hamlib, DATA-U delle Yaesu, USB-D delle Icom).
    #[serde(rename = "data")]
    Data,
    #[serde(rename = "lsb")]
    Lsb,
    /// LSB dati (`PKTLSB` per Hamlib, DATA-L delle Yaesu, LSB-D delle Icom).
    #[serde(rename = "data_lsb")]
    DataLsb,
    /// CW (CW-U delle Yaesu).
    #[serde(rename = "cw")]
    Cw,
    /// CW inverso (`CWR` per Hamlib, CW-L delle Yaesu).
    #[serde(rename = "cw_r")]
    CwR,
    /// RTTY (RTTY-L delle Yaesu: la banda laterale normale della RTTY).
    #[serde(rename = "rtty")]
    Rtty,
    /// RTTY inverso (`RTTYR` per Hamlib, RTTY-U delle Yaesu).
    #[serde(rename = "rtty_r")]
    RttyR,
    /// FM (richiesta #180: SSTV e dati sui 2 m FM).
    #[serde(rename = "fm")]
    Fm,
    /// FM dati (`PKTFM` per Hamlib, DATA-FM delle Yaesu FT-991/FTDX, FM-D delle Icom dove esiste).
    #[serde(rename = "data_fm")]
    DataFm,
}

impl CatMode {
    /// Il nome del modo per Hamlib.
    pub fn hamlib_name(self) -> Option<&'static str> {
        match self {
            CatMode::None => None,
            CatMode::Usb => Some("USB"),
            CatMode::Data => Some("PKTUSB"),
            CatMode::Lsb => Some("LSB"),
            CatMode::DataLsb => Some("PKTLSB"),
            CatMode::Cw => Some("CW"),
            CatMode::CwR => Some("CWR"),
            CatMode::Rtty => Some("RTTY"),
            CatMode::RttyR => Some("RTTYR"),
            CatMode::Fm => Some("FM"),
            CatMode::DataFm => Some("PKTFM"),
        }
    }
}

/// Il modo da scrivere adesso: quello di «Modo per il CW» se Aurora e' in CW (pagina dei modi testuali in CW, WinKeyer) e la scelta non e'
/// «Non cambiare»; altrimenti quello dei modi digitali, come prima della richiesta #129 (con il CW su «Non cambiare» nulla cambia).
pub fn active_cat_mode(digital: CatMode, cw: CatMode, cw_active: bool) -> CatMode {
    if cw_active && cw != CatMode::None { cw } else { digital }
}

/// I tratti dove l'FM e' il modo previsto (richiesta #180), in Hz, estremi compresi. 10 m dal piano HF IARU Regione 1 (2020: FM simplex
/// 29200-29300, ingresso ripetitori, chiamata, simplex e uscita ripetitori 29520-29700); 6 m, 2 m e 70 cm dal Band Plan ARI (FM simplex e
/// gateway 50540-50580, ingresso ripetitori FM/DV 51210-51390, simplex 51410-51590, uscita 51810-51990; 2 m ingresso ripetitori da 144962,5
/// a 145193,5, FM/DV simplex e uscita ripetitori 145206-145793,5; 70 cm uscita 430025-430375, ingresso 431225-431975, uscita 432825-433200,
/// simplex 433400-433587,5). Fuori: i tratti «tutti i modi», satelliti (145194, 145800-146000), MGM/APRS (144800) e il 4 m, che nel piano
/// non ha tratti FM propri.
const FM_SEGMENTS_HZ: &[(u64, u64)] = &[
    (29_200_000, 29_300_000),
    (29_520_000, 29_700_000),
    (50_540_000, 50_580_000),
    (51_210_000, 51_390_000),
    (51_410_000, 51_590_000),
    (51_810_000, 51_990_000),
    (144_962_500, 145_193_500),
    (145_206_000, 145_793_500),
    (430_025_000, 430_375_000),
    (431_225_000, 431_975_000),
    (432_825_000, 433_200_000),
    (433_400_000, 433_587_500),
];

/// La frequenza di chiamata SSTV di 2 m (144.500, centro di attivita' SSTV del piano IARU Regione 1), trattata come FM solo per USB dati
/// (#188): sta in un tratto «tutti i modi» fuori da [`FM_SEGMENTS_HZ`], ma chi sceglie 144.500 dal menu della pagina SSTV la' fa SSTV in FM.
/// Solo il canale (+-5 kHz), senza toccare il resto dei tratti; l'ISS (145.800, satelliti) resta fuori come prima. Il 432.500 non c'e':
/// nessun menu di Aurora lo usa (decisione del proprietario, #188).
const FM_CHANNELS_HZ: &[u64] = &[144_500_000];
const FM_CHANNEL_HALF_WIDTH_HZ: u64 = 5_000;

/// La frequenza cade in un tratto FM del piano di banda?
pub fn in_fm_segment(hz: u64) -> bool {
    FM_SEGMENTS_HZ.iter().any(|&(lo, hi)| (lo..=hi).contains(&hz))
}

/// La frequenza cade su un canale di chiamata SSTV (144.500 +-5 kHz)?
pub fn in_fm_channel(hz: u64) -> bool {
    FM_CHANNELS_HZ.iter().any(|&c| hz.abs_diff(c) <= FM_CHANNEL_HALF_WIDTH_HZ)
}

/// «Modo FM dati automatico sulle frequenze FM» (richiesta #180, spento di fabbrica): con l'opzione accesa e la frequenza in un tratto FM,
/// USB dati e LSB dati diventano FM dati, USB e LSB diventano FM. Gli altri modi (CW, RTTY, FM, «Non toccare») restano come sono: con
/// «Non toccare» non si scrive niente nemmeno sulle frequenze FM. `has_data_fm = false` (TCI, OmniRig, radio senza FM dati) da' l'FM.
/// Sul canale SSTV 144.500 (#188) cambia solo USB dati: USB, LSB, LSB dati e il resto restano come scelti (Aurora non impone il modo).
pub fn auto_fm_cat_mode(chosen: CatMode, dial_hz: Option<u64>, enabled: bool, has_data_fm: bool) -> CatMode {
    if !enabled {
        return chosen;
    }
    let Some(hz) = dial_hz else { return chosen };
    if !in_fm_segment(hz) {
        if in_fm_channel(hz) && chosen == CatMode::Data {
            return if has_data_fm { CatMode::DataFm } else { CatMode::Fm };
        }
        return chosen;
    }
    match chosen {
        CatMode::Data | CatMode::DataLsb if has_data_fm => CatMode::DataFm,
        CatMode::Data | CatMode::DataLsb | CatMode::Usb | CatMode::Lsb => CatMode::Fm,
        other => other,
    }
}

/// Il modo da scrivere adesso con l'opzione FM automatica: solo sulla strada dei modi digitali (in CW con «Modo per il CW» scelto non cambia).
pub fn effective_cat_mode(digital: CatMode, cw: CatMode, cw_active: bool, fm_auto: bool, dial_hz: Option<u64>, has_data_fm: bool) -> CatMode {
    if cw_active && cw != CatMode::None {
        cw
    } else {
        auto_fm_cat_mode(digital, dial_hz, fm_auto, has_data_fm)
    }
}

/// I modi di Aurora che sulla radio vogliono USB dati (richiesta #173): i modi del motore (FT8, FT4, JT65, JT9, JT4, Q65, MSK144, FST4,
/// FST4W, WSPR) e i modi testuali in banda laterale (PSK, Olivia, Contestia, MFSK, Thor, Domino, FSQ, JS8). Non lo vogliono CW e RTTY
/// (hanno il loro modo sulla radio), SSTV, DRM e WEFAX (si usano anche in FM o in USB/LSB scelti dall'operatore) e tutto il resto.
pub fn aurora_mode_wants_data(mode: &str) -> bool {
    let m = mode.trim().to_uppercase();
    if crate::modes::button_id(&m).is_some() {
        return true;
    }
    ["PSK", "BPSK", "QPSK", "OLIVIA", "CONTESTIA", "MFSK", "THOR", "DOMINO", "FSQ", "JS8"].iter().any(|p| m.starts_with(p))
}

/// «Passando a un modo digitale, metti la radio in USB dati» (richiesta #173): il modo da scrivere al cambio di modo di Aurora, oppure `None`
/// (opzione spenta, modo di Aurora che non vuole USB dati, oppure «Modo» gia' scelto: allora Aurora scrive gia' quello a ogni cambio di
/// frequenza e non lo si contraddice). Sulle frequenze FM con l'FM automatico (#180) vale la sua scelta (FM dati o FM).
pub fn data_mode_target(enabled: bool, chosen: CatMode, aurora_mode: &str, dial_hz: Option<u64>, fm_auto: bool, has_data_fm: bool) -> Option<CatMode> {
    if !enabled || chosen != CatMode::None || !aurora_mode_wants_data(aurora_mode) {
        return None;
    }
    Some(auto_fm_cat_mode(CatMode::Data, dial_hz, fm_auto, has_data_fm))
}

/// Tutto cio' che serve per collegare una radio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RigConfig {
    pub backend: Backend,
    /// Numero del modello di Hamlib (0 = nessuna scelta ancora).
    pub model: u32,
    /// Nome mostrato («Yaesu FT-2000»).
    pub rig_name: String,
    /// Porta seriale (`COM3`) oppure `host:porta` per le radio di rete.
    pub port: String,
    /// Velocita' in baud; 0 = quella del modello.
    pub baud: u32,
    /// 0 = predefiniti del modello, altrimenti 7 o 8.
    pub data_bits: u8,
    /// 0 = predefiniti del modello, altrimenti 1 o 2.
    pub stop_bits: u8,
    pub handshake: Handshake,
    /// Forza la linea DTR (`Some(true)` alta, `Some(false)` bassa); `None` = regola di sicurezza.
    pub force_dtr: Option<bool>,
    pub force_rts: Option<bool>,
    pub ptt: PttMethod,
    /// Porta del PTT per DTR/RTS; vuota = la stessa del CAT.
    pub ptt_port: String,
    pub split: SplitMode,
    /// «Modo per FT8/FT4 e gli altri modi digitali».
    pub cat_mode: CatMode,
    /// «Modo per il CW»: vale quando Aurora e' in CW (pagina dei modi testuali in CW, WinKeyer). `None` (di fabbrica) = come i modi digitali,
    /// cioe' il comportamento di prima.
    pub cw_mode: CatMode,
    /// «Sulle frequenze FM scrivi FM dati invece di USB dati» (richiesta #180): spento di fabbrica; acceso, dove il modo scelto si scrive gia'
    /// (cambio di frequenza, collegamento, CW) sulle frequenze FM del piano di banda va FM dati (o FM), vedi [`auto_fm_cat_mode`].
    pub fm_auto: bool,
    /// «Passando a un modo digitale, metti la radio in USB dati» (richiesta #173): spento di fabbrica (Aurora non scrive il modo da sola); acceso,
    /// con «Modo» su «Non cambiare», al cambio di modo di Aurora verso un modo digitale la radio passa a USB dati se non c'e' gia', vedi
    /// [`data_mode_target`]. Mai all'avvio, alla chiusura o al cambio di banda, mai in trasmissione.
    pub data_mode_on_digital: bool,
    /// Indirizzo CI-V delle Icom; 0 = quello del modello.
    pub civ_address: u8,
    /// Intervallo di lettura (s); per le seriali non scende sotto 2.
    pub poll_secs: u32,
    /// Collega la radio da solo all'avvio di Aurora (spento di base: la trasmissione non parte mai senza che lo si sia scelto).
    pub auto_connect: bool,
    /// Indicatore salvato: l'accensione automatica di `auto_connect` al primo collegamento riuscito e' gia' stata fatta (una volta sola),
    /// cosi' chi poi la spegne la ritrova spenta.
    pub auto_connect_offered: bool,
    /// «Condividi la radio»: `rigctld` ascolta (solo su questo PC, 127.0.0.1) sulla porta fissa `share_port` invece che su una a caso,
    /// cosi' Log4OM2, GridTracker, JTDX e gli altri si collegano ad Aurora come a una radio «Hamlib NET rigctl».
    pub share_enabled: bool,
    pub share_port: u16,
    /// «Leggi anche gli altri dati della radio»: preamplificatore, AGC, NB/NR, guadagni, RIT/XIT, secondo VFO... a turno, in ricezione.
    /// Spento di base: sulle seriali lente occupa la porta.
    pub read_extras: bool,
    /// «Accendi» di JTDX (`RigPower`): accende la radio via CAT (`\set_powerstat 1`) al primo collegamento dopo l'avvio di Aurora.
    pub power_on: bool,
    /// «Spegni» di JTDX (`RigPower_off`): spegne la radio via CAT (`\set_powerstat 0`) alla chiusura di Aurora (non al cambio di radio).
    pub power_off: bool,
    /// «All'avvio riporta la radio all'ultima frequenza e al modo dell'ultima volta»: SPENTO di base dal 2026-11-29 (il proprietario: chi usa anche
    /// altri programmi non vuole che Aurora ricordi e imponga il suo ultimo stato); spento, Aurora non sposta la radio all'avvio e legge soltanto
    /// dov'e'. Chiave nuova: le copie con la scelta vecchia (acceso di fabbrica) ripartono da spento.
    #[serde(rename = "restore_on_start_v2")]
    pub restore_on_start: bool,
    /// «Ricorda la potenza scelta in Aurora e rimettila al collegamento»: spento di base; acceso, la potenza scelta con + e − si salva e si riscrive alla
    /// radio a ogni collegamento (senza, Aurora non scrive mai la potenza da sola).
    pub remember_power: bool,
    /// «Alla chiusura riporta la radio com'era prima di aprire Aurora»: SPENTO di base dal 2026-11-29 (il proprietario non capiva perche' la radio
    /// cambiasse frequenza chiudendo Aurora); acceso, alla chiusura la radio torna sulla frequenza e nel modo
    /// che aveva quando Aurora l'ha trovata (solo con Hamlib).
    // chiave nuova: le copie con la scelta vecchia (acceso di fabbrica) ripartono dal nuovo valore di base, spento
    #[serde(rename = "restore_on_exit_v2")]
    pub restore_on_exit: bool,
    /// «In trasmissione leggi la potenza»: acceso di base. Su alcune radio (Kenwood TS-850 e simili) ogni lettura di un misuratore diverso fa cambiare
    /// alla radio il selettore del suo strumento, con il «clic» del relais (segnalazione #77): spegnendone una si legge una cosa sola.
    pub read_tx_power: bool,
    /// «In trasmissione leggi il ROS»: acceso di base. Spento, la protezione che ferma la trasmissione con ROS alto non ha il dato e non scatta.
    pub read_tx_swr: bool,
    /// «In trasmissione leggi anche l'ALC»: spento di base (e' un misuratore in piu' che, su alcune radio, fa cambiare lo strumento al selettore). Il valore compare nel
    /// campo ALC del display della radio (solo con Hamlib).
    pub read_tx_alc: bool,
    /// «PTT dati (audio posteriore/USB)»: spento di base. Acceso, il PTT parte come «dati» (rigctld `T 3`, `RIG_PTT_ON_DATA`) e la radio usa l'audio
    /// del connettore dati o USB invece del microfono: come «Rear/Data» di WSJT-X, che lo fa solo per le radio che Hamlib dichiara mic/dati (TS-890S...).
    pub ptt_data: bool,
    /// Indirizzo `host:porta` del server TCI (con il backend TCI); vuoto = quello di base, `127.0.0.1:40001`.
    pub tci_address: String,
    /// Il ricevitore della SDR comandato via TCI: 0 = RX1, 1 = RX2 («TCI Client RX1» / «TCI Client RX2» di WSJT-X).
    pub tci_receiver: u8,
    /// Indirizzo host:porta del server UDP di FT-991(A) Link; vuoto = quello di base, 127.0.0.1:50001.
    pub ft991_address: String,
    /// La radio di OmniRig comandata: 1 (Rig1) o 2 (Rig2), per chi ha due radio in OmniRig.
    pub omnirig_rig: u8,
    /// Indirizzo `host:porta` della porta di gestione di Cat4OM (di base `127.0.0.1:17300`): da li' Aurora scopre i gruppi e la loro porta
    /// Control, come Decodium.
    pub cat4om_management: String,
    /// Il gruppo di Cat4OM (`id` o nome); vuoto = scoperta automatica (il gruppo con la radio scritta, altrimenti il primo in funzione).
    pub cat4om_group: String,
    /// Indirizzo `host:porta` del Control Port del gruppo scritto a mano; vuoto = quello scoperto dalla gestione. Il vecchio valore di base
    /// `127.0.0.1:17301` dei file salvati fino alla 0.11.237 diventa vuoto una volta sola all'apertura (vedi [`RigConfig::migrate`]).
    pub cat4om_address: String,
    /// La chiave del gruppo di Cat4OM (vuota se il gruppo non la chiede): va solo nella prova SHA-256 dell'`hello`, mai nei registri.
    pub cat4om_key: String,
    /// La radio del gruppo (`radioId` o nome); vuoto = la prima collegata.
    pub cat4om_radio: String,
    /// Host del server di Ham Radio Deluxe; vuoto = quello di base, 127.0.0.1.
    pub hrd_host: String,
    /// Porta TCP del server di Ham Radio Deluxe; 0 = quella di base, 7809.
    pub hrd_port: u16,
    /// La radio di HRD (indice o nome); vuoto = la prima dell'elenco.
    pub hrd_radio: String,
    /// Scostamento di frequenza per i transverter (spento di fabbrica): vedi `transverter`.
    pub transverter: crate::transverter::TransverterConfig,
}

/// Porta TCP di `rigctld` di base (quella che i programmi propongono per «Hamlib NET rigctl»).
pub const DEFAULT_SHARE_PORT: u16 = 4532;

impl Default for RigConfig {
    fn default() -> Self {
        RigConfig {
            backend: Backend::Hamlib,
            model: 0,
            rig_name: String::new(),
            port: String::new(),
            baud: 0,
            data_bits: 0,
            stop_bits: 0,
            handshake: Handshake::Default,
            force_dtr: None,
            force_rts: None,
            ptt: PttMethod::Cat,
            ptt_port: String::new(),
            split: SplitMode::None,
            cat_mode: CatMode::None,
            cw_mode: CatMode::None,
            fm_auto: false,
            data_mode_on_digital: false,
            civ_address: 0,
            poll_secs: 2,
            auto_connect: false,
            auto_connect_offered: false,
            read_extras: false,
            share_enabled: false,
            share_port: DEFAULT_SHARE_PORT,
            power_on: false,
            power_off: false,
            restore_on_start: false,
            remember_power: false,
            restore_on_exit: false,
            read_tx_power: true,
            read_tx_swr: true,
            read_tx_alc: false,
            ptt_data: false,
            tci_address: crate::tci::DEFAULT_TCI_ADDRESS.to_string(),
            tci_receiver: 0,
            ft991_address: crate::ft991link::DEFAULT_FT991_ADDRESS.to_string(),
            omnirig_rig: 1,
            cat4om_management: crate::cat4om::DEFAULT_CAT4OM_MANAGEMENT.to_string(),
            cat4om_group: String::new(),
            cat4om_address: String::new(),
            cat4om_key: String::new(),
            cat4om_radio: String::new(),
            hrd_host: crate::hrd::DEFAULT_HRD_HOST.to_string(),
            hrd_port: crate::hrd::DEFAULT_HRD_PORT,
            hrd_radio: String::new(),
            transverter: crate::transverter::TransverterConfig::default(),
        }
    }
}

/// Le velocita' offerte dalla schermata.
pub const BAUDS: [u32; 8] = [1200, 2400, 4800, 9600, 19200, 38400, 57600, 115200];

/// Una porta seriale (`COM3`, `/dev/ttyUSB0`) e non un indirizzo di rete.
/// I modelli «Dummy» di Hamlib (1 = Dummy, 6 = Dummy senza VFO): nessuna radio, al massimo il PTT su una linea della seriale.
const DUMMY_MODELS: [u32; 2] = [1, 6];

/// Il numero del driver Icom nei modelli di Hamlib (3xxx).
const ICOM_BACKEND: u32 = 3;

pub fn is_serial_port(port: &str) -> bool {
    let up = port.to_ascii_uppercase();
    if let Some(rest) = up.strip_prefix("COM") {
        return !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit());
    }
    up.starts_with("/DEV/") || up.starts_with("\\\\.\\")
}

/// Il nome della porta come lo vuole Hamlib su Windows: da COM10 in su serve il prefisso `\\.\`.
pub fn hamlib_port(port: &str) -> String {
    let up = port.to_ascii_uppercase();
    match up.strip_prefix("COM").and_then(|n| n.parse::<u32>().ok()) {
        Some(n) if n >= 10 => format!("\\\\.\\COM{n}"),
        _ => port.to_string(),
    }
}

fn token_ok(text: &str) -> bool {
    crate::hamlib::token_valid(text)
}

impl RigConfig {
    /// Controlla i valori; l'errore e' un codice breve che l'interfaccia traduce.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.rig_name.chars().count() > 80 || self.rig_name.chars().any(char::is_control) {
            return Err("bad_rig_name");
        }
        if self.model > 99_999 {
            return Err("bad_model");
        }
        if !self.port.is_empty() && !token_ok(&self.port) {
            return Err("bad_port");
        }
        if !self.tci_address.is_empty() && !token_ok(&self.tci_address) {
            return Err("bad_tci_address");
        }
        if self.tci_receiver > 1 {
            return Err("bad_tci_receiver");
        }
        if !(1..=2).contains(&self.omnirig_rig) {
            return Err("bad_omnirig_rig");
        }
        if !self.ft991_address.is_empty() && !token_ok(&self.ft991_address) {
            return Err("bad_ft991_address");
        }
        if !self.cat4om_management.is_empty() && !token_ok(&self.cat4om_management) {
            return Err("bad_cat4om_management");
        }
        if self.cat4om_group.chars().count() > 64 || self.cat4om_group.chars().any(char::is_control) {
            return Err("bad_cat4om_group");
        }
        if !self.cat4om_address.is_empty() && !token_ok(&self.cat4om_address) {
            return Err("bad_cat4om_address");
        }
        if self.cat4om_key.chars().count() > 128 || self.cat4om_key.chars().any(char::is_control) {
            return Err("bad_cat4om_key");
        }
        if self.cat4om_radio.chars().count() > 64 || self.cat4om_radio.chars().any(char::is_control) {
            return Err("bad_cat4om_radio");
        }
        if !self.ptt_port.is_empty() && !token_ok(&self.ptt_port) {
            return Err("bad_port");
        }
        if self.baud != 0 && !BAUDS.contains(&self.baud) {
            return Err("bad_baud");
        }
        if !matches!(self.data_bits, 0 | 7 | 8) || !matches!(self.stop_bits, 0..=2) {
            return Err("bad_serial");
        }
        if !(1..=99).contains(&self.poll_secs) {
            return Err("bad_poll");
        }
        if matches!(self.ptt, PttMethod::Dtr | PttMethod::Rts) && self.port.is_empty() && self.ptt_port.is_empty() {
            return Err("bad_ptt");
        }
        if !(1024..=65535).contains(&self.share_port) {
            return Err("bad_share_port");
        }
        self.transverter.validate()
    }

    /// La porta Control di Cat4OM scritta a mano, da usare senza scoperta; `None` se vuota (allora si scopre dalla gestione). Anche
    /// `127.0.0.1:17301` vale se l'ha scritta l'operatore: il vecchio valore di base si toglie solo dai file vecchi ([`RigConfig::migrate`]).
    pub fn cat4om_control_override(&self) -> Option<String> {
        let address = self.cat4om_address.trim();
        (!address.is_empty()).then(|| address.to_string())
    }

    /// Le configurazioni salvate dalle versioni fino alla 0.11.237 (`from_old` = il file non ha ancora la porta di gestione di Cat4OM): il
    /// vecchio valore di base della porta Control (`127.0.0.1:17301`, proposto da Aurora ma sbagliato nelle installazioni vere) diventa
    /// vuoto, cioe' scoperta. Nei file nuovi un 17301 scritto a mano resta.
    pub fn migrate(&mut self, from_old: bool) {
        if from_old && self.cat4om_address.trim() == crate::cat4om::LEGACY_CAT4OM_ADDRESS {
            self.cat4om_address.clear();
        }
    }

    /// L'intervallo di lettura in uso: le seriali non scendono sotto 2 s.
    pub fn effective_poll_secs(&self) -> u32 {
        if is_serial_port(&self.port) { self.poll_secs.max(2) } else { self.poll_secs.max(1) }
    }

    /// Gli argomenti per `rigctld`. Le linee DTR e RTS si tengono basse all'apertura (molte interfacce hanno una delle due sul PTT e
    /// un adattatore le alza per un istante): solo se la porta e' seriale, l'utente non ha chiesto altro, la linea non e' il PTT di questa porta
    /// e, per RTS, non c'e' handshake hardware (con «predefinito» Hamlib potrebbe sceglierlo e rifiutare la scrittura).
    pub fn to_rigctld(&self, exe: &Path) -> Result<RigctldConfig, RigError> {
        self.validate().map_err(|code| RigError(format!("impostazione radio non valida ({code})")))?;
        if self.model == 0 {
            return Err(RigError("scegli prima il modello della radio".into()));
        }
        // Il Dummy (solo PTT, senza CAT) non apre la porta della radio: con `-r COMx` uguale alla porta del PTT Hamlib 4.7 usa per il
        // PTT il descrittore della porta della radio, mai aperto, e `T 1` risponde RPRT 0 senza muovere RTS/DTR (#216). Al Dummy non si
        // da' ne' la porta ne' le impostazioni seriali della radio: la porta va solo in `ptt_pathname`, come fa WSJT-X con «None».
        let dummy = DUMMY_MODELS.contains(&self.model);
        let serial = !dummy && is_serial_port(&self.port);
        let mut conf: Vec<(String, String)> = Vec::new();
        // data_bits, stop_bits, handshake e civaddr sono della porta della radio, che il Dummy non ha
        if !dummy {
            if self.data_bits != 0 {
                conf.push(("data_bits".into(), self.data_bits.to_string()));
            }
            if self.stop_bits != 0 {
                conf.push(("stop_bits".into(), self.stop_bits.to_string()));
            }
            match self.handshake {
                Handshake::Default => {}
                Handshake::None => conf.push(("serial_handshake".into(), "None".into())),
                Handshake::Xonxoff => conf.push(("serial_handshake".into(), "XONXOFF".into())),
                Handshake::Hardware => conf.push(("serial_handshake".into(), "Hardware".into())),
            }
            if self.civ_address != 0 {
                conf.push(("civaddr".into(), self.civ_address.to_string()));
            }
        }
        let ptt_on_cat_port = |same: bool| same && matches!(self.ptt, PttMethod::Dtr | PttMethod::Rts);
        let ptt_same_port = self.ptt_port.is_empty() || self.ptt_port == self.port;
        if serial {
            let dtr_is_ptt = ptt_on_cat_port(ptt_same_port) && self.ptt == PttMethod::Dtr;
            let rts_is_ptt = ptt_on_cat_port(ptt_same_port) && self.ptt == PttMethod::Rts;
            let line = |high: bool| if high { "ON" } else { "OFF" }.to_string();
            match self.force_dtr {
                Some(high) => conf.push(("dtr_state".into(), line(high))),
                None if !dtr_is_ptt => conf.push(("dtr_state".into(), "OFF".into())),
                None => {}
            }
            let handshake_explicit = matches!(self.handshake, Handshake::None | Handshake::Xonxoff);
            match self.force_rts {
                Some(high) if self.handshake != Handshake::Hardware => conf.push(("rts_state".into(), line(high))),
                None if !rts_is_ptt && handshake_explicit => conf.push(("rts_state".into(), "OFF".into())),
                _ => {}
            }
        }
        match self.ptt {
            PttMethod::Cat => {}
            PttMethod::Vox => conf.push(("ptt_type".into(), "None".into())),
            PttMethod::Dtr | PttMethod::Rts => {
                conf.push(("ptt_type".into(), if self.ptt == PttMethod::Dtr { "DTR" } else { "RTS" }.into()));
                // il modello Dummy non e' una radio seriale: Hamlib allora non copia la porta della radio su quella del PTT e apre un
                // percorso vuoto (PTT morto con «solo RTS, senza CAT»). La porta del PTT gli si da' sempre.
                if !ptt_same_port {
                    conf.push(("ptt_pathname".into(), hamlib_port(&self.ptt_port)));
                } else if dummy && !self.port.is_empty() {
                    conf.push(("ptt_pathname".into(), hamlib_port(&self.port)));
                }
                // condividere la porta con la radio ha senso solo se c'e' una radio seriale
                if !dummy {
                    conf.push(("ptt_share".into(), "1".into()));
                }
            }
        }
        // «meno scatti» negli split delle Icom. Solo per le Icom (modelli 3xxx): e' un'impostazione del loro driver, e Hamlib 4.5
        // (Debian 12) con un'impostazione sconosciuta chiude rigctld prima di aprire la porta (FT-857D su Linux, segnalazione #41)
        if self.model / 1000 == ICOM_BACKEND {
            conf.push(("no_xchg".into(), "1".into()));
        }
        // «Accendi»: Hamlib accende la radio da solo quando apre la porta (`auto_power_on`). Il comando `\set_powerstat 1` dopo il
        // collegamento non bastava: con la radio spenta il collegamento non andava a buon fine (FT-2000, 8/11/2026)
        if self.power_on {
            conf.push(("auto_power_on".into(), "1".into()));
        }
        Ok(RigctldConfig {
            exe: exe.to_path_buf(),
            model: self.model,
            port: (!dummy && !self.port.is_empty()).then(|| hamlib_port(&self.port)),
            baud: (!dummy && self.baud != 0).then_some(self.baud),
            conf,
            tcp_port: self.share_enabled.then_some(self.share_port),
            // condividendo la radio, i programmi che leggono i due VFO (Log4OM con «VFO MODE») chiedono rigctld con --vfo
            vfo_mode: self.share_enabled,
        })
    }
}

/// Frequenza di spostamento (XIT) per lo split: l'audio resta tra 1500 e 2000 Hz.
pub fn split_xit_hz(tx_audio_hz: u32) -> i64 {
    i64::from(tx_audio_hz / 500) * 500 - 1500
}

/// Frequenza di trasmissione della radio (dial) per una frequenza audio di trasmissione. Un valore a piu' di 1 MHz dalla ricezione e' un dato
/// sporco (sembra un salto di banda): si ripiega su RX + 4 kHz.
pub fn split_tx_dial_hz(rx_dial_hz: u64, tx_audio_hz: u32) -> u64 {
    let tx = (rx_dial_hz as i64 + split_xit_hz(tx_audio_hz)).max(0) as u64;
    if tx.abs_diff(rx_dial_hz) > 1_000_000 { rx_dial_hz + 4000 } else { tx }
}

/// Se un messaggio di errore e' un timeout o un guasto di ingresso/uscita (la radio o il cavo, non un rifiuto del comando).
pub fn is_io_failure(message: &str) -> bool {
    let m = message.to_lowercase();
    ["timeout", "ingresso/uscita", "non risponde", "chiuso la connessione", "lettura:", "scrittura:", "terminato", "si e' fermato"].iter().any(|k| m.contains(k))
}

/// Il testo di un errore dice che la porta seriale e' occupata da un altro programma.
pub fn is_port_busy_text(raw: &str) -> bool {
    let m = raw.to_lowercase();
    ["already open", "access denied", "accesso negato", "occupata", "in uso", "sharing violation"].iter().any(|w| m.contains(w))
}

/// Il testo di un errore dice che la porta seriale non esiste.
pub fn is_port_missing_text(raw: &str) -> bool {
    let m = raw.to_lowercase();
    ["no such file", "cannot find", "non trova", "invalid port", "does not exist", "specificato"].iter().any(|w| m.contains(w))
}

/// Traduce l'errore tecnico in un testo comprensibile: Hamlib mette nel messaggio l'ultima riga di debug invece del testo dell'errore.
pub fn friendly_error(raw: &str) -> String {
    let m = raw.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| m.contains(w));
    if has(&["porta di condivisione"]) {
        raw.to_string()
    } else if has(&["bad cpu type"]) || (cfg!(target_os = "macos") && has(&["os error 86"])) {
        // macOS: rigctld compilato per un altro processore (per esempio solo Apple Silicon su un Mac Intel)
        "rigctld (Hamlib) incluso in Aurora non puo' girare su questo Mac: e' compilato per un altro processore (Apple Silicon o Intel). Scarica e installa l'ultima versione di Aurora.".into()
    } else if has(&["rigctld non trovato"]) {
        "Manca rigctld (Hamlib): probabilmente l'antivirus l'ha tolto. Su Windows premi «Ripristina Hamlib»; altrimenti mettilo accanto ad Aurora o indica il percorso nella variabile AURORA_RIGCTLD.".into()
    } else if is_port_busy_text(raw) {
        "La porta seriale e' occupata da un altro programma: chiudilo (o scegli un'altra porta) e riprova.".into()
    } else if is_port_missing_text(raw) {
        "La porta seriale non esiste: controlla il numero (Windows puo' rinumerarla) e che la radio sia accesa e collegata.".into()
    } else if has(&["ha chiuso il collegamento"]) && has(&["hamlib net rigctl"]) {
        "Hamlib NET rigctl non avvia nessuna radio: si collega a un rigctld gia' in funzione sulla porta scelta. Avvialo (o scegli il modello della tua radio con la porta COM e la velocita' giuste) e riprova.".into()
    } else if has(&["ha chiuso il collegamento"]) {
        "La radio non risponde a Hamlib (rigctld chiude il collegamento): controlla che sia accesa, la porta COM, la velocita' (baud) e il modello scelto; per le Yaesu anche le impostazioni CAT della radio.".into()
    } else if has(&["timeout", "non risponde"]) {
        "La radio non risponde: controlla accensione, cavo, porta, velocita' (baud) e, per le Yaesu, le impostazioni CAT della radio.".into()
    } else if has(&["ingresso/uscita", "lettura:", "scrittura:", "chiuso la connessione"]) {
        "Errore sulla porta seriale: la connessione con la radio si e' interrotta.".into()
    } else if has(&["si e' fermato", "terminato"]) {
        format!("rigctld si e' fermato: controlla modello, porta e velocita'. ({raw})")
    } else if has(&["non implementata", "non disponibile"]) {
        "La radio non supporta questo comando.".into()
    } else if has(&["rifiutato"]) {
        "La radio ha rifiutato il comando.".into()
    } else {
        raw.to_string()
    }
}

/// Un collegamento TCP chiuso di colpo dall'altra parte (Windows 10054 e 10053, «connection reset», «interrotta forzatamente»), in
/// qualunque lingua di Windows: si riconosce dal codice dell'errore o dalle parole inglesi.
pub fn is_connection_reset(raw: &str) -> bool {
    let m = raw.to_lowercase();
    ["os error 10054", "os error 10053", "os error 104)", "connection reset", "forcibly closed", "connection aborted", "broken pipe", "os error 32)"].iter().any(|w| m.contains(w))
}

/// Un profilo salvato: nome e configurazione.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RigProfile {
    pub name: String,
    pub config: RigConfig,
}

/// Il contenuto di `radio.json`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RadioFile {
    /// La configurazione viva.
    pub config: RigConfig,
    pub profiles: Vec<RigProfile>,
    /// Il profilo caricato per ultimo (solo per mostrarlo: non si riapplica all'avvio).
    pub active_profile: Option<String>,
    /// Il transverter in uso (banda operativa) l'ultima volta che l'operatore ha scelto una frequenza: alla riconnessione la frequenza letta si
    /// converte con quello. Fuori da `config`, cosi' una schermata con dati vecchi non lo cambia. `None` = radio diretta.
    pub transverter_active: Option<String>,
}

/// Errori delle operazioni sui profili e sul file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    BadName,
    NotFound,
    Invalid(&'static str),
    Write(String),
}

impl StoreError {
    pub fn code(&self) -> &'static str {
        match self {
            StoreError::BadName => "bad_name",
            StoreError::NotFound => "no_such_profile",
            StoreError::Invalid(code) => code,
            StoreError::Write(_) => "write_failed",
        }
    }
}

/// Il nome di un profilo: spazi compressi, non vuoto, al massimo 80 caratteri, senza caratteri di controllo.
pub fn normalize_profile_name(name: &str) -> Result<String, StoreError> {
    let clean = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() || clean.chars().count() > 80 || clean.chars().any(char::is_control) {
        return Err(StoreError::BadName);
    }
    Ok(clean)
}

/// Il file dei profili e della configurazione viva.
pub struct RadioStore {
    path: PathBuf,
    file: Mutex<RadioFile>,
}

impl RadioStore {
    /// Apre il file; se manca o non e' leggibile si parte dai valori di base (un file rovinato si mette da parte come `.bad`).
    pub fn open(path: &Path) -> RadioStore {
        // un file salvato fino alla 0.11.237 non ha ancora la porta di gestione di Cat4OM: solo li' si toglie il vecchio valore di base
        let mut old_config = false;
        let mut old_profiles: Vec<bool> = Vec::new();
        let file = match std::fs::read_to_string(path) {
            Ok(text) => {
                if let Ok(raw) = serde_json::from_str::<serde_json::Value>(&text) {
                    let old = |c: Option<&serde_json::Value>| c.is_some_and(|c| c.get("cat4om_management").is_none());
                    old_config = old(raw.get("config"));
                    old_profiles = raw.get("profiles").and_then(|p| p.as_array()).map(|list| list.iter().map(|p| old(p.get("config"))).collect()).unwrap_or_default();
                }
                serde_json::from_str::<RadioFile>(&text).unwrap_or_else(|e| {
                    tracing::warn!("{} non leggibile ({e}): parto dai valori di base", path.display());
                    let _ = std::fs::rename(path, path.with_extension("json.bad"));
                    RadioFile::default()
                })
            }
            Err(_) => RadioFile::default(),
        };
        let mut file = file;
        file.config.migrate(old_config);
        for (i, profile) in file.profiles.iter_mut().enumerate() {
            profile.config.migrate(old_profiles.get(i).copied().unwrap_or(false));
        }
        RadioStore { path: path.to_path_buf(), file: Mutex::new(file) }
    }

    pub fn snapshot(&self) -> RadioFile {
        self.file.lock().map(|f| f.clone()).unwrap_or_default()
    }

    pub fn config(&self) -> RigConfig {
        self.snapshot().config
    }

    /// Cambia la configurazione viva senza salvarla (la scelta di `AURORA_RIG` all'avvio).
    pub fn adopt_backend(&self, backend: Backend) {
        if let Ok(mut f) = self.file.lock() {
            f.config.backend = backend;
        }
    }

    fn change(&self, edit: impl FnOnce(&mut RadioFile) -> Result<(), StoreError>) -> Result<RadioFile, StoreError> {
        let mut guard = self.file.lock().map_err(|_| StoreError::Write("file della radio non disponibile".into()))?;
        let mut next = guard.clone();
        edit(&mut next)?;
        write_atomic(&self.path, &next).map_err(StoreError::Write)?;
        *guard = next.clone();
        Ok(next)
    }

    /// Il transverter in uso salvato (vedi [`RadioFile::transverter_active`]).
    pub fn transverter_active(&self) -> Option<String> {
        self.snapshot().transverter_active
    }

    /// Salva il transverter in uso, solo se e' cambiato.
    pub fn set_transverter_active(&self, band: Option<String>) -> Result<(), StoreError> {
        if self.transverter_active() == band {
            return Ok(());
        }
        self.change(|f| {
            f.transverter_active = band;
            Ok(())
        })
        .map(|_| ())
    }

    /// Salva la configurazione viva.
    pub fn set_config(&self, config: RigConfig) -> Result<RadioFile, StoreError> {
        config.validate().map_err(StoreError::Invalid)?;
        self.change(|f| {
            // l'indicatore non si perde mai: una schermata con dati vecchi non lo riazzera
            let offered = f.config.auto_connect_offered;
            f.config = config;
            f.config.auto_connect_offered |= offered;
            Ok(())
        })
    }

    /// Al primo collegamento riuscito fatto dall'utente accende `auto_connect` e segna l'indicatore. Ritorna `true` se l'ha acceso ora;
    /// con l'indicatore gia' segnato non cambia nulla (chi l'ha spenta la ritrova spenta).
    pub fn offer_auto_connect(&self) -> Result<bool, StoreError> {
        if self.config().auto_connect_offered {
            return Ok(false);
        }
        self.change(|f| {
            f.config.auto_connect = true;
            f.config.auto_connect_offered = true;
            Ok(())
        })
        .map(|_| true)
    }

    /// Salva la configurazione viva come profilo `name` (se esiste lo sostituisce).
    pub fn save_profile(&self, name: &str) -> Result<RadioFile, StoreError> {
        let name = normalize_profile_name(name)?;
        self.change(|f| {
            let config = f.config.clone();
            match f.profiles.iter_mut().find(|p| p.name.eq_ignore_ascii_case(&name)) {
                Some(p) => {
                    p.name = name.clone();
                    p.config = config;
                }
                None => f.profiles.push(RigProfile { name: name.clone(), config }),
            }
            f.active_profile = Some(name);
            Ok(())
        })
    }

    /// Porta il profilo nella configurazione viva. Non collega nulla.
    pub fn load_profile(&self, name: &str) -> Result<RadioFile, StoreError> {
        self.change(|f| {
            let p = f.profiles.iter().find(|p| p.name.eq_ignore_ascii_case(name.trim())).cloned().ok_or(StoreError::NotFound)?;
            let offered = f.config.auto_connect_offered;
            f.config = p.config;
            f.config.auto_connect_offered |= offered;
            f.active_profile = Some(p.name);
            Ok(())
        })
    }

    /// Un profilo nuovo, con le impostazioni di base, che diventa quello vivo. Senza nome ne propone uno libero.
    pub fn new_profile(&self, name: Option<&str>) -> Result<RadioFile, StoreError> {
        self.change(|f| {
            let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
                Some(n) => normalize_profile_name(n)?,
                None => suggest_name(&f.config, &f.profiles),
            };
            if f.profiles.iter().any(|p| p.name.eq_ignore_ascii_case(&name)) {
                return Err(StoreError::BadName);
            }
            let config = RigConfig { backend: f.config.backend, ..RigConfig::default() };
            f.profiles.push(RigProfile { name: name.clone(), config: config.clone() });
            f.config = config;
            f.active_profile = Some(name);
            Ok(())
        })
    }

    pub fn delete_profile(&self, name: &str) -> Result<RadioFile, StoreError> {
        self.change(|f| {
            let before = f.profiles.len();
            f.profiles.retain(|p| !p.name.eq_ignore_ascii_case(name.trim()));
            if f.profiles.len() == before {
                return Err(StoreError::NotFound);
            }
            if f.active_profile.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(name.trim())) {
                f.active_profile = None;
            }
            Ok(())
        })
    }
}

/// «<radio> <backend>», con un numero se esiste gia'.
fn suggest_name(config: &RigConfig, profiles: &[RigProfile]) -> String {
    let rig = if config.rig_name.trim().is_empty() { "Radio" } else { config.rig_name.trim() };
    let backend = match config.backend {
        Backend::Hamlib => "Hamlib",
        Backend::Omnirig => "OmniRig",
        Backend::Tci => "TCI",
        Backend::Ft991link => "FT-991(A) Link",
        Backend::Cat4om => "Cat4OM",
        Backend::Hrd => "Ham Radio Deluxe",
        Backend::None => "senza CAT",
    };
    let base: String = format!("{rig} {backend}").chars().take(76).collect();
    let taken = |n: &str| profiles.iter().any(|p| p.name.eq_ignore_ascii_case(n));
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|i| format!("{base} {i}"))
        .find(|n| !taken(n))
        .unwrap_or(base)
}

fn write_atomic(path: &Path, file: &RadioFile) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(file).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {

    #[test]
    fn alla_chiusura_la_radio_resta_dove_e_e_la_vecchia_scelta_non_vale_piu() {
        // di fabbrica la radio non si sposta chiudendo Aurora
        assert!(!RigConfig::default().restore_on_exit);
        // la vecchia chiave (acceso di fabbrica) viene ignorata: ripartono tutti dal nuovo valore di base
        let old: RigConfig = serde_json::from_str(r#"{"restore_on_exit": true}"#).expect("config vecchia");
        assert!(!old.restore_on_exit);
        // la scelta nuova si salva e si rilegge
        let on: RigConfig = serde_json::from_str(r#"{"restore_on_exit_v2": true}"#).expect("config nuova");
        assert!(on.restore_on_exit);
        // il ritorno alla frequenza dell'ultima volta all'avvio resta acceso
        // dal 2026-11-29 all'avvio Aurora non sposta la radio e non scrive la potenza: legge soltanto com'e'
        assert!(!RigConfig::default().restore_on_start && !RigConfig::default().remember_power);
    }

    #[test]
    fn a_connection_closed_by_rigctld_says_the_radio_does_not_answer() {
        for raw in ["rigctld: lettura: Se ha forzado la interrupción de una conexión existente por el host remoto. (os error 10054)", "rigctld: write: Connection reset by peer (os error 104)"] {
            assert!(is_connection_reset(raw), "{raw}");
        }
        assert!(!is_connection_reset("rigctld: lettura: timeout"));
        let msg = friendly_error("rigctld ha chiuso il collegamento: la radio non risponde a Hamlib (x)");
        assert!(msg.contains("non risponde a Hamlib"), "{msg}");
        let net = friendly_error("rigctld ha chiuso il collegamento: la radio non risponde a Hamlib (x) [Hamlib NET rigctl: serve un rigctld]");
        assert!(net.contains("gia' in funzione"), "{net}");
    }
    use super::*;

    #[test]
    fn spot_radio_mode_links() {
        for b in [Backend::Hamlib, Backend::Cat4om, Backend::Tci, Backend::Omnirig] {
            assert!(writes_spot_radio_mode(b), "{b:?}");
        }
        for b in [Backend::Ft991link, Backend::Hrd, Backend::None] {
            assert!(!writes_spot_radio_mode(b), "{b:?}");
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aurora-radio-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("radio.json")
    }

    fn ft2000() -> RigConfig {
        RigConfig { model: 1029, rig_name: "Yaesu FT-2000".into(), port: "COM3".into(), baud: 38400, data_bits: 8, stop_bits: 2, handshake: Handshake::Hardware, ..RigConfig::default() }
    }

    #[test]
    fn serial_ports_are_told_from_network_addresses() {
        assert!(is_serial_port("COM3") && is_serial_port("com12") && is_serial_port("/dev/ttyUSB0"));
        assert!(!is_serial_port("localhost:4532") && !is_serial_port("COM") && !is_serial_port(""));
        assert_eq!(hamlib_port("COM3"), "COM3");
        assert_eq!(hamlib_port("COM10"), "\\\\.\\COM10");
        assert_eq!(hamlib_port("192.168.1.5:4532"), "192.168.1.5:4532");
    }

    #[test]
    fn the_ft2000_maps_to_rigctld_arguments() {
        let r = ft2000().to_rigctld(Path::new("rigctld.exe")).expect("config");
        assert_eq!((r.model, r.port.as_deref(), r.baud), (1029, Some("COM3"), Some(38400)));
        let conf: Vec<String> = r.conf.iter().map(|(k, v)| format!("{k}={v}")).collect();
        assert!(conf.contains(&"data_bits=8".to_string()) && conf.contains(&"stop_bits=2".to_string()) && conf.contains(&"serial_handshake=Hardware".to_string()));
        // DTR basso per sicurezza; RTS non si forza con l'handshake hardware
        assert!(conf.contains(&"dtr_state=OFF".to_string()));
        assert!(!conf.iter().any(|c| c.starts_with("rts_state")));
        assert!(!conf.iter().any(|c| c.starts_with("ptt_type")));
        assert!(crate::hamlib::rigctld_args(&r, 4532).is_ok(), "gli argomenti passano i controlli di rigctld");
    }

    #[test]
    fn dtr_and_rts_are_kept_low_unless_they_are_the_ptt() {
        let mut c = RigConfig { model: 1022, port: "COM4".into(), handshake: Handshake::None, ..RigConfig::default() };
        let conf = |c: &RigConfig| c.to_rigctld(Path::new("x")).expect("config").conf.into_iter().collect::<std::collections::BTreeMap<_, _>>();
        let m = conf(&c);
        assert_eq!((m.get("dtr_state").map(String::as_str), m.get("rts_state").map(String::as_str)), (Some("OFF"), Some("OFF")));
        c.ptt = PttMethod::Rts;
        let m = conf(&c);
        assert_eq!(m.get("rts_state"), None, "RTS e' il PTT: non si forza");
        assert_eq!((m.get("ptt_type").map(String::as_str), m.get("ptt_share").map(String::as_str)), (Some("RTS"), Some("1")));
        c.ptt = PttMethod::Dtr;
        c.ptt_port = "COM12".into();
        let m = conf(&c);
        assert_eq!(m.get("ptt_pathname").map(String::as_str), Some("\\\\.\\COM12"));
        assert_eq!(m.get("dtr_state").map(String::as_str), Some("OFF"), "il DTR del PTT e' sull'altra porta: quello del CAT resta basso");
        c.force_dtr = Some(true);
        assert_eq!(conf(&c).get("dtr_state").map(String::as_str), Some("ON"));
    }

    #[test]
    fn no_xchg_only_for_icom_and_the_dummy_gets_its_ptt_port() {
        let conf = |c: &RigConfig| c.to_rigctld(Path::new("x")).expect("config").conf.into_iter().collect::<std::collections::BTreeMap<_, _>>();
        // Hamlib 4.5 (Debian 12) chiude rigctld con un'impostazione che il driver non conosce: no_xchg e' solo delle Icom
        let ic7100 = RigConfig { model: 3070, port: "/dev/ttyUSB0".into(), baud: 4800, ..RigConfig::default() };
        assert_eq!(conf(&ic7100).get("no_xchg").map(String::as_str), Some("1"));
        let ft857 = RigConfig { model: 1022, port: "/dev/ttyUSB1".into(), baud: 38400, ptt: PttMethod::Rts, ..RigConfig::default() };
        assert_eq!(conf(&ft857).get("no_xchg"), None);
        assert_eq!(conf(&ft857).get("ptt_pathname"), None, "radio seriale: Hamlib usa la stessa porta da solo");
        // solo PTT su RTS, senza CAT (Dummy): Hamlib non copia la porta della radio su quella del PTT, gliela si da'
        let dummy = RigConfig { model: 1, port: "/dev/ttyUSB1".into(), ptt: PttMethod::Rts, ..RigConfig::default() };
        let m = conf(&dummy);
        assert_eq!((m.get("ptt_type").map(String::as_str), m.get("ptt_pathname").map(String::as_str)), (Some("RTS"), Some("/dev/ttyUSB1")));
        // i percorsi stabili di Linux sono lunghi
        let long = RigConfig { model: 3070, port: "/dev/serial/by-id/usb-Silicon_Labs_CP2102_USB_to_UART_Bridge_Controller_IC-7100_02012345-if00-port0".into(), ..RigConfig::default() };
        assert!(long.validate().is_ok());
        assert!(long.to_rigctld(Path::new("x")).is_ok());
    }

    #[test]
    fn dummy_with_rts_ptt_gets_no_rig_port_so_hamlib_opens_the_ptt_port() {
        // #216: Dummy + PTT RTS su COM6 (stessa porta in «porta» e «porta PTT»). Con `-r COM6` Hamlib 4.7 usava per il PTT il
        // descrittore della porta della radio, mai aperto dal Dummy: `T 1` dava RPRT 0 e la linea RTS non si muoveva.
        let dummy = RigConfig {
            model: 1,
            port: "COM6".into(),
            ptt_port: "COM6".into(),
            baud: 4800,
            data_bits: 8,
            stop_bits: 2,
            handshake: Handshake::None,
            ptt: PttMethod::Rts,
            ..RigConfig::default()
        };
        let r = dummy.to_rigctld(Path::new("x")).expect("config");
        assert_eq!((r.port, r.baud), (None, None), "niente -r/-s per il Dummy");
        let m = r.conf.into_iter().collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(m.get("ptt_type").map(String::as_str), Some("RTS"));
        assert_eq!(m.get("ptt_pathname").map(String::as_str), Some(hamlib_port("COM6").as_str()));
        for key in ["ptt_share", "data_bits", "stop_bits", "serial_handshake", "dtr_state", "rts_state"] {
            assert_eq!(m.get(key), None, "{key} non va al Dummy");
        }
        // anche con la porta del PTT diversa (o vuota) la porta va solo al PTT
        let other = RigConfig { ptt_port: "COM7".into(), ..dummy.clone() };
        let r = other.to_rigctld(Path::new("x")).expect("config");
        assert_eq!(r.port, None);
        assert_eq!(r.conf.iter().find(|(k, _)| k == "ptt_pathname").map(|(_, v)| v.clone()), Some(hamlib_port("COM7")));
        // le radio vere tengono porta, velocita' e condivisione del PTT
        let real = RigConfig { model: 2004, ..dummy };
        let r = real.to_rigctld(Path::new("x")).expect("config");
        assert_eq!((r.port, r.baud), (Some(hamlib_port("COM6")), Some(4800)));
        assert!(r.conf.iter().any(|(k, v)| k == "ptt_share" && v == "1"));
    }

    #[test]
    fn sharing_the_radio_fixes_the_rigctld_port_and_old_files_still_load() {
        let mut c = ft2000();
        assert_eq!(c.to_rigctld(Path::new("x")).expect("config").tcp_port, None, "senza condivisione la porta e' a caso");
        c.share_enabled = true;
        assert_eq!(c.to_rigctld(Path::new("x")).expect("config").tcp_port, Some(4532));
        c.share_port = 4600;
        assert_eq!(c.to_rigctld(Path::new("x")).expect("config").tcp_port, Some(4600));
        let old: RigConfig = serde_json::from_str(r#"{"model":1029,"port":"COM3"}"#).expect("file vecchio");
        assert!(!old.share_enabled && old.share_port == DEFAULT_SHARE_PORT);
    }

    #[test]
    fn invalid_values_are_refused_with_a_code() {
        let bad = |edit: fn(&mut RigConfig)| {
            let mut c = ft2000();
            edit(&mut c);
            c.validate().expect_err("doveva rifiutare")
        };
        assert_eq!(bad(|c| c.port = "COM3 & calc".into()), "bad_port");
        assert_eq!(bad(|c| c.baud = 12345), "bad_baud");
        assert_eq!(bad(|c| c.poll_secs = 0), "bad_poll");
        assert_eq!(bad(|c| c.poll_secs = 100), "bad_poll");
        assert_eq!(bad(|c| c.data_bits = 9), "bad_serial");
        assert_eq!(bad(|c| { c.ptt = PttMethod::Dtr; c.port.clear(); c.ptt_port.clear(); }), "bad_ptt");
        assert_eq!(bad(|c| c.rig_name = "x".repeat(81)), "bad_rig_name");
        assert_eq!(bad(|c| c.share_port = 80), "bad_share_port");
        assert_eq!(bad(|c| c.share_port = 0), "bad_share_port");
        assert_eq!(bad(|c| c.cat4om_address = "127.0.0.1:17301 x".into()), "bad_cat4om_address");
        assert_eq!(bad(|c| c.cat4om_key = "a\nb".into()), "bad_cat4om_key");
        assert_eq!(bad(|c| c.cat4om_radio = "x".repeat(65)), "bad_cat4om_radio");
        assert_eq!(bad(|c| c.cat4om_management = "127.0.0.1:17300 x".into()), "bad_cat4om_management");
        assert_eq!(bad(|c| c.cat4om_group = "a\tb".into()), "bad_cat4om_group");
        assert_eq!(bad(|c| c.cat4om_group = "g".repeat(65)), "bad_cat4om_group");
        let old: RigConfig = serde_json::from_str(r#"{"model":1029}"#).expect("file vecchio");
        assert_eq!(
            (old.cat4om_management.as_str(), old.cat4om_group.as_str(), old.cat4om_address.as_str(), old.cat4om_key.as_str(), old.cat4om_radio.as_str()),
            ("127.0.0.1:17300", "", "", "", ""),
            "i file senza Cat4OM si leggono: scoperta dalla gestione"
        );
        assert!(RigConfig::default().to_rigctld(Path::new("x")).is_err(), "senza modello non si collega");
        assert_eq!(ft2000().effective_poll_secs(), 2);
        let mut fast = ft2000();
        fast.poll_secs = 1;
        assert_eq!(fast.effective_poll_secs(), 2, "le seriali non scendono sotto 2 s");
        fast.port = "localhost:4532".into();
        assert_eq!(fast.effective_poll_secs(), 1);
    }

    #[test]
    fn the_old_cat4om_default_becomes_discovery_and_a_written_port_is_kept() {
        let with = |address: &str| RigConfig { backend: Backend::Cat4om, cat4om_address: address.into(), ..RigConfig::default() };
        assert_eq!(with("").cat4om_control_override(), None, "vuoto: scoperta");
        assert_eq!(with("127.0.0.1:17301").cat4om_control_override().as_deref(), Some("127.0.0.1:17301"), "scritto a mano nella versione nuova: si usa");
        assert_eq!(with(" 127.0.0.1:5001 ").cat4om_control_override().as_deref(), Some("127.0.0.1:5001"), "scritta a mano: si usa");
        assert_eq!(with("192.168.1.20:17301").cat4om_control_override().as_deref(), Some("192.168.1.20:17301"), "un altro PC: si usa");
        // il file di una versione vecchia, con il valore di base di allora nella configurazione e in un profilo
        let path = temp("cat4om-legacy");
        std::fs::create_dir_all(path.parent().expect("cartella")).expect("cartella");
        let old = r#"{"config":{"backend":"cat4om","cat4om_address":"127.0.0.1:17301","cat4om_radio":"run"},
            "profiles":[{"name":"TS-990","config":{"backend":"cat4om","cat4om_address":"127.0.0.1:17301"}},
                        {"name":"Remota","config":{"backend":"cat4om","cat4om_address":"127.0.0.1:5001"}}]}"#;
        std::fs::write(&path, old).expect("scrittura");
        let f = RadioStore::open(&path).snapshot();
        assert_eq!((f.config.cat4om_address.as_str(), f.config.cat4om_management.as_str(), f.config.cat4om_radio.as_str()), ("", "127.0.0.1:17300", "run"));
        assert_eq!(f.profiles[0].config.cat4om_address, "");
        assert_eq!(f.profiles[1].config.cat4om_address, "127.0.0.1:5001", "la porta scritta a mano resta");
        // un file della versione nuova (con la porta di gestione): il 17301 scritto a mano resta
        let new = r#"{"config":{"backend":"cat4om","cat4om_management":"127.0.0.1:17300","cat4om_address":"127.0.0.1:17301"}}"#;
        std::fs::write(&path, new).expect("scrittura");
        assert_eq!(RadioStore::open(&path).snapshot().config.cat4om_address, "127.0.0.1:17301");
    }

    #[test]
    fn split_follows_the_decodium_rule() {
        assert_eq!(split_xit_hz(1500), 0);
        assert_eq!(split_xit_hz(2200), 500);
        assert_eq!(split_xit_hz(300), -1500);
        // l'audio che esce dalla radio resta tra 1500 e 2000
        for f in [200u32, 750, 1499, 1500, 2199, 2999] {
            let audio = i64::from(f) - split_xit_hz(f);
            assert!((1500..2000).contains(&audio), "{f} -> {audio}");
        }
        assert_eq!(split_tx_dial_hz(14_074_000, 2200), 14_074_500);
        assert_eq!(split_tx_dial_hz(14_074_000, 300), 14_072_500);
    }

    #[test]
    fn errors_are_translated_and_classified() {
        assert!(friendly_error("rigctld si e' fermato (exit code: 1): rig_open: Access denied").contains("occupata"));
        assert!(friendly_error("f: timeout: la radio non risponde (-5)").contains("non risponde"));
        assert!(friendly_error("rigctld non trovato: C:/x").contains("AURORA_RIGCTLD"));
        assert!(friendly_error("rigctld non avviato: Bad CPU type in executable (os error 86)").contains("altro processore"));
        assert!(is_io_failure("f: timeout: la radio non risponde (-5)"));
        assert!(is_io_failure("rigctld: lettura: connessione interrotta"));
        assert!(!is_io_failure("M: comando rifiutato dalla radio (-9)"));
    }

    #[test]
    fn profiles_are_saved_loaded_renamed_and_deleted() {
        let path = temp("profiles");
        let store = RadioStore::open(&path);
        store.set_config(ft2000()).expect("salva");
        store.save_profile("  FT-2000   casa ").expect("profilo");
        let f = store.snapshot();
        assert_eq!(f.profiles.len(), 1);
        assert_eq!(f.profiles[0].name, "FT-2000 casa");
        assert_eq!(f.active_profile.as_deref(), Some("FT-2000 casa"));
        // un'altra radio nella configurazione viva, poi il profilo la riporta com'era
        store.set_config(RigConfig { model: 3085, ..RigConfig::default() }).expect("salva");
        assert_eq!(store.config().model, 3085);
        store.load_profile("ft-2000 CASA").expect("carica");
        assert_eq!(store.config().model, 1029);
        // salvare con lo stesso nome sostituisce
        store.set_config(RigConfig { model: 1, ..ft2000() }).expect("salva");
        store.save_profile("FT-2000 casa").expect("rimpiazza");
        assert_eq!(store.snapshot().profiles.len(), 1);
        assert_eq!(store.snapshot().profiles[0].config.model, 1);
        // nuovo: nome proposto e configurazione di base
        let f = store.new_profile(None).expect("nuovo");
        assert_eq!(f.profiles.len(), 2);
        assert_eq!(f.config.model, 0);
        assert!(f.active_profile.as_deref().is_some_and(|n| n.ends_with("Hamlib")));
        assert!(store.new_profile(Some("FT-2000 casa")).is_err(), "nome gia' usato");
        store.delete_profile("FT-2000 casa").expect("elimina");
        assert_eq!(store.snapshot().profiles.len(), 1);
        assert_eq!(store.delete_profile("non c'e'").expect_err("manca"), StoreError::NotFound);
        assert_eq!(store.load_profile("non c'e'").expect_err("manca"), StoreError::NotFound);
        assert_eq!(store.save_profile("   ").expect_err("vuoto"), StoreError::BadName);
        assert_eq!(store.save_profile(&"x".repeat(81)).expect_err("lungo"), StoreError::BadName);
        // il file sopravvive alla riapertura
        let again = RadioStore::open(&path);
        assert_eq!(again.snapshot(), store.snapshot());
    }

    #[test]
    fn a_broken_file_does_not_stop_the_program_and_nothing_secret_is_written() {
        let path = temp("broken");
        std::fs::create_dir_all(path.parent().expect("cartella")).expect("cartella");
        std::fs::write(&path, "{ non e' json").expect("scrittura");
        let store = RadioStore::open(&path);
        assert_eq!(store.snapshot(), RadioFile::default());
        assert!(path.with_extension("json.bad").is_file());
        store.set_config(ft2000()).expect("salva");
        let text = std::fs::read_to_string(&path).expect("lettura");
        for secret in ["password", "token", "secret", "call"] {
            assert!(!text.to_lowercase().contains(secret), "{secret}");
        }
        // i campi mancanti prendono i valori di base (file di una versione piu' vecchia)
        std::fs::write(&path, r#"{"config":{"model":1029}}"#).expect("scrittura");
        let old = RadioStore::open(&path).config();
        assert_eq!((old.model, old.poll_secs, old.backend), (1029, 2, Backend::Hamlib));
    }

    #[test]
    fn the_cat_modes_keep_their_old_names_and_old_files_load_unchanged() {
        // i file salvati prima della richiesta #129: stessi valori, il modo del CW non c'e' e vale «come i modi digitali»
        for (text, mode) in [("none", CatMode::None), ("usb", CatMode::Usb), ("data", CatMode::Data)] {
            let old: RigConfig = serde_json::from_str(&format!(r#"{{"model":1029,"cat_mode":"{text}"}}"#)).expect("file vecchio");
            assert_eq!((old.cat_mode, old.cw_mode), (mode, CatMode::None));
            assert_eq!(serde_json::to_value(mode).expect("json"), serde_json::json!(text));
            // senza modo del CW, anche in CW si scrive quello di sempre
            assert_eq!(active_cat_mode(old.cat_mode, old.cw_mode, true), mode);
        }
        let d = RigConfig::default();
        assert_eq!((d.cat_mode, d.cw_mode), (CatMode::None, CatMode::None), "di fabbrica non si tocca niente");
        let back: RigConfig = serde_json::from_str(&serde_json::to_string(&d).expect("json")).expect("rilettura");
        assert_eq!(back, d);
        let names = [
            (CatMode::Lsb, "lsb", "LSB"),
            (CatMode::DataLsb, "data_lsb", "PKTLSB"),
            (CatMode::Cw, "cw", "CW"),
            (CatMode::CwR, "cw_r", "CWR"),
            (CatMode::Rtty, "rtty", "RTTY"),
            (CatMode::RttyR, "rtty_r", "RTTYR"),
            (CatMode::Fm, "fm", "FM"),
            (CatMode::DataFm, "data_fm", "PKTFM"),
        ];
        for (mode, text, hamlib) in names {
            assert_eq!(serde_json::to_value(mode).expect("json"), serde_json::json!(text));
            assert_eq!(serde_json::from_value::<CatMode>(serde_json::json!(text)).expect("lettura"), mode);
            assert_eq!(mode.hamlib_name(), Some(hamlib));
        }
        assert_eq!(active_cat_mode(CatMode::Data, CatMode::Cw, true), CatMode::Cw);
        assert_eq!(active_cat_mode(CatMode::Data, CatMode::Cw, false), CatMode::Data);
    }

    #[test]
    fn fm_frequencies_turn_data_usb_into_data_fm_only_with_the_option() {
        // #180: 145.500 (chiamata FM 2 m) e 29.600 (simplex FM 10 m) sono FM
        assert_eq!(auto_fm_cat_mode(CatMode::Data, Some(145_500_000), true, true), CatMode::DataFm);
        assert_eq!(auto_fm_cat_mode(CatMode::Data, Some(29_600_000), true, true), CatMode::DataFm);
        assert_eq!(auto_fm_cat_mode(CatMode::Usb, Some(145_500_000), true, true), CatMode::Fm);
        assert_eq!(auto_fm_cat_mode(CatMode::Data, Some(433_500_000), true, true), CatMode::DataFm);
        // senza FM dati (TCI, OmniRig): FM
        assert_eq!(auto_fm_cat_mode(CatMode::Data, Some(145_500_000), true, false), CatMode::Fm);
        // 144.800 (APRS/MGM), 144.300 SSB e 14.074 HF non cambiano
        for hz in [144_800_000, 144_300_000, 14_074_000, 145_800_000] {
            assert_eq!(auto_fm_cat_mode(CatMode::Data, Some(hz), true, true), CatMode::Data, "{hz}");
        }
        // opzione spenta, frequenza ignota, «Non toccare», CW e RTTY: nulla cambia
        assert_eq!(auto_fm_cat_mode(CatMode::Data, Some(145_500_000), false, true), CatMode::Data);
        assert_eq!(auto_fm_cat_mode(CatMode::Data, None, true, true), CatMode::Data);
        for mode in [CatMode::None, CatMode::Cw, CatMode::Rtty, CatMode::Fm, CatMode::DataFm] {
            assert_eq!(auto_fm_cat_mode(mode, Some(145_500_000), true, true), mode);
        }
        // #188: chiamata SSTV 144.500 (menu SSTV), +-5 kHz compresi: solo USB dati diventa FM dati (FM senza FM dati)
        for hz in [144_500_000, 144_495_000, 144_505_000] {
            assert_eq!(auto_fm_cat_mode(CatMode::Data, Some(hz), true, true), CatMode::DataFm, "{hz}");
            assert_eq!(auto_fm_cat_mode(CatMode::Data, Some(hz), true, false), CatMode::Fm, "{hz}");
            assert_eq!(auto_fm_cat_mode(CatMode::Data, Some(hz), false, true), CatMode::Data, "{hz}");
            // USB, LSB, LSB dati e gli altri restano come scelti
            for mode in [CatMode::Usb, CatMode::Lsb, CatMode::DataLsb, CatMode::None, CatMode::Cw, CatMode::Rtty] {
                assert_eq!(auto_fm_cat_mode(mode, Some(hz), true, true), mode, "{hz}");
            }
        }
        // fuori dal canale e 432.500 (tolto): nulla cambia
        for hz in [144_494_999, 144_505_001, 144_490_000, 144_510_000, 432_500_000] {
            assert_eq!(auto_fm_cat_mode(CatMode::Data, Some(hz), true, true), CatMode::Data, "{hz}");
            assert_eq!(auto_fm_cat_mode(CatMode::Usb, Some(hz), true, true), CatMode::Usb, "{hz}");
        }
        // in CW con «Modo per il CW» scelto vale quello
        assert_eq!(effective_cat_mode(CatMode::Data, CatMode::Cw, true, true, Some(145_500_000), true), CatMode::Cw);
        assert_eq!(effective_cat_mode(CatMode::Data, CatMode::None, true, true, Some(145_500_000), true), CatMode::DataFm);
        // file vecchi senza la chiave: spenta
        let old: RigConfig = serde_json::from_str(r#"{"model":1036,"cat_mode":"data"}"#).expect("file vecchio");
        assert!(!old.fm_auto && !RigConfig::default().fm_auto);
    }

    #[test]
    fn data_mode_on_digital_is_off_and_only_for_sideband_data_modes() {
        // #173: file vecchi senza la chiave e valori di fabbrica: spenta
        let old: RigConfig = serde_json::from_str(r#"{"model":1036}"#).expect("file vecchio");
        assert!(!old.data_mode_on_digital && !RigConfig::default().data_mode_on_digital);
        for m in ["FT8", "ft4", "JT65", "JT9", "JT4", "Q65", "Q65-30A", "MSK144", "FST4", "FST4W-120", "WSPR", "PSK31", "BPSK63", "OLIVIA", "JS8"] {
            assert!(aurora_mode_wants_data(m), "{m}");
        }
        for m in ["CW", "RTTY", "SSTV", "DRM", "WEFAX", "SSB", "FM", "AM", ""] {
            assert!(!aurora_mode_wants_data(m), "{m}");
        }
        // spenta, Aurora in CW o con un «Modo» gia' scelto (lo scrive gia' lui): niente
        assert_eq!(data_mode_target(false, CatMode::None, "FT8", Some(14_074_000), false, true), None);
        assert_eq!(data_mode_target(true, CatMode::None, "CW", Some(14_074_000), false, true), None);
        assert_eq!(data_mode_target(true, CatMode::Usb, "FT8", Some(14_074_000), false, true), None);
        // accesa: USB dati, FM dati sulle frequenze FM con l'FM automatico
        assert_eq!(data_mode_target(true, CatMode::None, "FT8", Some(14_074_000), false, true), Some(CatMode::Data));
        assert_eq!(data_mode_target(true, CatMode::None, "FT8", Some(145_500_000), true, true), Some(CatMode::DataFm));
        assert_eq!(data_mode_target(true, CatMode::None, "FT8", Some(145_500_000), true, false), Some(CatMode::Fm));
    }

    #[test]
    fn the_saved_config_rejects_invalid_values() {
        let store = RadioStore::open(&temp("invalid"));
        let mut c = ft2000();
        c.baud = 7;
        assert_eq!(store.set_config(c).expect_err("baud"), StoreError::Invalid("bad_baud"));
        assert_eq!(store.config(), RigConfig::default());
    }
}
