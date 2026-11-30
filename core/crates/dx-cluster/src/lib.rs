//! Client DX Cluster di Aurora: si collega via telnet a uno o piu' cluster (pubblici o propri), entra con il
//! nominativo, raccoglie gli spot e li tiene in memoria per l'interfaccia. Tutto si imposta dalle impostazioni.

pub mod rbn;
pub mod spot;
pub mod telnet;
pub mod web;

use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::{mpsc, oneshot},
    task::JoinHandle,
};

pub const MAX_SERVERS: usize = 8;
pub const MAX_COMMANDS: usize = 10;
pub const MIN_SPOTS: usize = 50;
pub const MAX_SPOTS: usize = 2_000;
pub const MIN_AGE_MIN: u32 = 5;
pub const MAX_AGE_MIN: u32 = 1_440;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const KEEPALIVE: Duration = Duration::from_secs(240);
/// Un server che accetta il collegamento ma non chiede il nominativo ne' manda spot entro questo tempo e' da considerare giu':
/// si passa subito al riprovare (gli altri cluster sono gia' in funzione in parallelo).
const LOGIN_TIMEOUT: Duration = Duration::from_secs(15);
/// Quanti spot recenti si chiedono al cluster appena entrati, cosi' la lista si riempie subito invece di aspettare i nuovi.
const HISTORY_SPOTS: u32 = 30;
/// Attesa dopo il nominativo (e la password, se c'e') prima di chiedere lo storico: il cluster deve aver finito l'accesso.
const HISTORY_DELAY: Duration = Duration::from_millis(1500);
const MAX_LINE: usize = 2_000;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServerCfg {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub enabled: bool,
    /// Nome con cui si entra (per esempio il nominativo con un SSID, `IU3ABC-2`); vuoto = il nominativo di stazione.
    #[serde(default)]
    pub username: String,
    /// Password del cluster, se ne chiede una (molti cluster la vogliono per accettare gli spot). Non torna mai all'interfaccia.
    #[serde(default)]
    pub password: String,
}

impl ServerCfg {
    /// Chiave che lo identifica: `host:porta`.
    pub fn key(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

/// Il cluster di Aurora (nodo IU3WJQ-7): di base e' il primo dell'elenco e da li' partono gli spot.
pub const AURORA_CLUSTER_NAME: &str = "IU3WJQ-7";
pub const AURORA_CLUSTER_HOST: &str = "cluster.iu3wjq.com";
pub const AURORA_CLUSTER_PORT: u16 = 8000;

/// Se nell'elenco c'e' il cluster di Aurora lo porta in cima (e lo chiama «IU3WJQ-7» se aveva il nome «IU3WJQ»): l'ordine dell'elenco e' quello
/// con cui gli spot passano al cluster successivo. Gli altri nomi e le altre scelte non si toccano.
/// Prima di rimpiazzare un file di impostazioni con quello di fabbrica ne tiene una copia (`dx-cluster.json.bak`): le credenziali non si perdono mai.
fn backup_cluster_file(path: &Path) {
    let _ = std::fs::copy(path, path.with_extension("json.bak"));
}

fn aurora_cluster_first(config: &mut Config) {
    let key = format!("{AURORA_CLUSTER_HOST}:{AURORA_CLUSTER_PORT}");
    if let Some(i) = config.servers.iter().position(|s| s.key() == key) {
        let mut server = config.servers.remove(i);
        if server.name == "IU3WJQ" {
            server.name = AURORA_CLUSTER_NAME.to_string();
        }
        config.servers.insert(0, server);
    }
}

/// Da dove partono gli spot del pulsante «Spot DX».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpotVia {
    /// Il sito DXSummit (come JTDX): lo spot resta su DXSummit e non entra nella rete dei cluster.
    Dxsummit,
    /// Il cluster telnet collegato (comando `DX`): lo spot entra nella rete dei cluster. Di base (scelta del proprietario, 2026-11-19).
    #[default]
    Telnet,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    /// Collegamento acceso. Acceso di fabbrica: si collega appena c'e' il nominativo di stazione; si spegne dalle impostazioni.
    pub enabled: bool,
    /// Nominativo con cui si entra nei cluster.
    pub callsign: String,
    pub servers: Vec<ServerCfg>,
    /// Comandi mandati al cluster dopo l'accesso (per esempio `set/ft8` o filtri).
    pub login_commands: Vec<String>,
    /// Quanti spot tenere in memoria.
    pub max_spots: usize,
    /// Dopo quanti minuti uno spot si scarta.
    pub max_age_min: u32,
    /// Da dove partono gli spot: DXSummit o il cluster telnet.
    #[serde(default)]
    pub spot_via: SpotVia,
    /// Il cluster (`host:porta`) da cui partono gli spot via telnet; vuoto = il primo collegato.
    #[serde(default)]
    pub spot_server: String,
    /// Se tutti i cluster telnet sono giu' (da almeno un minuto e mezzo) gli spot si leggono dal web (DX Summit, poi HamQTH) finche' uno non torna.
    #[serde(default = "web_fallback_default")]
    pub web_fallback: bool,
}

fn web_fallback_default() -> bool {
    true
}

impl Default for Config {
    fn default() -> Config {
        let server = |name: &str, host: &str, port: u16| ServerCfg { name: name.into(), host: host.into(), port, enabled: true, ..ServerCfg::default() };
        Config {
            enabled: true,
            callsign: String::new(),
            // il cluster di Aurora per primo (da li' partono gli spot di base); se non risponde gli spot passano al successivo collegato
            servers: vec![
                server(AURORA_CLUSTER_NAME, AURORA_CLUSTER_HOST, AURORA_CLUSTER_PORT),
                server("HamQTH", "hamqth.com", 7300),
                server("Hamcloud", "dx.hamnet.network", 7300),
                server("VE7CC", "ve7cc.net", 23),
            ],
            login_commands: Vec::new(),
            max_spots: 500,
            max_age_min: 60,
            spot_via: SpotVia::Telnet,
            spot_server: format!("{AURORA_CLUSTER_HOST}:{AURORA_CLUSTER_PORT}"),
            web_fallback: true,
        }
    }
}

fn valid_host(host: &str) -> bool {
    !host.is_empty() && host.len() <= 253 && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// Nominativo: lettere, cifre, barra e trattino, 3-16 caratteri, con almeno una cifra.
pub fn valid_callsign(call: &str) -> bool {
    (3..=16).contains(&call.len())
        && call.chars().all(|c| c.is_ascii_alphanumeric() || c == '/' || c == '-')
        && call.chars().any(|c| c.is_ascii_digit())
}

/// Una riga di caratteri stampabili.
fn plain_line(text: &str) -> bool {
    let t = text.trim();
    !t.is_empty() && t.len() <= 80 && t.chars().all(|c| c.is_ascii() && !c.is_ascii_control())
}

/// Comandi che Aurora manda al cluster: solo consultazione e impostazioni (`sh/dx`, `set/ft8`, filtri...).
/// Mai spot, annunci o messaggi: sarebbero pubblici e a nome dell'operatore.
const ALLOWED_PREFIXES: &[&str] = &["sh/", "show/", "sh ", "show ", "set/", "unset/", "accept/", "reject/", "clear/", "help", "bye"];

pub fn valid_command(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    plain_line(text) && ALLOWED_PREFIXES.iter().any(|p| lower.starts_with(p))
}

impl Config {
    /// Ripara cio' che non va in impostazioni lette da un file, tenendo tutto il resto: nome utente e password dei cluster che l'utente ha
    /// configurato restano memorizzati anche se un altro valore del file non e' piu' valido (prima bastava un campo sbagliato e si tornava
    /// alle impostazioni di fabbrica, perdendo ogni credenziale).
    pub fn repaired(mut self) -> Config {
        if !self.callsign.is_empty() && !valid_callsign(&self.callsign) {
            self.callsign.clear();
        }
        self.servers.retain(|s| valid_host(&s.host) && s.port != 0);
        self.servers.truncate(MAX_SERVERS);
        for s in &mut self.servers {
            if s.name.trim().is_empty() || s.name.len() > 40 || s.name.chars().any(char::is_control) {
                s.name = s.host.clone();
            }
            if !s.username.is_empty() && !valid_callsign(&s.username) {
                s.username.clear();
            }
            if s.password.len() > 64 || s.password.chars().any(|c| !c.is_ascii() || c.is_ascii_control()) {
                s.password.clear();
            }
        }
        self.login_commands.retain(|c| valid_command(c));
        self.login_commands.truncate(MAX_COMMANDS);
        self.max_spots = self.max_spots.clamp(MIN_SPOTS, MAX_SPOTS);
        self.max_age_min = self.max_age_min.clamp(MIN_AGE_MIN, MAX_AGE_MIN);
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.callsign.is_empty() && !valid_callsign(&self.callsign) {
            return Err("callsign: non e' un nominativo valido".into());
        }
        if self.servers.len() > MAX_SERVERS {
            return Err(format!("servers: al massimo {MAX_SERVERS}"));
        }
        for s in &self.servers {
            if s.name.trim().is_empty() || s.name.len() > 40 || s.name.chars().any(char::is_control) {
                return Err("servers: nome non valido".into());
            }
            if !valid_host(&s.host) || s.port == 0 {
                return Err(format!("servers: {}:{} non e' un indirizzo valido", s.host, s.port));
            }
            if !s.username.is_empty() && !valid_callsign(&s.username) {
                return Err("servers: il nome di accesso deve essere un nominativo (anche con SSID)".into());
            }
            if s.password.len() > 64 || s.password.chars().any(|c| !c.is_ascii() || c.is_ascii_control()) {
                return Err("servers: password non valida".into());
            }
        }
        if self.login_commands.len() > MAX_COMMANDS || self.login_commands.iter().any(|c| !valid_command(c)) {
            return Err(format!("login_commands: al massimo {MAX_COMMANDS} comandi di testo semplice, 80 caratteri"));
        }
        if !(MIN_SPOTS..=MAX_SPOTS).contains(&self.max_spots) {
            return Err(format!("max_spots: tra {MIN_SPOTS} e {MAX_SPOTS}"));
        }
        if !(MIN_AGE_MIN..=MAX_AGE_MIN).contains(&self.max_age_min) {
            return Err(format!("max_age_min: tra {MIN_AGE_MIN} e {MAX_AGE_MIN}"));
        }
        Ok(())
    }
}

/// Esito della prova di un server: si collega, aspetta il benvenuto e si scollega senza entrare.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Probe {
    pub ok: bool,
    /// Quanto ha impiegato il collegamento, in millisecondi.
    pub ms: Option<u64>,
    /// La prima riga di benvenuto del server, se ne ha mandata una.
    pub banner: Option<String>,
    pub error: Option<String>,
}

/// Verifica che un server risponda, senza dire chi siamo: niente nominativo, quindi nessuna traccia nel cluster.
pub async fn probe(host: &str, port: u16) -> Probe {
    let fail = |error: String| Probe { ok: false, ms: None, banner: None, error: Some(error) };
    if !valid_host(host) || port == 0 {
        return fail("indirizzo non valido".into());
    }
    let started = std::time::Instant::now();
    let mut stream = match tokio::time::timeout(Duration::from_secs(5), TcpStream::connect((host, port))).await {
        Err(_) => return fail("nessuna risposta entro 5 secondi".into()),
        Ok(Err(e)) => return fail(format!("{e}")),
        Ok(Ok(stream)) => stream,
    };
    let ms = started.elapsed().as_millis() as u64;
    let mut buf = [0u8; 512];
    let banner = match tokio::time::timeout(Duration::from_secs(2), stream.read(&mut buf)).await {
        Ok(Ok(n)) if n > 0 => {
            let (text, _) = telnet::Decoder::default().feed(&buf[..n]);
            String::from_utf8_lossy(&text)
                .lines()
                .map(|l| l.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string())
                .find(|l| !l.is_empty())
                .map(|l| l.chars().take(100).collect::<String>())
        }
        _ => None,
    };
    Probe { ok: true, ms: Some(ms), banner, error: None }
}

/// Un server pubblico noto, da aggiungere con un clic. Verificati raggiungibili il 2026-10-24.
#[derive(Debug, Clone, Serialize)]
pub struct CatalogEntry {
    pub name: &'static str,
    pub host: &'static str,
    pub port: u16,
    pub software: &'static str,
    pub place: &'static str,
    pub note: &'static str,
}

const fn entry(name: &'static str, host: &'static str, port: u16, software: &'static str, place: &'static str, note: &'static str) -> CatalogEntry {
    CatalogEntry { name, host, port, software, place, note }
}

pub const CATALOG: &[CatalogEntry] = &[
    entry("HamQTH", "hamqth.com", 7300, "DXSpider", "Repubblica Ceca", "Cluster molto frequentato, ottimo per l'Europa"),
    entry("N2KI New York", "dxc.n2ki.com", 7300, "DXSpider", "New York, USA", "Per inviare spot serve la registrazione"),
    entry("HamServe UK", "dxc.hamserve.uk", 7300, "DXSpider", "Regno Unito", ""),
    entry("Hamcloud", "dx.hamnet.network", 7300, "DXSpider", "Germania", "Dal 2025 raccoglie anche il vecchio DB0LJ"),
    entry("VE7CC", "ve7cc.net", 23, "CC Cluster", "Vancouver, Canada", "Molto veloce, spot automatici RBN filtrati"),
    entry("NC7J", "dxc.nc7j.com", 7373, "AR-Cluster", "Stati Uniti", ""),
    entry("W3LPL", "dxc.w3lpl.net", 7373, "AR-Cluster", "Stati Uniti", "Molto trafficato"),
    entry("AE5E", "dxspots.com", 7300, "CC Cluster", "Minnesota, USA", ""),
    entry("DXFun", "dxfun.com", 8000, "DXSpider", "Internazionale", ""),
    entry("Reverse Beacon Network (CW, RTTY)", "telnet.reversebeacon.net", 7000, "RBN", "Rete mondiale di ricevitori automatici", "Spot automatici, non di persone"),
    entry("Reverse Beacon Network (FT8, FT4)", "telnet.reversebeacon.net", 7001, "RBN", "Rete mondiale di ricevitori automatici", "Spot automatici dei segnali FT8 e FT4"),
];

/// Uno spot con i dati del servizio.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spot {
    /// Numero progressivo: l'interfaccia chiede "da questo in poi".
    pub id: u64,
    pub received_ms: u64,
    pub server: String,
    pub spotter: String,
    pub freq_khz: f64,
    pub dx_call: String,
    pub comment: String,
    pub time_utc: String,
    pub grid: Option<String>,
    pub band: Option<&'static str>,
    pub mode: Option<String>,
    pub country: Option<String>,
    pub continent: Option<String>,
    /// Continente di chi ha mandato lo spot (dal suo nominativo senza «-1», «-#»): per il filtro «Spotter» (Luc ON7KEC, 2026-11-10).
    pub spotter_continent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ServerStatus {
    pub key: String,
    pub name: String,
    /// `connecting`, `connected` o `error`.
    pub state: &'static str,
    pub detail: Option<String>,
    pub spots: u64,
    pub since_ms: u64,
}

/// Dato un nominativo, ne dice paese e continente (dal file cty.dat).
pub type Enricher = Arc<dyn Fn(&str) -> Option<(String, String)> + Send + Sync>;

fn unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

pub struct ClusterService {
    path: PathBuf,
    config: Mutex<Config>,
    spots: Mutex<VecDeque<Spot>>,
    next_id: AtomicU64,
    status: Mutex<BTreeMap<String, ServerStatus>>,
    senders: Mutex<BTreeMap<String, mpsc::UnboundedSender<String>>>,
    tasks: Mutex<Vec<JoinHandle<()>>>,
    enricher: Mutex<Option<Enricher>>,
    /// Il nominativo dei dati di stazione: e' quello con cui si entra nei cluster (quello del file vale solo se questo manca).
    station_call: Mutex<String>,
    /// Spot mandati via telnet che aspettano di tornare indietro dal cluster (`DX de <noi>: ...`): server, DX, chi aspetta.
    waiting: Mutex<Vec<(String, String, oneshot::Sender<()>)>>,
    /// Reverse Beacon Network e server spot locale (`rbn.json` accanto a queste impostazioni).
    rbn: Arc<rbn::RbnService>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl ClusterService {
    /// Legge la configurazione salvata; se manca o e' rovinata parte dai valori predefiniti. Non si collega a nulla.
    pub fn open(path: &Path) -> Arc<ClusterService> {
        let text = std::fs::read_to_string(path).ok();
        let parsed = text.as_deref().and_then(|t| serde_json::from_str::<Config>(t).ok());
        let mut config = match parsed {
            Some(c) => {
                let fixed = c.clone().repaired();
                if fixed != c {
                    tracing::warn!("impostazioni del DX Cluster riparate: un valore non era valido, le credenziali dei cluster restano");
                    backup_cluster_file(path);
                }
                fixed
            }
            None => {
                if text.is_some() {
                    tracing::warn!("impostazioni del DX Cluster illeggibili: copia di sicurezza accanto al file, si riparte da quelle di fabbrica");
                    backup_cluster_file(path);
                }
                Config::default()
            }
        };
        if config.validate().is_err() {
            backup_cluster_file(path);
            config = Config::default();
        }
        aurora_cluster_first(&mut config);
        Arc::new(ClusterService {
            path: path.to_path_buf(),
            config: Mutex::new(config),
            spots: Mutex::new(VecDeque::new()),
            next_id: AtomicU64::new(1),
            status: Mutex::new(BTreeMap::new()),
            senders: Mutex::new(BTreeMap::new()),
            tasks: Mutex::new(Vec::new()),
            enricher: Mutex::new(None),
            station_call: Mutex::new(String::new()),
            waiting: Mutex::new(Vec::new()),
            rbn: rbn::RbnService::open(&path.with_file_name("rbn.json")),
        })
    }

    pub fn config(&self) -> Config {
        lock(&self.config).clone()
    }

    /// Reverse Beacon Network e server spot locale: segue nominativo di stazione e paesi del cluster.
    pub fn rbn(&self) -> Arc<rbn::RbnService> {
        Arc::clone(&self.rbn)
    }

    pub fn set_enricher(&self, enricher: Enricher) {
        self.rbn.set_enricher(Arc::clone(&enricher));
        *lock(&self.enricher) = Some(enricher);
    }

    /// Il nominativo dei dati di stazione (Impostazioni › Stazione): lo si usa sempre per entrare nei cluster, senza doverlo scrivere qui.
    /// Se cambia mentre il cluster e' acceso i collegamenti si rifanno con quello nuovo.
    pub fn set_station_call(self: &Arc<Self>, call: &str) {
        self.rbn.set_station_call(call);
        let call = call.trim().to_uppercase();
        let changed = {
            let mut now = lock(&self.station_call);
            let changed = *now != call;
            *now = call;
            changed
        };
        if changed && lock(&self.config).enabled {
            self.restart();
        }
    }

    /// Il nominativo con cui si entra: quello di stazione; se manca o non e' valido, quello scritto nelle impostazioni del cluster.
    pub fn callsign(&self) -> String {
        let station = lock(&self.station_call).clone();
        if valid_callsign(&station) { station } else { lock(&self.config).callsign.trim().to_uppercase() }
    }

    /// Valida, salva su disco e rifa' i collegamenti con le impostazioni nuove.
    pub fn set_config(self: &Arc<Self>, config: Config) -> Result<(), String> {
        config.validate()?;
        let text = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, &self.path)).map_err(|e| format!("salvataggio: {e}"))?;
        *lock(&self.config) = config;
        self.restart();
        Ok(())
    }

    /// Chiude i collegamenti e li riapre secondo le impostazioni (nessuno se spento o senza nominativo).
    pub fn restart(self: &Arc<Self>) {
        for task in lock(&self.tasks).drain(..) {
            task.abort();
        }
        lock(&self.senders).clear();
        lock(&self.status).clear();
        let config = self.config();
        let callsign = self.callsign();
        if !config.enabled || !valid_callsign(&callsign) {
            return;
        }
        let mut tasks = lock(&self.tasks);
        for server in config.servers.iter().filter(|s| s.enabled) {
            let (svc, server, call, commands) = (Arc::clone(self), server.clone(), callsign.clone(), config.login_commands.clone());
            tasks.push(tokio::spawn(run_server(svc, server, call, commands)));
        }
        if config.web_fallback {
            tasks.push(tokio::spawn(run_web_fallback(Arc::clone(self))));
        }
    }

    /// Gli spot piu' recenti di `since` (piu' nuovi per primi), al massimo `limit`.
    pub fn spots_since(&self, since: u64, limit: usize) -> Vec<Spot> {
        lock(&self.spots).iter().filter(|s| s.id > since).take(limit).cloned().collect()
    }

    pub fn statuses(&self) -> Vec<ServerStatus> {
        lock(&self.status).values().cloned().collect()
    }

    /// Manda un comando a un cluster collegato (per esempio `sh/dx 20`).
    pub fn send_command(&self, server_key: &str, text: &str) -> Result<(), String> {
        if !valid_command(text) {
            return Err("comando non valido".into());
        }
        let senders = lock(&self.senders);
        let sender = senders.get(server_key).ok_or_else(|| "server non collegato".to_string())?;
        sender.send(text.trim().to_string()).map_err(|_| "server non collegato".to_string())
    }

    /// Manda uno spot dal cluster telnet scelto (o dal primo collegato) con il comando `DX <kHz> <nominativo> <commento>` e aspetta che il
    /// cluster lo ripeta (`DX de <noi>: ...`), segno che l'ha accettato. Restituisce il nome del cluster. Il commento si riduce a 30 caratteri
    /// stampabili, come lo tagliano i cluster.
    pub async fn send_spot(&self, dx_call: &str, freq_khz: f64, comment: &str, wait: Duration) -> Result<String, String> {
        let dx = dx_call.trim().to_uppercase();
        if dx.is_empty() || dx.len() > 20 || !dx.chars().all(|c| c.is_ascii_alphanumeric() || c == '/') {
            return Err("nominativo non valido".into());
        }
        if !freq_khz.is_finite() || !(100.0..=1_000_000.0).contains(&freq_khz) {
            return Err("frequenza non valida".into());
        }
        let comment: String = comment.chars().filter(|c| c.is_ascii() && !c.is_ascii_control()).take(30).collect();
        let config = self.config();
        // i cluster da provare, nell'ordine: prima quello scelto per gli spot (se e' nell'elenco e collegato), poi gli altri collegati nell'ordine
        // dell'elenco. Se il primo non risponde si passa subito al successivo
        let candidates: Vec<(String, String, mpsc::UnboundedSender<String>)> = {
            let senders = lock(&self.senders);
            let status = lock(&self.status);
            let connected = |k: &str| status.get(k).is_some_and(|s| s.state == "connected");
            let mut keys: Vec<String> = Vec::new();
            if !config.spot_server.is_empty() && config.servers.iter().any(|s| s.key() == config.spot_server) && connected(&config.spot_server) {
                keys.push(config.spot_server.clone());
            }
            for s in &config.servers {
                let k = s.key();
                if !keys.contains(&k) && connected(&k) {
                    keys.push(k);
                }
            }
            keys.into_iter()
                .filter_map(|k| {
                    let name = config.servers.iter().find(|s| s.key() == k).map_or_else(|| k.clone(), |s| s.name.clone());
                    senders.get(&k).cloned().map(|sender| (k, name, sender))
                })
                .collect()
        };
        if candidates.is_empty() {
            let listed = config.servers.iter().any(|s| s.key() == config.spot_server);
            return Err(if config.spot_server.is_empty() || !listed { "nessun cluster telnet collegato".to_string() } else { format!("il cluster {} non e' collegato", config.spot_server) });
        }
        // con piu' cluster ogni tentativo aspetta poco, cosi' il passaggio al successivo e' subito
        let each = if candidates.len() > 1 { wait.min(Duration::from_secs(8)) } else { wait };
        let command = format!("DX {freq_khz:.1} {dx} {comment}").trim_end().to_string();
        let mut last_error = String::new();
        for (key, name, sender) in candidates {
            let (tx, rx) = oneshot::channel();
            lock(&self.waiting).push((key.clone(), dx.clone(), tx));
            if sender.send(command.clone()).is_err() {
                lock(&self.waiting).retain(|(k, d, _)| !(k == &key && d == &dx));
                last_error = format!("il cluster {name} non e' collegato");
                continue;
            }
            let echoed = tokio::time::timeout(each, rx).await;
            lock(&self.waiting).retain(|(_, _, s)| !s.is_closed());
            match echoed {
                Ok(Ok(())) => return Ok(name),
                _ => last_error = format!("il cluster {name} non ha ripetuto lo spot: forse vuole l'accesso con password (Impostazioni › DX Cluster)"),
            }
        }
        Err(last_error)
    }

    /// Il nostro spot e' tornato indietro da un cluster: chi lo aspettava viene avvisato.
    fn spot_echoed(&self, server_key: &str, spotter: &str, dx_call: &str) {
        let me = self.callsign();
        let base = |c: &str| c.split('-').next().unwrap_or(c).to_uppercase();
        if me.is_empty() || base(spotter) != base(&me) {
            return;
        }
        let mut waiting = lock(&self.waiting);
        let mut i = 0;
        while i < waiting.len() {
            if waiting[i].0 == server_key && waiting[i].1 == dx_call {
                let (_, _, tx) = waiting.remove(i);
                let _ = tx.send(());
            } else {
                i += 1;
            }
        }
    }

    fn set_status(&self, server: &ServerCfg, state: &'static str, detail: Option<String>) {
        let mut all = lock(&self.status);
        let key = server.key();
        let spots = all.get(&key).map_or(0, |s| s.spots);
        all.insert(key.clone(), ServerStatus { key, name: server.name.clone(), state, detail, spots, since_ms: unix_ms() });
    }

    /// Uno spot mandato da noi (pulsante «Spot» di Aurora, via DXSummit): entra subito nell'elenco con il nostro nominativo come spotter. Prima si
    /// vedeva solo se e quando un cluster collegato lo ripeteva, cioe' spesso mai.
    pub fn add_own_spot(&self, dx_call: &str, freq_khz: f64, comment: &str, source: &str) {
        let spotter = self.callsign();
        if spotter.is_empty() || dx_call.trim().is_empty() {
            return;
        }
        let secs = unix_ms() / 1000 % 86_400;
        let parsed = spot::Parsed {
            spotter,
            freq_khz,
            dx_call: dx_call.trim().to_uppercase(),
            comment: comment.trim().to_string(),
            time_utc: format!("{:02}{:02}", secs / 3600, secs / 60 % 60),
            grid: None,
            band: spot::band_of_khz(freq_khz),
            mode: spot::guess_mode(comment, freq_khz),
        };
        self.push_parsed(source, None, parsed);
    }

    fn push_spot(&self, server: &ServerCfg, parsed: spot::Parsed) {
        self.spot_echoed(&server.key(), &parsed.spotter, &parsed.dx_call);
        self.push_parsed(&server.name, Some(server.key()), parsed);
    }

    fn push_parsed(&self, server_name: &str, status_key: Option<String>, parsed: spot::Parsed) {
        let (max_spots, max_age_ms) = {
            let c = lock(&self.config);
            (c.max_spots, u64::from(c.max_age_min) * 60_000)
        };
        let enriched = lock(&self.enricher).as_ref().and_then(|e| e(&parsed.dx_call));
        let spotter_base = parsed.spotter.split('-').next().unwrap_or(&parsed.spotter).to_string();
        let spotter_continent = lock(&self.enricher).as_ref().and_then(|e| e(&spotter_base)).map(|(_, k)| k);
        let now = unix_ms();
        let mut spots = lock(&self.spots);
        // lo stesso spot arriva da piu' cluster: si tiene il primo
        let duplicate = spots
            .iter()
            .take(300)
            .any(|s| s.dx_call == parsed.dx_call && s.spotter == parsed.spotter && s.time_utc == parsed.time_utc && (s.freq_khz - parsed.freq_khz).abs() < 0.15);
        if duplicate {
            return;
        }
        let (country, continent) = enriched.map_or((None, None), |(a, b)| (Some(a), Some(b)));
        spots.push_front(Spot {
            id: self.next_id.fetch_add(1, Ordering::SeqCst),
            received_ms: now,
            server: server_name.to_string(),
            spotter: parsed.spotter,
            freq_khz: parsed.freq_khz,
            dx_call: parsed.dx_call,
            comment: parsed.comment,
            time_utc: parsed.time_utc,
            grid: parsed.grid,
            band: parsed.band,
            mode: parsed.mode,
            country,
            continent,
            spotter_continent,
        });
        spots.truncate(max_spots);
        while spots.back().is_some_and(|s| now.saturating_sub(s.received_ms) > max_age_ms) {
            spots.pop_back();
        }
        drop(spots);
        if let Some(key) = status_key
            && let Some(s) = lock(&self.status).get_mut(&key)
        {
            s.spots += 1;
        }
    }
}

/// Chiave e riga di stato della fonte di riserva dal web.
const WEB_KEY: &str = "web:0";
/// Ogni quanto si guarda se i cluster telnet sono collegati (secondi).
const WEB_CHECK_SECS: u64 = 15;
/// Da quanto tempo devono essere tutti giu' prima di passare al web (secondi): un cluster che si riconnette in fretta non fa partire il web.
const WEB_AFTER_SECS: u64 = 90;
/// Ogni quanto si legge il web quando e' in uso (secondi).
const WEB_POLL_SECS: u64 = 60;

/// Il web serve solo se c'e' almeno un cluster telnet acceso, nessuno e' collegato e la situazione dura da abbastanza.
fn web_needed(enabled_servers: usize, telnet_connected: bool, down_for: Duration) -> bool {
    enabled_servers > 0 && !telnet_connected && down_for >= Duration::from_secs(WEB_AFTER_SECS)
}

/// La fonte di riserva: con tutti i cluster telnet giu' legge gli spot dal web ogni minuto; appena uno telnet si collega smette e toglie la sua riga di stato.
async fn run_web_fallback(svc: Arc<ClusterService>) {
    let server = ServerCfg { name: "Web".into(), host: "web".into(), port: 0, enabled: true, ..ServerCfg::default() };
    let mut down_since: Option<std::time::Instant> = None;
    let mut last_poll: Option<std::time::Instant> = None;
    loop {
        tokio::time::sleep(Duration::from_secs(WEB_CHECK_SECS)).await;
        let enabled = svc.config().servers.iter().filter(|s| s.enabled).count();
        let telnet_up = lock(&svc.status).values().any(|s| s.key != WEB_KEY && s.state == "connected");
        if telnet_up || enabled == 0 {
            down_since = None;
            last_poll = None;
            lock(&svc.status).remove(WEB_KEY);
            continue;
        }
        let since = *down_since.get_or_insert_with(std::time::Instant::now);
        if !web_needed(enabled, telnet_up, since.elapsed()) || last_poll.is_some_and(|t| t.elapsed() < Duration::from_secs(WEB_POLL_SECS)) {
            continue;
        }
        last_poll = Some(std::time::Instant::now());
        match tokio::task::spawn_blocking(web::fetch).await {
            Ok(Ok((name, list))) => {
                let mut named = server.clone();
                named.name = name.to_string();
                svc.set_status(&named, "connected", Some("fonte di riserva: i cluster telnet non rispondono".into()));
                // dal piu' vecchio al piu' nuovo, cosi' il piu' nuovo resta in cima
                for p in list.into_iter().rev() {
                    svc.push_parsed(name, Some(WEB_KEY.to_string()), p);
                }
            }
            Ok(Err(e)) => svc.set_status(&server, "error", Some(e)),
            Err(e) => svc.set_status(&server, "error", Some(e.to_string())),
        }
    }
}

/// Attesa massima fra due tentativi di riconnessione del primo cluster dell'elenco (secondi).
const PRIMARY_RETRY_MAX_SECS: u64 = 120;
/// Attesa massima per gli altri cluster (secondi).
const OTHER_RETRY_MAX_SECS: u64 = 300;
/// Fra un accesso e il successivo dello stesso nominativo allo stesso cluster passano almeno questi secondi: DXSpider (e molti altri) chiude
/// l'accesso troppo ravvicinato e allunga il blocco a ogni nuovo tentativo («Accesso troppo ravvicinato: bloccato per N secondi»); con
/// tentativi ogni 10 s una stazione restava fuori per sempre (segnalazione del gestore di un cluster, 2026-11-29: 1048 chiusure in 2 ore).
const LOGIN_GAP_SECS: u64 = 30;

/// L'ultimo avvio di un accesso per ogni cluster e nominativo, in tutto il programma: anche una riapertura dei collegamenti dalle
/// impostazioni non si fa prima di `LOGIN_GAP_SECS`.
fn last_logins() -> &'static Mutex<std::collections::HashMap<String, std::time::Instant>> {
    static LAST: std::sync::OnceLock<Mutex<std::collections::HashMap<String, std::time::Instant>>> = std::sync::OnceLock::new();
    LAST.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// Quanto aspettare ancora (secondi) prima di un nuovo accesso: `LOGIN_GAP_SECS` dall'ultimo avvio con quella chiave (0 se e' il primo).
fn login_pause(last: Option<std::time::Instant>, now: std::time::Instant) -> u64 {
    match last {
        Some(t) => LOGIN_GAP_SECS.saturating_sub(now.saturating_duration_since(t).as_secs()),
        None => 0,
    }
}

/// I secondi di blocco che il cluster ha detto («bloccato per 120 secondi», «login delayed for 30 secs», «too quickly, wait 60 seconds»):
/// il primo numero seguito da una parola che comincia per «sec», solo se il testo parla di accesso ravvicinato.
pub fn blocked_seconds(text: &str) -> Option<u64> {
    let low = text.to_lowercase();
    let about_login = ["too quickly", "troppo ravvicinato", "login delayed", "login-delay", "too soon", "too fast"].iter().any(|k| low.contains(k));
    if !about_login {
        return None;
    }
    let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    words.windows(2).find_map(|w| (w[1].starts_with("sec") && w[0].chars().all(|c| c.is_ascii_digit())).then(|| w[0].parse().ok()).flatten())
}

/// Tiene un server collegato: se cade riprova con attese sempre piu' lunghe (da 30 s a 2 o 5 minuti), mai a meno di 30 s dall'accesso
/// precedente, e aspetta quanto dice il cluster se rifiuta un accesso troppo ravvicinato.
async fn run_server(svc: Arc<ClusterService>, server: ServerCfg, callsign: String, commands: Vec<String>) {
    let key = server.key();
    let mut wait = LOGIN_GAP_SECS;
    // il primo cluster dell'elenco e' quello da cui partono gli spot: se cade lo si riprova ogni pochi secondi (gli altri fino a 2 minuti),
    // cosi' appena torna disponibile gli spot tornano a lui
    let is_primary = svc.config().servers.first().is_some_and(|s| s.key() == key);
    let max_wait = if is_primary { PRIMARY_RETRY_MAX_SECS } else { OTHER_RETRY_MAX_SECS };
    let login_key = format!("{key}|{}", callsign.to_uppercase());
    loop {
        svc.set_status(&server, "connecting", None);
        // mai due accessi dello stesso nominativo allo stesso cluster a meno di 30 s (anche dopo una riapertura dalle impostazioni)
        let pause = login_pause(lock(last_logins()).get(&login_key).copied(), std::time::Instant::now());
        if pause > 0 {
            tokio::time::sleep(Duration::from_secs(pause)).await;
        }
        lock(last_logins()).insert(login_key.clone(), std::time::Instant::now());
        let (tx, rx) = mpsc::unbounded_channel();
        lock(&svc.senders).insert(key.clone(), tx);
        let started = std::time::Instant::now();
        let outcome = session(&svc, &server, &callsign, &commands, rx).await;
        lock(&svc.senders).remove(&key);
        let detail = match outcome {
            Ok(()) => "connessione chiusa dal server".to_string(),
            Err(e) => e,
        };
        tracing::info!("dx cluster {}: {detail}", server.name);
        let detail_for_wait = detail.clone();
        svc.set_status(&server, "error", Some(detail));
        if started.elapsed() > Duration::from_secs(60) {
            wait = LOGIN_GAP_SECS;
        }
        // il cluster ha detto per quanto tempo l'accesso e' bloccato: non si riprova prima (con un po' di margine, al massimo 15 minuti)
        let told = blocked_seconds(&detail_for_wait).map(|n| (n + 5).min(900));
        let this_wait = told.map_or(wait, |n| n.max(wait));
        tokio::time::sleep(Duration::from_secs(this_wait)).await;
        wait = (wait * 2).min(max_wait);
    }
}

async fn session(svc: &Arc<ClusterService>, server: &ServerCfg, callsign: &str, commands: &[String], mut outgoing: mpsc::UnboundedReceiver<String>) -> Result<(), String> {
    let stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect((server.host.as_str(), server.port)))
        .await
        .map_err(|_| "nessuna risposta dal server".to_string())?
        .map_err(|e| format!("collegamento non riuscito: {e}"))?;
    let (mut reader, mut writer) = stream.into_split();
    svc.set_status(server, "connecting", Some("collegato, attendo l'accesso".into()));
    let login_deadline = tokio::time::Instant::now() + LOGIN_TIMEOUT;
    let mut announced = false;
    let mut history_at: Option<tokio::time::Instant> = None;
    let wants_history = !asks_history(commands);
    let needs_password = !server.password.trim().is_empty();

    let mut decoder = telnet::Decoder::default();
    let mut line: Vec<u8> = Vec::new();
    let mut buf = [0u8; 4096];
    let mut logged_in = false;
    let mut password_sent = false;
    // il cluster ha scritto «Sorry» (DXSpider e simili) dopo l'accesso: poi chiude, e il motivo e' nominativo o password sbagliati
    let mut refused = false;
    // l'ultima riga scritta dal cluster: se chiude, si mostra cosi' l'utente vede cosa ha detto (per esempio il motivo del rifiuto)
    let mut last_said = String::new();
    let login = if server.username.trim().is_empty() { callsign.to_string() } else { server.username.trim().to_uppercase() };
    let mut keepalive = tokio::time::interval(KEEPALIVE);
    keepalive.tick().await;

    loop {
        tokio::select! {
            read = reader.read(&mut buf) => {
                let n = read.map_err(|e| format!("lettura: {e}"))?;
                if n == 0 {
                    if refused {
                        return Err("il cluster ha rifiutato il nominativo o la password: controlla il nome utente e la password nelle impostazioni del DX Cluster".into());
                    }
                    if logged_in && !last_said.is_empty() {
                        return Err(format!("connessione chiusa dal server dopo «{last_said}»"));
                    }
                    return Ok(());
                }
                // PC lento: gli spot arrivati durante la decodifica si leggono appena finisce (al massimo 30 s dopo); nel frattempo il
                // resto aspetta nel buffer della connessione, non si perde niente
                aurora_core::idle::wait_free(aurora_core::idle::MAX_WAIT).await;
                let (text, replies) = decoder.feed(&buf[..n]);
                if !replies.is_empty() {
                    writer.write_all(&replies).await.map_err(|e| format!("scrittura: {e}"))?;
                }
                for byte in text {
                    match byte {
                        b'\n' => {
                            let text = String::from_utf8_lossy(&line).into_owned();
                            line.clear();
                            if logged_in && text.trim().to_ascii_lowercase().starts_with("sorry") {
                                refused = true;
                            }
                            let parsed_spot = spot::parse_spot(&text);
                            if logged_in && !text.trim().is_empty() && parsed_spot.is_none() {
                                last_said = text.trim().chars().take(80).collect();
                            }
                            if let Some(parsed) = parsed_spot {
                                logged_in = true;
                                if !announced {
                                    announced = true;
                                    svc.set_status(server, "connected", None);
                                }
                                svc.push_spot(server, parsed);
                            } else if !logged_in && telnet::is_login_prompt(&text) {
                                logged_in = true;
                                log_in(&mut writer, &login, commands).await?;
                                history_at = wants_history.then(|| tokio::time::Instant::now() + HISTORY_DELAY);
                                announced = true;
                                svc.set_status(server, "connected", None);
                            } else if logged_in && !password_sent && telnet::is_password_prompt(&text) {
                                password_sent = true;
                                send_password(&mut writer, &server.password).await?;
                                history_at = wants_history.then(|| tokio::time::Instant::now() + HISTORY_DELAY);
                            }
                        }
                        // \r, NUL e i BEL (due a fine riga negli spot di DXSpider) non fanno parte del testo
                        control if control < 0x20 && control != b'\t' => {}
                        other => line.push(other),
                    }
                    if line.len() > MAX_LINE {
                        line.clear();
                    }
                }
                // la richiesta del nominativo di solito non finisce con un a capo
                if !logged_in && telnet::is_login_prompt(&String::from_utf8_lossy(&line)) {
                    logged_in = true;
                    line.clear();
                    log_in(&mut writer, &login, commands).await?;
                    history_at = wants_history.then(|| tokio::time::Instant::now() + HISTORY_DELAY);
                    announced = true;
                    svc.set_status(server, "connected", None);
                } else if logged_in && !password_sent && telnet::is_password_prompt(&String::from_utf8_lossy(&line)) {
                    // anche la richiesta della password di solito non finisce con un a capo
                    password_sent = true;
                    line.clear();
                    send_password(&mut writer, &server.password).await?;
                    history_at = wants_history.then(|| tokio::time::Instant::now() + HISTORY_DELAY);
                }
            }
            _ = tokio::time::sleep_until(login_deadline), if !logged_in => {
                return Err("il server risponde ma non chiede il nominativo: lo considero fuori servizio".into());
            }
            _ = async { tokio::time::sleep_until(history_at.unwrap_or_else(tokio::time::Instant::now)).await }, if history_at.is_some() && (!needs_password || password_sent) => {
                history_at = None;
                writer.write_all(format!("sh/dx {HISTORY_SPOTS}\r\n").as_bytes()).await.map_err(|e| format!("scrittura: {e}"))?;
            }
            Some(command) = outgoing.recv() => {
                writer.write_all(format!("{command}\r\n").as_bytes()).await.map_err(|e| format!("scrittura: {e}"))?;
            }
            _ = keepalive.tick() => {
                writer.write_all(b"\r\n").await.map_err(|e| format!("scrittura: {e}"))?;
            }
        }
    }
}

/// Il cluster chiede la password: si manda quella salvata; se non c'e', ci si ferma con un errore che dice cosa fare.
/// La password come la vuole il cluster: senza spazi ai bordi (copiata da una pagina se ne porta dietro, e il cluster risponde «Sorry»).
fn password_to_send(password: &str) -> &str {
    password.trim()
}

async fn send_password(writer: &mut tokio::net::tcp::OwnedWriteHalf, password: &str) -> Result<(), String> {
    let password = password_to_send(password);
    if password.is_empty() {
        return Err("il cluster chiede una password: scrivila nelle impostazioni del DX Cluster".into());
    }
    writer.write_all(format!("{password}\r\n").as_bytes()).await.map_err(|e| format!("scrittura: {e}"))
}

/// Vero se fra i comandi dell'utente c'e' gia' una richiesta di spot recenti (`sh/dx`, `show/dx`): allora non si aggiunge la nostra.
fn asks_history(commands: &[String]) -> bool {
    commands.iter().any(|c| {
        let c = c.trim().to_ascii_lowercase();
        c.starts_with("sh/dx") || c.starts_with("show/dx")
    })
}

async fn log_in(writer: &mut tokio::net::tcp::OwnedWriteHalf, callsign: &str, commands: &[String]) -> Result<(), String> {
    writer.write_all(format!("{callsign}\r\n").as_bytes()).await.map_err(|e| format!("scrittura: {e}"))?;
    for command in commands {
        tokio::time::sleep(Duration::from_millis(400)).await;
        writer.write_all(format!("{}\r\n", command.trim()).as_bytes()).await.map_err(|e| format!("scrittura: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn lo_storico_si_chiede_solo_se_l_utente_non_lo_ha_gia_fatto() {
        assert!(!asks_history(&[]));
        assert!(!asks_history(&["set/dx/filter".to_string()]));
        assert!(asks_history(&["set/ft8".to_string(), " SH/DX 50".to_string()]));
        assert!(asks_history(&["show/dx 10".to_string()]));
    }

    #[test]
    fn il_web_serve_solo_con_tutti_i_telnet_giu_da_abbastanza() {
        let long = Duration::from_secs(WEB_AFTER_SECS);
        assert!(web_needed(4, false, long), "tutti giu' da 90 s: si passa al web");
        assert!(!web_needed(4, false, Duration::from_secs(WEB_AFTER_SECS - 1)), "un cluster che si riconnette in fretta non fa partire il web");
        assert!(!web_needed(4, true, long), "basta un cluster telnet collegato");
        assert!(!web_needed(0, false, long), "senza cluster telnet accesi non si va sul web da soli");
    }

    #[test]
    fn la_configurazione_vecchia_senza_il_web_lo_ha_acceso() {
        let c: Config = serde_json::from_str(r#"{"enabled":true,"callsign":"IU3ABC","servers":[],"login_commands":[],"max_spots":500,"max_age_min":60}"#).expect("config");
        assert!(c.web_fallback, "di fabbrica la riserva dal web e' accesa");
        assert!(Config::default().web_fallback);
    }

    #[test]
    fn il_cluster_che_dice_i_secondi_di_blocco_si_ascolta() {
        use super::blocked_seconds;
        assert_eq!(blocked_seconds("connessione chiusa dal server dopo «Accesso troppo ravvicinato: bloccato per 120 secondi»"), Some(120));
        assert_eq!(blocked_seconds("Logging in too quickly, login delayed for 30 secs"), Some(30));
        assert_eq!(blocked_seconds("too quickly, wait 60 seconds"), Some(60));
        // senza accesso ravvicinato o senza numero non c'e' niente da ascoltare
        assert_eq!(blocked_seconds("Sorry, wrong password after 3 seconds"), None);
        assert_eq!(blocked_seconds("login delayed"), None);
        assert_eq!(blocked_seconds(""), None);
    }

    #[test]
    fn fra_due_accessi_passano_almeno_trenta_secondi() {
        use super::{login_pause, LOGIN_GAP_SECS};
        use std::time::{Duration, Instant};
        let now = Instant::now();
        assert_eq!(login_pause(None, now), 0);
        assert_eq!(login_pause(Some(now), now), LOGIN_GAP_SECS);
        assert_eq!(login_pause(Some(now - Duration::from_secs(10)), now), LOGIN_GAP_SECS - 10);
        assert_eq!(login_pause(Some(now - Duration::from_secs(45)), now), 0);
    }

    use super::*;
    use tokio::{
        io::{AsyncBufReadExt, BufReader},
        net::TcpListener,
    };

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aurora-cluster-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("dx-cluster.json")
    }

    fn local(port: u16) -> ServerCfg {
        ServerCfg { name: "Prova".into(), host: "127.0.0.1".into(), port, enabled: true, ..ServerCfg::default() }
    }

    #[test]
    fn a_password_copied_with_spaces_around_it_is_sent_without_them() {
        assert_eq!(password_to_send("  segreta  "), "segreta");
        assert_eq!(password_to_send("	segreta
"), "segreta");
        assert_eq!(password_to_send("se gre ta"), "se gre ta", "gli spazi dentro restano");
        assert_eq!(password_to_send("   "), "", "solo spazi = nessuna password");
    }

    #[tokio::test]
    async fn the_probe_reaches_a_live_server_and_reads_its_welcome() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            s.write_all(&[255, 253, 24]).await.unwrap();
            s.write_all(b"\r\nBenvenuti nel cluster di prova\r\nlogin: ").await.unwrap();
            tokio::time::sleep(Duration::from_millis(300)).await;
        });
        let p = probe("127.0.0.1", port).await;
        assert!(p.ok, "{p:?}");
        assert_eq!(p.banner.as_deref(), Some("Benvenuti nel cluster di prova"));
        assert!(p.ms.is_some() && p.error.is_none());
    }

    #[tokio::test]
    async fn the_probe_says_why_a_server_does_not_answer() {
        let closed = probe("127.0.0.1", 1).await;
        assert!(!closed.ok && closed.error.is_some() && closed.ms.is_none(), "{closed:?}");
        assert!(!probe("; rm", 7300).await.ok);
        assert!(!probe("host.example", 0).await.ok);
    }

    #[test]
    fn the_defaults_are_valid_and_off() {
        let c = Config::default();
        assert!(c.validate().is_ok());
        assert!(c.enabled, "acceso di fabbrica: si collega appena c'e' il nominativo di stazione");
        assert!(c.servers.len() <= MAX_SERVERS);
    }

    #[test]
    fn the_catalog_entries_are_all_valid_servers() {
        for e in CATALOG {
            let s = ServerCfg { name: e.name.into(), host: e.host.into(), port: e.port, enabled: true, ..ServerCfg::default() };
            assert!(Config { servers: vec![s], ..Config::default() }.validate().is_ok(), "{}", e.name);
        }
    }

    #[test]
    fn refuses_invalid_values() {
        let bad = |f: &dyn Fn(&mut Config)| {
            let mut c = Config::default();
            f(&mut c);
            c.validate().is_err()
        };
        assert!(bad(&|c| c.callsign = "AB".into()));
        assert!(bad(&|c| c.callsign = "NOCIFRA".into()));
        assert!(bad(&|c| c.callsign = "A1 B2".into()));
        assert!(bad(&|c| c.servers[0].host = "; rm".into()));
        assert!(bad(&|c| c.servers[0].port = 0));
        assert!(bad(&|c| c.servers[0].name = String::new()));
        assert!(bad(&|c| c.servers = (0..9).map(|i| local(7000 + i)).collect()));
        assert!(bad(&|c| c.login_commands = vec!["a\r\nb".into()]));
        assert!(bad(&|c| c.login_commands = vec![String::new()]));
        assert!(bad(&|c| c.login_commands = vec!["dx 14074 K1ABC cq".into()]), "niente spot pubblici");
        assert!(bad(&|c| c.login_commands = vec!["ann/full ciao a tutti".into()]));
        assert!(bad(&|c| c.login_commands = vec!["talk W1AW ciao".into()]));
        assert!(bad(&|c| c.login_commands = vec!["x".repeat(81)]));
        assert!(bad(&|c| c.max_spots = 10));
        assert!(bad(&|c| c.max_age_min = 1));
        let ok = Config {
            callsign: "IU3ABC".into(),
            login_commands: vec!["set/ft8".into(), "SH/DX 10".into(), "accept/spots on hf/ft8".into()],
            ..Config::default()
        };
        assert!(ok.validate().is_ok());
    }

    #[tokio::test]
    async fn nothing_connects_while_switched_off_or_without_a_callsign() {
        let svc = ClusterService::open(&temp("off"));
        let mut c = Config { servers: vec![local(9)], ..Config::default() };
        svc.set_config(c.clone()).unwrap();
        assert!(svc.statuses().is_empty(), "spento");
        c.enabled = true;
        svc.set_config(c).unwrap();
        assert!(svc.statuses().is_empty(), "senza nominativo");
    }

    #[tokio::test]
    async fn logs_in_collects_spots_and_forwards_commands() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (read, mut write) = stream.into_split();
            let mut reader = BufReader::new(read);
            write.write_all(&[255, 253, 24]).await.unwrap(); // IAC DO TERMINAL-TYPE
            write.write_all(b"Benvenuti\r\nlogin: ").await.unwrap();
            // prima del nominativo il client rifiuta l'opzione proposta (byte di telnet): si legge in byte
            let mut call = Vec::new();
            reader.read_until(10, &mut call).await.unwrap();
            let refusal_or_call = String::from_utf8_lossy(&call).into_owned();
            write.write_all(b"Hello IU3ABC, there are 3 users\r\nDX de W3LPL:     14074.0  JA1ABC       FT8 -10 dB                     1234Z\r\n").await.unwrap();
            write.write_all(b"DX de W3LPL:     14074.0  JA1ABC       FT8 -10 dB                     1234Z\r\n").await.unwrap();
            // come i veri DXSpider: senza commento e con due BEL in fondo alla riga
            write.write_all(b"DX de ON6VL:      7124.7  OT5A                                        1406Z\x07\x07\r\n").await.unwrap();
            write.write_all(b"DX de G4ABC:      7010.5  K1ABC        cw 22 wpm       0856Z IO91\r\n").await.unwrap();
            let mut history = Vec::new();
            reader.read_until(10, &mut history).await.unwrap();
            let mut command = Vec::new();
            reader.read_until(10, &mut command).await.unwrap();
            // arrivano il comando dell'utente e lo storico che Aurora chiede da sola, in uno o nell'altro ordine
            let mut both = [String::from_utf8_lossy(&history).trim().to_string(), String::from_utf8_lossy(&command).trim().to_string()];
            both.sort();
            (refusal_or_call, both.join("|"))
        });

        let svc = ClusterService::open(&temp("flow"));
        svc.set_enricher(Arc::new(|call: &str| (call == "JA1ABC").then(|| ("Japan".to_string(), "AS".to_string()))));
        let c = Config { enabled: true, callsign: "IU3ABC".into(), servers: vec![local(port)], ..Config::default() };
        svc.set_config(c).unwrap();

        let mut waited = 0;
        while svc.spots_since(0, 10).len() < 3 && waited < 60 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            waited += 1;
        }
        let spots = svc.spots_since(0, 10);
        assert_eq!(spots.len(), 3, "lo spot doppio si tiene una volta sola: {spots:?}");
        assert_eq!(spots[0].dx_call, "K1ABC", "i piu' nuovi per primi");
        assert_eq!(spots[0].grid.as_deref(), Some("IO91"));
        assert_eq!(spots[1].dx_call, "OT5A", "la riga con i BEL e senza commento e' uno spot");
        assert_eq!(spots[1].time_utc, "1406");
        assert_eq!(spots[2].country.as_deref(), Some("Japan"));
        assert_eq!(svc.spots_since(spots[2].id, 10).len(), 2, "dall'id in poi");
        let status = svc.statuses();
        assert_eq!((status[0].state, status[0].spots), ("connected", 3));

        svc.send_command(&format!("127.0.0.1:{port}"), "sh/dx 5").unwrap();
        assert!(svc.send_command("altro:1", "sh/dx").is_err());
        assert!(svc.send_command(&format!("127.0.0.1:{port}"), "dx 14074 K1ABC").is_err(), "uno spot e' pubblico");
        assert!(svc.send_command(&format!("127.0.0.1:{port}"), "a\nb").is_err());
        let (call, command) = server.await.unwrap();
        assert!(call.contains("IU3ABC"), "{call:?}");
        assert_eq!(command, "sh/dx 30|sh/dx 5", "il comando dell'utente e lo storico chiesto in automatico");
    }

    #[test]
    fn by_default_the_aurora_cluster_comes_first_and_spots_go_out_by_telnet_from_it() {
        let c = Config::default();
        assert_eq!(c.spot_via, SpotVia::Telnet);
        assert_eq!(c.spot_server, "cluster.iu3wjq.com:8000");
        assert_eq!(c.servers[0].key(), "cluster.iu3wjq.com:8000");
        assert_eq!(c.servers[0].name, "IU3WJQ-7");
        let keys: Vec<String> = c.servers.iter().map(ServerCfg::key).collect();
        assert_eq!(keys, ["cluster.iu3wjq.com:8000", "hamqth.com:7300", "dx.hamnet.network:7300", "ve7cc.net:23"], "i quattro server di serie");
        assert!(c.validate().is_ok());
    }

    /// Un valore sbagliato nel file non cancella le credenziali degli altri cluster.
    #[test]
    fn a_bad_value_in_the_file_does_not_wipe_the_saved_credentials() {
        let server = |name: &str, host: &str, user: &str, pass: &str| ServerCfg { name: name.into(), host: host.into(), port: 7300, enabled: true, username: user.into(), password: pass.into(), ..ServerCfg::default() };
        let c = Config {
            callsign: "non un nominativo!".into(),
            servers: vec![server("Mio", "a.b", "IU3ABC-2", "segreta"), server("Altro", "c.d", "not a call", "x
y")],
            max_spots: 9_999_999,
            ..Config::default()
        };
        assert!(c.validate().is_err());
        let fixed = c.repaired();
        assert!(fixed.validate().is_ok());
        assert_eq!((fixed.servers[0].username.as_str(), fixed.servers[0].password.as_str()), ("IU3ABC-2", "segreta"), "credenziali valide intatte");
        assert!(fixed.servers[1].username.is_empty() && fixed.servers[1].password.is_empty());
        // da file: la copia di sicurezza resta accanto
        let path = temp("repair");
        let bad = serde_json::json!({ "enabled": true, "callsign": "", "servers": [{ "name": "Mio", "host": "a.b", "port": 7300, "enabled": true, "username": "IU3ABC", "password": "segreta" }], "login_commands": ["dx 14074 K1ABC"], "max_spots": 500, "max_age_min": 60 });
        std::fs::write(&path, bad.to_string()).unwrap();
        let svc = ClusterService::open(&path);
        let cfg = svc.config();
        assert!(cfg.servers.iter().any(|s| s.name == "Mio" && s.password == "segreta"), "la password e' ancora li'");
        assert!(cfg.login_commands.is_empty(), "il comando non valido e' tolto");
        assert!(path.with_extension("json.bak").exists());
    }

    #[test]
    fn the_aurora_cluster_is_moved_to_the_top_of_an_existing_list_and_renamed() {
        let server = |name: &str, host: &str, port: u16| ServerCfg { name: name.into(), host: host.into(), port, enabled: true, ..ServerCfg::default() };
        let mut c = Config { servers: vec![server("HamQTH", "hamqth.com", 7300), server("IU3WJQ", "cluster.iu3wjq.com", 8000), server("Altro", "a.b", 7300)], ..Config::default() };
        aurora_cluster_first(&mut c);
        let names: Vec<&str> = c.servers.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["IU3WJQ-7", "HamQTH", "Altro"]);
        // un nome scelto dall'utente non si cambia, senza il cluster l'elenco resta com'e'
        let mut c = Config { servers: vec![server("HamQTH", "hamqth.com", 7300), server("Mio", "cluster.iu3wjq.com", 8000)], ..Config::default() };
        aurora_cluster_first(&mut c);
        assert_eq!((c.servers[0].name.as_str(), c.servers[1].name.as_str()), ("Mio", "HamQTH"));
        let mut c = Config { servers: vec![server("HamQTH", "hamqth.com", 7300)], ..Config::default() };
        aurora_cluster_first(&mut c);
        assert_eq!(c.servers.len(), 1);
    }

    /// Il cluster scelto per gli spot non ripete lo spot: si passa subito al successivo collegato.
    #[tokio::test]
    async fn a_spot_falls_back_to_the_next_connected_cluster_when_the_first_does_not_repeat_it() {
        let first_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let second_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (p1, p2) = (first_listener.local_addr().unwrap().port(), second_listener.local_addr().unwrap().port());
        // il primo accetta l'accesso ma non ripete mai lo spot
        let first = tokio::spawn(async move {
            let (stream, _) = first_listener.accept().await.unwrap();
            let (read, mut write) = stream.into_split();
            let mut reader = BufReader::new(read);
            write.write_all(b"login: ").await.unwrap();
            let mut login = String::new();
            reader.read_line(&mut login).await.unwrap();
            let mut history = String::new();
            reader.read_line(&mut history).await.unwrap();
            let mut got = String::new();
            reader.read_line(&mut got).await.unwrap();
            got
        });
        // il secondo ripete lo spot
        let second = tokio::spawn(async move {
            let (stream, _) = second_listener.accept().await.unwrap();
            let (read, mut write) = stream.into_split();
            let mut reader = BufReader::new(read);
            write.write_all(b"login: ").await.unwrap();
            let mut login = String::new();
            reader.read_line(&mut login).await.unwrap();
            let mut history = String::new();
            reader.read_line(&mut history).await.unwrap();
            let mut got = String::new();
            reader.read_line(&mut got).await.unwrap();
            write.write_all(b"DX de IU3ABC:   14083.2  IZ7XYZ       FT8                      1713Z
").await.unwrap();
            got
        });
        let svc = ClusterService::open(&temp("fallback"));
        let mut a = local(p1);
        a.name = "Primo".into();
        let mut b = local(p2);
        b.name = "Secondo".into();
        let c = Config { enabled: true, callsign: "IU3ABC".into(), servers: vec![a.clone(), b], spot_via: SpotVia::Telnet, spot_server: a.key(), ..Config::default() };
        svc.set_config(c).unwrap();
        let mut waited = 0;
        while svc.statuses().iter().filter(|s| s.state == "connected").count() < 2 && waited < 50 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            waited += 1;
        }
        tokio::time::sleep(Duration::from_millis(2000)).await;
        let done = svc.send_spot("iz7xyz", 14083.2, "FT8", Duration::from_millis(600)).await;
        assert_eq!(done.as_deref(), Ok("Secondo"), "passa al successivo");
        assert_eq!(first.await.unwrap().trim(), "DX 14083.2 IZ7XYZ FT8");
        assert_eq!(second.await.unwrap().trim(), "DX 14083.2 IZ7XYZ FT8");
    }

    #[tokio::test]
    async fn logs_in_with_name_and_password_and_a_spot_counts_only_when_the_cluster_repeats_it() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (read, mut write) = stream.into_split();
            let mut reader = BufReader::new(read);
            write.write_all(b"Please enter your real callsign:\r\nlogin: ").await.unwrap();
            let mut login = String::new();
            reader.read_line(&mut login).await.unwrap();
            write.write_all(b"password: ").await.unwrap();
            let mut password = String::new();
            reader.read_line(&mut password).await.unwrap();
            write.write_all(b"Hello IU3ABC-2\r\n").await.unwrap();
            let mut history = String::new();
            reader.read_line(&mut history).await.unwrap();
            // il primo spot si ripete (accettato), il secondo no
            let mut first = String::new();
            reader.read_line(&mut first).await.unwrap();
            write.write_all(b"DX de IU3ABC-2:   14083.2  IZ7XYZ       FT8 +5 dB                      1713Z\r\n").await.unwrap();
            let mut second = String::new();
            reader.read_line(&mut second).await.unwrap();
            (login, password, first, second)
        });

        let svc = ClusterService::open(&temp("spot"));
        let mut cfg = local(port);
        cfg.username = "IU3ABC-2".into();
        cfg.password = "segreta".into();
        let c = Config { enabled: true, callsign: "IU3ABC".into(), servers: vec![cfg], spot_via: SpotVia::Telnet, ..Config::default() };
        svc.set_config(c).unwrap();
        let mut waited = 0;
        while !svc.statuses().first().is_some_and(|s| s.state == "connected") && waited < 50 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            waited += 1;
        }
        tokio::time::sleep(Duration::from_millis(2000)).await;

        let done = svc.send_spot("iz7xyz", 14083.2, "FT8 +5 dB \u{7}", Duration::from_secs(5)).await;
        assert_eq!(done.as_deref(), Ok("Prova"));
        let refused = svc.send_spot("K1ABC", 7010.5, "cw", Duration::from_millis(500)).await;
        assert!(refused.is_err_and(|e| e.contains("non ha ripetuto")));
        assert!(svc.send_spot("K1ABC", f64::NAN, "", Duration::from_millis(10)).await.is_err());

        let (login, password, first, second) = server.await.unwrap();
        assert_eq!(login.trim(), "IU3ABC-2");
        assert_eq!(password.trim(), "segreta");
        assert_eq!(first.trim(), "DX 14083.2 IZ7XYZ FT8 +5 dB", "commento senza caratteri di controllo");
        assert_eq!(second.trim(), "DX 7010.5 K1ABC cw");
    }

    #[test]
    fn a_login_name_must_be_a_callsign_and_old_files_without_the_new_fields_still_load() {
        let mut c = Config::default();
        c.servers[0].username = "not a call".into();
        assert!(c.validate().is_err());
        c.servers[0].username = "IU3ABC-2".into();
        c.servers[0].password = "a\nb".into();
        assert!(c.validate().is_err());
        let old = r#"{"enabled":true,"callsign":"","servers":[{"name":"A","host":"a.b","port":7300,"enabled":true}],"login_commands":[],"max_spots":500,"max_age_min":60}"#;
        let parsed: Config = serde_json::from_str(old).unwrap();
        assert_eq!(parsed.spot_via, SpotVia::Telnet, "di base gli spot partono dal cluster telnet");
        assert!(parsed.servers[0].password.is_empty());
    }

    #[tokio::test]
    async fn an_unreachable_server_is_reported_as_an_error() {
        let svc = ClusterService::open(&temp("down"));
        let c = Config { enabled: true, callsign: "IU3ABC".into(), servers: vec![local(1)], ..Config::default() };
        svc.set_config(c).unwrap();
        let mut waited = 0;
        while svc.statuses().first().is_none_or(|s| s.state != "error") && waited < 60 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            waited += 1;
        }
        let status = svc.statuses();
        assert_eq!(status[0].state, "error");
        assert!(status[0].detail.is_some());
    }

    #[test]
    fn the_configuration_survives_a_restart_and_a_broken_file_gives_the_defaults() {
        let path = temp("persist");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let svc = ClusterService::open(&path);
            let mut c = svc.config();
            c.callsign = "IU3ABC".into();
            c.max_spots = 123;
            svc.set_config(c.clone()).unwrap();
            assert_eq!(ClusterService::open(&path).config(), c);
        });
        std::fs::write(&path, "non e' json").unwrap();
        assert_eq!(ClusterService::open(&path).config(), Config::default());
    }

    #[test]
    fn the_station_callsign_is_used_and_the_written_one_only_without_it() {
        let svc = ClusterService::open(&temp("default"));
        // spento, per non collegarsi davvero durante la prova
        svc.set_config(Config { enabled: false, ..Config::default() }).expect("salvato");
        assert_eq!(svc.callsign(), "", "nessun nominativo: non si entra");
        svc.set_station_call("iu3abc");
        assert_eq!(svc.callsign(), "IU3ABC", "quello dei dati di stazione, senza scriverlo nel cluster");
        svc.set_station_call("");
        assert_eq!(svc.callsign(), "");
    }
}
