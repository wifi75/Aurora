//! La macchina a stati della sequenza dei QSO.
//!
//! E' il porting della logica di QSO di JTDX 2.2.159, letta nei sorgenti pubblici e verificata nell'eseguibile (`docs/analisi-jtdx-reverse-rea.md`):
//!
//! | JTDX | Qui |
//! |---|---|
//! | `QsoHistory` (stato per stazione) | [`crate::history::QsoHistory`] |
//! | `DisplayText::displayDecodedText` / `displayTransmittedText` | [`crate::classify`] |
//! | `MainWindow::readFromStdout` (riga per riga, guardia di frequenza, `reply_other`) | [`Sequencer::on_decodes`] |
//! | `MainWindow::process_Auto` (contatori, scelta di chi chiamare, messaggio dallo stato) | `process_auto` |
//! | `MainWindow::processMessage` (doppio clic) | [`Sequencer::reply_to`] |
//! | `MainWindow::guiUpdate` (avvio, ritrasmissione, registrazione al 73, watchdog) | [`Sequencer::next_tx`] |
//!
//! Il principio e' quello di JTDX: **lo stato del QSO e' dato da cio' che si e' ricevuto e trasmesso con quella stazione** (la tabella
//! `QsoHistory`) e a ogni stato corrisponde il messaggio Tx da cui parte la trasmissione successiva (`process_Auto`):
//!
//! | stato letto | prossimo Tx |
//! |---|---|
//! | RFIN, RCQ | Tx1 (Tx2 con «Salta Tx1») |
//! | RCALL | Tx2 `DX MIA -07` |
//! | RREPORT | Tx3 `DX MIA R-07` |
//! | RRREPORT | Tx4 `DX MIA RR73` |
//! | RRR, RRR73, R73 | Tx5 `DX MIA 73` |
//! | SRR73 / S73 / FIN | niente: si ferma (con la registrazione automatica) |
//!
//! Nessun orologio e nessun I/O: il chiamante passa i periodi (`Slot`) e i secondi UTC.

/// Chiusure (RRR/RR73/73) ripetute al massimo per un QSO gia' a log quando non c'e' un limite scelto.
const LOGGED_CLOSING_TRIES: u32 = 3;
/// Quante volte si ripete RRR a chi continua a mandare il suo R+rapporto dopo il nostro RRR o RR73 (poi si registra, se serve, e ci si ferma).
const RRR_REPEATS: u32 = 5;

use std::collections::{HashMap, HashSet};

use crate::contest::{Activity, ContestSeq, contest_cq, contest_msgs, sent_exchange, translate};
use crate::classify::{DisplayState, RxContext, classify_rx, classify_tx, de_call_and_grid, report as decoded_report, words};
use crate::history::{Autoseq, Qso, QsoHistory, Sec, Status, algo};
use crate::message::{Body, Message, base_call, is_std_call, normalize_cq_modifier, is_valid_call, is_valid_locator, parse, same_station, split_fox};
use crate::score::{CallerFacts, caller_score};
use crate::slot::{Mode, Slot};
use crate::stdmsg::{StdMessages, apply_msk144_short, gen_cq, gen_std_msgs};
use crate::types::{AbandonReason, CallerInfo, CallerSelection, Decoded, Event, Options, Phase, QsoRecord, ReportPolicy, SeqError, Station, StopReason, Tx};

/// Chi sa dire cosa ricorda il registro di una stazione (continente, priorita'): le evidenziazioni di JTDX.
pub type CallerInfoFn = Box<dyn Fn(&str) -> CallerInfo + Send>;

/// Un rapporto come lo scrive JTDX (`%+2.2d`): `-07`, `+05`.
fn rpt_text(n: i32) -> String {
    format!("{n:+03}")
}

/// Il giorno UTC (`AAAAMMGG`) di un istante in secondi dall'epoca UNIX.
fn utc_day(utc_s: f64) -> u32 {
    aurora_core::adif::utc_day(utc_s.max(0.0).floor() as u64)
}

/// I secondi del giorno di un istante UTC.
fn day_secs(utc_s: f64) -> Sec {
    (utc_s.max(0.0).floor() as u64 % 86_400) as Sec
}

/// Quel che serve a scrivere il QSO nel registro.
#[derive(Clone, Debug, Default)]
struct QsoLogInfo {
    /// Secondi del giorno in cui e' cominciato il QSO (`m_dateTimeQSOOn`).
    on_sec: Sec,
}

/// La sequenza automatica dei QSO.
pub struct Sequencer {
    /// RRR ripetuti a un QSO gia' a log (vedi `RRR_REPEATS`).
    rrr_repeats: u32,
    /// Periodi saltati dopo il nostro RR73 (gia' a log) aspettando il suo 73 o un suo R+rapporto ripetuto (vedi `Status::Srr73`).
    rr73_waits: u32,
    /// La stazione che in questo periodo ha mandato il suo RR73 dentro la riga doppia «A RR73; B <DX> -nn» (una Fox o chi lavora come lei): ha gia'
    /// passato al chiamante dopo e il nostro 73 non gli serve (segnalazione di Pere EA3CUU, #254). `(nominativo base, periodo)`.
    combined_rr73: Option<(String, Slot)>,
    /// L'ultimo periodo contato in `rr73_waits` (una volta sola per periodo).
    rr73_wait_slot: Option<Slot>,
    /// In questo periodo non si trasmette: si aspetta la risposta al nostro RR73.
    hold_slot: bool,
    /// «Tx until 73» (MSK144/Q65): la stazione e il periodo del primo RR73 ripetuto, da cui si conta il tempo massimo.
    rr73_repeat_from: Option<(String, Slot)>,
    mode: Mode,
    my: Station,
    my_base: String,
    opts: Options,
    hist: QsoHistory,
    ds: DisplayState,
    ds_max_r_time: Sec,
    caller_info: Option<CallerInfoFn>,

    // la finestra principale di JTDX
    /// «Abilita Tx» (`m_enableTx`).
    enabled: bool,
    /// Il DX in collegamento (`m_hisCall`, vuoto = nessuno) e il suo locatore.
    his_call: String,
    his_grid: String,
    /// Il rapporto che si manda (`rptSpinBox`) come numero e come testo (`m_rpt`).
    rpt: i32,
    rpt_text: String,
    /// Il messaggio da cui parte la prossima trasmissione (`m_ntx`, 1..=6).
    ntx: u8,
    tx_even: bool,
    /// Il periodo per cui sono stati generati gli ultimi messaggi (`m_txGenerated`).
    tx_generated: bool,
    /// Testi Tx scritti a mano dall'operatore (come i campi Tx1-Tx6 di JTDX): valgono finche' i messaggi non si rigenerano («Gen.Msgs»,
    /// nuovo rapporto, stazione liberata). I primi cinque valgono per il DX a cui sono stati scritti (`tx_edits_for`).
    tx_edits: [Option<String>; 6],
    tx_edits_for: String,
    /// Lo stato letto da `process_Auto` (`m_status`).
    status: Status,
    /// Frequenza di ricezione (`RxFreqSpinBox`).
    rx_hz: i32,
    last_calling_freq: i32,

    // letture della decodifica in corso
    reply_me: bool,
    reply_other: bool,
    reply_cq73: bool,
    process_auto_done: bool,
    call_first_73: bool,
    decode_started_for: Option<Slot>,
    /// Cooldown dopo una rinuncia: per tanti periodi non si cercano altri CQ (`m_counter`).
    counter: u32,
    used_freq: i32,

    // trasmissione
    last_tx: Option<(Slot, Tx)>,
    /// `m_restart`: il messaggio e' cambiato mentre si trasmetteva.
    restart: bool,
    /// Si sta trasmettendo il periodo che segue quello che si sta decodificando.
    rx_transmitting: bool,
    /// Il messaggio con cui e' cominciata l'ultima trasmissione (`m_transmittedQSOProgress`).
    transmitted_ntx: u8,
    cur_slot: Slot,
    current_message: String,
    last_message_sent: String,
    msg_sent0: String,
    rpt_sent: String,
    rpt_rcvd: String,
    last_logged: Option<(String, f64)>,
    qso_log: QsoLogInfo,

    // watchdog
    idle_minutes: u32,
    watchdog_expired: bool,
    last_minute: Option<i64>,
    sec_tx_stopped: f64,
    pending_tx_end: Option<f64>,

    worked: HashSet<String>,
    /// Giorno (`AAAAMMGG`, UTC) dell'ultimo QSO di questa sessione per banda e nominativo base (`banda|NOMINATIVO`, vedi `day_key`): si unisce a
    /// `CallerInfo::last_qso` del log. Sempre per banda, anche fuori dal contest (come `last_qso` del log).
    worked_days: HashMap<String, u32>,
    /// La banda in uso (`20m`...; vuota = non nota), per `worked_days`.
    band: String,
    /// In contest la banda su cui si opera: «gia' lavorato» vale solo su quella banda (su un'altra il QSO conta). Vuoto fuori dal contest.
    worked_scope: String,
    announced: HashSet<String>,
    /// Cosa il registro dice delle stazioni sentite (per il punteggio di «Best caller first»).
    info_cache: HashMap<String, CallerInfo>,
    /// AutoSeq spento da un messaggio libero che non e' un 73 (`m_wasAutoSeq`): si riaccende alla generazione dei messaggi successiva.
    auto_seq_suspended: bool,
    events: Vec<Event>,
    reported: Option<(Phase, Option<String>, u8)>,
    /// La sequenza di contest scelta (`None` = QSO normali, comportamento di sempre).
    contest: Option<ContestSeq>,
    /// Le scelte dell'operatore che il contest cambia («Salta Tx1», RRR, Hound): tornano com'erano quando il contest si spegne.
    contest_saved: Option<(bool, bool, bool)>,
    /// Gli scambi di contest ricevuti, per nominativo di base (l'ultimo vale).
    contest_rcvd: HashMap<String, String>,
    /// Q65 Pileup: chi ci ha appena mandato il solo locatore (senza «R»). WSJT-X risponde con «R + locatore» (Tx3) anche se il nostro
    /// locatore e' gia' partito (`DecodedMessageReaction.cpp:606`), dove la sequenza di JTDX andrebbe gia' alla chiusura.
    pileup_plain_grid: Option<String>,
}

impl Sequencer {
    pub fn new(mode: Mode, my: Station, opts: Options) -> Result<Self, SeqError> {
        if !is_valid_call(&my.call) {
            return Err(SeqError::InvalidCall(my.call));
        }
        if !is_valid_locator(&my.grid) {
            return Err(SeqError::InvalidGrid(my.grid));
        }
        let tx_even = opts.tx_even;
        let mut hist = QsoHistory::new();
        hist.set_own(&opts.my_continent, &opts.my_prefix, &my.grid, opts.strict_directional_cq);
        let tx_hz = opts.tx_freq_hz as i32;
        Ok(Sequencer {
            rrr_repeats: 0,
            rr73_waits: 0,
            combined_rr73: None,
            rr73_wait_slot: None,
            hold_slot: false,
            rr73_repeat_from: None,
            mode,
            my_base: base_call(&my.call),
            my,
            opts,
            hist,
            ds: DisplayState::default(),
            ds_max_r_time: 0,
            caller_info: None,
            enabled: false,
            his_call: String::new(),
            his_grid: String::new(),
            rpt: 0,
            rpt_text: rpt_text(0),
            ntx: 6,
            tx_even,
            tx_generated: tx_even,
            tx_edits: Default::default(),
            tx_edits_for: String::new(),
            status: Status::None,
            rx_hz: tx_hz,
            last_calling_freq: tx_hz,
            reply_me: false,
            reply_other: false,
            reply_cq73: false,
            process_auto_done: false,
            call_first_73: false,
            decode_started_for: None,
            counter: 0,
            used_freq: 0,
            last_tx: None,
            restart: false,
            rx_transmitting: false,
            transmitted_ntx: 6,
            cur_slot: Slot(0),
            current_message: String::new(),
            last_message_sent: String::new(),
            msg_sent0: String::new(),
            rpt_sent: String::new(),
            rpt_rcvd: String::new(),
            last_logged: None,
            qso_log: QsoLogInfo::default(),
            idle_minutes: 0,
            watchdog_expired: false,
            last_minute: None,
            sec_tx_stopped: 0.0,
            pending_tx_end: None,
            worked: HashSet::new(),
            worked_days: HashMap::new(),
            band: String::new(),
            worked_scope: String::new(),
            announced: HashSet::new(),
            info_cache: HashMap::new(),
            auto_seq_suspended: false,
            events: Vec::new(),
            reported: None,
            contest: None,
            contest_saved: None,
            contest_rcvd: HashMap::new(),
            pileup_plain_grid: None,
        })
    }

    // ---- lettura dello stato ------------------------------------------------------------

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn station(&self) -> &Station {
        &self.my
    }

    pub fn options(&self) -> &Options {
        &self.opts
    }

    /// Chi sa dire continente e priorita' di una stazione (registro, `cty.dat`, desiderati). Senza, ogni stazione ha continente ignoto e priorita' 0.
    pub fn set_caller_info(&mut self, info: Option<CallerInfoFn>) {
        self.caller_info = info;
    }

    /// Il continente di una stazione secondo chi lo sa (vuoto se ignoto): serve anche ai numeri della Fox.
    pub fn continent_of(&self, call: &str) -> String {
        self.caller_info.as_ref().map(|f| f(call).continent).unwrap_or_default()
    }

    pub fn set_options(&mut self, opts: Options) {
        let auto_seq_changed = opts.auto_seq != self.opts.auto_seq;
        let strict_changed = opts.strict_directional_cq != self.opts.strict_directional_cq || opts.my_continent != self.opts.my_continent || opts.my_prefix != self.opts.my_prefix;
        let mut opts = opts;
        if let Some(c) = &self.contest {
            // durante il contest le scelte dell'operatore si ricordano per dopo; valgono quelle del contest
            self.contest_saved = Some((opts.skip_tx1, opts.use_rrr, opts.hound));
            Self::force_contest_options(c, &mut opts);
        }
        let skip_changed = opts.skip_tx1 != self.opts.skip_tx1;
        let skip = opts.skip_tx1;
        self.opts = opts;
        if strict_changed {
            self.hist.set_own(&self.opts.my_continent, &self.opts.my_prefix, &self.my.grid, self.opts.strict_directional_cq);
        }
        if auto_seq_changed {
            // l'utente che preme AutoSeq annulla l'eventuale spegnimento da messaggio libero (`on_AutoSeqButton_clicked`)
            self.auto_seq_suspended = false;
        }
        // come `on_skipTx1_clicked` di JTDX: se il messaggio scelto e' ancora quello di partenza, accendere «Salta Tx1» porta da Tx1 a Tx2
        // e spegnerlo da Tx2 a Tx1. Se il DX ci ha gia' scritto, Tx2 e' un avanzamento vero del QSO e non si tocca.
        if skip_changed && !self.his_call.is_empty() && !self.dx_has_written() {
            let to = match (skip, self.ntx) {
                (true, 1) => Some(2),
                (false, 2) => Some(1),
                _ => None,
            };
            if let Some(n) = to {
                self.ntx = n;
                if self.transmitting_now() {
                    self.restart = true;
                }
            }
        }
        self.note_state();
    }

    /// Le opzioni che il contest impone: si parte da Tx2 (tranne EU VHF), chiusura del regolamento, niente Hound.
    fn force_contest_options(c: &ContestSeq, opts: &mut Options) {
        if c.activity.is_special() {
            opts.skip_tx1 = c.activity.starts_with_tx2();
            opts.use_rrr = c.rrr;
        }
        opts.hound = false;
    }

    /// Accende (`Some`) o spegne (`None`) la sequenza di contest. Fuori dal contest nulla cambia rispetto ai QSO normali. Il seriale e'
    /// quello dato: lo decide il log del contest (QSO a log + 1), che lo rimanda dopo ogni QSO registrato o scartato.
    pub fn set_contest(&mut self, contest: Option<ContestSeq>) {
        match (contest, self.contest.take()) {
            (Some(c), _) => {
                if self.contest_saved.is_none() {
                    self.contest_saved = Some((self.opts.skip_tx1, self.opts.use_rrr, self.opts.hound));
                }
                let mut opts = self.opts.clone();
                Self::force_contest_options(&c, &mut opts);
                self.opts = opts;
                self.contest = Some(c);
            }
            (None, _) => {
                if let Some((skip, rrr, hound)) = self.contest_saved.take() {
                    self.opts.skip_tx1 = skip;
                    self.opts.use_rrr = rrr;
                    self.opts.hound = hound;
                }
                self.contest_rcvd.clear();
                self.pileup_plain_grid = None;
            }
        }
        self.note_state();
    }

    /// La sequenza di contest in uso.
    pub fn contest(&self) -> Option<&ContestSeq> {
        self.contest.as_ref()
    }

    /// Lo scambio di contest ricevuto da una stazione (vuoto se non e' arrivato).
    pub fn contest_exchange_of(&self, call: &str) -> String {
        self.contest_rcvd.get(&base_call(call)).cloned().unwrap_or_default()
    }

    /// Un messaggio decodificato nella forma che la sequenza capisce: in contest lo scambio diretto a noi diventa un rapporto (e si ricorda).
    fn contest_view(&mut self, d: &Decoded) -> Decoded {
        let Some(c) = &self.contest else { return d.clone() };
        let pileup = c.activity == Activity::Q65Pileup;
        match translate(c.activity, &d.text, &self.my.call, d.snr) {
            Some(t) => {
                if pileup {
                    self.pileup_plain_grid = (!t.roger).then(|| base_call(&t.from));
                }
                self.contest_rcvd.insert(base_call(&t.from), t.exchange);
                Decoded { text: t.text, snr: d.snr, freq_hz: d.freq_hz }
            }
            None => d.clone(),
        }
    }

    /// Il testo che va in onda per Tx`n`: in contest Tx2, Tx3, Tx4 e il CQ prendono la forma del contest (se non li ha scritti l'operatore).
    fn wire_text(&self, n: u8, std_text: String) -> String {
        let Some(c) = &self.contest else { return std_text };
        if self.edit_for(n).is_some() {
            return std_text;
        }
        if n == 6 {
            return contest_cq(c, &self.my.call, &self.my.grid).unwrap_or(std_text);
        }
        if self.his_call.is_empty() || !(2..=4).contains(&n) {
            return std_text;
        }
        let std = self.std_msgs();
        contest_msgs(c, &std, &self.my.call, &self.my.grid, &self.his_call, self.rpt_value())
            .and_then(|m| m.get(n).map(str::to_string))
            .unwrap_or(std_text)
    }

    /// Quante volte di fila e' stato trasmesso il messaggio corrente al DX (il `count` di `QsoHistory`).
    pub fn dx_tx_count(&self) -> u32 {
        self.hist.entry(&self.his_call).map_or(0, |t| t.count.max(0) as u32)
    }

    /// Il DX ha mandato almeno un messaggio che avanza il QSO (rapporto, locatore diretto a noi...).
    pub fn dx_has_written(&self) -> bool {
        self.hist
            .entry(&self.his_call)
            .is_some_and(|t| matches!(t.srx_c, Status::Rcall | Status::Rreport | Status::Rrreport | Status::Rrr | Status::Rrr73 | Status::R73))
    }

    /// Cambio di banda: ferma la trasmissione (Abilita Tx spento), libera la stazione DX e svuota la memoria della sequenza
    /// (`clearDX` e `QsoHistory::init` di JTDX). Le impostazioni e la lista dei lavorati restano.
    pub fn band_changed(&mut self) {
        self.reset_all(true);
    }

    /// Cambia il modo (FT8 <-> FT4): i periodi hanno un'altra durata, quindi il QSO in corso e la trasmissione si fermano e si riparte da capo
    /// (`switch_mode`: `QsoHistory::init`). Le impostazioni e la lista dei lavorati restano.
    pub fn set_mode(&mut self, mode: Mode) {
        if mode == self.mode {
            return;
        }
        self.mode = mode;
        self.cur_slot = Slot(0);
        self.reset_all(true);
    }

    fn reset_all(&mut self, stop: bool) {
        if !self.his_call.is_empty() {
            let old = std::mem::take(&mut self.his_call);
            self.events.push(Event::Abandoned { call: old, reason: AbandonReason::Cleared });
        }
        self.his_grid.clear();
        if stop && self.enabled {
            self.stop(StopReason::Halt);
        }
        self.hist.init();
        self.ds = DisplayState::default();
        self.announced.clear();
        self.last_tx = None;
        self.restart = false;
        self.current_message.clear();
        self.last_message_sent.clear();
        self.status = Status::None;
        self.counter = 0;
        self.process_auto_done = false;
        self.hold_slot = false;
        self.decode_started_for = None;
        self.ntx = 6;
        self.tx_generated = self.tx_even;
        self.rx_hz = self.tx_hz();
        self.note_state();
    }

    /// «Gen.Msgs»: rigenera i messaggi Tx1-Tx5 per il DX in collegamento e rimette il messaggio di partenza (Tx1, o Tx2 con «Salta Tx1»),
    /// come `genStdMsgs` di JTDX. Senza DX non c'e' nulla da rigenerare. I testi si compongono sempre dal DX e dal rapporto correnti.
    pub fn regen_messages(&mut self) {
        self.tx_edits = Default::default();
        // `m_txGenerated = m_txFirst` sta in cima a `genStdMsgs`, prima del controllo sul DX (verificato in `jtdx.exe` a 0x474800)
        self.tx_generated = self.tx_even;
        self.restore_auto_seq();
        if !self.his_call.is_empty() {
            self.ntx = self.start_ntx();
        }
        self.note_state();
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Il periodo di trasmissione e' pari.
    pub fn tx_even(&self) -> bool {
        self.tx_even
    }

    /// Cambio a mano del periodo (`TxMinuteButton`). Come in JTDX (`on_TxMinuteButton_clicked`): con Abilita Tx e AutoSeq accesi, se il
    /// periodo e' diverso da quello per cui sono stati generati i messaggi il DX viene liberato.
    pub fn set_tx_even(&mut self, even: bool) {
        self.tx_even = even;
        if self.tx_generated != even && self.enabled && self.auto_seq_effective() {
            self.clear_dx();
        }
        // il periodo e' cambiato: l'eventuale trasmissione gia' pianificata in questo periodo non vale piu'
        self.last_tx = None;
        self.restart = false;
    }

    /// AutoSeq e' acceso e non e' stato spento da un messaggio libero.
    pub fn auto_seq_effective(&self) -> bool {
        self.opts.auto_seq && !self.auto_seq_suspended
    }

    /// Il DX in collegamento.
    pub fn dx(&self) -> Option<&str> {
        (!self.his_call.is_empty()).then_some(self.his_call.as_str())
    }

    pub fn dx_grid(&self) -> Option<&str> {
        (!self.his_grid.is_empty()).then_some(self.his_grid.as_str())
    }

    /// La frequenza di ricezione che la sequenza ha scelto (segue il DX, come `process_Auto`).
    pub fn rx_freq(&self) -> u32 {
        self.rx_hz.max(0) as u32
    }

    /// Un cambio di frequenza di ricezione fatto dall'utente (cursore Rx).
    pub fn set_rx_freq(&mut self, hz: u32) {
        self.rx_hz = hz as i32;
    }

    /// Il DX ha chiuso (RRR, RR73 o 73) e il nostro 73 (Tx5) non e' ancora finito: non e' partito o e' in onda nel periodo `slot`.
    /// Finche' e' vero una risposta automatica a un'altra stazione aspetta, altrimenti prendeva il posto del 73 (Pere EA3CUU, #200).
    pub fn closing_73_pending(&self, slot: Slot) -> bool {
        if self.his_call.is_empty() || self.ntx != 5 {
            return false;
        }
        let (status, ..) = self.hist.log_data(&self.his_call);
        // appena il 73 parte (anche in ritrasmissione, dopo l'avvio anticipato) la tabella passa a S73 o a Fin: il 73 e' in onda ma non
        // ancora finito, e la risposta automatica deve aspettare lo stesso (prima qui valeva solo Rrr/Rrr73/R73 e il 73 veniva sostituito)
        if !matches!(status, Status::Rrr | Status::Rrr73 | Status::R73 | Status::S73 | Status::Fin) {
            return false;
        }
        // il 73 e' gia' andato in un periodo concluso: il QSO e' finito davvero
        !self.last_tx.as_ref().is_some_and(|(s, tx)| tx.n == 5 && s.0 < slot.0)
    }

    /// Un QSO e' in corso con il DX, che ci ha gia' risposto: rapporto o R+rapporto da mandare (Tx2/Tx3), RR73 (Tx4) non ancora finito o il
    /// 73 di chiusura ancora da mandare. Una risposta automatica a un'altra stazione aspetta la fine del QSO invece di sostituirlo (#200):
    /// in WSJT-X nessuna risposta arriva da sola a interrompere un QSO avviato.
    pub fn qso_in_progress(&self, slot: Slot) -> bool {
        if self.closing_73_pending(slot) {
            return true;
        }
        if self.his_call.is_empty() || !self.enabled || self.is_calling() {
            return false;
        }
        match self.ntx {
            2 | 3 => true,
            // il nostro RR73 gia' andato in un periodo concluso: il QSO e' a log, si puo' passare oltre (la coda si apre da li')
            4 => !self.last_tx.as_ref().is_some_and(|(s, tx)| tx.n == 4 && s.0 < slot.0),
            _ => false,
        }
    }

    /// Il 73 (Tx5) e' partito nel periodo `slot` (e' in onda adesso, se `slot` e' quello in corso).
    pub fn sent_73_in(&self, slot: Slot) -> bool {
        self.last_tx.as_ref().is_some_and(|(s, tx)| tx.n == 5 && *s == slot)
    }

    /// Il numero del messaggio da cui parte la prossima trasmissione (6 = CQ, 0 = nessuno).
    pub fn ntx(&self) -> u8 {
        self.shown_ntx()
    }

    /// Si sta ancora chiamando il DX (primo messaggio della sequenza: Tx1, o Tx2 con «Salta Tx1»): il DX non ha ancora risposto.
    pub fn is_calling(&self) -> bool {
        self.ntx() <= self.start_ntx()
    }

    pub fn phase(&self) -> Phase {
        if !self.his_call.is_empty() {
            Phase::from_ntx(self.ntx)
        } else if self.enabled && self.ntx == 6 {
            Phase::Cq
        } else {
            Phase::Idle
        }
    }

    /// I chiamanti che aspettano: stazioni che ci hanno scritto nei 5 minuti dopo il nostro ultimo CQ (o nell'ultimo periodo) e che non sono il DX.
    pub fn queued(&self) -> Vec<String> {
        self.hist_callers().into_iter().map(|(call, _)| call).collect()
    }

    fn hist_callers(&self) -> Vec<(String, Sec)> {
        let mut out: Vec<(String, Sec)> = Vec::new();
        for call in &self.announced {
            if same_station(call, &self.his_call) {
                continue;
            }
            if let Some(t) = self.hist.entry(call)
                && matches!(t.status, Status::Rcall | Status::Rreport | Status::Rrreport)
            {
                out.push((t.call.clone(), t.b_time));
            }
        }
        out.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        out
    }

    /// I sei testi Tx1..Tx6 correnti (vuoti quelli che non si possono comporre senza DX).
    pub fn tx_texts(&self) -> [String; 6] {
        let mut out: [String; 6] = Default::default();
        if !self.his_call.is_empty() {
            let m = self.std_msgs();
            for (i, slot) in out.iter_mut().take(5).enumerate() {
                if let Some(t) = m.get(i as u8 + 1) {
                    *slot = t.to_string();
                }
            }
        }
        out[5] = self.cq_text();
        for n in 1..=6u8 {
            if let Some(t) = self.edit_for(n) {
                out[usize::from(n) - 1] = t;
            }
        }
        if self.contest.is_some() {
            for n in 1..=6u8 {
                let i = usize::from(n) - 1;
                out[i] = self.wire_text(n, std::mem::take(&mut out[i]));
            }
        }
        out
    }

    /// Il testo scritto a mano per Tx`n`, se c'e' e vale ancora (per i primi cinque, solo per lo stesso DX).
    fn edit_for(&self, n: u8) -> Option<String> {
        let edit = self.tx_edits.get(usize::from(n).checked_sub(1)?)?.as_ref()?;
        if n != 6 && !same_station(&self.tx_edits_for, &self.his_call) {
            return None;
        }
        Some(edit.clone())
    }

    /// Scrive a mano il testo di Tx`n` (1-6), come i campi dei messaggi di JTDX: maiuscolo, spazi singoli, al piu' 37 caratteri (`character*37 msg`).
    /// Un testo vuoto toglie la modifica e torna il messaggio standard. Tx1-Tx5 hanno bisogno di un DX.
    pub fn set_tx_text(&mut self, n: u8, text: &str) -> Result<(), SeqError> {
        if !(1..=6).contains(&n) {
            return Err(SeqError::InvalidTxNumber(n));
        }
        if n != 6 && self.his_call.is_empty() {
            return Err(SeqError::NoDx);
        }
        let clean: String = text.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
        let clean: String = clean.chars().take(37).collect();
        let slot = usize::from(n) - 1;
        if clean.is_empty() {
            self.tx_edits[slot] = None;
        } else {
            if n != 6 && !same_station(&self.tx_edits_for, &self.his_call) {
                // altro DX: le modifiche dei messaggi 1-5 fatte per il precedente non valgono piu'
                for e in self.tx_edits.iter_mut().take(5) {
                    *e = None;
                }
            }
            if n != 6 {
                self.tx_edits_for = self.his_call.clone();
            }
            self.tx_edits[slot] = Some(clean);
        }
        self.note_state();
        Ok(())
    }

    fn worked_key(&self, call: &str) -> String {
        if self.worked_scope.is_empty() { base_call(call) } else { format!("{}|{}", self.worked_scope, base_call(call)) }
    }

    pub fn is_worked(&self, call: &str) -> bool {
        self.worked.contains(&self.worked_key(call))
    }

    /// Segna come gia' lavorata una stazione (per esempio dal log all'avvio).
    pub fn mark_worked(&mut self, call: &str) {
        let k = self.worked_key(call);
        self.worked.insert(k);
    }

    /// Come `mark_worked`, con il giorno del QSO (`AAAAMMGG`, UTC) sulla banda in uso: serve a `ignore_worked_recent` e `answer_worked_before_year`.
    pub fn mark_worked_on(&mut self, call: &str, day: u32) {
        let k = self.worked_key(call);
        self.worked.insert(k);
        let d = self.worked_days.entry(self.day_key(call)).or_insert(day);
        *d = (*d).max(day);
    }

    fn day_key(&self, call: &str) -> String {
        format!("{}|{}", self.band, base_call(call))
    }

    /// La banda in uso (`20m`...): l'ultimo QSO della sessione si conta per banda, come quello del log.
    pub fn set_band(&mut self, band: &str) {
        self.band = band.trim().to_ascii_lowercase();
    }

    /// L'ultimo QSO noto con `call` sulla banda in uso: il piu' recente tra il log (`CallerInfo::last_qso`) e i QSO di questa sessione.
    fn last_qso_day(&self, call: &str, info: &CallerInfo) -> Option<u32> {
        info.last_qso.max(self.worked_days.get(&self.day_key(call)).copied())
    }

    /// Con «Non rispondere a chi e' stato lavorato oggi o ieri» acceso (`ignore_worked_recent`): `call` ha l'ultimo QSO sulla banda in uso oggi o ieri
    /// (UTC, rispetto all'istante `now_s`)? Falso con l'opzione spenta. Lo usano anche le scelte automatiche del motore che rispondono senza passare
    /// dai candidati (Wait and Pounce, «Rispondi a tutti»).
    pub fn ignores_recent(&self, call: &str, now_s: f64) -> bool {
        if !self.opts.ignore_worked_recent {
            return false;
        }
        let info = self.info_of(call);
        self.last_qso_day(call, &info).is_some_and(|d| d >= utc_day(now_s - 86_400.0))
    }

    /// In contest «gia' lavorato» vale per banda (le regole dei contest multibanda contano lo stesso nominativo su ogni banda): `scope` e'
    /// la banda in uso; vuoto = per nominativo e basta (fuori dal contest).
    pub fn set_worked_scope(&mut self, scope: &str) {
        self.worked_scope = scope.trim().to_ascii_lowercase();
    }

    /// Gli eventi accumulati dall'ultima chiamata.
    pub fn drain_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Il registro delle stazioni (per le prove e per chi vuole mostrare lo stato).
    pub fn history(&self) -> &QsoHistory {
        &self.hist
    }

    // ---- comandi -------------------------------------------------------------------------

    /// Un intervento dell'operatore (clic, tasto, comando): azzera il watchdog come `eventFilter` e `txwatchdog(false)` di JTDX.
    pub fn user_activity(&mut self) {
        self.txwatchdog(false);
    }

    /// Doppio clic su una riga decodificata, o risposta automatica a un CQ: imposta il DX, compone
    /// i sei messaggi, sceglie il periodo opposto al suo e abilita la trasmissione.
    ///
    /// Il messaggio da cui si parte e' quello di `processMessage` di JTDX: da un CQ (o da un
    /// messaggio altrui) Tx1, o Tx2 con «Salta Tx1»; da un messaggio diretto a noi, in base a cio' che
    /// contiene (locatore Tx2, rapporto Tx3, R+rapporto Tx4, RRR/RR73/73 Tx5).
    pub fn reply_to(&mut self, slot: Slot, decode: &Decoded) -> Result<(), SeqError> {
        self.reply_to_with(slot, decode, true)
    }

    /// Come `reply_to`, ma con `enable` falso non accende «Abilita Tx»: e' il doppio clic con «AutoTX» spento (`doubleClickOnCall` di JTDX accende
    /// Enable Tx solo se `m_autoTx`). Il DX e il messaggio di partenza si scelgono comunque; la trasmissione parte quando Enable Tx si accende.
    pub fn reply_to_with(&mut self, slot: Slot, decode: &Decoded, enable: bool) -> Result<(), SeqError> {
        let translated = self.contest_view(decode);
        let decode = &translated;
        self.cur_slot = self.cur_slot.max(slot);
        // «DE <nominativo> 73» di un'altra stazione (la firma di chiusura dei modi JT con nominativo composto): il doppio clic la chiama come
        // da un CQ, Tx1 o Tx2 con «Salta Tx1» (WSJT-X 3.3.0-beta13, «start a call when selecting DE signoff messages»). Quella del DX in corso
        // resta com'era.
        // Riga DXpedition `A RR73; B <DX> rpt` (i3=0 n3=1): il mittente e' il DX tra `< >` (`DecodedText::deCallAndGrid` di WSJT-X legge
        // dopo «; »). Si usa la parte che ci riguarda: il rapporto se B siamo noi, la chiusura se A siamo noi, altrimenti la seconda, diretta
        // ad altri, che fa partire dal Tx1 (issue #193: senza, la riga non era leggibile e restava il DX di prima).
        let fox_part = split_fox(&decode.text).map(|(first, second)| {
            let to_me = |m: &str| m.split_whitespace().next().is_some_and(|to| same_station(to, &self.my.call));
            match second {
                Some(s) if to_me(&s) || !to_me(&first) => s,
                _ => first,
            }
        });
        let text = fox_part.as_deref().unwrap_or(&decode.text);
        let parsed = match de_signoff_call(text) {
            Some(call) if !same_station(&call, &self.his_call) => Message::Cq { modifier: None, call, grid: None },
            _ => parse(text),
        };
        let (call, grid, directed) = match parsed {
            Message::Cq { call, grid, .. } => (call, grid, None),
            Message::Directed { to, from, body } => {
                let to_me = same_station(&to, &self.my.call);
                let grid = match &body { Body::Grid(g) | Body::RGrid(g) => Some(g.clone()), _ => None };
                (from, grid, to_me.then_some(body))
            }
            Message::Other => return Err(SeqError::NotReplyable(decode.text.clone())),
        };
        if same_station(&call, &self.my.call) {
            return Err(SeqError::OwnCall);
        }
        self.txwatchdog(false);
        let ntx = match &directed {
            // «R + locatore» non porta il suo rapporto: si ripete il nostro rapporto e si aspetta il suo (senza, il QSO non e' valido)
            Some(Body::Grid(_)) | Some(Body::RGrid(_)) | Some(Body::Other) => 2,
            Some(Body::Report(_)) => 3,
            Some(Body::RReport(_)) => 4,
            Some(Body::Rrr) | Some(Body::Rr73) | Some(Body::Bye) => 5,
            None => self.start_ntx(),
        };
        // la riga cliccata entra nella memoria se non c'era ancora (di norma e' gia' stata letta a fine decodifica)
        let slot_sec = day_secs(slot.start_s(self.mode));
        let known = self.hist.entry(&call).is_some_and(|t| t.time >= slot_sec);
        if !known {
            self.record_rx(slot, decode, true);
        }
        // un altro DX sostituisce il precedente
        let call_changed = base_call(&call) != base_call(&self.his_call) || call != self.his_call;
        if call_changed && !self.his_call.is_empty() {
            let old = std::mem::take(&mut self.his_call);
            self.events.push(Event::Abandoned { call: old, reason: AbandonReason::Replaced });
        }
        self.tx_even = !slot.is_even();
        self.rx_hz = decode.freq_hz as i32;
        // un messaggio diretto a me dice gia' a che punto e' il QSO (R-07: ha il mio rapporto): lo stato riparte da li', non da zero,
        // altrimenti al periodo dopo la sequenza tornava al rapporto invece di mandare RR73. Vale anche quando il DX era gia' quello
        // (ripresa dopo «Canc DX» o da Wait and Reply): prima la memoria restava al suo messaggio vecchio e dopo l'RRR si tornava al
        // rapporto (BG2EFX, 2026-11-07). Come WSJT-X, che a ogni doppio clic riparte dal messaggio scelto (`processMessage`)
        let from_click = match &directed {
            Some(Body::Grid(_)) | Some(Body::RGrid(_)) => Status::Rcall,
            Some(Body::Report(_)) => Status::Rreport,
            Some(Body::RReport(_)) => Status::Rrreport,
            Some(Body::Rrr) => Status::Rrr,
            Some(Body::Rr73) => Status::Rrr73,
            Some(Body::Bye) => Status::R73,
            Some(Body::Other) | None => Status::None,
        };
        if call_changed {
            self.his_grid.clear();
            self.his_call = call.clone();
            self.rpt_rcvd.clear();
        }
        if call_changed || from_click != Status::None {
            self.hist.reset_count(&call, from_click);
        }
        if let Some(g) = grid {
            self.his_grid = g;
        }
        self.gen_std_msgs(decode.snr);
        self.ntx = ntx;
        if directed.is_none() && self.opts.skip_tx1 && !self.opts.hound && call_changed {
            // evita che i valori vecchi della memoria rompano la sequenza (`m_qsoHistory.remove(hiscall)`)
            self.hist.remove(&call);
        }
        let b_time = self.hist.entry(&call).map_or(slot_sec, |t| t.b_time);
        self.qso_log.on_sec = b_time;
        self.announced.remove(&call);
        self.last_tx = None;
        self.restart = false;
        if enable {
            self.enabled = true;
        }
        self.note_state();
        Ok(())
    }

    /// Comincia a chiamare CQ, con un modificatore se si vuole («DX», «NA», «POTA», «000»).
    ///
    /// E' il comando `TriggerCQ` con l'invio (`MainWindow`, connessione `trigger_CQ`): preme il Tx6 e poi, se non e' gia' acceso, «Abilita Tx».
    pub fn call_cq(&mut self, modifier: Option<&str>) -> Result<(), SeqError> {
        let modifier = normalize_cq_modifier(modifier.unwrap_or(""))?;
        // con un nominativo non standard il CQ non ha posto per il modificatore (`gen_cq` lo toglierebbe): meglio fermarsi che
        // trasmettere un CQ diverso da quello scritto. In contest il CQ ha la sua forma e resta com'era.
        if modifier.is_some() && self.contest.is_none() && !is_std_call(&self.my.call) {
            return Err(SeqError::ModifierNeedsStandardCall(self.my.call.clone()));
        }
        self.txwatchdog(false);
        // un modificatore scelto apposta vale piu' del CQ scritto a mano prima: altrimenti uscirebbe ancora il testo vecchio
        if modifier.is_some() {
            self.tx_edits[5] = None;
        }
        self.opts.cq_modifier = modifier;
        self.txb(6);
        self.enabled = true;
        self.note_state();
        Ok(())
    }

    /// «Ferma Tx»: ferma la trasmissione e le serie di CQ. Il DX resta impostato, come in JTDX:
    /// `set_enabled(true)` riprende da dove si era.
    pub fn halt(&mut self) {
        if self.enabled {
            self.stop(StopReason::Halt);
        } else {
            self.halt_housekeeping();
        }
        self.note_state();
    }

    /// «Abilita Tx». Con `false` equivale a `halt`.
    pub fn set_enabled(&mut self, on: bool) {
        if on {
            self.enabled = true;
            self.note_state();
        } else {
            self.halt();
        }
    }

    /// Il locatore proprio cambiato durante la sessione (un Location via UDP, da un GPS o da un programma di mappe): vale per i messaggi
    /// generati da qui in poi e per le distanze, come `Configuration::set_location` di WSJT-X.
    pub fn set_my_grid(&mut self, grid: &str) -> Result<(), SeqError> {
        if !is_valid_locator(grid) {
            return Err(SeqError::InvalidGrid(grid.to_string()));
        }
        self.my.grid = grid.to_string();
        self.hist.set_own(&self.opts.my_continent, &self.opts.my_prefix, &self.my.grid, self.opts.strict_directional_cq);
        self.note_state();
        Ok(())
    }

    /// Il DX scritto a mano nei campi «DX Call» e «DX Grid» (o da un Configure via UDP): `call` sostituisce il DX in collegamento (il
    /// precedente si considera abbandonato), `grid` ne imposta il locatore. Non abilita la trasmissione; i messaggi si rigenerano con
    /// [`Sequencer::regen_messages`] («Gen.Msgs»).
    pub fn set_dx(&mut self, call: Option<&str>, grid: Option<&str>) -> Result<(), SeqError> {
        let call = call.map(|c| c.trim().to_uppercase()).filter(|c| !c.is_empty());
        if let Some(c) = &call
            && !is_valid_call(c)
        {
            return Err(SeqError::InvalidCall(c.clone()));
        }
        let grid = grid.map(str::trim).filter(|g| !g.is_empty());
        if let Some(g) = grid
            && !is_valid_locator(g)
        {
            return Err(SeqError::InvalidGrid(g.to_string()));
        }
        if let Some(c) = call
            && c != self.his_call
        {
            let old = std::mem::replace(&mut self.his_call, c.clone());
            if !old.is_empty() {
                self.events.push(Event::Abandoned { call: old, reason: AbandonReason::Replaced });
            }
            self.his_grid.clear();
            self.rpt_rcvd.clear();
            self.hist.reset_count(&c, Status::None);
        }
        if let Some(g) = grid {
            self.his_grid = g.to_string();
        }
        self.note_state();
        Ok(())
    }

    /// «Canc DX»: libera la stazione; si torna al messaggio CQ.
    pub fn clear_dx(&mut self) {
        let old = self.his_call.clone();
        self.clear_dx_inner();
        if !old.is_empty() {
            self.events.push(Event::Abandoned { call: old, reason: AbandonReason::Cleared });
        }
        self.note_state();
    }

    /// Scelta a mano del messaggio da cui parte la prossima trasmissione (il pallino «Next»).
    pub fn select_tx(&mut self, n: u8) -> Result<(), SeqError> {
        if !(1..=6).contains(&n) {
            return Err(SeqError::InvalidTxNumber(n));
        }
        if n != 6 && self.his_call.is_empty() {
            return Err(SeqError::NoDx);
        }
        if n == 6 {
            self.restore_auto_seq();
            self.ntx = 6;
        } else {
            self.ntx = n;
        }
        self.note_state();
        Ok(())
    }

    /// Un messaggio libero e' partito (o sta per partire): con AutoSeq acceso e un testo che non e' un 73 (nessuna delle prime quattro parole
    /// e' `73`, `TNX`, `TKS` o `TU`) JTDX spegne AutoSeq e lo riaccende alla generazione dei messaggi successiva (`m_FTsetAutoSeqOff`,
    /// `m_wasAutoSeq`, `isAutoSeq73`).
    /// Il periodo `slot` porta l'RR73 di `call` dentro una riga doppia «A RR73; B <call> -nn»: chi lo riceve non risponde col 73, perche' `call` e' gia'
    /// passata al chiamante dopo (come un Hound, il QSO si registra e ci si ferma). Va detto prima di `on_decodes_at` di quel periodo.
    pub fn note_combined_rr73(&mut self, call: &str, slot: Slot) {
        self.combined_rr73 = Some((base_call(call), slot));
    }

    pub fn note_free_text(&mut self, text: &str) {
        if self.opts.auto_seq && !self.auto_seq_suspended && !is_autoseq_73(text) {
            self.auto_seq_suspended = true;
        }
        self.note_state();
    }

    /// Dopo la generazione dei messaggi (`genStdMsgs`, `on_txb6_clicked`) AutoSeq torna com'era.
    fn restore_auto_seq(&mut self) {
        self.auto_seq_suspended = false;
    }

    // ---- ricezione -----------------------------------------------------------------------

    /// I messaggi decodificati al termine del periodo `slot` (senza l'orologio: vale il periodo successivo come periodo in trasmissione).
    pub fn on_decodes(&mut self, slot: Slot, decodes: &[Decoded]) {
        self.on_decodes_at(slot, decodes, None);
    }

    /// Come `on_decodes`, con l'ora attuale (secondi UTC), che serve al watchdog.
    ///
    /// Equivale a `readFromStdout` di JTDX: ogni riga aggiorna la memoria della sequenza (anche con AutoSeq spento), il DX che risponde a un altro
    /// ferma la trasmissione, e a fine decodifica (o subito, a seconda del livello di AutoSeq) gira `process_Auto`. Se si sta gia' trasmettendo il
    /// periodo successivo (avvio anticipato) e il messaggio cambia, [`Sequencer::next_tx`] restituisce la ritrasmissione.
    pub fn on_decodes_at(&mut self, slot: Slot, decodes: &[Decoded], now: Option<f64>) {
        self.cur_slot = self.cur_slot.max(slot);
        if let Some(now) = now {
            self.advance_clock(now);
        }
        self.start_decode_if_needed(slot);
        self.rx_transmitting = self.last_tx.as_ref().is_some_and(|(s, _)| s.0 == slot.0 + 1);
        for d in decodes {
            let d = self.contest_view(d);
            self.read_line(slot, &d);
        }
        // `<DecodeFinished>`
        if self.auto_seq_effective() && !self.process_auto_done {
            self.process_auto_done = true;
            self.process_auto();
        }
        self.rx_transmitting = false;
        self.note_state();
    }

    /// Il periodo `slot` comincia a essere decodificato: si azzerano le letture (`decode()`: `m_reply_me`, `m_processAuto_done`...).
    fn start_decode_if_needed(&mut self, slot: Slot) {
        if self.decode_started_for == Some(slot) {
            return;
        }
        self.decode_started_for = Some(slot);
        self.reply_me = false;
        self.reply_other = false;
        self.reply_cq73 = false;
        self.process_auto_done = false;
        self.hold_slot = false;
        self.call_first_73 = false;
        self.used_freq = 0;
    }

    /// Una riga decodificata (`readFromStdout`, ramo della riga).
    fn read_line(&mut self, slot: Slot, d: &Decoded) {
        let msg = words(&d.text).join(" ");
        let freq = d.freq_hz as i32;
        let my_base = self.my_base.clone();
        let his_base = base_call(&self.his_call);
        let (to_call, _) = first_word_call(&d.text);
        let mycallinmsg = !my_base.is_empty() && base_call(&to_call) == my_base;
        let (de_call, _grid) = de_call_and_grid(&d.text);
        let de_is_his = !de_call.is_empty() && !self.his_call.is_empty() && base_call(&de_call) == his_base;
        if de_is_his {
            self.rx_hz = freq;
        }
        if !de_call.is_empty() && !self.reply_me && base_call(&de_call) == his_base {
            if mycallinmsg {
                self.reply_me = true;
                self.reply_other = false;
            } else if msg.contains("73") || msg.starts_with("CQ") {
                self.reply_other = false;
                self.reply_cq73 = true;
            } else if !self.reply_cq73 {
                self.reply_other = true;
            }
        }
        // il rapporto che il DX ci manda (`m_rptRcvd`)
        let (_, rep) = decoded_report(&d.text, &my_base, &his_base);
        if let Some((r, _)) = rep.filter(|(r, _)| !r.is_empty()) {
            self.rpt_rcvd = r;
        }
        // la memoria della sequenza (`displayDecodedText`)
        self.record_rx(slot, d, false);

        if mycallinmsg {
            if de_is_his {
                let has73 = msg.contains(" 73");
                let has_rr73 = msg.contains("RR73");
                if self.auto_seq_effective()
                    && !self.process_auto_done
                    && ((!has73 && !has_rr73)
                        || (has73 && self.status == Status::Rrreport && self.tx4_is_rrr())
                        || (has_rr73 && self.status == Status::Rreport)
                        || self.opts.call_mode == 0
                        || self.opts.single_qso
                        || self.opts.hound)
                {
                    self.process_auto_done = true;
                    self.process_auto();
                } else if (has73 || has_rr73) && self.opts.call_mode <= 1 {
                    self.call_first_73 = true;
                }
            } else if self.opts.call_mode == 1 && !self.process_auto_done && self.auto_seq_effective() && self.his_call.is_empty() {
                self.process_auto_done = true;
                self.process_auto();
            }
        } else if de_is_his && !msg.starts_with("CQ ") && !msg.starts_with("DE ") && !msg.starts_with("QRZ ") && !msg.contains(" 73") && !msg.contains(" RR73") && !msg.contains(" RRR") {
            // il DX parla con un altro: se e' vicino alla nostra frequenza (o sempre, con `SeqHaltTxReplyOther`) si ferma la trasmissione
            self.used_freq = freq;
            if self.enabled && !self.reply_me && !self.opts.hound && !self.opts.split_active && ((self.used_freq - self.tx_hz()).abs() < self.opts.guard_hz(self.mode) || self.opts.abandon_if_dx_answers_other) {
                self.halt_tx_reason(StopReason::ReplyOther);
            }
        }
    }

    /// `displayDecodedText`: lo stato della riga e, se c'e', la registrazione in `QsoHistory`. `forced` vale per il doppio clic.
    fn record_rx(&mut self, slot: Slot, d: &Decoded, forced: bool) {
        let c_time = day_secs(slot.start_s(self.mode));
        let his_base = base_call(&self.his_call);
        if c_time != 0 && c_time != self.ds_max_r_time {
            self.ds_max_r_time = c_time;
            self.hist.set_time(c_time);
            if !his_base.is_empty() {
                let (st, g) = self.hist.status(&his_base);
                self.ds.mystatus = Some(st);
                self.ds.mygrid = if g.is_empty() { self.his_grid.chars().take(4).collect() } else { g };
                self.ds.myhiscall = his_base.clone();
            }
        }
        let his_grid4: String = self.his_grid.chars().take(4).collect();
        let ctx = RxContext { my_base: &self.my_base, his_base: &his_base, his_grid4: &his_grid4, rx_freq: self.rx_hz, rr73_marker: self.opts.rr73_marker };
        let class = classify_rx(&d.text, &ctx, &mut self.ds, &self.hist, d.freq_hz as i32);
        if class.check_call.is_empty() {
            return;
        }
        let relevant = matches!(class.std_type, 1 | 2 | 4) || (class.std_type == 3 && !class.param.is_empty());
        if !relevant {
            return;
        }
        let not_dx = !forced && !same_station(&class.check_call, &self.his_call);
        let needs_day = not_dx && (self.opts.ignore_worked_recent || self.opts.answer_worked_before_year);
        // la scheda della stazione si chiede prima solo se serve la data dell'ultimo QSO (opzioni spente: tutto come prima)
        let early_info = needs_day.then(|| self.info_of(&class.check_call));
        let last_day = early_info.as_ref().and_then(|i| self.last_qso_day(&class.check_call, i));
        let (today, yesterday) = (utc_day(slot.start_s(self.mode)), utc_day(slot.start_s(self.mode) - 86_400.0));
        // «Non rispondere a chi e' stato lavorato oggi o ieri» (`actionIgnoreToday` di WSJT-X): vale per chi chiama e per i CQ (ricerca tra i CQ,
        // Auto Call), anche con «Risp B4»; la scavalca solo la scelta a mano. Il DX attuale non si tocca.
        if self.opts.ignore_worked_recent && not_dx && matches!(class.status, Some(Status::Rcall | Status::Rcq)) && last_day.is_some_and(|d| d >= yesterday) {
            if class.status == Some(Status::Rcall) {
                self.events.push(Event::CallerIgnored { call: class.check_call.clone() });
            }
            return;
        }
        // «Risp B4 solo se non lavorata quest'anno»: l'ultimo QSO e' di un anno precedente, la stazione si tratta come non lavorata
        let old_year = self.opts.answer_worked_before_year && last_day.is_some_and(|d| d / 10_000 < today / 10_000);
        // un chiamante gia' lavorato non entra tra i candidati se «Risp B4» e' spento (non il DX attuale)
        if class.status == Some(Status::Rcall)
            && not_dx
            && !self.opts.answer_worked_before
            && !old_year
            && self.is_worked(&class.check_call)
        {
            self.events.push(Event::CallerIgnored { call: class.check_call.clone() });
            return;
        }
        let info = match early_info {
            Some(i) => i,
            None => self.info_of(&class.check_call),
        };
        // gia' lavorata sulla banda (priorita' 0 con `worked_band`; 0 senza `worked_band` e' solo «niente di nuovo»): con l'ultimo QSO di un anno
        // precedente conta come «nuovo nominativo su banda» (5), cosi' i blocchi A e B la scelgono anche senza «Risp B4». Il valore alzato vale solo
        // per la scelta di JTDX: la scheda in `info_cache` (Best caller first) resta quella vera. Senza evidenziazioni si risponde gia' a tutti.
        let priority = if old_year && self.opts.highlights && info.priority == 0 && info.worked_band { 5 } else { info.priority };
        if self.info_cache.len() >= 5000 {
            // la scheda si ricostruisce da sola alla prossima decodifica: si evita solo che l'elenco cresca senza fine
            self.info_cache.clear();
        }
        self.info_cache.insert(base_call(&class.check_call), info.clone());
        let status = class.status.unwrap_or(Status::None);
        let continent: String = info.continent.chars().take(2).collect();
        self.hist.message(&class.check_call, status, i32::from(priority), &class.param, &class.tyyp, &continent, &info.prefix, c_time, &rpt_text(d.snr.clamp(-50, 49)), d.freq_hz as i32);
        if status == Status::Rcall && !same_station(&class.check_call, &self.his_call) && self.announced.insert(class.check_call.clone()) {
            self.events.push(Event::CallerQueued { call: class.check_call.clone() });
        }
    }

    fn info_of(&self, call: &str) -> CallerInfo {
        let mut info = self.caller_info.as_ref().map(|f| f(call)).unwrap_or_default();
        if info.continent.trim().is_empty() {
            // JTDX non sceglie mai una stazione senza continente: senza registro nessuna lo ha, quindi vale «??»
            info.continent = crate::history::UNKNOWN_CONTINENT.to_string();
        }
        info
    }

    // ---- process_Auto --------------------------------------------------------------------

    /// `MainWindow::process_Auto` (`REA 0x47d3e0`): legge lo stato della stazione in collegamento, applica i contatori di rinuncia, sceglie il
    /// prossimo chiamante o il CQ e il messaggio da trasmettere.
    fn process_auto(&mut self) {
        let hound = self.opts.hound;
        let mut counters = true;
        let mut counters2 = true;
        self.status = Status::None;
        let mut his_call = self.his_call.clone();
        let mut io = Autoseq { grid: self.his_grid.clone(), rep: self.rpt_text.clone(), rx: self.rx_hz, tx: self.tx_hz(), time: 0, count: 0, prio: 0 };
        if !his_call.is_empty() {
            io.count = if hound { -1 } else { 0 };
            self.status = self.hist.autoseq_call(&his_call, &mut io, hound);
            // ogni nuovo calcolo riparte senza attesa: se nel frattempo e' arrivato un suo messaggio si risponde subito
            self.hold_slot = false;
            if self.status != Status::Srr73 {
                self.rr73_waits = 0;
                self.rr73_wait_slot = None;
            }
            if self.rx_transmitting {
                io.count -= 1;
            }
            let count = io.count;
            let prio = io.prio;
            let limits = self.opts.limits;
            let guard = self.opts.guard_hz(self.mode);
            let st = self.status;
            if hound {
                // WSJT-X Fox lascia cadere il QSO se l'R+rapporto del Hound non e' decodificato dopo tre trasmissioni
                if matches!(st, Status::Srreport | Status::Rreport) && count > 3 {
                    self.halt_tx_reason(StopReason::Halt);
                    self.hist.reset_count(&his_call, Status::Rcq);
                    self.opts.tx_freq_hz = self.last_calling_freq.max(0) as u32;
                    self.status = Status::Rcq;
                }
            } else if (st == Status::Srr73 || st >= Status::S73)
                && !self.opts.single_qso
                && !self.opts.autolog
                && self.last_logged.as_ref().is_some_and(|(c, _)| *c == self.his_call)
                && !self.opts.follow_dx_freq
                && (io.tx == 1 || (io.rx - self.tx_hz()).abs() > guard)
            {
                // fine QSO senza registrazione automatica: si passa al prossimo senza fermarsi
                self.clear_dx_inner();
                his_call.clear();
                io.grid.clear();
                self.status = Status::None;
            } else if (st == Status::Rcq || st == Status::Scall || (st == Status::Sreport && self.opts.skip_tx1 && !hound))
                && let Some(limit) = limits.answer_cq
                && ((prio > 4 && prio < 17) || prio < 2 || self.opts.strict_directional_cq)
                && (limit as i32 <= count || self.reply_other)
            {
                let old = his_call.clone();
                self.clear_dx_inner();
                self.events.push(Event::Abandoned { call: old.clone(), reason: if self.reply_other { AbandonReason::DxAnsweredOther } else { AbandonReason::NoReply } });
                if self.reply_other {
                    counters2 = false;
                } else {
                    self.counter = limit;
                    self.hist.calllist(&old, io.rep.trim().parse().unwrap_or(0), io.time);
                }
                self.hist.reset_count(&old, Status::None);
                his_call.clear();
                io.grid.clear();
                self.status = Status::None;
                if self.opts.single_qso {
                    counters = false;
                }
            } else if (st == Status::Rcall || (st == Status::Sreport && !self.opts.skip_tx1))
                && let Some(limit) = limits.answer_in_call
                && (limit as i32 <= count || self.reply_other)
            {
                let old = his_call.clone();
                self.clear_dx_inner();
                self.events.push(Event::Abandoned { call: old.clone(), reason: if self.reply_other { AbandonReason::DxAnsweredOther } else { AbandonReason::NoReply } });
                self.hist.calllist(&old, io.rep.trim().parse().unwrap_or(0), io.time);
                self.hist.reset_count(&old, Status::None);
                his_call.clear();
                io.grid.clear();
                self.status = Status::None;
                counters2 = false;
                if self.opts.single_qso {
                    counters = false;
                }
            } else if matches!(st, Status::Rreport | Status::Srreport) && let Some(limit) = limits.sent_r_report && limit as i32 <= count {
                let old = his_call.clone();
                self.clear_dx_inner();
                self.events.push(Event::Abandoned { call: old.clone(), reason: AbandonReason::NoReply });
                self.hist.reset_count(&old, Status::None);
                his_call.clear();
                io.grid.clear();
                self.status = Status::None;
                counters2 = false;
                if self.opts.single_qso {
                    counters = false;
                }
            } else if matches!(st, Status::Rrr | Status::Rrr73 | Status::R73 | Status::Srr73 | Status::S73)
                // «Tx until 73»: la ripetizione del nostro RR73 la ferma il tempo massimo, non il contatore
                && !(st == Status::Srr73 && self.tx_until_73_limit_s().is_some())
                && let logged = self.last_logged.as_ref().is_some_and(|(c, _)| *c == self.his_call)
                // anche senza limite scelto, un QSO gia' a log non ripete la chiusura all'infinito: dopo 3 tentativi si pulisce tutto
                // il nostro RRR e' gia' partito: il QSO e' valido anche se il suo 73 non arriva mai
                && let rrr_sent = self.tx4_is_rrr() && self.ntx == 4
                // con «Registra solo dopo il 73» il nostro RR73 e' partito ma non e' a log: si smette dopo gli stessi tentativi, senza registrare
                && let rr73_waiting = self.opts.log_after_73 && !self.tx4_is_rrr() && self.ntx == 4
                && let Some(limit) = limits.closing.or((logged || rrr_sent || rr73_waiting).then_some(LOGGED_CLOSING_TRIES))
                && limit as i32 <= count
            {
                // molte stazioni non rispondono al RRR: dopo l'ultimo tentativo il QSO si registra lo stesso (o si chiede conferma)
                let logged = if rrr_sent && !logged {
                    self.log_qso(self.cur_slot, self.cur_slot.start_s(self.mode));
                    true
                } else {
                    logged
                };
                let old = his_call.clone();
                // un QSO chiuso da noi (RR73/73 inviato) che non riceve il 73 e' comunque concluso: non e' un tentativo fallito
                self.clear_dx_inner();
                if !logged {
                    self.events.push(Event::Abandoned { call: old.clone(), reason: AbandonReason::NoReply });
                }
                self.hist.reset_count(&old, Status::None);
                his_call.clear();
                io.grid.clear();
                self.status = Status::None;
                counters2 = false;
                if self.opts.single_qso {
                    counters = false;
                }
            }
        }

        if his_call.is_empty() && counters && !hound && self.opts.call_mode != 0 {
            // la ricerca tra i CQ degli altri vale solo se il prossimo periodo di trasmissione e' quello che segue il periodo decodificato
            let decoded_even = self.decode_started_for.is_some_and(|s| s.is_even());
            let next_is_ours = self.tx_even != decoded_even;
            let mut flags: u32 = 0;
            if self.opts.call_prio_cq && !self.opts.follow_dx_freq && counters2 && self.counter == 0 && next_is_ours {
                flags = algo::CQ_SEARCH;
            } else if self.counter > 0 {
                self.counter -= 1;
            }
            if !self.opts.highlights || self.opts.answer_worked_before {
                flags |= algo::ANSWER_WORKED;
            }
            if !self.opts.highlights || self.opts.call_worked_before {
                flags |= algo::CALL_WORKED;
            } else if self.opts.call_higher_new_call {
                flags |= algo::HIGHER_NEW_CALL;
            }
            if self.opts.report_priority {
                flags |= algo::REPORT_PRIORITY;
            }
            if self.opts.max_distance {
                flags |= algo::MAX_DISTANCE;
            }
            let mut pick_io = Autoseq { rx: self.rx_hz, tx: self.tx_hz(), ..Autoseq::default() };
            let picked = if self.opts.caller_selection == CallerSelection::BestCallerFirst {
                // «Best caller first» di Decodium: punteggio al posto delle priorita' di JTDX
                let cache = &self.info_cache;
                let now = self.ds_max_r_time;
                let scorer = |t: &Qso| {
                    let info = cache.get(&base_call(&t.call));
                    caller_score(&CallerFacts {
                        snr: t.s_rep.trim().parse().ok(),
                        waited_s: f64::from(now.saturating_sub(t.b_time)),
                        dxcc_new: info.is_some_and(|i| i.dxcc_new),
                        dxcc_new_band: info.is_some_and(|i| i.dxcc_new_band),
                        worked_band: info.is_some_and(|i| i.worked_band),
                        worked_elsewhere: info.is_some_and(|i| i.worked_elsewhere),
                        pinned: false,
                    })
                };
                self.hist.autoseq_pick_with(flags, &mut pick_io, Some(&scorer))
            } else {
                self.hist.autoseq_pick(flags, &mut pick_io)
            };
            if let Some(pick) = picked {
                self.status = pick.status;
                self.his_call = pick.call.clone();
                his_call = pick.call.clone();
                io = pick.out;
                if !io.rep.is_empty() && io.rep == self.rpt_text {
                    // forza la rigenerazione dei messaggi (`m_rpt = "-60"`)
                    self.rpt_text = "-60".to_string();
                }
                self.announced.remove(&his_call);
            } else if self.transmitted_ntx != 6 {
                self.txb(6);
            }
        }

        if io.rx > 0 && io.rx != self.rx_hz {
            self.rx_hz = io.rx;
        }
        if self.status > Status::None {
            if !io.grid.is_empty() && self.his_grid.chars().take(4).collect::<String>() != io.grid {
                self.his_grid = io.grid.clone();
            }
            if io.time < 86_400 && self.status < Status::R73 {
                self.qso_log.on_sec = io.time;
            }
            if !io.rep.is_empty() && io.rep != self.rpt_text {
                let n: i32 = io.rep.trim().parse().unwrap_or(0);
                if self.status == Status::Sreport {
                    self.status = if self.opts.skip_tx1 && !hound { Status::Rcq } else { Status::Rreport };
                }
                self.gen_std_msgs(n);
            }
            let skip = self.opts.skip_tx1 && !hound;
            match self.status {
                Status::Rfin | Status::Rcq => self.txb(if skip { 2 } else { 1 }),
                Status::Rcall => {
                    if self.enabled && self.auto_seq_effective() && self.opts.call_mode > 0 {
                        self.txwatchdog(false);
                    }
                    self.txb(2);
                }
                Status::Rreport => {
                    if self.enabled && self.auto_seq_effective() && self.opts.call_mode > 0 {
                        self.txwatchdog(false);
                    }
                    self.txb(3);
                }
                // Q65 Pileup: il DX ha mandato il solo locatore dopo il nostro: si manda «R + locatore» (Tx3) come WSJT-X
                Status::Rrreport if self.pileup_plain_grid.as_deref().is_some_and(|c| c == base_call(&self.his_call))
                    && !self.last_logged.as_ref().is_some_and(|(c, _)| *c == self.his_call) =>
                {
                    self.pileup_plain_grid = None;
                    self.status = Status::Rreport;
                    self.txb(3);
                }
                Status::Rrreport => {
                    // QSO gia' a log (rapporti scambiati) ma l'altro continua a mandare il suo R+rapporto perche' non riceve il nostro RRR:
                    // si risponde ancora, al massimo RRR_REPEATS volte, poi si smette (prima si continuava all'infinito)
                    let logged = self.last_logged.as_ref().is_some_and(|(c, _)| *c == self.his_call);
                    // dal 2026-11-07 l'RRR non mette a log (come WSJT-X): il limite vale anche dopo un RRR gia' partito, e se il suo 73
                    // non arriva il QSO si registra all'ultima risposta (scelta del proprietario dell'ultimo tentativo, 0.11.124)
                    let rrr_sent = self.tx4_is_rrr() && self.ntx == 4;
                    if logged || rrr_sent {
                        self.rrr_repeats += 1;
                    } else {
                        self.rrr_repeats = 0;
                    }
                    if (logged || rrr_sent) && self.rrr_repeats > RRR_REPEATS {
                        if !logged {
                            self.log_qso(self.cur_slot, self.cur_slot.start_s(self.mode));
                        }
                        self.auto_stop_tx(StopReason::QsoFinished, false);
                    } else {
                        self.txb(4);
                    }
                }
                Status::Rrr => self.txb(5),
                Status::Rrr73 => {
                    // l'RR73 arrivato nella riga doppia di una Fox vale come per un Hound: niente 73, il QSO e' chiuso (#254)
                    // (si confronta con il periodo che si sta decodificando e non con `cur_slot`: se la decodifica finisce dopo che la nostra
                    // trasmissione del periodo seguente e' gia' partita, `cur_slot` e' gia' avanti di uno e il 73 partiva lo stesso, #254)
                    let combined = self.combined_rr73.as_ref().is_some_and(|(c, sl)| *c == base_call(&self.his_call) && self.decode_started_for == Some(*sl));
                    if !hound && !combined {
                        self.txb(5);
                    } else {
                        // fine di un QSO con una spedizione: si registra e si ferma. Nel caso nuovo della riga doppia in modo normale il QSO puo' essere gia'
                        // a log (di solito si registra mentre parte il 73): non si registra due volte
                        let now = self.cur_slot.start_s(self.mode);
                        let logged = combined && !hound && self.last_logged.as_ref().is_some_and(|(c, t)| *c == self.his_call && (now - *t).abs() <= self.mode.period_s().floor() * 2.0);
                        if !logged {
                            self.log_qso(self.cur_slot, now);
                        }
                        if self.enabled || self.rx_transmitting {
                            self.halt_tx_reason(StopReason::QsoFinished);
                        }
                    }
                }
                Status::Srr73 if self.tx_until_73_limit_s().is_some() => self.repeat_rr73_until_73(),
                Status::Srr73 => {
                    // con «Registra solo dopo il 73» l'RR73 partito vale come chiusura anche se non e' ancora a log (si aspetta il suo 73)
                    let logged = self.last_logged.as_ref().is_some_and(|(c, _)| *c == self.his_call) || self.opts.log_after_73;
                    if !self.opts.single_qso && !self.opts.autolog && logged {
                        self.auto_stop_tx(StopReason::QsoFinished, false);
                    } else if logged {
                        // il nostro RR73 e' partito ed e' a log, da lui non e' arrivato niente di nuovo: come WSJT-X non lo si ripete da soli.
                        // Si salta il periodo e si ascolta: se ripete il suo R+rapporto si risponde (`Status::Rrreport`), se manda il 73 si
                        // chiude; dopo LOGGED_CLOSING_TRIES periodi senza niente ci si ferma (richiesta del proprietario 2026-11-07, R4PEX)
                        if self.rr73_wait_slot != Some(self.cur_slot) {
                            self.rr73_wait_slot = Some(self.cur_slot);
                            self.rr73_waits += 1;
                        }
                        if self.rr73_waits > LOGGED_CLOSING_TRIES {
                            self.rr73_waits = 0;
                            self.auto_stop_tx(StopReason::QsoFinished, false);
                        } else {
                            self.hold_slot = true;
                        }
                    }
                }
                // dopo il nostro RRR arriva il suo 73: il QSO e' finito, si registra qui e ci si ferma senza mandare un altro 73 (come
                // WSJT-X in FT8/FT4; JTDX risponde ancora 73 con il Tx5)
                Status::R73 if self.tx4_is_rrr() && self.ntx == 4 => {
                    // l'RRR non registra piu' (dal 2026-11-07): si registra qui, una volta sola
                    if self.last_logged.as_ref().is_none_or(|(c, _)| *c != self.his_call) {
                        self.log_qso(self.cur_slot, self.cur_slot.start_s(self.mode));
                    }
                    if self.opts.autolog {
                        if self.enabled || self.rx_transmitting {
                            self.halt_tx_reason(StopReason::QsoFinished);
                        }
                    } else {
                        // come dopo il Tx5: si torna al CQ
                        self.clear_dx_inner();
                    }
                }
                Status::R73 => {
                    // «Registra solo dopo il 73»: il 73 dell'altro e' arrivato, adesso il QSO si registra (una volta sola)
                    if self.opts.log_after_73 && self.last_logged.as_ref().is_none_or(|(c, _)| *c != self.his_call) {
                        self.log_qso(self.cur_slot, self.cur_slot.start_s(self.mode));
                    }
                    self.txb(5)
                }
                Status::S73 => self.auto_stop_tx(StopReason::QsoFinished, false),
                Status::Fin => {
                    // «Registra solo dopo il 73»: il suo 73 dopo il nostro RR73 chiude il QSO, ora si registra (una volta sola)
                    if self.opts.log_after_73 && self.last_logged.as_ref().is_none_or(|(c, _)| *c != self.his_call) {
                        self.log_qso(self.cur_slot, self.cur_slot.start_s(self.mode));
                    }
                    // tutti i rami di JTDX (1 QSO, registrazione automatica, non registrato, non titolare della frequenza) fermano la trasmissione
                    let reason = if self.opts.single_qso { StopReason::SingleQso } else { StopReason::QsoFinished };
                    self.auto_stop_tx(reason, false);
                }
                _ => {}
            }
        } else {
            if self.enabled && self.his_call.is_empty() {
                self.rx_hz = self.tx_hz();
            }
            if !counters && self.opts.single_qso {
                self.auto_stop_tx(StopReason::SingleQso, true);
            }
        }
    }

    /// `autoStopTx`: ferma la trasmissione e, con la registrazione automatica, libera il DX.
    fn auto_stop_tx(&mut self, reason: StopReason, counter_triggered: bool) {
        if self.enabled || self.rx_transmitting {
            self.halt_tx_reason(reason);
        }
        if self.opts.skip_tx1 && counter_triggered && self.ntx == 2 && !self.his_call.is_empty() {
            // evita che la memoria rompa il prossimo tentativo con questa stazione
            let call = self.his_call.clone();
            self.hist.remove(&call);
        }
        // `autoStopTx`: `(clear_DX || autolog) && !m_hisCall.isEmpty() && !m_houndMode`
        if (self.opts.autolog || self.opts.clear_dx) && !self.his_call.is_empty() && !self.opts.hound {
            self.clear_dx_inner();
        }
    }

    /// `on_txbN_clicked`: sceglie il messaggio; se si sta trasmettendo il messaggio riparte (`m_restart`).
    fn txb(&mut self, n: u8) {
        if n == 6 {
            // `on_txb6_clicked`: svuota il DX, riaccende AutoSeq
            self.restore_auto_seq();
            if !self.his_call.is_empty() {
                self.his_call.clear();
                self.his_grid.clear();
            }
        }
        self.ntx = n;
        if self.rx_transmitting {
            self.restart = true;
        }
    }

    // ---- trasmissione --------------------------------------------------------------------

    /// Cosa trasmettere nel periodo `slot`, se ne tocca a noi. `now` sono i secondi UTC attuali: servono alla finestra di avvio e al watchdog.
    ///
    /// Si puo' partire in qualunque istante dei primi 13,64 s (FT8) o 6,04 s (FT4) del periodo: chi trasmette emette la **coda** del
    /// messaggio dal punto giusto (avvio tardivo). La stessa chiamata ripetuta nello stesso periodo da' lo stesso messaggio senza contarlo due
    /// volte; se nel frattempo la decodifica ha cambiato il messaggio (`m_restart`) da' il nuovo con `retransmit` vero.
    /// Ogni trasmissione ripetuta conta verso i contatori di rinuncia.
    pub fn next_tx(&mut self, slot: Slot, now: f64) -> Option<Tx> {
        self.cur_slot = self.cur_slot.max(slot);
        self.advance_clock(now);
        self.start_decode_if_needed(Slot(slot.0.saturating_sub(1)));
        if !self.enabled {
            return None;
        }
        let in_progress = self.last_tx.as_ref().is_some_and(|(s, _)| *s == slot);
        if self.opts.watchdog_min > 0 && self.idle_minutes >= self.opts.watchdog_min && !in_progress {
            if self.contest_keeps_tx() {
                // in contest il watchdog non ferma mai la trasmissione: si ricomincia a contare e si continua a chiamare
                self.idle_minutes = 0;
            } else {
                self.txwatchdog(true);
                self.stop(StopReason::Watchdog);
                self.note_state();
                return None;
            }
        }
        if slot.is_even() != self.tx_even {
            return None;
        }
        if let Some((s, old)) = self.last_tx.clone()
            && s == slot
        {
            if !self.restart {
                return Some(old);
            }
            self.restart = false;
            let tx = self.emit_tx(slot, now, true)?;
            self.note_state();
            if tx.text == old.text && tx.freq_hz == old.freq_hz {
                // stesso messaggio: JTDX lo riconta ma l'audio e' lo stesso
                return Some(old);
            }
            return Some(tx);
        }
        if now - slot.start_s(self.mode) > self.opts.late_limit_s(self.mode) {
            self.note_state();
            return None;
        }
        // livello 2 (e 0/1 con un 73): `process_Auto` all'inizio della trasmissione, con quanto e' stato decodificato fin qui
        if self.auto_seq_effective()
            && !self.process_auto_done
            && (self.opts.call_mode == 2 || (self.opts.call_mode <= 1 && (self.call_first_73 || self.status >= Status::Rrr73)))
        {
            self.process_auto_done = true;
            self.process_auto();
            if !self.enabled {
                self.note_state();
                return None;
            }
        }
        // avvio anticipato (AutoSeq 3, `begin_slot` a 14,1 s) con la nostra chiusura gia' partita (RR73 o RRR) e da ripetere: la decodifica
        // del periodo appena finito non e' ancora arrivata (~15,4 s) e puo' portare proprio il suo 73. Si aspetta lei: a fine decodifica
        // `after_slot` richiama `next_tx` e la chiusura riparte solo se serve (#170: partiva un secondo RR73/RRR, lasciato finire dalla #71)
        if self.closing_repeat_waits_for_decode(slot) {
            self.note_state();
            return None;
        }
        // in attesa della risposta al nostro RR73: per tutto questo periodo non si trasmette
        if self.hold_slot {
            self.note_state();
            return None;
        }
        // #232 (G0JEI): il QSO e' gia' a log e l'ultimo messaggio mandato a questa stazione era il nostro RR73 o 73. Se a questo punto il
        // prossimo messaggio tornasse al rapporto (Tx1-Tx3: succede quando il 73 dell'altro non e' ancora stato decodificato e la sequenza
        // si e' riazzerata) si rimanderebbe il rapporto a QSO chiuso. Non si trasmette: un nuovo rapporto arriva solo se l'altro lo chiede
        // (allora la sequenza passa da sola al Tx4).
        if (1..=3).contains(&self.ntx) && self.closed_qso_just_sent(now) {
            self.halt_tx_reason(StopReason::QsoFinished);
            self.note_state();
            return None;
        }
        let tx = self.emit_tx(slot, now, false);
        self.note_state();
        tx
    }

    /// Il QSO col DX in corso e' a log da meno di due periodi e l'ultimo messaggio trasmesso a lui conteneva il 73 o l'RR73.
    fn closed_qso_just_sent(&self, now: f64) -> bool {
        if self.his_call.is_empty() {
            return false;
        }
        let logged_now = self.last_logged.as_ref().is_some_and(|(c, t)| *c == self.his_call && (now - *t).abs() <= self.mode.period_s().floor() * 2.0);
        let words: Vec<&str> = self.current_message.split_whitespace().collect();
        logged_now && words.contains(&self.his_call.as_str()) && (words.contains(&"73") || words.contains(&"RR73"))
    }

    /// Il Tx4 (RR73 o RRR) e' gia' partito in un periodo precedente (anche come ritrasmissione) ed e' di nuovo il prossimo messaggio, ma
    /// `process_Auto` della decodifica del periodo precedente non ha ancora girato: con AutoSeq la ripetizione della chiusura aspetta quella
    /// decodifica (vedi `next_tx`).
    fn closing_repeat_waits_for_decode(&self, slot: Slot) -> bool {
        self.auto_seq_effective()
            && !self.process_auto_done
            && !self.his_call.is_empty()
            && self.ntx == 4
            && self.last_tx.as_ref().is_some_and(|(s, tx)| tx.n == 4 && s.0 < slot.0)
    }

    /// L'inizio (o la ripartenza) di una trasmissione nel periodo `slot`: genera il messaggio, lo registra nella memoria (`displayTransmittedText`),
    /// registra il QSO se e' il primo 73 e aggiorna i contatori. `None` se non c'e' niente da trasmettere.
    fn emit_tx(&mut self, slot: Slot, now: f64, restart: bool) -> Option<Tx> {
        let n = if self.ntx == 0 { 6 } else { self.ntx };
        let text = self.text_for(n);
        if text.trim().is_empty() {
            // «Transmission of the empty message is not allowed»
            self.halt_tx_reason(StopReason::Halt);
            return None;
        }
        if self.opts.hound && n == 6 {
            // «Transmission of CQ message is not allowed in the Hound mode»
            self.halt_tx_reason(StopReason::Halt);
            return None;
        }
        // in FT8/FT4 JTDX toglie le parentesi `<>` dal testo trasmesso (`m_curMsgTx`) prima di registrarlo
        let plain = text.replace(['<', '>'], "");
        let parts: Vec<&str> = plain.split_whitespace().collect();
        let progress_roger = (3..=5).contains(&n);
        // come WSJT-X (`message_is_73`, verificato sui sorgenti 2.7 e 3.0.1): chiude e mette a log solo un messaggio con 73 o RR73.
        // RRR non registra (scelta del proprietario 2026-11-07, prima Aurora registrava al primo RRR come JTDX): il QSO va a log quando
        // arriva il suo 73 (`Status::R73`) o, se non arriva, all'ultimo tentativo di chiusura
        let is_73 = progress_roger && (parts.contains(&"73") || parts.contains(&"RR73"));
        let last_parts: Vec<&str> = self.current_message.split_whitespace().collect();
        let last_is_73 = last_parts.contains(&"73") || last_parts.contains(&"RR73");
        self.last_message_sent = std::mem::take(&mut self.current_message);
        self.current_message = plain.clone();
        let sent_first_73 = is_73
            && self.last_logged.as_ref().is_none_or(|(c, _)| *c != self.his_call)
            && (!last_is_73 || !self.last_message_sent.contains(self.his_call.as_str()));
        // con «Registra solo dopo il 73» il nostro RR73 (Tx4) non registra: il QSO si registra quando arriva il 73 dell'altro
        let wait_for_73 = self.opts.log_after_73 && n == 4;
        if sent_first_73 && !wait_for_73 && !self.his_call.is_empty() {
            let period = self.mode.period_s();
            if self.last_logged.as_ref().is_none_or(|(c, t)| *c != self.his_call || (now - *t).abs() > period.floor() * 2.0) {
                self.log_qso(slot, now);
            }
        }
        // il rapporto che abbiamo mandato (`m_rptSent`)
        if parts.len() >= 3 && (parts[1] == self.my.call || parts[1] == self.my_base) {
            let r = parts[2];
            if let Ok(v) = r.parse::<i32>()
                && (-50..50).contains(&v)
            {
                self.rpt_sent = r.to_string();
            } else if let Some(rest) = r.strip_prefix('R')
                && let Ok(v) = rest.parse::<i32>()
                && (-50..50).contains(&v)
            {
                self.rpt_sent = rest.to_string();
            }
        }
        // la memoria della sequenza (`displayTransmittedText`)
        let ttime = day_secs(now);
        let tx_hz = self.tx_hz();
        let skip_mark = self.opts.skip_tx1 && !self.opts.hound;
        if let Some((call, status, param, tyyp)) = classify_tx(&plain, &self.my_base, &self.his_call, skip_mark) {
            self.hist.message(&call, status, 0, &param, &tyyp, "", "", ttime, "", tx_hz);
        }
        if !restart {
            if self.opts.watchdog_min > 0 && plain != self.msg_sent0 {
                // un messaggio nuovo azzera il watchdog; ripetere lo stesso no
                self.txwatchdog(false);
                self.msg_sent0 = plain.clone();
            }
            if self.auto_seq_effective() && n == 6 && !self.his_call.is_empty() {
                // il campo del DX deve restare vuoto mentre si trasmette il CQ sotto AutoSeq
                self.his_call.clear();
                self.his_grid.clear();
            }
            if self.opts.hound && n == 1 {
                self.last_calling_freq = tx_hz;
            }
            self.transmitted_ntx = n;
            self.pending_tx_end = Some(slot.start_s(self.mode) + self.opts.late_limit_s(self.mode) - 0.5);
        }
        // in contest va in onda la forma del contest; la memoria della sequenza ha registrato quella standard
        let text = self.wire_text(n, text);
        let tx = Tx { n, text, freq_hz: tx_hz.max(0) as u32, even_slot: self.tx_even, retransmit: restart };
        self.last_tx = Some((slot, tx.clone()));
        Some(tx)
    }

    /// «Log QSO» a mano (`on_logQSOButton_clicked` di WSJT-X): registra il QSO con la stazione in corso, con i rapporti che si conoscono.
    /// Senza DX non fa niente; restituisce se ha registrato. A mano si registra anche senza il rapporto dell'altro, come WSJT-X
    /// (scelta del proprietario, 2026-11-11): la regola «senza rapporto niente log» di 6a139da5 vale solo per la registrazione automatica.
    pub fn log_now(&mut self, slot: Slot, now: f64) -> bool {
        self.log_qso_with(slot, now, true)
    }

    /// Il DX attuale ha chiuso il QSO (RRR, RR73 o 73) e il QSO non e' ancora a log: lo registra adesso, con la regola della registrazione automatica.
    /// Serve prima di cambiare stazione (risposta a un altro CQ): la registrazione normale arriva al periodo dopo e il cambio di DX la perdeva
    /// (Ruben EA5BZ, #107). Restituisce se ha registrato.
    pub fn log_if_closed(&mut self, slot: Slot, now: f64) -> bool {
        if self.his_call.is_empty() {
            return false;
        }
        let (status, ..) = self.hist.log_data(&self.his_call);
        matches!(status, Status::Rrr | Status::Rrr73 | Status::R73) && self.log_qso_with(slot, now, false)
    }

    /// Il rapporto da inviare scelto a mano (`rptSpinBox` di WSJT-X): vale da subito per i messaggi Tx2/Tx3, senza cambiare il messaggio in corso.
    pub fn set_report(&mut self, rpt: i32) {
        self.rpt = rpt.clamp(-50, 49);
        self.rpt_text = rpt_text(self.rpt_value());
    }

    /// Il rapporto che si invia adesso (quello misurato o quello scelto a mano).
    pub fn report(&self) -> i32 {
        self.rpt_value()
    }
    /// Il QSO si registra (`logQSOTimer`): rapporto inviato e ricevuto dalla memoria della sequenza (`log_data`), come in `on_logQSOButton_clicked`.
    fn log_qso(&mut self, slot: Slot, now: f64) {
        self.log_qso_with(slot, now, false);
    }

    /// Registra il QSO; `manual` (pulsante «Log QSO») registra anche senza il rapporto ricevuto. Restituisce se ha registrato.
    fn log_qso_with(&mut self, slot: Slot, now: f64, manual: bool) -> bool {
        if self.his_call.is_empty() {
            return false;
        }
        let (status, b_time, r_rep, s_rep) = self.hist.log_data(&self.his_call);
        let (mut rst_sent, mut rst_rcvd, on_sec) = if status > Status::Sreport {
            (s_rep, r_rep, b_time)
        } else {
            (String::new(), String::new(), self.qso_log.on_sec)
        };
        if rst_rcvd.is_empty() {
            rst_rcvd = self.rpt_rcvd.clone();
        }
        if rst_sent.is_empty() {
            rst_sent = self.rpt_sent.clone();
        }
        if rst_sent.is_empty() {
            rst_sent = rpt_text(self.rpt_value());
        }
        // senza il rapporto dell'altro il QSO non e' valido e non va a log (scelta del proprietario, 2026-11-08: stazioni che rispondono
        // «R + locatore» o chiudono senza mai mandare il rapporto)
        // a mano (pulsante «Log QSO») si registra comunque, come WSJT-X (2026-11-11)
        if rst_rcvd.trim().is_empty() && !manual {
            self.events.push(Event::Abandoned { call: self.his_call.clone(), reason: AbandonReason::NoReport });
            return false;
        }
        let off_ms = slot.start_ms(self.mode);
        let day_ms = (off_ms / 86_400_000) * 86_400_000;
        let mut on_ms = day_ms + u64::from(on_sec) * 1000;
        if on_ms > off_ms {
            on_ms = on_ms.saturating_sub(86_400_000);
        }
        // un QSO lungo piu' di 10 periodi non e' credibile: si prende l'ora di fine (`10 * periodo`)
        if off_ms.abs_diff(on_ms) > (self.mode.period_s() as u64) * 10_000 {
            on_ms = off_ms;
        }
        // contest: lo scambio inviato (con il seriale di questo QSO) e quello ricevuto; il seriale si consuma
        let (exch_sent, exch_rcvd) = match &self.contest {
            Some(c) if c.activity.is_special() => (sent_exchange(c, &self.my.grid, self.rpt_value()), self.contest_exchange_of(&self.his_call)),
            _ => (String::new(), String::new()),
        };
        if let Some(c) = &mut self.contest
            && c.activity.is_special()
        {
            c.serial = c.serial.saturating_add(1);
        }
        let mut grid: String = self.his_grid.chars().take(4).collect();
        if grid.is_empty() && exch_rcvd.len() == 4 && crate::message::is_grid(&exch_rcvd) {
            grid = exch_rcvd.clone();
        }
        let record = QsoRecord {
            call: self.his_call.clone(),
            grid,
            rst_sent,
            rst_rcvd,
            mode: self.mode,
            time_on_ms: on_ms,
            time_off_ms: off_ms,
            tx_freq_hz: self.tx_hz().max(0) as u32,
            rx_freq_hz: self.hist.entry(&self.his_call).map_or(self.rx_hz, |t| t.rx).max(0) as u32,
            exch_sent,
            exch_rcvd,
        };
        let day = utc_day(now);
        let his = self.his_call.clone();
        self.mark_worked_on(&his, day);
        self.last_logged = Some((self.his_call.clone(), now));
        self.events.push(Event::QsoComplete(record));
        true
    }

    // ---- stato e messaggi ------------------------------------------------------------------

    /// La frequenza di trasmissione (con Tx = Rx e' quella di ricezione).
    fn tx_hz(&self) -> i32 {
        if self.opts.follow_dx_freq && !self.his_call.is_empty() {
            self.rx_hz
        } else {
            self.opts.tx_freq_hz as i32
        }
    }

    fn start_ntx(&self) -> u8 {
        if self.opts.skip_tx1 && !self.opts.hound { 2 } else { 1 }
    }

    fn rpt_value(&self) -> i32 {
        match self.opts.report {
            ReportPolicy::Measured => self.rpt,
            ReportPolicy::Fixed(n) => n,
        }
    }

    /// `genStdMsgs(rpt)`: aggiorna il rapporto e rimette il messaggio di partenza (i testi si compongono a richiesta).
    fn gen_std_msgs(&mut self, rpt: i32) {
        self.tx_edits = Default::default();
        self.restore_auto_seq();
        self.tx_generated = self.tx_even;
        self.rpt = rpt.clamp(-50, 49);
        self.rpt_text = rpt_text(self.rpt_value());
        if !self.his_call.is_empty() {
            self.ntx = self.start_ntx();
        }
    }

    /// «Sh» in MSK144 (`m_bShMsgs`) fuori dai contest: WSJT-X scrive i messaggi brevi solo con `SpecOp::NONE` (`mainwindow.cpp:10040`).
    fn msk_short(&self) -> bool {
        self.mode == Mode::Msk144 && self.opts.msk_short && self.contest.is_none()
    }

    /// Il Tx4 e' RRR: la casella RRR, oppure «Sh» in MSK144 (`Rr73Policy::tx4AllowsRr73` e' falso con i messaggi brevi, `Rr73Policy.cpp:10-11`).
    /// «MSK144/Q65: Tx until 73 is received» (WSJT-X 3.3.0 beta 13): il tempo massimo in secondi se la ripetizione dell'RR73 vale adesso
    /// (opzione accesa, MSK144 o Q65, Tx4 = RR73 e non RRR, fuori dal modo Hound).
    fn tx_until_73_limit_s(&self) -> Option<f64> {
        if !matches!(self.mode, Mode::Msk144 | Mode::Q65) || self.tx4_is_rrr() || self.opts.hound {
            return None;
        }
        self.opts.tx_until_73_min.map(|m| f64::from(m.clamp(1, 60)) * 60.0)
    }

    /// Il nostro RR73 e' partito e dalla stazione non e' arrivato il 73: si ripete l'RR73 nel prossimo periodo, finche' il tempo dal primo RR73
    /// resta sotto il massimo; poi la trasmissione si ferma comunque (mai una ripetizione senza fine).
    fn repeat_rr73_until_73(&mut self) {
        let Some(limit_s) = self.tx_until_73_limit_s() else {
            return;
        };
        let first = match &self.rr73_repeat_from {
            Some((call, slot)) if *call == self.his_call => *slot,
            _ => {
                let slot = self.last_tx.as_ref().filter(|(_, tx)| tx.n == 4).map_or(self.cur_slot, |(s, _)| *s);
                self.rr73_repeat_from = Some((self.his_call.clone(), slot));
                slot
            }
        };
        // il prossimo RR73 partirebbe nel periodo dopo `cur_slot`: il suo inizio non deve andare oltre il massimo
        let next_start_s = (self.cur_slot.0.saturating_sub(first.0) + 1) as f64 * self.mode.period_s();
        if next_start_s >= limit_s {
            self.rr73_repeat_from = None;
            self.auto_stop_tx(StopReason::QsoFinished, false);
        } else {
            self.txb(4);
        }
    }

    fn tx4_is_rrr(&self) -> bool {
        self.opts.use_rrr || self.msk_short()
    }

    fn std_msgs(&self) -> StdMessages {
        let mut msgs = gen_std_msgs(&self.my.call, &self.my.grid, &self.his_call, self.rpt_value(), self.tx4_is_rrr());
        if self.msk_short() {
            apply_msk144_short(&mut msgs, &self.my.call, &self.his_call, self.rpt_value());
        }
        msgs
    }

    fn cq_text(&self) -> String {
        gen_cq(&self.my.call, &self.my.grid, self.opts.cq_modifier.as_deref())
    }

    fn text_for(&self, n: u8) -> String {
        if let Some(t) = self.edit_for(n) {
            return t;
        }
        if n == 6 {
            return self.cq_text();
        }
        if self.his_call.is_empty() {
            return String::new();
        }
        self.std_msgs().get(n).map(str::to_string).unwrap_or_default()
    }

    /// `clearDX` senza evento: libera la stazione e rimette il messaggio CQ.
    fn clear_dx_inner(&mut self) {
        self.rr73_repeat_from = None;
        self.tx_edits = Default::default();
        self.his_call.clear();
        self.his_grid.clear();
        self.tx_generated = self.tx_even;
        self.rx_hz = self.tx_hz();
        self.ntx = 6;
        self.restore_auto_seq();
    }

    fn transmitting_now(&self) -> bool {
        self.rx_transmitting
    }

    /// `haltTx` per una causa interna: Abilita Tx si spegne e la trasmissione in corso si ferma.
    fn halt_tx_reason(&mut self, reason: StopReason) {
        if self.enabled {
            self.stop(reason);
        } else {
            self.halt_housekeeping();
        }
    }

    /// Una gara accesa: la trasmissione non si ferma da sola. Q65 Pileup (EME) non e' una gara e si ferma come nei QSO normali.
    fn contest_keeps_tx(&self) -> bool {
        self.contest.as_ref().is_some_and(|c| c.activity.keeps_tx_on())
    }

    fn stop(&mut self, reason: StopReason) {
        // in contest Abilita Tx e l'Auto CQ non si spengono da soli (richiesta del proprietario, 2026-11-10): a fine QSO, con il watchdog,
        // se il DX risponde a un altro o non c'e' altro da fare, si libera la stazione e si torna subito al CQ. Ferma solo l'operatore.
        if self.contest_keeps_tx() && reason != StopReason::Halt {
            self.watchdog_expired = false;
            self.idle_minutes = 0;
            self.clear_dx_inner();
            return;
        }
        self.enabled = false;
        self.halt_housekeeping();
        self.events.push(Event::Stopped(reason));
    }

    /// Quanto fa `on_stopTxButton_clicked` oltre a spegnere Abilita Tx.
    fn halt_housekeeping(&mut self) {
        if self.last_tx.is_some() || self.rx_transmitting {
            if self.opts.skip_tx1 && !self.his_call.is_empty() && self.ntx == 2 {
                let call = self.his_call.clone();
                self.hist.remove(&call);
            }
            self.sec_tx_stopped = self.sec_tx_stopped.max(0.0);
        }
        self.last_tx = None;
        self.restart = false;
        self.pending_tx_end = None;
    }

    // ---- watchdog ---------------------------------------------------------------------------

    /// `txwatchdog`: con `false` azzera i minuti di inattivita'; con `true` il watchdog e' scaduto.
    fn txwatchdog(&mut self, triggered: bool) {
        self.watchdog_expired = triggered;
        if !triggered {
            self.idle_minutes = 0;
        }
    }

    /// `on_the_minute`: a ogni minuto UTC si somma un minuto di inattivita' solo se si e' trasmesso negli ultimi 32 s (FT8) o 16 s (FT4).
    fn advance_clock(&mut self, now: f64) {
        let cur_min = (now / 60.0).floor() as i64;
        let last = *self.last_minute.get_or_insert(cur_min);
        let limit = match self.mode {
            Mode::Ft8 => 32.0,
            Mode::Ft4 => 16.0,
            Mode::Jt65 | Mode::Jt9 | Mode::Jt4 => 32.0,
            Mode::Q65 => 32.0,
            Mode::Msk144 => 32.0,
            Mode::Fst4 | Mode::Fst4w | Mode::Wspr => 32.0,
        };
        for m in (last + 1)..=cur_min {
            let t = m as f64 * 60.0;
            if let Some(end) = self.pending_tx_end
                && end <= t
            {
                self.sec_tx_stopped = end;
                self.pending_tx_end = None;
            }
            if self.opts.watchdog_min == 0 {
                self.idle_minutes = 0;
                continue;
            }
            let update = self.watchdog_expired || t - self.sec_tx_stopped <= limit;
            if update && self.idle_minutes < self.opts.watchdog_min {
                self.idle_minutes += 1;
            }
        }
        self.last_minute = Some(cur_min);
        if let Some(end) = self.pending_tx_end
            && end <= now
        {
            self.sec_tx_stopped = end;
            self.pending_tx_end = None;
        }
    }

    fn shown_ntx(&self) -> u8 {
        if !self.his_call.is_empty() {
            self.ntx
        } else if self.enabled && self.ntx == 6 {
            6
        } else {
            0
        }
    }

    fn note_state(&mut self) {
        let key = (self.phase(), (!self.his_call.is_empty()).then(|| self.his_call.clone()), self.shown_ntx());
        if self.reported.as_ref() != Some(&key) {
            self.events.push(Event::StateChanged { phase: key.0, dx: key.1.clone(), ntx: key.2 });
            self.reported = Some(key);
        }
    }

    /// Il nominativo e' standard per l'FT8 (utile a chi compone i messaggi a mano).
    pub fn my_call_is_standard(&self) -> bool {
        is_std_call(&self.my.call)
    }

    /// Il nominativo del DX in corso non e' standard (composto, `DL/IU3ABC`): in contest i messaggi di gara non si possono comporre.
    pub fn his_call_is_compound(&self) -> bool {
        !self.his_call.is_empty() && !is_std_call(&self.his_call)
    }
}

/// `isAutoSeq73`: una delle prime quattro parole e' `73`, `TNX`, `TKS` o `TU`.
pub fn is_autoseq_73(text: &str) -> bool {
    text.split_whitespace().take(4).any(|w| matches!(w, "73" | "TNX" | "TKS" | "TU"))
}

/// La prima parola di un messaggio se e' un nominativo (`DecodedText::call`), con il testo normalizzato.
/// Il nominativo di una firma di chiusura «DE <nominativo> 73» (tre parole esatte), se e' un nominativo valido.
fn de_signoff_call(text: &str) -> Option<String> {
    let w: Vec<String> = text.split_whitespace().map(str::to_ascii_uppercase).collect();
    match w.as_slice() {
        [de, call, bye] if de == "DE" && bye == "73" => {
            let call = call.trim_start_matches('<').trim_end_matches('>');
            is_valid_call(call).then(|| call.to_string())
        }
        _ => None,
    }
}

fn first_word_call(text: &str) -> (String, String) {
    let w = words(text);
    let first = w.first().cloned().unwrap_or_default();
    let is_call = matches!(parse(&format!("{first} X1ABC")), Message::Directed { .. });
    (if is_call && !matches!(first.as_str(), "CQ" | "DE" | "QRZ") { first } else { String::new() }, w.join(" "))
}
