use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use aurora_core::adif::{self, AdifQso, adif_day};
pub use aurora_core::adif::{day_text, utc_day};
use dxcc::DxccDb;
use serde::Serialize;

use crate::matrix::{Cell, ModeClass};

/// Che cosa c'e' di nuovo in una stazione rispetto ai QSO gia' fatti, dal piu' raro al meno raro
/// (come l'ordine dei colori di JTDX).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Novelty {
    /// Paese mai collegato, su nessuna banda.
    NewDxcc,
    /// Paese gia' collegato, ma non su questa banda.
    NewDxccBand,
    /// Zona CQ mai collegata.
    NewZone,
    NewZoneBand,
    /// Zona ITU mai collegata.
    NewItu,
    NewItuBand,
    /// Locatore (4 caratteri) mai collegato.
    NewGrid,
    NewGridBand,
    /// Prefisso (WPX) mai collegato.
    NewPx,
    NewPxBand,
    /// Stazione mai collegata.
    NewCall,
    NewCallBand,
    /// Stessa stazione gia' collegata su questa banda.
    Worked,
}

/// QSO gia' fatti: servono per capire se una stazione e' una novita'.
#[derive(Default)]
pub struct WorkedLog {
    pub(crate) qsos: usize,
    /// (banda, nominativo) gia' collegati.
    calls: HashSet<(String, String)>,
    /// Nominativi collegati su almeno una banda.
    any_call: HashSet<String>,
    /// Paesi collegati su almeno una banda.
    pub(crate) entities: HashSet<usize>,
    /// (paese, banda) collegati.
    pub(crate) entity_bands: HashSet<(usize, String)>,
    /// Paesi (e paesi per banda) con almeno un QSO confermato; `has_confirmations` = il log dice le conferme di qualche QSO.
    pub(crate) confirmed_entities: HashSet<usize>,
    pub(crate) confirmed_entity_bands: HashSet<(usize, String)>,
    /// Quadrati locatore (e quadrati per banda) con almeno un QSO confermato.
    confirmed_grids: HashSet<String>,
    confirmed_grid_bands: HashSet<(String, String)>,
    pub(crate) has_confirmations: bool,
    zones: HashSet<u8>,
    zone_bands: HashSet<(u8, String)>,
    itu: HashSet<u8>,
    itu_bands: HashSet<(u8, String)>,
    /// Locatori di 4 caratteri collegati.
    pub(crate) grids: HashSet<String>,
    pub(crate) grid_bands: HashSet<(String, String)>,
    prefixes: HashSet<String>,
    prefix_bands: HashSet<(String, String)>,
    band_qsos: HashMap<String, usize>,
    /// (paese, modo) collegati, su qualunque banda: per «nuovo modo».
    pub(crate) entity_modes: HashSet<(usize, ModeClass)>,
    /// (locatore a 4 caratteri, modo) collegati.
    pub(crate) grid_modes: HashSet<(String, ModeClass)>,
    /// QSO per (paese, banda, modo): la matrice DXCC.
    pub(crate) cells: HashMap<(usize, String, ModeClass), Cell>,
    /// QSO per (paese, banda) con qualunque modo, anche non noto.
    pub(crate) any_cells: HashMap<(usize, String), Cell>,
    /// QSO per (locatore a 4 caratteri, banda, modo come nel log): la Mappa DX colora i quadrati per banda, modo e conferma.
    grid_cells: HashMap<(String, String, String), Cell>,
    /// Chiavi dei QSO con data gia' contati (stesso QSO letto da due log: conta una volta sola).
    seen: HashSet<String>,
    /// Indice dei criteri di «nuovo» di JTDX (zona CQ, ITU, paese, locatore, prefisso, nominativo), ognuno a quattro livelli: in qualunque banda e
    /// modo, solo banda, solo modo, banda e modo (vedi `Criterion` e `novelty_flags`). Si tengono gli hash a 64 bit delle chiavi.
    criteria: HashSet<u64>,
    /// Giorno (`AAAAMMGG`, UTC) dell'ultimo QSO per (banda, nominativo base): per «gia' lavorato oggi o ieri» e «non lavorato quest'anno».
    last_band: HashMap<(String, String), u32>,
    /// Lo stesso per (banda, classe di modo, nominativo base); `None` = QSO senza modo, che vale per ogni modo (come `seen_at`).
    last_band_mode: HashMap<(String, Option<ModeClass>, String), u32>,
    /// Stato USA o provincia canadese per nominativo base, dal campo `STATE` dei QSO del log (solo codici validi per il paese).
    call_states: HashMap<String, String>,
    /// Stati e province collegati (chiavi `US:CA`, `VE:ON`), per banda e confermati.
    states: HashSet<String>,
    state_bands: HashSet<(String, String)>,
    confirmed_states: HashSet<String>,
}

pub use aurora_core::StateNovelty;

/// Lo stato che il nominativo da solo dice: Alaska e Hawaii dal paese, la provincia canadese dal prefisso.
fn state_from_call(region: dxcc::region::Region, call: &str, country: &str) -> Option<String> {
    match region {
        dxcc::region::Region::Us => dxcc::region::state_of_country(country).map(str::to_string),
        dxcc::region::Region::Canada => dxcc::region::canada_province(call).map(str::to_string),
    }
}

/// Il nominativo senza prefissi o suffissi di portatile (`IU3ABC/P`, `F/IU3ABC` -> `IU3ABC`): la parte piu' lunga che contiene una cifra.
fn base_of(call: &str) -> String {
    let up = call.trim().to_uppercase();
    up.split('/').filter(|p| p.chars().any(|c| c.is_ascii_digit())).max_by_key(|p| p.len()).map_or_else(|| up.clone(), str::to_string)
}

/// I sei criteri con cui JTDX decide che cosa e' «nuovo» (`LogBook::matchCQZ`, `matchITUZ`, `matchDXCC`, `matchGrid`, `matchPX`, `matchCall`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Crit {
    Cqz,
    Ituz,
    Dxcc,
    Grid,
    Px,
    Call,
}

/// Il filtro del log della scheda Generali (`ADIF::load` di JTDX): «usa questo nominativo», «usa questa griglia» e «filtra il LOG a partire dalla
/// data/ora». Un record entra se (nominativo vuoto o `STATION_CALLSIGN` uguale) e (griglia vuota o `MY_GRIDSQUARE` uguale nei primi quattro
/// caratteri) e (data vuota o `QSO_DATE` + `TIME_ON` >= data). I log che non dicono con quale nominativo o locatore si e' operato (il log interno,
/// Log4OM2) non si possono escludere per quei due motivi: restano; la data vale per tutti.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogFilter {
    pub call: Option<String>,
    pub grid: Option<String>,
    /// `AAAAMMGGHHMMSS`: i QSO precedenti non contano.
    pub from: Option<u64>,
}

impl LogFilter {
    /// La data/ora del filtro: solo cifre, al piu' 14, completata con zeri a destra (come fa JTDX con l'ora del QSO); vuota = nessun filtro.
    pub fn parse_from(text: &str) -> Option<u64> {
        let digits: String = text.trim().to_string();
        if digits.is_empty() || digits.len() > 14 || !digits.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        format!("{digits:0<14}").parse().ok()
    }

    /// Nessun filtro acceso.
    pub fn is_off(&self) -> bool {
        self.call.is_none() && self.grid.is_none() && self.from.is_none()
    }

    /// Il QSO passa il filtro?
    pub fn accepts(&self, q: &AdifQso) -> bool {
        if let Some(call) = &self.call
            && !q.station_call.is_empty()
            && !q.station_call.eq_ignore_ascii_case(call)
        {
            return false;
        }
        if let Some(grid) = &self.grid
            && !q.my_grid.is_empty()
            && !q.my_grid.chars().take(4).collect::<String>().eq_ignore_ascii_case(&grid.chars().take(4).collect::<String>())
        {
            return false;
        }
        if let Some(from) = self.from {
            // senza data il QSO non si puo' datare: JTDX lo confronta come numero (data vuota + ora = piccolo) e lo scarta
            let when = format!("{}{}", q.date.trim(), q.time_on.trim());
            let when: u64 = format!("{when:0<14}").parse().unwrap_or(0);
            if when < from {
                return false;
            }
        }
        true
    }
}

/// Il livello «modo» di una chiave: qualunque, non noto (QSO senza modo: conta per ogni modo, non si puo' dire il contrario) o uno preciso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ModeKey {
    Any,
    Unknown,
    Class(ModeClass),
}

/// La chiave di un criterio a un livello: banda e modo, come i due argomenti di `ADIF::match*` (vuoto = qualunque).
fn crit_key(crit: Crit, key: &str, band: &str, mode: ModeKey) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    crit.hash(&mut h);
    key.hash(&mut h);
    band.hash(&mut h);
    mode.hash(&mut h);
    h.finish()
}

/// Una voce delle evidenziazioni di JTDX (scheda Notifiche): «evidenzia nuovo X», «per banda», «per modo» (`newX`, `newXBand`, `newXBandMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Criterion {
    pub on: bool,
    /// «per banda»: nuovo anche se e' stato collegato solo su un'altra banda. Vale solo con `on`.
    pub band: bool,
    /// «per modo»: nuovo anche se e' stato collegato solo in un altro modo. Con `band` conta la coppia banda e modo.
    pub band_mode: bool,
}

impl Criterion {
    pub const fn new(on: bool, band: bool, band_mode: bool) -> Criterion {
        Criterion { on, band: on && band, band_mode: on && band_mode }
    }
}

/// Le evidenziazioni di «nuovo» di JTDX. Se nessuna e' accesa JTDX non calcola niente: nemmeno «gia' lavorato».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighlightFlags {
    pub cqz: Criterion,
    pub itu: Criterion,
    pub dxcc: Criterion,
    pub grid: Criterion,
    pub px: Criterion,
    pub call: Criterion,
    /// «Mostra anche i messaggi tra altre stazioni» (`newPotential`): le novita' valgono anche per i messaggi che non sono CQ.
    pub potential: bool,
    /// «Paese non confermato = nuovo» (`newDXCCUnconfirmed`, solo di Aurora, come GridTracker): un paese lavorato ma senza conferma
    /// (LoTW o QSL nel log) conta ancora come DXCC nuovo, anche per banda. Vale solo se il log dice le conferme.
    pub dxcc_unconfirmed: bool,
    /// «Griglia non confermata = nuova» (`newGridUnconfirmed`): come sopra per i quadrati locatore (richiesta di Luc, issue #17).
    pub grid_unconfirmed: bool,
}

impl HighlightFlags {
    /// Tutto acceso, per banda e per modo.
    pub const fn all_on() -> HighlightFlags {
        let c = Criterion::new(true, true, true);
        HighlightFlags { cqz: c, itu: c, dxcc: c, grid: c, px: c, call: c, potential: false, dxcc_unconfirmed: false, grid_unconfirmed: false }
    }

    /// Nessuna evidenziazione di «nuovo».
    pub const fn none() -> HighlightFlags {
        let c = Criterion::new(false, false, false);
        HighlightFlags { cqz: c, itu: c, dxcc: c, grid: c, px: c, call: c, potential: false, dxcc_unconfirmed: false, grid_unconfirmed: false }
    }

    /// Almeno una evidenziazione accesa (`newCQZ_ || newITUZ_ || newDXCC_ || newGrid_ || newPx_ || newCall_`).
    pub fn any(&self) -> bool {
        self.cqz.on || self.itu.on || self.dxcc.on || self.grid.on || self.px.on || self.call.on
    }

    /// I valori di fabbrica di JTDX (`Configuration::read_settings`): paese e nominativo accesi, ognuno anche per banda e per modo; zone CQ e ITU,
    /// locatore e prefisso spenti.
    pub const fn jtdx_defaults() -> HighlightFlags {
        let on = Criterion::new(true, true, true);
        let off = Criterion::new(false, false, false);
        HighlightFlags { cqz: off, itu: off, dxcc: on, grid: off, px: off, call: on, potential: false, dxcc_unconfirmed: false, grid_unconfirmed: false }
    }

    /// Dai valori delle impostazioni (nomi di `JTDX.ini`: `newCQZ`, `newCQZBand`, `newCQZBandMode`...): `get` risponde `None` se la voce manca
    /// (vale il valore di fabbrica di JTDX).
    pub fn from_lookup(get: impl Fn(&str) -> Option<bool>) -> HighlightFlags {
        let d = HighlightFlags::jtdx_defaults();
        let one = |name: &str, d: Criterion| Criterion::new(get(name).unwrap_or(d.on), get(&format!("{name}Band")).unwrap_or(d.band), get(&format!("{name}BandMode")).unwrap_or(d.band_mode));
        HighlightFlags { cqz: one("newCQZ", d.cqz), itu: one("newITUZ", d.itu), dxcc: one("newDXCC", d.dxcc), grid: one("newGrid", d.grid), px: one("newPx", d.px), call: one("newCall", d.call), potential: get("newPotential").unwrap_or(false), dxcc_unconfirmed: get("newDXCCUnconfirmed").unwrap_or(false), grid_unconfirmed: get("newGridUnconfirmed").unwrap_or(false) }
    }
}

impl Default for HighlightFlags {
    fn default() -> Self {
        HighlightFlags::jtdx_defaults()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BandStats {
    pub band: String,
    pub dxcc: usize,
    pub qsos: usize,
    /// Stati USA (WAS) collegati su questa banda.
    #[serde(default)]
    pub was: usize,
}

/// Avanzamento nei premi, calcolato dai QSO gia' fatti.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stats {
    pub qsos: usize,
    pub dxcc_worked: usize,
    pub dxcc_total: usize,
    pub cq_zones_worked: usize,
    pub cq_zones_total: usize,
    pub itu_zones_worked: usize,
    pub itu_zones_total: usize,
    pub grids: usize,
    pub prefixes: usize,
    pub calls: usize,
    pub bands: Vec<BandStats>,
    /// WAS: stati USA collegati e confermati (su 50) e province/territori canadesi (su 13), dal campo `STATE` del log e da cio' che dice il
    /// nominativo (Alaska, Hawaii, cifra del prefisso canadese).
    pub was_worked: usize,
    pub was_confirmed: usize,
    pub was_total: usize,
    pub ve_worked: usize,
    pub ve_confirmed: usize,
    pub ve_total: usize,
}

fn grid4(grid: &str) -> Option<String> {
    let g: String = grid.trim().chars().take(4).collect::<String>().to_uppercase();
    (g.chars().count() == 4).then_some(g)
}

/// Prefisso WPX: tutto fino all'ultima cifra del nominativo (senza suffissi come /P).
pub fn wpx_prefix(call: &str) -> Option<String> {
    let call = call.trim().to_uppercase();
    if call.starts_with('<') {
        return None;
    }
    let main = call
        .split('/')
        .filter(|p| !matches!(*p, "MM" | "AM") && !dxcc::is_operating_suffix(p))
        .max_by_key(|p| p.len())?;
    let last_digit = main.rfind(|c: char| c.is_ascii_digit())?;
    Some(main[..=last_digit].to_string())
}

impl WorkedLog {
    pub fn new() -> Self {
        WorkedLog::default()
    }

    /// Legge un file ADIF (formato `<CAMPO:lunghezza>valore`, lunghezze in byte). I record senza
    /// nominativo o senza banda, o senza `<EOR>` finale, vengono ignorati.
    pub fn from_adif(text: &str, db: &DxccDb) -> Self {
        let mut log = WorkedLog::new();
        for q in adif::parse_qsos(text) {
            log.add_adif_qso(&q, db);
        }
        log
    }

    /// Aggiunge un QSO senza modo noto: conta per paese, zone, locatore, prefisso e stazione, non per i modi.
    pub fn add_qso(&mut self, call: &str, grid: &str, band: &str, db: &DxccDb) {
        self.add_qso_mode(call, grid, band, "", db);
    }

    /// Aggiunge un QSO con il suo modo (`FT8`, `FT4`...; vuoto = non noto).
    pub fn add_qso_mode(&mut self, call: &str, grid: &str, band: &str, mode: &str, db: &DxccDb) {
        let q = AdifQso { call: call.to_string(), band: band.to_string(), mode: mode.to_string(), grid: grid.to_string(), ..AdifQso::default() };
        self.add_adif_qso(&q, db);
    }

    /// Aggiunge un QSO letto da un log. Se ha data e ora e lo stesso QSO (stessa stazione, banda, modo, giorno e minuto) e' gia' stato aggiunto
    /// da un'altra sorgente, non lo conta di nuovo. Ritorna `false` per un doppione o un QSO senza nominativo o banda.
    pub fn add_adif_qso(&mut self, q: &AdifQso, db: &DxccDb) -> bool {
        let call = q.call.trim().to_uppercase();
        let band = q.band.trim().to_lowercase();
        if call.is_empty() || band.is_empty() {
            return false;
        }
        let class = ModeClass::from_adif(&q.mode, "");
        if !q.date.is_empty() {
            let minute: String = q.time_on.chars().take(4).collect();
            let key = format!("{call}|{band}|{}|{}|{minute}", q.mode.trim().to_uppercase(), q.date);
            if !self.seen.insert(key) {
                return false;
            }
        }
        // il paese segue l'ARRL: quello scritto nel log (numero DXCC, poi nome) vale piu' del nominativo, che si usa solo se il log non lo dice
        // (spedizioni, nominativi vecchi o riassegnati); un'entita' cancellata o DXCC = 0 non conta tra i paesi. Le zone restano dal nominativo.
        let found = db.lookup(&call);
        let entity = match db.arrl_resolve(q.dxcc, &q.country) {
            dxcc::ArrlMatch::Entity(i) => Some(i),
            dxcc::ArrlMatch::Deleted | dxcc::ArrlMatch::NotDxcc => None,
            dxcc::ArrlMatch::Unknown => found.map(|f| f.entity),
        };
        let zones = found.map(|f| (f.cq_zone, f.itu_zone)).or_else(|| entity.map(|i| (db.entity(i).cq_zone, db.entity(i).itu_zone)));
        if let Some((cq_zone, itu_zone)) = zones {
            self.index(Crit::Cqz, &cq_zone.to_string(), &band, class);
            self.index(Crit::Ituz, &itu_zone.to_string(), &band, class);
            self.zones.insert(cq_zone);
            self.zone_bands.insert((cq_zone, band.clone()));
            self.itu.insert(itu_zone);
            self.itu_bands.insert((itu_zone, band.clone()));
        }
        if let Some(entity) = entity {
            self.index(Crit::Dxcc, &entity.to_string(), &band, class);
            self.entities.insert(entity);
            self.entity_bands.insert((entity, band.clone()));
            self.any_cells.entry((entity, band.clone())).or_default().add(q.confirmed);
            if q.confirmed.is_some() {
                self.has_confirmations = true;
            }
            if q.confirmed == Some(true) {
                self.confirmed_entities.insert(entity);
                self.confirmed_entity_bands.insert((entity, band.clone()));
            }
            if let Some(class) = class {
                self.entity_modes.insert((entity, class));
                self.cells.entry((entity, band.clone(), class)).or_default().add(q.confirmed);
            }
            self.add_state(&call, &q.state, &band, q.confirmed == Some(true), db.entity(entity).name.as_str());
        }
        if let Some(g) = grid4(&q.grid) {
            self.index(Crit::Grid, &g, &band, class);
            self.grid_bands.insert((g.clone(), band.clone()));
            self.grid_cells.entry((g.clone(), band.clone(), q.mode.trim().to_uppercase())).or_default().add(q.confirmed);
            if q.confirmed.is_some() {
                self.has_confirmations = true;
            }
            if q.confirmed == Some(true) {
                self.confirmed_grids.insert(g.clone());
                self.confirmed_grid_bands.insert((g.clone(), band.clone()));
            }
            if let Some(class) = class {
                self.grid_modes.insert((g.clone(), class));
            }
            self.grids.insert(g);
        }
        if let Some(px) = wpx_prefix(&call) {
            self.index(Crit::Px, &px, &band, class);
            self.prefix_bands.insert((px.clone(), band.clone()));
            self.prefixes.insert(px);
        }
        self.index(Crit::Call, &call, &band, class);
        if let Some(day) = adif_day(&q.date) {
            self.note_day(&call, &band, class, day);
        }
        self.any_call.insert(call.clone());
        *self.band_qsos.entry(band.clone()).or_insert(0) += 1;
        self.calls.insert((band, call));
        self.qsos += 1;
        true
    }

    /// Come `add_qso_mode`, con il giorno UTC del QSO (`AAAAMMGG`): serve a «lavorato oggi o ieri». Il giorno non entra nella chiave dei doppioni
    /// (senza ora due QSO dello stesso giorno sembrerebbero lo stesso).
    pub fn add_qso_on(&mut self, call: &str, grid: &str, band: &str, mode: &str, day: u32, db: &DxccDb) {
        self.add_qso_mode(call, grid, band, mode, db);
        let (c, b) = (call.trim().to_uppercase(), band.trim().to_lowercase());
        if !c.is_empty() && !b.is_empty() {
            self.note_day(&c, &b, ModeClass::from_adif(mode, ""), day);
        }
    }

    /// Ricorda il giorno se e' piu' recente di quello gia' noto.
    fn note_day(&mut self, call: &str, band: &str, class: Option<ModeClass>, day: u32) {
        let base = base_of(call);
        let a = self.last_band.entry((band.to_string(), base.clone())).or_insert(day);
        *a = (*a).max(day);
        let b = self.last_band_mode.entry((band.to_string(), class, base)).or_insert(day);
        *b = (*b).max(day);
    }

    /// Giorno (`AAAAMMGG`, UTC) dell'ultimo QSO con `call` (nominativo base) su `band`. Con `mode_class` conta solo quel modo (e i QSO senza modo,
    /// che non si possono escludere); senza, tutti i modi della banda. `None` se mai collegato o se nessun QSO aveva la data.
    pub fn last_qso(&self, call: &str, band: &str, mode_class: Option<ModeClass>) -> Option<u32> {
        let (base, band) = (base_of(call), band.trim().to_lowercase());
        match mode_class {
            None => self.last_band.get(&(band, base)).copied(),
            Some(c) => {
                let exact = self.last_band_mode.get(&(band.clone(), Some(c), base.clone())).copied();
                let unknown = self.last_band_mode.get(&(band, None, base)).copied();
                exact.max(unknown)
            }
        }
    }

    /// Registra un QSO nei livelli di un criterio: qualunque, solo banda, solo modo, banda e modo (come `ADIF::add`). Un QSO senza modo si
    /// ricorda a parte: vale per ogni modo (non si puo' dire che sia un altro).
    fn index(&mut self, crit: Crit, key: &str, band: &str, class: Option<ModeClass>) {
        self.criteria.insert(crit_key(crit, key, "", ModeKey::Any));
        self.criteria.insert(crit_key(crit, key, band, ModeKey::Any));
        match class {
            Some(c) => {
                self.criteria.insert(crit_key(crit, key, "", ModeKey::Class(c)));
                self.criteria.insert(crit_key(crit, key, band, ModeKey::Class(c)));
            }
            None => {
                self.criteria.insert(crit_key(crit, key, "", ModeKey::Unknown));
                self.criteria.insert(crit_key(crit, key, band, ModeKey::Unknown));
            }
        }
    }

    /// `ADIF::match*` di JTDX: l'elemento e' nel log con questa banda e questo modo (vuoti = qualunque)?
    fn seen_at(&self, crit: Crit, key: &str, band: &str, class: Option<ModeClass>) -> bool {
        match class {
            None => self.criteria.contains(&crit_key(crit, key, band, ModeKey::Any)),
            Some(c) => self.criteria.contains(&crit_key(crit, key, band, ModeKey::Class(c))) || self.criteria.contains(&crit_key(crit, key, band, ModeKey::Unknown)),
        }
    }

    /// Il criterio e' «nuovo» secondo le sue tre caselle (`DisplayText::displayDecodedText`): `Some(false)` nuovo in assoluto, `Some(true)` nuovo
    /// solo per banda o modo, `None` niente di nuovo. Senza banda e senza modo noti il livello banda/modo non si controlla (come `LogBook::match*`).
    fn criterion_news(&self, crit: Crit, key: &str, c: Criterion, band: &str, class: Option<ModeClass>) -> Option<bool> {
        if c.on && !self.seen_at(crit, key, "", None) {
            return Some(false);
        }
        if !(c.band || c.band_mode) || (band.is_empty() && class.is_none()) {
            return None;
        }
        // banda e modo insieme, solo banda, solo modo: gli argomenti con cui JTDX chiama `match*`
        // Per paese e zone (non per locatore, prefisso e nominativo) «banda» vince su «banda+modo»: se il paese e' gia' stato collegato su questa
        // banda, anche in RTTY o SSB, non e' «nuovo su banda» (scelta del proprietario; JTDX con tutte e due le caselle guarda banda e modo insieme).
        // Con la banda sconosciuta resta solo il modo: lo si controlla comunque.
        let by_area = matches!(crit, Crit::Dxcc | Crit::Cqz | Crit::Ituz);
        let (b, m) = match (c.band, c.band_mode) {
            (true, true) if by_area && !band.is_empty() => (band, None),
            (true, true) => (band, class),
            (true, false) => (band, None),
            _ => ("", class),
        };
        (!self.seen_at(crit, key, b, m)).then_some(true)
    }

    /// La novita' di una stazione come la calcola JTDX: stesso ordine (zona CQ, zona ITU, paese, locatore, prefisso, nominativo, ognuno prima in
    /// assoluto e poi per banda/modo) e stesse caselle (`flags`). Se la stazione non e' nuova per nessun criterio acceso e il suo nominativo e' nel log
    /// e' `Worked`; se non c'e' nel log non ha etichetta (in JTDX bastava che niente fosse nuovo). Senza nessun criterio acceso JTDX
    /// non calcola niente e qui il risultato e' `None`. `mode` e' il modo dei decode (FT8, FT4...); `None` se non si sa.
    ///
    /// Il paese non riconosciuto da `cty.dat` non e' mai nuovo (`matchDXCC`: `WorkedBefore = true`); il locatore conta solo se c'e'.
    pub fn novelty_flags(&self, call: &str, grid: Option<&str>, band: &str, mode: Option<&str>, flags: &HighlightFlags, db: &DxccDb) -> Option<Novelty> {
        self.novelty_detail(call, grid, band, mode, flags, db).map(|(n, _)| n)
    }

    /// Come `novelty_flags`, con in piu' `true` quando la novita' (paese o griglia) c'e' solo perche' sono lavorati ma non confermati
    /// («non confermato = nuovo» acceso): l'interfaccia li mostra in un colore piu' chiaro.
    pub fn novelty_detail(&self, call: &str, grid: Option<&str>, band: &str, mode: Option<&str>, flags: &HighlightFlags, db: &DxccDb) -> Option<(Novelty, bool)> {
        if !flags.any() {
            return None;
        }
        let call = call.trim().to_uppercase();
        let band = band.trim().to_lowercase();
        let class = mode.and_then(|m| ModeClass::from_adif(m, ""));
        let found = db.lookup(&call);
        let news = |crit: Crit, key: &str, c: Criterion| self.criterion_news(crit, key, c, &band, class);
        let pick = |n: Option<bool>, broad: Novelty, narrow: Novelty| n.map(|only_band| (if only_band { narrow } else { broad }, false));
        if let Some(f) = &found {
            if let Some(n) = pick(news(Crit::Cqz, &f.cq_zone.to_string(), flags.cqz), Novelty::NewZone, Novelty::NewZoneBand) {
                return Some(n);
            }
            if let Some(n) = pick(news(Crit::Ituz, &f.itu_zone.to_string(), flags.itu), Novelty::NewItu, Novelty::NewItuBand) {
                return Some(n);
            }
            if let Some(n) = pick(news(Crit::Dxcc, &f.entity.to_string(), flags.dxcc), Novelty::NewDxcc, Novelty::NewDxccBand) {
                return Some(n);
            }
            // lavorato ma non confermato: con la scelta accesa conta ancora come nuovo (come GridTracker)
            if flags.dxcc_unconfirmed && flags.dxcc.on && self.has_confirmations {
                if !self.confirmed_entities.contains(&f.entity) {
                    return Some((Novelty::NewDxcc, true));
                }
                if (flags.dxcc.band || flags.dxcc.band_mode) && !band.is_empty() && !self.confirmed_entity_bands.contains(&(f.entity, band.clone())) {
                    return Some((Novelty::NewDxccBand, true));
                }
            }
        }
        if let Some(g) = grid.and_then(grid4) {
            if let Some(n) = pick(news(Crit::Grid, &g, flags.grid), Novelty::NewGrid, Novelty::NewGridBand) {
                return Some(n);
            }
            // lavorata ma non confermata: con la scelta accesa conta ancora come nuova (come «Hunting: New + Unconfirmed» di GridTracker)
            if flags.grid_unconfirmed && flags.grid.on && self.has_confirmations {
                if !self.confirmed_grids.contains(&g) {
                    return Some((Novelty::NewGrid, true));
                }
                if (flags.grid.band || flags.grid.band_mode) && !band.is_empty() && !self.confirmed_grid_bands.contains(&(g.clone(), band.clone())) {
                    return Some((Novelty::NewGridBand, true));
                }
            }
        }
        if let Some(px) = wpx_prefix(&call)
            && let Some(n) = pick(news(Crit::Px, &px, flags.px), Novelty::NewPx, Novelty::NewPxBand)
        {
            return Some(n);
        }
        if let Some(n) = pick(news(Crit::Call, &call, flags.call), Novelty::NewCall, Novelty::NewCallBand) {
            return Some(n);
        }
        // «gia' lavorato» solo se proprio questo nominativo e' nel log (scelta del proprietario, diversa da JTDX: in JTDX con «nuovo
        // nominativo» spento ogni stazione di un paese gia' fatto risultava gia' lavorata, e la lista diventava quasi tutta verde)
        self.any_call.contains(&call).then_some((Novelty::Worked, false))
    }

    pub fn novelty(&self, call: &str, grid: Option<&str>, band: &str, db: &DxccDb) -> Novelty {
        let call = call.trim().to_uppercase();
        let band = band.trim().to_lowercase();
        if let Some(found) = db.lookup(&call) {
            if !self.entities.contains(&found.entity) {
                return Novelty::NewDxcc;
            }
            if !self.entity_bands.contains(&(found.entity, band.clone())) {
                return Novelty::NewDxccBand;
            }
            if !self.zones.contains(&found.cq_zone) {
                return Novelty::NewZone;
            }
            if !self.zone_bands.contains(&(found.cq_zone, band.clone())) {
                return Novelty::NewZoneBand;
            }
            if !self.itu.contains(&found.itu_zone) {
                return Novelty::NewItu;
            }
            if !self.itu_bands.contains(&(found.itu_zone, band.clone())) {
                return Novelty::NewItuBand;
            }
        }
        if let Some(g) = grid.and_then(grid4) {
            if !self.grids.contains(&g) {
                return Novelty::NewGrid;
            }
            if !self.grid_bands.contains(&(g, band.clone())) {
                return Novelty::NewGridBand;
            }
        }
        if let Some(px) = wpx_prefix(&call) {
            if !self.prefixes.contains(&px) {
                return Novelty::NewPx;
            }
            if !self.prefix_bands.contains(&(px, band.clone())) {
                return Novelty::NewPxBand;
            }
        }
        if !self.any_call.contains(&call) {
            return Novelty::NewCall;
        }
        if !self.calls.contains(&(band, call)) {
            return Novelty::NewCallBand;
        }
        Novelty::Worked
    }

    /// Stato o provincia di un QSO: quello scritto nel log se valido per il paese, altrimenti quello che dice il nominativo o un QSO precedente.
    fn add_state(&mut self, call: &str, logged: &str, band: &str, confirmed: bool, country: &str) {
        let Some(region) = dxcc::region::Region::of_country(country) else { return };
        let base = base_of(call);
        let code = if region.is_valid(logged) {
            self.call_states.insert(base, logged.to_string());
            Some(logged.to_string())
        } else {
            state_from_call(region, call, country).or_else(|| self.call_states.get(&base).cloned())
        };
        let Some(code) = code else { return };
        let key = region.key(&code);
        self.state_bands.insert((key.clone(), band.to_string()));
        if confirmed {
            self.confirmed_states.insert(key.clone());
        }
        self.states.insert(key);
    }

    /// Stato USA o provincia canadese di chi trasmette: dal nominativo (Alaska, Hawaii, prefisso canadese) o dal `STATE` di un QSO gia' a log
    /// con la stessa stazione. `None` fuori da USA e Canada o se non si sa (negli USA il nominativo non dice lo stato).
    pub fn state_of(&self, call: &str, db: &DxccDb) -> Option<String> {
        let found = db.lookup(call)?;
        let country = db.entity(found.entity).name.as_str();
        let region = dxcc::region::Region::of_country(country)?;
        state_from_call(region, call, country).or_else(|| self.call_states.get(&base_of(call)).cloned())
    }

    /// La novita' di uno stato o provincia sulla banda; `None` se gia' collegato sulla banda, se il paese non e' USA/Canada o se il log e' vuoto.
    pub fn state_novelty(&self, call: &str, state: &str, band: &str, db: &DxccDb) -> Option<StateNovelty> {
        if self.qsos == 0 {
            return None;
        }
        let found = db.lookup(call)?;
        let region = dxcc::region::Region::of_country(db.entity(found.entity).name.as_str())?;
        let key = region.key(state);
        if !self.states.contains(&key) {
            Some(StateNovelty::NewState)
        } else if !self.state_bands.contains(&(key, band.trim().to_lowercase())) {
            Some(StateNovelty::NewStateBand)
        } else {
            None
        }
    }

    /// Gli stati e le province collegati (`US:CA`, `VE:ON`), con le bande e la conferma: per la plancia dei premi e la scheda della stazione.
    pub fn worked_states(&self) -> Vec<(String, Vec<String>, bool)> {
        let mut out: Vec<(String, Vec<String>, bool)> = self
            .states
            .iter()
            .map(|k| {
                let mut bands: Vec<String> = self.state_bands.iter().filter(|(s, _)| s == k).map(|(_, b)| b.clone()).collect();
                bands.sort_by_key(|b| band_order(b));
                (k.clone(), bands, self.confirmed_states.contains(k))
            })
            .collect();
        out.sort();
        out
    }

    /// Avanzamento nei premi DXCC, WAZ, ITU, griglie e prefissi, con il dettaglio per banda.
    pub fn stats(&self, db: &DxccDb) -> Stats {
        let mut bands: Vec<BandStats> = self
            .band_qsos
            .iter()
            .map(|(band, qsos)| BandStats {
                band: band.clone(),
                dxcc: self.entity_bands.iter().filter(|(_, b)| b == band).count(),
                qsos: *qsos,
                was: self.state_bands.iter().filter(|(s, b)| b == band && s.starts_with("US:")).count(),
            })
            .collect();
        bands.sort_by_key(|b| band_order(&b.band));
        Stats {
            qsos: self.qsos,
            dxcc_worked: self.entities.len(),
            dxcc_total: db.dxcc_count(),
            cq_zones_worked: self.zones.len(),
            cq_zones_total: 40,
            itu_zones_worked: self.itu.len(),
            itu_zones_total: 90,
            grids: self.grids.len(),
            prefixes: self.prefixes.len(),
            calls: self.any_call.len(),
            bands,
            was_worked: self.states.iter().filter(|s| s.starts_with("US:")).count(),
            was_confirmed: self.confirmed_states.iter().filter(|s| s.starts_with("US:")).count(),
            was_total: dxcc::region::US_STATES.len(),
            ve_worked: self.states.iter().filter(|s| s.starts_with("VE:")).count(),
            ve_confirmed: self.confirmed_states.iter().filter(|s| s.starts_with("VE:")).count(),
            ve_total: dxcc::region::CA_PROVINCES.len(),
        }
    }

    /// Paesi di `cty.dat` mai collegati, in ordine alfabetico.
    pub fn missing_dxcc(&self, db: &DxccDb) -> Vec<String> {
        let mut names: Vec<String> = (0..db.len()).filter(|i| !db.entity(*i).wae && !self.entities.contains(i)).map(|i| db.entity(i).name.clone()).collect();
        names.sort();
        names
    }

    /// I nominativi collegati su almeno una banda.
    pub fn calls(&self) -> Vec<String> {
        self.any_call.iter().cloned().collect()
    }

    /// QSO completi letti o aggiunti.
    pub fn len(&self) -> usize {
        self.qsos
    }

    pub fn is_empty(&self) -> bool {
        self.qsos == 0
    }
}

/// Ordine delle bande dalla piu' bassa (altre bande in fondo, per nome).
fn band_order(band: &str) -> (usize, String) {
    const ORDER: [&str; 12] = ["160m", "80m", "60m", "40m", "30m", "20m", "17m", "15m", "12m", "10m", "6m", "2m"];
    (ORDER.iter().position(|b| *b == band).unwrap_or(ORDER.len()), band.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTY: &str = "\
Atlantis:                 14:  27:  EU:   43.00:    -7.00:    -1.0:  AT:
    AT,AU,AT5(15)[30];
Lemuria:                  05:  08:  NA:   10.00:    60.00:     5.0:  LM:
    LM,LMA,LMB;
";

    fn db() -> DxccDb {
        DxccDb::parse(CTY).unwrap()
    }

    const ADIF: &str = "Esportazione di prova\n<ADIF_VER:5>3.1.4 <EOH>\n\
<CALL:5>AT3AB<BAND:3>20m<GRIDSQUARE:6>FN42AB<MODE:3>FT8<RST_SENT:3:S>-10<COMMENT:6>caffè<EOR>\n\
<call:5>AT4CD<band:3>40m<gridsquare:4>GG55<EOR>\n\
<CALL:5>AT5EF<BAND:3>20M<EOR>\n";

    #[test]
    fn reads_adif_records_with_types_lowercase_tags_and_utf8_lengths() {
        let log = WorkedLog::from_adif(ADIF, &db());
        assert_eq!(log.len(), 3);
    }

    #[test]
    fn novelty_follows_the_precedence() {
        let db = db();
        let log = WorkedLog::from_adif(ADIF, &db);
        // paese mai collegato
        assert_eq!(log.novelty("LM1XY", Some("KK00"), "20m", &db), Novelty::NewDxcc);
        // paese collegato su 20m e 40m, su 15m no
        assert_eq!(log.novelty("AT9ZZ", Some("FN42"), "15m", &db), Novelty::NewDxccBand);
        // zona CQ 14, ITU 27 e griglia FN42 gia' collegate su 20m; il prefisso AT9 no
        assert_eq!(log.novelty("AT9ZZ", Some("FN42"), "20m", &db), Novelty::NewPx);
        // griglia mai collegata
        assert_eq!(log.novelty("AT9ZZ", Some("KK00"), "20m", &db), Novelty::NewGrid);
        // stessa stazione, stessa banda
        assert_eq!(log.novelty("AT3AB", Some("FN42"), "20m", &db), Novelty::Worked);
        // nominativo scritto in minuscolo
        assert_eq!(log.novelty("at3ab", Some("fn42"), "20m", &db), Novelty::Worked);
    }

    #[test]
    fn a_new_cq_zone_is_reported_before_a_new_grid() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_qso("AT3AB", "FN42", "20m", &db); // zona 14
        // AT5 ha la zona CQ 15 (sovrascritta), mai collegata
        assert_eq!(log.novelty("AT5XX", Some("KK00"), "20m", &db), Novelty::NewZone);
    }

    #[test]
    fn grid_is_compared_on_four_characters() {
        let db = db();
        let log = WorkedLog::from_adif(ADIF, &db);
        assert_ne!(log.novelty("AT9ZZ", Some("FN42"), "20m", &db), Novelty::NewGrid);
        assert_ne!(log.novelty("AT9ZZ", Some("fn42xy"), "20m", &db), Novelty::NewGrid);
    }

    #[test]
    fn new_qso_updates_immediately() {
        let db = db();
        let mut log = WorkedLog::new();
        assert_eq!(log.novelty("LM1XY", Some("KK00"), "20m", &db), Novelty::NewDxcc);
        log.add_qso("LM1XY", "KK00", "20m", &db);
        assert_eq!(log.len(), 1);
        assert_eq!(log.novelty("LM1XY", Some("KK00"), "20m", &db), Novelty::Worked);
        assert_eq!(log.novelty("LM2ZZ", Some("KK00"), "20m", &db), Novelty::NewPx, "il paese non e' piu' nuovo, il prefisso LM2 si");
    }

    #[test]
    fn unknown_calls_are_never_dxcc_news() {
        let db = db();
        let log = WorkedLog::from_adif(ADIF, &db);
        assert_eq!(log.novelty("QQ9QQ", None, "20m", &db), Novelty::NewPx, "senza paese restano prefisso e stazione");
        assert_eq!(log.novelty("QQ9QQ", Some("KK00"), "20m", &db), Novelty::NewGrid);
    }

    #[test]
    fn the_wpx_prefix_is_everything_up_to_the_last_digit() {
        assert_eq!(wpx_prefix("IK1ABC").as_deref(), Some("IK1"));
        assert_eq!(wpx_prefix("3DA0XX").as_deref(), Some("3DA0"));
        assert_eq!(wpx_prefix("kh6abc").as_deref(), Some("KH6"));
        assert_eq!(wpx_prefix("AT3AB/P").as_deref(), Some("AT3"));
        assert_eq!(wpx_prefix("<...>"), None);
        assert_eq!(wpx_prefix("ABC"), None);
    }

    #[test]
    fn every_level_of_novelty_follows_the_jtdx_order() {
        let db = db();
        // AT3AB: zona CQ 14 ITU 27, FN42, prefisso AT3, solo su 20m
        let log = WorkedLog::from_adif("<CALL:5>AT3AB<BAND:3>20m<GRIDSQUARE:4>FN42<EOR>
", &db);
        assert_eq!(log.novelty("AT3AB", Some("FN42"), "20m", &db), Novelty::Worked);
        assert_eq!(log.novelty("AT3AB", Some("FN42"), "15m", &db), Novelty::NewDxccBand, "il paese e' nuovo sulla banda: vince");
        // stesso paese, banda gia' fatta: dal piu' raro al meno raro
        assert_eq!(log.novelty("AT3CD", Some("FN42"), "20m", &db), Novelty::NewCall, "stessi zona, griglia e prefisso, stazione nuova");
        assert_eq!(log.novelty("AT9ZZ", Some("FN42"), "20m", &db), Novelty::NewPx);
        assert_eq!(log.novelty("AT3CD", Some("GG55"), "20m", &db), Novelty::NewGrid);
        assert_eq!(log.novelty("AT5XX", Some("FN42"), "20m", &db), Novelty::NewZone, "AT5 ha zona CQ 15");
    }

    #[test]
    fn band_variants_appear_when_the_item_was_worked_only_elsewhere() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_qso("AT3AB", "FN42", "20m", &db);
        log.add_qso("AT3CD", "FN43", "15m", &db); // il paese ha entrambe le bande
        // griglia FN42 e prefisso AT3 sono stati fatti solo su 20m
        assert_eq!(log.novelty("AT3EF", Some("FN42"), "15m", &db), Novelty::NewGridBand);
        assert_eq!(log.novelty("AT3EF", Some("FN43"), "20m", &db), Novelty::NewGridBand);
        // stazione fatta solo su 20m, vista ora su 15m, con griglia gia' fatta su 15m
        assert_eq!(log.novelty("AT3AB", Some("FN43"), "15m", &db), Novelty::NewCallBand);
    }

    #[test]
    fn stats_count_what_was_worked_per_award() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_qso("AT3AB", "FN42", "20m", &db);
        log.add_qso("AT5EF", "FN43", "15m", &db);
        log.add_qso("LM1XY", "KK00", "20m", &db);
        log.add_qso("LM1XY", "KK00", "20m", &db);
        let s = log.stats(&db);
        assert_eq!(s.qsos, 4);
        assert_eq!((s.dxcc_worked, s.dxcc_total), (2, 2));
        assert_eq!(s.cq_zones_worked, 3, "zone 14, 15 e 5");
        assert_eq!(s.cq_zones_total, 40);
        assert_eq!(s.itu_zones_total, 90);
        assert_eq!(s.grids, 3);
        assert_eq!(s.prefixes, 3, "AT3, AT5, LM1");
        assert_eq!(s.calls, 3, "LM1XY conta una volta sola");
        let b20 = s.bands.iter().find(|b| b.band == "20m").unwrap();
        assert_eq!((b20.dxcc, b20.qsos), (2, 3));
        let b15 = s.bands.iter().find(|b| b.band == "15m").unwrap();
        assert_eq!((b15.dxcc, b15.qsos), (1, 1));
    }

    #[test]
    fn missing_dxcc_lists_the_countries_never_worked() {
        let db = db();
        let mut log = WorkedLog::new();
        assert_eq!(log.missing_dxcc(&db), vec!["Atlantis".to_string(), "Lemuria".to_string()]);
        log.add_qso("LM1XY", "KK00", "20m", &db);
        assert_eq!(log.missing_dxcc(&db), vec!["Atlantis".to_string()]);
    }

    #[test]
    fn incomplete_records_are_ignored() {
        let text = "<CALL:5>AT3AB<EOR>\n<BAND:3>20m<EOR>\n<CALL:5>AT4CD<BAND:3>40m<EOR>\n";
        assert_eq!(WorkedLog::from_adif(text, &db()).len(), 1);
    }

    #[test]
    fn file_without_final_eor_or_with_garbage_is_ok() {
        let db = db();
        assert_eq!(WorkedLog::from_adif("<CALL:5>AT3AB<BAND:3>20m", &db).len(), 0);
        assert_eq!(WorkedLog::from_adif("", &db).len(), 0);
        assert_eq!(WorkedLog::from_adif("<<<:::>>> <CALL:99>x<EOR><BAND:abc>", &db).len(), 0);
        assert_eq!(WorkedLog::from_adif("<CALL:5>AT3", &db).len(), 0);
    }

    /// Solo nominativo (per banda e per modo), come la schermata di JTDX con «nuovo nominativo» e le sue due caselle.
    fn call_only(band: bool, band_mode: bool) -> HighlightFlags {
        HighlightFlags { call: Criterion::new(true, band, band_mode), ..HighlightFlags::none() }
    }

    fn qso(call: &str, band: &str, mode: &str) -> AdifQso {
        AdifQso { call: call.into(), band: band.into(), mode: mode.into(), ..AdifQso::default() }
    }

    /// Il paese scritto nel log (numero DXCC o nome ARRL) vale piu' del nominativo; senza i campi si deduce dal nominativo come prima.
    #[test]
    fn the_country_written_in_the_log_wins_over_the_callsign() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../desktop/cty-riserva/cty.dat");
        let Ok(db) = DxccDb::from_file(&path) else { return };
        let adif = "\
<CALL:6>IU3ABC<BAND:3>20m<DXCC:3>248<EOR>\
<CALL:6>IU3ABD<BAND:3>20m<DXCC:3>225<LOTW_QSL_RCVD:1>Y<EOR>\
<CALL:6>IU3ABE<BAND:3>40m<COUNTRY:5>SPAIN<EOR>\
<CALL:6>IU3ABF<BAND:3>40m<DXCC:3>229<EOR>\
<CALL:6>IU3ABG<BAND:3>40m<DXCC:1>0<EOR>\
<CALL:6>IU3ABH<BAND:3>40m<COUNTRY:9>Atlantide<EOR>\
<CALL:6>IU3ABI<BAND:3>15m<EOR>";
        let log = WorkedLog::from_adif(adif, &db);
        let names: std::collections::BTreeSet<String> = log.entities.iter().map(|&i| db.entity(i).name.clone()).collect();
        // Italia (dal numero e dai nominativi senza campo o con nome sconosciuto), Sardegna e Spagna dal log; Germania Est (cancellata) e DXCC 0 no
        assert_eq!(names.into_iter().collect::<Vec<_>>(), vec!["Italy", "Sardinia", "Spain"]);
        let sardinia = log.entities.iter().copied().find(|&i| db.entity(i).name == "Sardinia");
        assert!(sardinia.is_some_and(|s| log.confirmed_entities.contains(&s)), "la conferma va al paese del log");
        assert!(log.zones.contains(&15), "le zone restano dal nominativo");
        assert_eq!(log.len(), 7, "tutti i QSO restano nel log");
    }

    #[test]
    fn a_country_worked_but_not_confirmed_is_still_new_when_chosen() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_adif_qso(&AdifQso { confirmed: Some(false), ..qso("AT3AB", "20m", "FT8") }, &db);
        let mut flags = HighlightFlags::jtdx_defaults();
        assert_ne!(log.novelty_flags("AT1XY", None, "20m", Some("FT8"), &flags, &db), Some(Novelty::NewDxcc), "di base conta il lavorato");
        flags.dxcc_unconfirmed = true;
        assert_eq!(log.novelty_flags("AT1XY", None, "20m", Some("FT8"), &flags, &db), Some(Novelty::NewDxcc), "lavorato ma non confermato");
        log.add_adif_qso(&AdifQso { confirmed: Some(true), ..qso("AT3CD", "40m", "FT8") }, &db);
        assert_eq!(log.novelty_flags("AT1XY", None, "20m", Some("FT8"), &flags, &db), Some(Novelty::NewDxccBand), "confermato solo su 40 m");
        assert_ne!(log.novelty_flags("AT1XY", None, "40m", Some("FT8"), &flags, &db), Some(Novelty::NewDxccBand), "confermato su 40 m");
    }

    #[test]
    fn a_grid_worked_but_not_confirmed_is_still_new_when_chosen() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_adif_qso(&AdifQso { confirmed: Some(false), grid: "FN42".into(), ..qso("AT3AB", "20m", "FT8") }, &db);
        let mut flags = HighlightFlags::jtdx_defaults();
        flags.grid = Criterion::new(true, true, false);
        assert_ne!(log.novelty_flags("AT9ZZ", Some("FN42"), "20m", Some("FT8"), &flags, &db), Some(Novelty::NewGrid), "di base conta il lavorato");
        flags.grid_unconfirmed = true;
        assert_eq!(log.novelty_flags("AT9ZZ", Some("FN42"), "20m", Some("FT8"), &flags, &db), Some(Novelty::NewGrid), "lavorata ma non confermata");
        // l'interfaccia la colora piu' chiara: la novita' viene solo dalla mancata conferma (issue #40)
        assert_eq!(log.novelty_detail("AT9ZZ", Some("FN42"), "20m", Some("FT8"), &flags, &db), Some((Novelty::NewGrid, true)));
        assert_eq!(log.novelty_detail("AT9ZZ", Some("JN45"), "20m", Some("FT8"), &flags, &db), Some((Novelty::NewGrid, false)), "mai lavorata: nuova piena");
        log.add_adif_qso(&AdifQso { confirmed: Some(true), grid: "FN42".into(), ..qso("AT3CD", "40m", "FT8") }, &db);
        assert_eq!(log.novelty_flags("AT9ZZ", Some("FN42"), "20m", Some("FT8"), &flags, &db), Some(Novelty::NewGridBand), "confermata solo su 40 m");
        assert_eq!(log.novelty_detail("AT9ZZ", Some("FN42"), "20m", Some("FT8"), &flags, &db), Some((Novelty::NewGridBand, true)));
        assert_ne!(log.novelty_flags("AT9ZZ", Some("FN42"), "40m", Some("FT8"), &flags, &db), Some(Novelty::NewGridBand), "confermata su 40 m");
    }

    #[test]
    fn worked_before_needs_the_same_band_and_the_same_mode() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_adif_qso(&qso("AT3AB", "20m", "FT8"), &db);
        let flags = call_only(true, true);
        let at = |band: &str, mode: &str| log.novelty_flags("AT3AB", None, band, Some(mode), &flags, &db);
        assert_eq!(at("20m", "FT8"), Some(Novelty::Worked), "stessa banda e stesso modo: gia' lavorato");
        assert_eq!(at("20m", "FT4"), Some(Novelty::NewCallBand), "stessa banda, altro modo: nuovo per modo");
        assert_eq!(at("40m", "FT8"), Some(Novelty::NewCallBand), "altra banda, stesso modo: nuovo per banda");
        assert_eq!(at("40m", "FT4"), Some(Novelty::NewCallBand));
        assert_eq!(log.novelty_flags("AT9ZZ", None, "20m", Some("FT8"), &flags, &db), Some(Novelty::NewCall), "mai collegato");
    }

    #[test]
    fn worked_before_is_only_a_callsign_really_in_the_log() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_adif_qso(&qso("AT3AB", "20m", "FT8"), &db);
        // solo paese acceso (come chi spegne «nuovo nominativo"): un altro nominativo dello stesso paese non e' «gia' lavorato»
        let flags = HighlightFlags { dxcc: Criterion::new(true, false, false), ..HighlightFlags::none() };
        assert_eq!(log.novelty_flags("AT7XY", None, "20m", Some("FT8"), &flags, &db), None);
        assert_eq!(log.novelty_flags("at3ab", None, "40m", Some("FT4"), &flags, &db), Some(Novelty::Worked));
    }

    #[test]
    fn a_country_worked_on_the_band_in_any_mode_is_not_new_on_the_band() {
        let db = db();
        let mut log = WorkedLog::new();
        // un altro nominativo dello stesso paese, sulla stessa banda ma in RTTY
        log.add_adif_qso(&qso("AT3AB", "20m", "RTTY"), &db);
        let flags = HighlightFlags { dxcc: Criterion::new(true, true, true), ..HighlightFlags::none() };
        let n = log.novelty_flags("AT7XY", None, "20m", Some("FT8"), &flags, &db);
        assert_eq!(n, None, "stessa banda, altro modo e altro nominativo: il paese non e' nuovo su banda, e AT7XY non e' mai stato collegato");
        assert_eq!(log.novelty_flags("AT3AB", None, "20m", Some("FT8"), &flags, &db), Some(Novelty::Worked), "il nominativo nel log: gia' lavorato");
        assert_eq!(log.novelty_flags("AT7XY", None, "40m", Some("FT8"), &flags, &db), Some(Novelty::NewDxccBand), "altra banda: nuovo su banda");
    }

    #[test]
    fn a_country_with_unknown_band_is_still_checked_by_mode() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_adif_qso(&qso("AT3AB", "20m", "FT8"), &db);
        let flags = HighlightFlags { dxcc: Criterion::new(true, true, true), ..HighlightFlags::none() };
        assert_eq!(log.novelty_flags("AT7XY", None, "", Some("FT8"), &flags, &db), None, "banda ignota, modo gia' fatto: niente di nuovo, ma AT7XY non e' nel log");
        assert_eq!(log.novelty_flags("AT7XY", None, "", Some("RTTY"), &flags, &db), Some(Novelty::NewDxccBand), "banda ignota, modo mai fatto per il paese");
    }

    #[test]
    fn zones_follow_the_country_rule_but_grid_prefix_and_call_stay_mode_sensitive() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_adif_qso(&AdifQso { grid: "FN42".into(), ..qso("AT3AB", "20m", "RTTY") }, &db);
        let all = Criterion::new(true, true, true);
        let cqz = HighlightFlags { cqz: all, ..HighlightFlags::none() };
        let itu = HighlightFlags { itu: all, ..HighlightFlags::none() };
        // stessa zona CQ e ITU (AT3AB e AT7XY sono nel paese Atlantis, zona 14/27), stessa banda, altro modo: non nuova
        assert_eq!(log.novelty_flags("AT7XY", None, "20m", Some("FT8"), &cqz, &db), None, "niente di nuovo e AT7XY mai collegato: nessuna etichetta");
        assert_eq!(log.novelty_flags("AT7XY", None, "20m", Some("FT8"), &itu, &db), None);
        assert_eq!(log.novelty_flags("AT3AB", None, "20m", Some("FT8"), &cqz, &db), Some(Novelty::Worked), "solo chi e' nel log e' gia' lavorato");
        assert_eq!(log.novelty_flags("AT7XY", None, "40m", Some("FT8"), &cqz, &db), Some(Novelty::NewZoneBand));
        assert_eq!(log.novelty_flags("AT7XY", None, "40m", Some("FT8"), &itu, &db), Some(Novelty::NewItuBand));
        // locatore e nominativo: banda e modo insieme, come in JTDX
        let grid = HighlightFlags { grid: all, ..HighlightFlags::none() };
        assert_eq!(log.novelty_flags("AT7XY", Some("FN42"), "20m", Some("FT8"), &grid, &db), Some(Novelty::NewGridBand));
        assert_eq!(log.novelty_flags("AT7XY", Some("FN42"), "20m", Some("RTTY"), &grid, &db), None, "locatore gia' fatto, nominativo mai collegato");
        let call = call_only(true, true);
        assert_eq!(log.novelty_flags("AT3AB", None, "20m", Some("FT8"), &call, &db), Some(Novelty::NewCallBand));
        // «per banda e modo» da solo (senza «per banda») resta sul modo anche per il paese
        let dxcc_mode = HighlightFlags { dxcc: Criterion::new(true, false, true), ..HighlightFlags::none() };
        assert_eq!(log.novelty_flags("AT7XY", None, "40m", Some("RTTY"), &dxcc_mode, &db), None);
        assert_eq!(log.novelty_flags("AT7XY", None, "40m", Some("FT8"), &dxcc_mode, &db), Some(Novelty::NewDxccBand));
    }

    #[test]
    fn without_the_band_and_mode_boxes_worked_means_in_the_log_at_all() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_adif_qso(&qso("AT3AB", "20m", "FT8"), &db);
        let flags = call_only(false, false);
        assert_eq!(log.novelty_flags("AT3AB", None, "40m", Some("FT4"), &flags, &db), Some(Novelty::Worked), "su un'altra banda e in un altro modo e' comunque lavorato");
    }

    #[test]
    fn only_the_band_box_ignores_the_mode_and_only_the_mode_box_ignores_the_band() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_adif_qso(&qso("AT3AB", "20m", "FT8"), &db);
        let band = call_only(true, false);
        assert_eq!(log.novelty_flags("AT3AB", None, "20m", Some("FT4"), &band, &db), Some(Novelty::Worked), "solo banda: il modo non conta");
        assert_eq!(log.novelty_flags("AT3AB", None, "40m", Some("FT8"), &band, &db), Some(Novelty::NewCallBand));
        // JTDX: casella «per modo» senza «per banda» = solo modo (la banda non conta)
        let mode = call_only(false, true);
        assert_eq!(log.novelty_flags("AT3AB", None, "40m", Some("FT8"), &mode, &db), Some(Novelty::Worked), "solo modo: la banda non conta");
        assert_eq!(log.novelty_flags("AT3AB", None, "20m", Some("FT4"), &mode, &db), Some(Novelty::NewCallBand));
    }

    #[test]
    fn without_any_highlight_nothing_is_computed_not_even_worked() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_adif_qso(&qso("AT3AB", "20m", "FT8"), &db);
        assert_eq!(log.novelty_flags("AT3AB", None, "20m", Some("FT8"), &HighlightFlags::none(), &db), None);
    }

    #[test]
    fn a_new_thing_cancels_worked_and_the_jtdx_order_starts_from_the_cq_zone() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_adif_qso(&AdifQso { grid: "FN42".into(), ..qso("AT3AB", "20m", "FT8") }, &db);
        let all = HighlightFlags::all_on();
        // stessa stazione, stessa banda e modo, ma un locatore mai collegato: nuovo locatore, non piu' «gia' lavorato»
        assert_eq!(log.novelty_flags("AT3AB", Some("GG55"), "20m", Some("FT8"), &all, &db), Some(Novelty::NewGrid));
        assert_eq!(log.novelty_flags("AT3AB", Some("FN42"), "20m", Some("FT8"), &all, &db), Some(Novelty::Worked));
        // zona CQ nuova (AT5 e' la 15) vince su tutto, prima del paese: l'ordine di JTDX parte dalla zona CQ
        assert_eq!(log.novelty_flags("AT5XX", Some("GG55"), "20m", Some("FT8"), &all, &db), Some(Novelty::NewZone));
        // un paese mai collegato: con zona CQ gia' fatta e' il paese; Lemuria ha zona 05
        assert_eq!(log.novelty_flags("LM1XY", Some("KK00"), "20m", Some("FT8"), &all, &db), Some(Novelty::NewZone));
    }

    #[test]
    fn a_qso_without_a_mode_counts_for_every_mode() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_qso("AT3AB", "", "20m", &db);
        let flags = call_only(true, true);
        assert_eq!(log.novelty_flags("AT3AB", None, "20m", Some("FT4"), &flags, &db), Some(Novelty::Worked));
        assert_eq!(log.novelty_flags("AT3AB", None, "40m", Some("FT4"), &flags, &db), Some(Novelty::NewCallBand));
    }

    #[test]
    fn unknown_mode_checks_only_the_band_level() {
        let db = db();
        let mut log = WorkedLog::new();
        log.add_adif_qso(&qso("AT3AB", "20m", "FT8"), &db);
        let flags = call_only(true, true);
        assert_eq!(log.novelty_flags("AT3AB", None, "20m", None, &flags, &db), Some(Novelty::Worked));
        assert_eq!(log.novelty_flags("AT3AB", None, "40m", None, &flags, &db), Some(Novelty::NewCallBand));
    }

    #[test]
    fn flags_come_from_the_settings_names_and_default_to_on() {
        let get = |k: &str| match k {
            "newDXCC" => Some(false),
            "newCallBandMode" => Some(false),
            _ => None,
        };
        let f = HighlightFlags::from_lookup(get);
        assert!(!f.dxcc.on && !f.dxcc.band && !f.dxcc.band_mode, "senza la casella principale le altre due non contano");
        assert!(f.call.on && f.call.band && !f.call.band_mode);
        assert!(!f.cqz.on, "voce mancante: il valore di fabbrica di JTDX (zona CQ spenta)");
    }

    #[test]
    fn the_log_filter_works_like_adif_load() {
        let mut q = qso("AT3AB", "20m", "FT8");
        q.date = "20240315".into();
        q.time_on = "101500".into();
        q.station_call = "IU3ABC".into();
        q.my_grid = "IO91wm".into();
        let off = LogFilter::default();
        assert!(off.is_off() && off.accepts(&q));
        assert!(LogFilter { call: Some("IU3ABC".into()), ..off.clone() }.accepts(&q));
        assert!(!LogFilter { call: Some("IU3XYZ".into()), ..off.clone() }.accepts(&q), "altro nominativo di stazione");
        assert!(LogFilter { grid: Some("IO91".into()), ..off.clone() }.accepts(&q), "contano i primi quattro caratteri");
        assert!(!LogFilter { grid: Some("JN45".into()), ..off.clone() }.accepts(&q));
        let from = |t: &str| LogFilter { from: LogFilter::parse_from(t), ..off.clone() };
        assert!(from("20240315101500").accepts(&q), "uguale: entra");
        assert!(!from("20240315101501").accepts(&q));
        assert!(from("2024").accepts(&q) && !from("2025").accepts(&q), "data incompleta: completata con zeri");
        assert_eq!(LogFilter::parse_from(""), None);
        assert_eq!(LogFilter::parse_from("12ab"), None);
        assert_eq!(LogFilter::parse_from("202403151015001"), None, "piu' di 14 cifre");
        // un log che non dice con quale nominativo ha operato non si esclude per quel motivo; per la data si
        let bare = qso("AT3AB", "20m", "FT8");
        assert!(LogFilter { call: Some("IU3ABC".into()), grid: Some("IO91".into()), ..off.clone() }.accepts(&bare));
        assert!(!from("2024").accepts(&bare), "senza data non si puo' dire che sia recente");
    }

    /// Ultimo QSO per banda e per modo: un QSO ADIF di ieri in FT8 su 20m e uno di un anno fa in FT4 su 20m e 40m.
    #[test]
    fn last_qso_by_band_and_mode() {
        let db = db();
        let log = WorkedLog::from_adif(
            "<CALL:6>IU3ABC<BAND:3>20m<MODE:3>FT8<QSO_DATE:8>20261129<TIME_ON:4>1200<EOR>\n\
<CALL:8>IU3ABC/P<BAND:3>20m<MODE:3>FT4<QSO_DATE:8>20251130<TIME_ON:4>1300<EOR>\n\
<CALL:6>IU3ABC<BAND:3>40m<MODE:3>FT4<QSO_DATE:8>20251130<TIME_ON:4>1400<EOR>\n\
<CALL:5>AT3AB<BAND:3>20m<MODE:3>FT8<EOR>\n",
            &db,
        );
        assert_eq!(log.last_qso("IU3ABC", "20m", None), Some(20261129), "tutti i modi: vince il piu' recente");
        assert_eq!(log.last_qso("iu3abc", "20M", Some(ModeClass::Ft4)), Some(20251130), "solo FT4 (anche come /P)");
        assert_eq!(log.last_qso("IU3ABC", "20m", Some(ModeClass::Ft8)), Some(20261129));
        assert_eq!(log.last_qso("IU3ABC", "40m", None), Some(20251130));
        assert_eq!(log.last_qso("IU3ABC", "15m", None), None, "mai su 15m");
        assert_eq!(log.last_qso("AT3AB", "20m", None), None, "QSO senza data");
        let mut log = WorkedLog::new();
        log.add_qso_on("IU3ABC", "", "20m", "", 20261130, &db);
        assert_eq!(log.last_qso("IU3ABC", "20m", Some(ModeClass::Ft8)), Some(20261130), "un QSO senza modo vale per ogni modo");
        assert_eq!(utc_day(0), 19700101);
        assert_eq!(utc_day(1_796_000_000), 20261130);
        assert_eq!(day_text(20261129), "2026-11-29");
    }
}

/// Un quadrato locatore lavorato su una banda in un modo: quanti QSO e quanti confermati (`confirmed` null se il log non lo dice).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct GridCell {
    pub grid: String,
    pub band: String,
    pub mode: String,
    pub qsos: u32,
    pub confirmed: u32,
    pub unconfirmed: u32,
}

impl WorkedLog {
    /// I quadrati lavorati per banda e modo, in ordine di quadrato (per la Mappa DX).
    pub fn grid_cells(&self) -> Vec<GridCell> {
        let mut out: Vec<GridCell> = self
            .grid_cells
            .iter()
            .map(|((grid, band, mode), c)| GridCell { grid: grid.clone(), band: band.clone(), mode: mode.clone(), qsos: c.qsos, confirmed: c.confirmed, unconfirmed: c.unconfirmed })
            .collect();
        out.sort_by(|a, b| (&a.grid, &a.band, &a.mode).cmp(&(&b.grid, &b.band, &b.mode)));
        out
    }

}

#[cfg(test)]
mod state_tests {
    use super::*;

    fn qso(call: &str, band: &str, mode: &str) -> AdifQso {
        AdifQso { call: call.into(), band: band.into(), mode: mode.into(), ..AdifQso::default() }
    }

    const CTY_NA: &str = "United States:            05:  08:  NA:   37.60:    91.87:     5.0:  K:
    K,W;
Alaska:                   01:  01:  NA:   61.40:   148.87:     8.0:  KL:
    KL;
Canada:                   05:  09:  NA:   44.35:    78.75:     5.0:  VE:
    VE,VA,VO,VY;
Japan:                    25:  45:  AS:   36.40:  -138.38:    -9.0:  JA:
    JA;
";

    #[test]
    fn states_come_from_the_log_and_from_what_the_call_says() {
        let db = DxccDb::parse(CTY_NA).unwrap();
        let mut log = WorkedLog::new();
        log.add_adif_qso(&AdifQso { state: "MA".into(), confirmed: Some(true), ..qso("K1ABC", "20m", "FT8") }, &db);
        log.add_adif_qso(&AdifQso { state: "XX".into(), ..qso("W9XYZ", "20m", "FT8") }, &db);
        log.add_adif_qso(&qso("VE3ABC", "40m", "FT8"), &db);
        log.add_adif_qso(&qso("KL7AA", "20m", "CW"), &db);
        log.add_adif_qso(&AdifQso { state: "ON".into(), ..qso("JA1XYZ", "20m", "FT8") }, &db);
        assert_eq!(log.state_of("K1ABC", &db).as_deref(), Some("MA"), "dal STATE del log");
        assert_eq!(log.state_of("K1ABC/P", &db).as_deref(), Some("MA"));
        assert_eq!(log.state_of("W9XYZ", &db), None, "stato non valido: non inventato");
        assert_eq!(log.state_of("W1NEW", &db), None, "negli USA il nominativo non dice lo stato");
        assert_eq!(log.state_of("VA7ZZ", &db).as_deref(), Some("BC"), "prefisso canadese");
        assert_eq!(log.state_of("KL7BB", &db).as_deref(), Some("AK"));
        assert_eq!(log.state_of("JA1XYZ", &db), None, "fuori da USA e Canada");
        let s = log.stats(&db);
        assert_eq!((s.was_worked, s.was_confirmed, s.was_total), (2, 1, 50));
        assert_eq!((s.ve_worked, s.ve_confirmed, s.ve_total), (1, 0, 13));
        assert_eq!(s.bands.iter().find(|b| b.band == "20m").map(|b| b.was), Some(2));
        assert_eq!(log.worked_states().first().map(|w| w.0.as_str()), Some("US:AK"));
    }

    #[test]
    fn a_state_is_new_or_new_on_the_band() {
        let db = DxccDb::parse(CTY_NA).unwrap();
        let mut log = WorkedLog::new();
        assert_eq!(log.state_novelty("VE3ABC", "ON", "20m", &db), None, "log vuoto: niente novita'");
        log.add_adif_qso(&qso("VE3ABC", "40m", "FT8"), &db);
        assert_eq!(log.state_novelty("VE3XYZ", "ON", "20m", &db), Some(StateNovelty::NewStateBand));
        assert_eq!(log.state_novelty("VE3XYZ", "ON", "40M", &db), None);
        assert_eq!(log.state_novelty("VE7XYZ", "BC", "40m", &db), Some(StateNovelty::NewState));
        assert_eq!(log.state_novelty("JA1XYZ", "ON", "40m", &db), None);
    }
}
