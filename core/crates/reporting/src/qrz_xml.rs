//! Ricerca dei nominativi su QRZ.com con la sua interfaccia XML (`https://xmldata.qrz.com/xml/current/`, documentazione «QRZ XML Logbook Data
//! Specification», versione 1.34). E' un servizio diverso dal logbook ([`crate::qrz`]): vuole utente e password di QRZ, non la chiave del logbook.
//!
//! - Accesso: `?username=..&password=..&agent=..` risponde un nodo `<Session>` con `<Key>` (la chiave della sessione), `<Count>`, `<SubExp>`
//!   (scadenza dell'abbonamento XML oppure `non-subscriber`) e a volte `<Message>`; con credenziali sbagliate `<Error>` e nessuna `<Key>`.
//! - Ricerca: `?s=KEY&callsign=..` risponde `<Callsign>` (campi `call`, `fname`, `name`, `addr2` = citta', `country`, ...) e di nuovo `<Session>`.
//!   Una risposta senza `<Key>` vuol dire che la sessione non vale piu' (`Session Timeout`, `Invalid session key`): si rifa' l'accesso una volta.
//!   Un nominativo che non c'e' da' `<Error>Not found: XX1XX</Error>`.
//! - Senza abbonamento XML QRZ da' solo dati ridotti (la documentazione non dice quali campi: si prende quello che arriva) e lo dice con
//!   `<Message>A subscription is required to obtain the complete data</Message>`.
//!
//!
//! Lo stesso servizio fa anche la ricerca su HamQTH (`https://www.hamqth.com/xml.php`, API v1, gratuita con utente e password di HamQTH):
//! accesso `?u=..&p=..` -> `<session><session_id>`; ricerca `?id=..&callsign=..&prg=..` -> `<search>` (`nick`, `adr_name`, `adr_city`, `qth`,
//! `country`, `picture` = indirizzo assoluto della foto); errori in `<session><error>`: «Wrong user name or password», «Session does not exist or expired» (la sessione dura un'ora),
//! «Callsign not found».
//!
//! Del nominativo cercato si tengono **solo** nome, cognome, citta', stato, paese, locatore, le voci sulle QSL e (#162) l'indirizzo
//! della foto (`image` di QRZ, `picture` di HamQTH, usate solo con «Foto della stazione» accesa per quel servizio): email, indirizzo, telefono, data di nascita e il resto non si
//! leggono nemmeno. I risultati (anche «non trovato») restano in memoria per [`CACHE_SECS`]; la password non entra mai nel registro.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::Duration,
};

use serde::Serialize;

use crate::upload::{agent, short};

pub const URL: &str = "https://xmldata.qrz.com/xml/current/";
pub const HAMQTH_URL: &str = "https://www.hamqth.com/xml.php";
/// Il nome della password di QRZ.com nella protezione dei segreti.
pub const SECRET: &str = "qrz-xml";
/// La password di HamQTH.
pub const HAMQTH_SECRET: &str = "hamqth";

/// Quale servizio di ricerca.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Qrz,
    HamQth,
}

impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Provider::Qrz => "QRZ.com",
            Provider::HamQth => "HamQTH",
        }
    }
}
/// Quanto resta valido un risultato in memoria (tre giorni).
pub const CACHE_SECS: u64 = 3 * 24 * 3600;
/// Quanti nominativi al massimo in memoria.
pub const CACHE_MAX: usize = 5000;
pub const TIMEOUT: Duration = Duration::from_secs(8);

/// Quello che si mostra del nominativo cercato.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Person {
    pub call: String,
    /// Nome (`fname`).
    pub fname: String,
    /// Cognome (`name`).
    pub name: String,
    /// Citta' (`addr2`).
    pub city: String,
    pub country: String,
    /// Stato o provincia (`state` di QRZ, `us_state` di HamQTH), vuoto se il servizio non lo dice.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub state: String,
    /// Usa LoTW (`lotw` di QRZ, `lotw` di HamQTH); `None` se il servizio non lo dice.
    pub lotw: Option<bool>,
    /// Accetta eQSL (`eqsl`).
    pub eqsl: Option<bool>,
    /// Accetta la QSL diretta per posta (`mqsl` di QRZ, `qsldirect` di HamQTH).
    pub direct: Option<bool>,
    /// Il QSL manager (`qslmgr` di QRZ, `qsl_via` di HamQTH), vuoto se non c'e'.
    pub qsl_via: String,
    /// Accetta la QSL via bureau (`qsl` di HamQTH; QRZ non lo dice).
    pub bureau: Option<bool>,
    /// Locatore (`grid` di QRZ e di HamQTH), vuoto se il servizio non lo dice: serve a compilare il log (SSTV).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub grid: String,
    /// Indirizzo della foto della stazione (`image` di QRZ, solo https su un dominio di QRZ, oppure `picture` di HamQTH, solo https su
    /// hamqth.com: vedi [`qrz_photo_ok`] e [`hamqth_photo_ok`]); vuoto se non c'e' o se l'abbonamento QRZ non la da'. Non si mostra mai nel riquadro: la foto passa dal motore ([`PhotoCache`]).
    #[serde(skip)]
    pub image: String,
}

impl Person {
    /// Nessuna informazione sulle QSL: vale la pena chiedere a un altro servizio.
    pub fn qsl_unknown(&self) -> bool {
        self.lotw.is_none() && self.eqsl.is_none() && self.direct.is_none() && self.bureau.is_none() && self.qsl_via.is_empty()
    }

    /// Completa con un'altra ricerca le QSL (e nome/citta' se mancano), senza toccare quello che c'e' gia'.
    pub fn fill_from(&mut self, other: &Person) {
        self.lotw = self.lotw.or(other.lotw);
        self.eqsl = self.eqsl.or(other.eqsl);
        self.direct = self.direct.or(other.direct);
        self.bureau = self.bureau.or(other.bureau);
        if self.qsl_via.is_empty() {
            self.qsl_via = other.qsl_via.clone();
        }
        if self.city.is_empty() {
            self.city = other.city.clone();
        }
        if self.state.is_empty() {
            self.state = other.state.clone();
        }
        if self.grid.is_empty() {
            self.grid = other.grid.clone();
        }
        if self.fname.is_empty() && self.name.is_empty() {
            self.fname = other.fname.clone();
            self.name = other.name.clone();
        }
    }
}

/// «1»/«Y» = si', «0»/«N» = no, altro o assente = non si sa.
fn yes_no(v: Option<String>) -> Option<bool> {
    match v?.trim().to_ascii_uppercase().as_str() {
        "1" | "Y" | "YES" => Some(true),
        "0" | "N" | "NO" => Some(false),
        _ => None,
    }
}

/// L'esito di una ricerca.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Yes(Person),
    NotFound,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LookupError {
    /// Utente o password rifiutati (con il testo di QRZ).
    Login(String),
    /// Rete, tempo scaduto, risposta d'errore.
    Network(String),
    /// Risposta non leggibile o errore di QRZ.
    Service(String),
}

impl LookupError {
    pub fn message(&self) -> String {
        match self {
            LookupError::Login(m) => format!("accesso rifiutato ({m})"),
            LookupError::Network(m) => format!("servizio non raggiungibile ({m})"),
            LookupError::Service(m) => m.clone(),
        }
    }
}

#[derive(Default)]
struct State {
    /// Per quale utente valgono sessione e risultati.
    user: String,
    key: Option<String>,
    /// `Some(false)` = sessione senza abbonamento XML (dati ridotti).
    subscriber: Option<bool>,
    cache: HashMap<String, (u64, Found)>,
}

/// Il servizio di ricerca: una sessione per volta, risultati in memoria.
pub struct Lookup {
    provider: Provider,
    url: String,
    user_agent: String,
    timeout: Duration,
    state: Mutex<State>,
}

/// Il testo del primo `<tag>...</tag>` (con le entita' XML sciolte).
fn tag(body: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = body.find(&open)? + open.len();
    let end = body[start..].find(&close)? + start;
    let text = body[start..end].replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&");
    Some(text.trim().to_string())
}

/// Il blocco `<name>...</name>` intero (vuoto se manca).
fn block<'a>(body: &'a str, name: &str) -> &'a str {
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    match (body.find(&open), body.find(&close)) {
        (Some(a), Some(b)) if b > a => &body[a..b],
        _ => "",
    }
}

/// La sessione di una risposta: chiave, abbonamento, errore.
#[derive(Debug, PartialEq, Eq)]
pub struct Session {
    pub key: Option<String>,
    pub subscriber: bool,
    pub expires: String,
    pub error: Option<String>,
}

pub fn read_session(body: &str) -> Option<Session> {
    if body.contains("<session>") {
        let s = block(body, "session");
        return Some(Session { key: tag(s, "session_id").filter(|k| !k.is_empty()), subscriber: true, expires: String::new(), error: tag(s, "error").filter(|e| !e.is_empty()) });
    }
    let s = block(body, "Session");
    if s.is_empty() {
        return None;
    }
    let expires = tag(s, "SubExp").unwrap_or_default();
    let message = tag(s, "Message").unwrap_or_default();
    let subscriber = !expires.is_empty() && !expires.eq_ignore_ascii_case("non-subscriber") && !message.to_lowercase().contains("subscription is required");
    Some(Session { key: tag(s, "Key").filter(|k| !k.is_empty()), subscriber, expires, error: tag(s, "Error").filter(|e| !e.is_empty()) })
}

/// Un locatore Maidenhead valido (4, 6 o 8 caratteri), con le lettere come si scrivono di solito (IO91wm), o vuoto.
fn grid_of(text: &str) -> String {
    let g: Vec<char> = text.trim().chars().collect();
    let ok = matches!(g.len(), 4 | 6 | 8)
        && g[0].is_ascii_alphabetic()
        && g[1].is_ascii_alphabetic()
        && g[2].is_ascii_digit()
        && g[3].is_ascii_digit()
        && (g.len() < 6 || (g[4].is_ascii_alphabetic() && g[5].is_ascii_alphabetic()))
        && (g.len() < 8 || (g[6].is_ascii_digit() && g[7].is_ascii_digit()));
    if !ok {
        return String::new();
    }
    g.iter().enumerate().map(|(i, c)| if i < 2 { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }).collect()
}

/// Solo i campi ammessi del nodo `<Callsign>`.
pub fn read_person(body: &str) -> Option<Person> {
    let h = block(body, "search");
    if !h.is_empty() {
        // HamQTH: `nick` e' il nome con cui la stazione si fa chiamare, `adr_name` il nome completo (vuoto se nascosto)
        let get = |n: &str| short(&tag(h, n).unwrap_or_default(), 60);
        let full = get("adr_name");
        let city = if get("adr_city").is_empty() { get("qth") } else { get("adr_city") };
        let (fname, name) = if full.is_empty() { (get("nick"), String::new()) } else { (String::new(), full) };
        return Some(Person {
            call: get("callsign").to_uppercase(),
            fname,
            name,
            city,
            country: get("country"),
            state: get("us_state").to_uppercase(),
            lotw: yes_no(tag(h, "lotw")),
            eqsl: yes_no(tag(h, "eqsl")),
            direct: yes_no(tag(h, "qsldirect")),
            qsl_via: get("qsl_via"),
            bureau: yes_no(tag(h, "qsl")),
            grid: grid_of(&get("grid")),
            // la foto della stazione (#162): solo https su hamqth.com, l'indirizzo non si mostra mai
            image: tag(h, "picture").filter(|u| hamqth_photo_ok(u)).unwrap_or_default(),
        });
    }
    let c = block(body, "Callsign");
    if c.is_empty() {
        return None;
    }
    let get = |n: &str| short(&tag(c, n).unwrap_or_default(), 60);
    Some(Person {
        call: get("call").to_uppercase(),
        fname: get("fname"),
        name: get("name"),
        city: get("addr2"),
        country: get("country"),
        state: get("state").to_uppercase(),
        lotw: yes_no(tag(c, "lotw")),
        eqsl: yes_no(tag(c, "eqsl")),
        direct: yes_no(tag(c, "mqsl")),
        qsl_via: get("qslmgr"),
        bureau: None,
        grid: grid_of(&get("grid")),
        image: tag(c, "image").filter(|u| qrz_photo_ok(u)).unwrap_or_default(),
    })
}

/// L'indirizzo di una foto si scarica solo se e' https su un dominio ammesso (l'indirizzo arriva dalla risposta: niente richieste verso
/// indirizzi qualsiasi), senza credenziali, porta, spazi, barre rovesciate o caratteri codificati nel nome del server. `domains` sono i
/// domini ammessi: vale il dominio stesso o un suo sottodominio (`www.`), mai un dominio che lo contiene soltanto (`hamqth.com.evil.tld`).
fn host_ok(url: &str, domains: &[&str]) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    if url.len() > 400 || url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') {
        return false;
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default().to_ascii_lowercase();
    // solo lettere, cifre, punto e trattino nel nome del server: niente che un altro lettore di indirizzi possa leggere in modo diverso
    let plain = host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    if host.is_empty() || !plain || host.ends_with('.') || host.starts_with('.') || host.contains("..") {
        return false;
    }
    domains.iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

/// Foto di QRZ: https su `qrz.com` o `qrzcdn.com` (vedi [`host_ok`]).
pub fn qrz_photo_ok(url: &str) -> bool {
    host_ok(url, &["qrz.com", "qrzcdn.com"])
}

/// Foto di HamQTH (`picture`, #162): https solo su `hamqth.com` o un suo sottodominio (vedi [`host_ok`]).
pub fn hamqth_photo_ok(url: &str) -> bool {
    host_ok(url, &["hamqth.com"])
}

/// Un indirizzo di foto ammesso, di QRZ o di HamQTH. Per scaricare si usa il controllo del servizio da cui viene la foto
/// ([`qrz_photo_ok`] o [`hamqth_photo_ok`]), che vale anche per la redirezione.
pub fn photo_url_ok(url: &str) -> bool {
    qrz_photo_ok(url) || hamqth_photo_ok(url)
}

/// Quanto puo' pesare una foto.
pub const PHOTO_MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Quante foto (o «nessuna foto») si tengono in memoria.
pub const PHOTO_CACHE_MAX: usize = 64;
/// Dopo quanto un indirizzo che non ha dato una foto si riprova.
pub const PHOTO_RETRY_SECS: u64 = 3600;

/// Una foto scaricata: tipo (`image/jpeg`...) e byte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Photo {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// Le foto delle stazioni (#162), in memoria per indirizzo: una sola richiesta per foto (anche «nessuna foto» si ricorda per
/// [`PHOTO_RETRY_SECS`]), User-Agent di Aurora, al massimo una redirezione e solo verso un indirizzo ammesso, al massimo [`PHOTO_MAX_BYTES`], solo tipi `image/*`.
pub struct PhotoCache {
    user_agent: String,
    timeout: Duration,
    items: Mutex<HashMap<String, (u64, Option<Photo>)>>,
}

impl PhotoCache {
    pub fn new(user_agent: &str, timeout: Duration) -> PhotoCache {
        PhotoCache { user_agent: user_agent.to_string(), timeout, items: Mutex::default() }
    }

    fn items(&self) -> std::sync::MutexGuard<'_, HashMap<String, (u64, Option<Photo>)>> {
        self.items.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// La foto (bloccante): dalla memoria o scaricata una volta. `None` = nessuna foto (indirizzo non ammesso, errore, non un'immagine).
    /// La redirezione resta sul servizio da cui viene la foto: una foto di HamQTH non puo' rimandare a QRZ ne' il contrario.
    pub fn get(&self, url: &str, now_secs: u64) -> Option<Photo> {
        let check: fn(&str) -> bool = if qrz_photo_ok(url) { qrz_photo_ok } else { hamqth_photo_ok };
        self.get_checked(url, now_secs, check)
    }

    /// Come [`PhotoCache::get`] con il controllo dell'indirizzo a scelta (per le prove con un server finto in chiaro).
    pub fn get_checked(&self, url: &str, now_secs: u64, allowed: fn(&str) -> bool) -> Option<Photo> {
        if !allowed(url) {
            return None;
        }
        if let Some((at, photo)) = self.items().get(url)
            && (photo.is_some() || now_secs.saturating_sub(*at) < PHOTO_RETRY_SECS)
        {
            return photo.clone();
        }
        let photo = self.download(url, allowed);
        let mut items = self.items();
        if items.len() >= PHOTO_CACHE_MAX {
            items.clear();
        }
        items.insert(url.to_string(), (now_secs, photo.clone()));
        photo
    }

    fn download(&self, url: &str, allowed: fn(&str) -> bool) -> Option<Photo> {
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(self.timeout)).http_status_as_error(false).max_redirects(0).user_agent(&self.user_agent).build().into();
        // al massimo una redirezione, seguita a mano e solo verso un indirizzo ammesso (il CDN di QRZ): mai verso indirizzi qualsiasi
        let mut target = url.to_string();
        let mut response = None;
        for _ in 0..2 {
            let r = agent.get(&target).call().map_err(|e| tracing::debug!("foto non scaricata: {}", crate::eqsl::describe(&e))).ok()?;
            if matches!(r.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
                let next = r.headers().get("location").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
                if !allowed(&next) {
                    return None;
                }
                target = next;
                continue;
            }
            response = Some(r);
            break;
        }
        let mut response = response?;
        if response.status().as_u16() != 200 {
            return None;
        }
        let content_type = response.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default().split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
        if !matches!(content_type.as_str(), "image/jpeg" | "image/png" | "image/gif" | "image/webp") {
            return None;
        }
        let bytes = response.body_mut().with_config().limit(PHOTO_MAX_BYTES).read_to_vec().ok()?;
        if bytes.is_empty() {
            return None;
        }
        Some(Photo { content_type, bytes })
    }
}

impl Lookup {
    pub fn new(provider: Provider, url: &str, user_agent: &str, timeout: Duration) -> Lookup {
        Lookup { provider, url: url.to_string(), user_agent: user_agent.to_string(), timeout, state: Mutex::default() }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Le credenziali sono cambiate (o il servizio e' stato spento): sessione e risultati si dimenticano.
    pub fn reset(&self) {
        *self.state() = State::default();
    }

    /// Lo stato di un nominativo gia' cercato (solo dalla memoria, nessuna richiesta in rete); `None` se non e' in memoria o non lo dice.
    pub fn cached_state(&self, call: &str) -> Option<String> {
        let call = call.trim().to_uppercase();
        match self.state().cache.get(&call) {
            Some((_, Found::Yes(p))) if !p.state.is_empty() => Some(p.state.clone()),
            _ => None,
        }
    }

    /// La sessione attuale e' senza abbonamento XML (`None` = nessuna sessione ancora).
    pub fn subscriber(&self) -> Option<bool> {
        self.state().subscriber
    }

    fn get(&self, query: &[(&str, &str)]) -> Result<String, LookupError> {
        let mut req = agent(self.timeout, &self.user_agent).get(&self.url);
        for (k, v) in query {
            req = req.query(*k, *v);
        }
        let mut response = req.call().map_err(|e| LookupError::Network(crate::eqsl::describe(&e)))?;
        let code = response.status().as_u16();
        let text = response.body_mut().read_to_string().map_err(|e| LookupError::Network(e.to_string()))?;
        if code != 200 {
            return Err(LookupError::Network(format!("risposta {code}")));
        }
        Ok(text)
    }

    /// Apre una sessione nuova (bloccante).
    fn login(&self, user: &str, password: &str) -> Result<Session, LookupError> {
        let agent_name = self.user_agent.clone();
        let body = match self.provider {
            Provider::Qrz => self.get(&[("username", user), ("password", password), ("agent", &agent_name)])?,
            Provider::HamQth => self.get(&[("u", user), ("p", password)])?,
        };
        let session = read_session(&body).ok_or_else(|| LookupError::Service("risposta non leggibile".into()))?;
        if session.key.is_none() {
            return Err(LookupError::Login(short(session.error.as_deref().unwrap_or("nessuna sessione"), 120)));
        }
        let mut st = self.state();
        if st.user != user {
            st.cache.clear();
        }
        st.user = user.to_string();
        st.key.clone_from(&session.key);
        st.subscriber = Some(session.subscriber);
        Ok(session)
    }

    /// Prova le credenziali con un accesso nuovo; dice se c'e' l'abbonamento XML.
    pub fn test(&self, user: &str, password: &str) -> Result<String, String> {
        self.reset();
        let s = self.login(user, password).map_err(|e| e.message())?;
        Ok(if self.provider == Provider::HamQth {
            "accesso a HamQTH riuscito".to_string()
        } else if s.subscriber {
            format!("accesso riuscito, abbonamento XML fino a {}", short(&s.expires, 40))
        } else {
            "accesso riuscito, ma senza abbonamento XML: QRZ da' solo dati ridotti".to_string()
        })
    }

    /// Cerca un nominativo (bloccante): prima in memoria, poi su QRZ; la sessione scaduta si rinnova una volta.
    pub fn lookup(&self, user: &str, password: &str, call: &str, now_secs: u64) -> Result<Found, LookupError> {
        let call = call.trim().to_uppercase();
        {
            let mut st = self.state();
            if st.user != user {
                *st = State::default();
            }
            if let Some((at, found)) = st.cache.get(&call)
                && now_secs.saturating_sub(*at) < CACHE_SECS
            {
                return Ok(found.clone());
            }
        }
        for attempt in 0..2 {
            // la chiave si legge e il lucchetto si lascia subito: dentro il `match` resterebbe chiuso e `login` lo aspetterebbe per sempre
            let saved = self.state().key.clone();
            let key = match saved {
                Some(k) => k,
                None => self.login(user, password)?.key.unwrap_or_default(),
            };
            let program: String = self.user_agent.chars().filter(|c| !c.is_whitespace()).collect();
            let body = match self.provider {
                Provider::Qrz => self.get(&[("s", &key), ("callsign", &call)])?,
                Provider::HamQth => self.get(&[("id", &key), ("callsign", &call), ("prg", &program)])?,
            };
            let session = read_session(&body);
            if let Some(person) = read_person(&body) {
                let found = Found::Yes(person);
                self.remember(&call, now_secs, &found, session.as_ref());
                return Ok(found);
            }
            let error = session.as_ref().and_then(|s| s.error.clone()).unwrap_or_default();
            let lower = error.to_lowercase();
            if lower.starts_with("not found") || lower.contains("callsign not found") {
                self.remember(&call, now_secs, &Found::NotFound, session.as_ref());
                return Ok(Found::NotFound);
            }
            let expired = session.as_ref().is_some_and(|s| s.key.is_none()) || lower.contains("expired") || lower.contains("does not exist") || lower.contains("timeout") || lower.contains("invalid session");
            if expired && attempt == 0 {
                // sessione scaduta o non valida: si rifa' l'accesso e si riprova una volta
                self.state().key = None;
                continue;
            }
            return Err(LookupError::Service(if error.is_empty() { "risposta non leggibile".into() } else { short(&error, 120) }));
        }
        Err(LookupError::Service("sessione non rinnovata".into()))
    }

    fn remember(&self, call: &str, now_secs: u64, found: &Found, session: Option<&Session>) {
        let mut st = self.state();
        if let Some(s) = session
            && s.key.is_some()
        {
            st.key.clone_from(&s.key);
            st.subscriber = Some(s.subscriber);
        }
        if st.cache.len() >= CACHE_MAX {
            st.cache.retain(|_, (at, _)| now_secs.saturating_sub(*at) < CACHE_SECS);
            if st.cache.len() >= CACHE_MAX {
                st.cache.clear();
            }
        }
        st.cache.insert(call.to_string(), (now_secs, found.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        sync::{Arc, atomic::{AtomicUsize, Ordering}},
    };

    const LOGIN_OK: &str = "<?xml version=\"1.0\" ?><QRZDatabase version=\"1.34\"><Session><Key>K1</Key><Count>1</Count><SubExp>Wed Jan 1 12:34:03 2031</SubExp></Session></QRZDatabase>";

    /// Un finto QRZ: risponde secondo la richiesta e conta gli accessi e le ricerche.
    fn fake(expire_first: bool) -> (String, Arc<AtomicUsize>, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/xml/current/", listener.local_addr().unwrap());
        let logins = Arc::new(AtomicUsize::new(0));
        let searches = Arc::new(AtomicUsize::new(0));
        let (l, s) = (logins.clone(), searches.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut line = String::new();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                reader.read_line(&mut line).unwrap();
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                        break;
                    }
                }
                let body = if line.contains("username=") {
                    let n = l.fetch_add(1, Ordering::SeqCst);
                    if line.contains("password=giusta") {
                        LOGIN_OK.replace("K1", &format!("K{}", n + 1))
                    } else {
                        "<QRZDatabase><Session><Error>Username/password incorrect</Error></Session></QRZDatabase>".to_string()
                    }
                } else {
                    let n = s.fetch_add(1, Ordering::SeqCst);
                    if expire_first && n == 0 {
                        "<QRZDatabase><Session><Error>Session Timeout</Error></Session></QRZDatabase>".to_string()
                    } else if line.contains("callsign=IU3ABC") {
                        "<QRZDatabase><Callsign><call>IU3ABC</call><fname>Mario</fname><name>Rossi</name><addr1>Via Segreta 1</addr1><addr2>Padova</addr2><country>Italy</country><grid>io91WM</grid><email>nascosta@example.com</email></Callsign><Session><Key>K9</Key><SubExp>non-subscriber</SubExp></Session></QRZDatabase>".to_string()
                    } else {
                        "<QRZDatabase><Session><Key>K9</Key><Error>Not found: XX1XX</Error></Session></QRZDatabase>".to_string()
                    }
                };
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        (url, logins, searches)
    }

    #[test]
    fn session_and_person_are_read_without_private_fields() {
        let s = read_session(LOGIN_OK).unwrap();
        assert_eq!(s.key.as_deref(), Some("K1"));
        assert!(s.subscriber);
        let reduced = read_session("<Session><Key>A</Key><SubExp>non-subscriber</SubExp><Message>A subscription is required to obtain the complete data</Message></Session>").unwrap();
        assert!(!reduced.subscriber);
        let p = read_person("<Callsign><call>iu3abc</call><fname>A &amp; B</fname><email>x@y</email></Callsign>").unwrap();
        assert_eq!(p, Person { call: "IU3ABC".into(), fname: "A & B".into(), ..Person::default() });
    }

    #[test]
    fn login_search_cache_and_not_found() {
        let (url, logins, searches) = fake(false);
        let q = Lookup::new(Provider::Qrz, &url, "Aurora/test", Duration::from_secs(5));
        let Found::Yes(p) = q.lookup("IU3ABC", "giusta", "iu3abc", 100).unwrap() else { panic!("trovato") };
        assert_eq!((p.fname.as_str(), p.name.as_str(), p.city.as_str(), p.country.as_str(), p.grid.as_str()), ("Mario", "Rossi", "Padova", "Italy", "IO91wm"));
        assert_eq!(q.subscriber(), Some(false), "senza abbonamento: dati ridotti");
        // dalla memoria: nessuna nuova richiesta
        assert!(matches!(q.lookup("IU3ABC", "giusta", "IU3ABC", 200).unwrap(), Found::Yes(_)));
        assert_eq!(searches.load(Ordering::SeqCst), 1);
        assert_eq!(q.lookup("IU3ABC", "giusta", "XX1XX", 200).unwrap(), Found::NotFound);
        assert_eq!(q.lookup("IU3ABC", "giusta", "XX1XX", 300).unwrap(), Found::NotFound);
        assert_eq!(searches.load(Ordering::SeqCst), 2);
        // scaduta la memoria si richiede
        q.lookup("IU3ABC", "giusta", "IU3ABC", 100 + CACHE_SECS).unwrap();
        assert_eq!(searches.load(Ordering::SeqCst), 3);
        assert_eq!(logins.load(Ordering::SeqCst), 1, "una sola sessione");
    }

    #[test]
    fn an_expired_session_is_renewed_once() {
        let (url, logins, searches) = fake(true);
        let q = Lookup::new(Provider::Qrz, &url, "Aurora/test", Duration::from_secs(5));
        assert!(matches!(q.lookup("IU3ABC", "giusta", "IU3ABC", 1).unwrap(), Found::Yes(_)));
        assert_eq!(logins.load(Ordering::SeqCst), 2);
        assert_eq!(searches.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn the_photo_address_is_kept_only_on_qrz_over_https() {
        let p = read_person("<Callsign><call>IU3ABC</call><image>https://cdn-xml.qrz.com/c/iu3abc/foto.jpg</image></Callsign>").unwrap();
        assert_eq!(p.image, "https://cdn-xml.qrz.com/c/iu3abc/foto.jpg");
        assert!(read_person("<Callsign><call>IU3ABC</call><image>http://cdn-xml.qrz.com/x.jpg</image></Callsign>").unwrap().image.is_empty(), "solo https");
        assert!(photo_url_ok("https://qrz.com/a.png") && photo_url_ok("https://s3.qrzcdn.com/a.png"));
        for bad in ["https://evilqrz.com/a.jpg", "https://qrz.com.example.org/a.jpg", "https://user@qrz.com/a.jpg", "https://qrz.com:8443/a.jpg", "https://127.0.0.1/a.jpg", "ftp://qrz.com/a", "https://qrz.com/a b.jpg"] {
            assert!(!photo_url_ok(bad), "{bad}");
        }
        assert!(serde_json::to_string(&p).map(|j| !j.contains("image")).unwrap_or(false), "l'indirizzo non esce nel riquadro");
    }

    #[test]
    fn the_hamqth_picture_is_kept_only_on_hamqth_over_https() {
        let ok = "https://www.hamqth.com/userfiles/o/ok/ok2cqr/_profile/ok2cqr_nove.jpg";
        let p = read_person(&format!("<HamQTH><search><callsign>iu3abc</callsign><nick>Mario</nick><picture>{ok}</picture></search></HamQTH>")).unwrap();
        assert_eq!(p.image, ok);
        assert!(hamqth_photo_ok(ok) && hamqth_photo_ok("https://hamqth.com/a.png") && photo_url_ok(ok));
        let long = format!("https://www.hamqth.com/{}.jpg", "a".repeat(400));
        let bad = [
            "http://www.hamqth.com/x.jpg",
            "https://u@www.hamqth.com/x.jpg",
            "https://www.hamqth.com@evil.tld/x.jpg",
            "https://www.hamqth.com:443/x.jpg",
            "https://hamqth.com.evil.tld/x.jpg",
            "https://evilhamqth.com/x.jpg",
            "https://evil.tld/#.hamqth.com",
            "https://evil.tld?.hamqth.com",
            "https://evil.tld\\.hamqth.com/x.jpg",
            "https://www.hamqth.com\\@evil.tld/x.jpg",
            "https://www%2ehamqth.com/x.jpg",
            "//www.hamqth.com/x.jpg",
            "/userfiles/x.jpg",
            "https://hamqth.com./x.jpg",
            "https://.hamqth.com/x.jpg",
            "https://www..hamqth.com/x.jpg",
            "https:///x.jpg",
            "https://www.hamqth.com/a b.jpg",
            "https://www.hamqth.com;evil.tld/x.jpg",
            "https://www.hamqthé.com/x.jpg",
            "https://www.hаmqth.com/x.jpg",
            long.as_str(),
        ];
        for b in bad {
            assert!(!hamqth_photo_ok(b) && !photo_url_ok(b), "{b}");
            let q = read_person(&format!("<HamQTH><search><callsign>iu3abc</callsign><picture>{b}</picture></search></HamQTH>")).unwrap();
            assert!(q.image.is_empty(), "{b}");
        }
        // i due servizi non si scambiano gli indirizzi: QRZ non da' foto su HamQTH, HamQTH non da' foto su QRZ
        assert!(read_person(&format!("<Callsign><call>IU3ABC</call><image>{ok}</image></Callsign>")).unwrap().image.is_empty());
        let q = read_person("<HamQTH><search><callsign>iu3abc</callsign><picture>https://cdn-xml.qrz.com/x.jpg</picture></search></HamQTH>").unwrap();
        assert!(q.image.is_empty());
        assert!(!qrz_photo_ok(ok) && !hamqth_photo_ok("https://cdn-xml.qrz.com/x.jpg"));
        // nessuna foto nel nodo: campo vuoto, e l'indirizzo non esce mai nel riquadro
        assert!(read_person("<HamQTH><search><callsign>iu3abc</callsign><picture></picture></search></HamQTH>").unwrap().image.is_empty());
        assert!(serde_json::to_string(&p).map(|j| !j.contains("hamqth.com")).unwrap_or(false));
        // fill_from non copia la foto (QRZ prima, HamQTH a parte)
        let mut first = Person { call: "IU3ABC".into(), ..Person::default() };
        first.fill_from(&p);
        assert!(first.image.is_empty());
    }

    #[test]
    fn the_photo_is_downloaded_once_and_only_if_it_is_an_image() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let hits = Arc::new(AtomicUsize::new(0));
        let h = hits.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let mut agent = String::new();
                loop {
                    let mut l = String::new();
                    if reader.read_line(&mut l).unwrap_or(0) == 0 || l == "\r\n" {
                        break;
                    }
                    if l.to_ascii_lowercase().starts_with("user-agent:") {
                        agent = l;
                    }
                }
                h.fetch_add(1, Ordering::SeqCst);
                if line.contains("/sposta") || line.contains("/fuori") {
                    let to = if line.contains("/sposta") { line.split_whitespace().nth(1).unwrap_or_default().replace("/sposta", "/foto.jpg") } else { "http://evil.example/x.jpg".to_string() };
                    let host = format!("http://{}", stream.local_addr().unwrap());
                    let to = if to.starts_with('/') { format!("{host}{to}") } else { to };
                    let _ = write!(stream, "HTTP/1.1 302 Found
Location: {to}
Content-Length: 0
Connection: close

");
                    continue;
                }
                let (ctype, body): (&str, &[u8]) = if !agent.contains("Aurora") { ("text/plain", b"no") } else if line.contains("/foto.jpg") { ("image/jpeg", b"\xff\xd8\xff") } else { ("text/html", b"<html>") };
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(body);
            }
        });
        let cache = PhotoCache::new("Aurora/test", Duration::from_secs(5));
        let any = |_: &str| true;
        let photo = cache.get_checked(&format!("{base}/foto.jpg"), 1, any).expect("foto");
        assert_eq!((photo.content_type.as_str(), photo.bytes.as_slice()), ("image/jpeg", &b"\xff\xd8\xff"[..]));
        assert!(cache.get_checked(&format!("{base}/foto.jpg"), 2, any).is_some());
        assert_eq!(hits.load(Ordering::SeqCst), 1, "dalla memoria");
        assert!(cache.get_checked(&format!("{base}/pagina"), 2, any).is_none(), "non un'immagine");
        assert!(cache.get_checked(&format!("{base}/pagina"), 3, any).is_none());
        assert_eq!(hits.load(Ordering::SeqCst), 2, "anche «nessuna foto» si ricorda");
        assert!(cache.get(&format!("{base}/foto.jpg"), 4).is_none(), "in chiaro e fuori da QRZ non si scarica");
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        // una redirezione verso un indirizzo ammesso si segue, verso uno non ammesso no
        let no_evil = |u: &str| !u.contains("evil");
        assert!(cache.get_checked(&format!("{base}/sposta"), 5, no_evil).is_some(), "redirezione seguita");
        assert!(cache.get_checked(&format!("{base}/fuori"), 5, no_evil).is_none(), "redirezione fuori non seguita");
        assert_eq!(hits.load(Ordering::SeqCst), 5, "redirezione: due richieste; fuori: una sola");
    }

    #[test]
    fn only_real_locators_are_kept() {
        assert_eq!(grid_of(" io91wm "), "IO91wm");
        assert_eq!(grid_of("IO91"), "IO91");
        assert_eq!(grid_of("IO91WM12"), "IO91wm12");
        assert_eq!(grid_of("Padova"), "");
        assert_eq!(grid_of("IO9"), "");
    }

    #[test]
    fn hamqth_answers_are_read() {
        let login = read_session("<HamQTH><session><session_id>abc</session_id></session></HamQTH>").unwrap();
        assert_eq!(login.key.as_deref(), Some("abc"));
        let expired = read_session("<HamQTH><session><error>Session does not exist or expired</error></session></HamQTH>").unwrap();
        assert!(expired.key.is_none());
        let p = read_person("<HamQTH><search><callsign>iu3abc</callsign><nick>Mario</nick><qth>Padova</qth><country>Italy</country><grid>IO91WM</grid><adr_name></adr_name><email>x@y</email></search></HamQTH>").unwrap();
        assert_eq!(p, Person { call: "IU3ABC".into(), fname: "Mario".into(), name: String::new(), city: "Padova".into(), country: "Italy".into(), grid: "IO91wm".into(), ..Person::default() });
    }

    #[test]
    fn hamqth_session_search_and_renewal() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/xml.php", listener.local_addr().unwrap());
        let logins = Arc::new(AtomicUsize::new(0));
        let l = logins.clone();
        std::thread::spawn(move || {
            let mut searches = 0;
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                        break;
                    }
                }
                let body = if line.contains("?u=") {
                    l.fetch_add(1, Ordering::SeqCst);
                    if line.contains("p=giusta") { "<HamQTH><session><session_id>S1</session_id></session></HamQTH>" } else { "<HamQTH><session><error>Wrong user name or password</error></session></HamQTH>" }
                } else {
                    searches += 1;
                    if searches == 1 {
                        "<HamQTH><session><error>Session does not exist or expired</error></session></HamQTH>"
                    } else if line.contains("callsign=IU3ABC") && line.contains("prg=") {
                        "<HamQTH><search><callsign>IU3ABC</callsign><nick>Mario</nick><adr_city>Padova</adr_city><country>Italy</country></search></HamQTH>"
                    } else {
                        "<HamQTH><session><error>Callsign not found</error></session></HamQTH>"
                    }
                };
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        let q = Lookup::new(Provider::HamQth, &url, "Aurora 1.0", Duration::from_secs(5));
        let Found::Yes(p) = q.lookup("IU3ABC", "giusta", "IU3ABC", 1).unwrap() else { panic!("trovato") };
        assert_eq!((p.fname.as_str(), p.city.as_str()), ("Mario", "Padova"));
        assert_eq!(logins.load(Ordering::SeqCst), 2, "sessione scaduta rinnovata");
        assert_eq!(q.lookup("IU3ABC", "giusta", "XX9XX", 1).unwrap(), Found::NotFound);
        assert!(matches!(Lookup::new(Provider::HamQth, &url, "A", Duration::from_secs(5)).lookup("IU3ABC", "no", "IU3ABC", 1), Err(LookupError::Login(_))));
    }

    #[test]
    fn wrong_credentials_are_reported() {
        let (url, _, searches) = fake(false);
        let q = Lookup::new(Provider::Qrz, &url, "Aurora/test", Duration::from_secs(5));
        let e = q.lookup("IU3ABC", "sbagliata", "IU3ABC", 1).unwrap_err();
        assert!(matches!(&e, LookupError::Login(m) if m.contains("incorrect")));
        assert!(!e.message().contains("sbagliata"), "la password non compare");
        assert_eq!(searches.load(Ordering::SeqCst), 0);
        assert!(q.test("IU3ABC", "sbagliata").is_err());
        assert!(q.test("IU3ABC", "giusta").unwrap().contains("abbonamento XML fino"));
    }
}
