//! IC-820H (modello Hamlib 3032): la frequenza di trasmissione dei satelliti scritta sulla banda secondaria con trame CI-V grezze mandate
//! tramite `rigctld` (`+w`), perche' Hamlib per questo modello non ha la banda «Sub» (`V Sub` -> RPRT -9).
//!
//! Dalla tabella dei comandi CI-V del manuale della famiglia IC-821H: `03` legge la frequenza della banda selezionata (5 byte BCD, cifra
//! degli Hz nel semibyte basso del primo byte), `05` la scrive, `07 D0` seleziona la banda principale e `07 D1` la secondaria. Con il modo
//! satellite acceso la radio puo' scambiare le due selezioni («al contrario»): la prova automatica scopre quale dei due comandi porta
//! sull'altra banda e quale riporta indietro, e non scrive mai una frequenza senza aver riletto di essere sulla banda giusta.
//!
//! Regola di sicurezza: nessuna `05` parte se la lettura appena fatta non e' nella banda della trasmissione e diversa dalla banda di
//! ricezione; ogni uscita dopo un cambio di banda rimanda il comando di ritorno.

/// Indirizzo CI-V di fabbrica dell'IC-820H.
pub const RADIO_ADDR: u8 = 0x42;
/// Indirizzo del controllore (il PC).
pub const CTRL_ADDR: u8 = 0xE0;
/// `07 D0`: banda principale.
pub const SEL_MAIN: u8 = 0xD0;
/// `07 D1`: banda secondaria.
pub const SEL_SUB: u8 = 0xD1;
/// Scarto massimo fra frequenza scritta e riletta (Hz). La radio arrotonda al suo passo di sintonia: con 10 Hz la conferma falliva per 14 o 33 Hz
/// (pacchetti di Vladimir, 2026-11-22) e il ripiego si spegneva senza un vero errore.
pub const TOLERANCE_HZ: u64 = 300;

/// La trama CI-V completa (`FE FE 42 E0 <comando> FD`) come la vuole il comando `w` di `rigctld`: `\0xFE\0xFE...`.
/// Le cifre sono maiuscole di proposito: con `xfd` minuscolo Hamlib conterebbe una seconda lettura e aspetterebbe fino al timeout.
pub fn frame_text(body: &[u8]) -> String {
    frame_bytes(body).iter().map(|b| format!("\\0x{b:02X}")).collect()
}

/// I byte della trama CI-V completa (`FE FE 42 E0 <comando> FD`).
pub fn frame_bytes(body: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0xFE, 0xFE, RADIO_ADDR, CTRL_ADDR];
    bytes.extend_from_slice(body);
    bytes.push(0xFD);
    bytes
}

/// I byte come li scrive il registro: `FE FE 42 E0 03 FD`.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

/// La lunghezza della risposta della radio a una trama: `03` -> `FE FE E0 42 03 <5 byte BCD> FD` (11 byte), gli altri comandi -> `FB`/`FA`
/// (6 byte).
pub fn reply_len(body: &[u8]) -> usize {
    if body == [0x03] { 11 } else { 6 }
}

/// Come si manda una trama attraverso `rigctld`. Il comando `w` non serve con le Icom: senza terminatore Hamlib legge fino al timeout, e
/// con `xfd` minuscolo si ferma alla prima `FD`, cioe' all'eco della trama, e butta la risposta. Si usa `W` (send_cmd_rx) con il numero
/// esatto di byte da leggere: prima eco piu' risposta (interfaccia CI-V che rimanda l'eco), poi, se non arriva niente, la sola risposta
/// (interfaccia senza eco).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    /// `W <trama> <eco + risposta>`.
    EchoAndReply,
    /// `W <trama> <risposta>`.
    ReplyOnly,
}

impl Transport {
    /// Quanti byte chiedere a `rigctld` per questa trama.
    pub fn count(self, body: &[u8]) -> usize {
        match self {
            Transport::EchoAndReply => frame_bytes(body).len() + reply_len(body),
            Transport::ReplyOnly => reply_len(body),
        }
    }

    pub fn other(self) -> Transport {
        match self {
            Transport::EchoAndReply => Transport::ReplyOnly,
            Transport::ReplyOnly => Transport::EchoAndReply,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Transport::EchoAndReply => "W eco+risposta",
            Transport::ReplyOnly => "W solo risposta",
        }
    }
}

/// La frequenza in 5 byte BCD, dal byte meno significativo (1 e 10 Hz) al piu' significativo (100 MHz e 1 GHz). `None` oltre 9,99 GHz.
pub fn encode_freq(hz: u64) -> Option<[u8; 5]> {
    if hz >= 10_000_000_000 {
        return None;
    }
    let mut out = [0u8; 5];
    let mut rest = hz;
    for byte in &mut out {
        let low = (rest % 10) as u8;
        rest /= 10;
        let high = (rest % 10) as u8;
        rest /= 10;
        *byte = (high << 4) | low;
    }
    Some(out)
}

/// La frequenza dai byte BCD della risposta a `03` (5 byte; le radio piu' vecchie ne danno 4). `None` se un semibyte non e' una cifra.
pub fn decode_freq(bytes: &[u8]) -> Option<u64> {
    if !(4..=5).contains(&bytes.len()) {
        return None;
    }
    let mut hz: u64 = 0;
    for b in bytes.iter().rev() {
        let (high, low) = (u64::from(b >> 4), u64::from(b & 0x0F));
        if high > 9 || low > 9 {
            return None;
        }
        hz = hz * 100 + high * 10 + low;
    }
    Some(hz)
}

/// I byte scritti da `rigctld` nella risposta a `w` (`\0xFE\0xFE...` o `0xFE 0xFE ...`); le altre parole (il conteggio, «Reply:») si saltano.
pub fn parse_bytes(lines: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    for line in lines {
        let mut rest = line.as_str();
        while let Some(pos) = rest.find("0x").or_else(|| rest.find("0X")) {
            let hex = rest.get(pos + 2..pos + 4).unwrap_or("");
            if hex.len() == 2
                && let Ok(b) = u8::from_str_radix(hex, 16)
            {
                out.push(b);
                rest = rest.get(pos + 4..).unwrap_or("");
            } else {
                rest = rest.get(pos + 2..).unwrap_or("");
            }
        }
    }
    out
}

/// Cosa ha risposto la radio a una trama.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// `FB`: comando accettato.
    Ack,
    /// `FA`: comando rifiutato.
    Nak,
    /// Risposta a `03`: la frequenza della banda selezionata.
    Freq(u64),
    /// Solo l'eco della trama mandata (o niente): la radio non ha risposto.
    Nothing,
    /// Una risposta della radio che non si sa leggere.
    Other(Vec<u8>),
}

/// Le trame della radio verso il PC (`FE FE E0 42 ... FD`) dentro i byte letti; l'eco della trama mandata (`FE FE 42 E0`) si scarta.
pub fn classify(bytes: &[u8]) -> Answer {
    let mut found = None;
    for chunk in bytes.split(|b| *b == 0xFD) {
        // la trama comincia dall'ultimo preambolo (byte di disturbo prima di FE FE si scartano)
        let Some(start) = chunk.windows(2).position(|w| w == [0xFE, 0xFE]) else { continue };
        let mut frame = &chunk[start..];
        while frame.len() > 2 && frame[2] == 0xFE {
            frame = &frame[1..];
        }
        if frame.len() < 5 || frame[2] != CTRL_ADDR || frame[3] != RADIO_ADDR {
            continue;
        }
        let body = &frame[4..];
        let answer = match body {
            [0xFB] => Answer::Ack,
            [0xFA] => Answer::Nak,
            [0x03, rest @ ..] => decode_freq(rest).map_or_else(|| Answer::Other(body.to_vec()), Answer::Freq),
            _ => Answer::Other(body.to_vec()),
        };
        found = Some(answer);
    }
    found.unwrap_or(Answer::Nothing)
}

/// Chi manda le trame alla radio e restituisce la risposta letta, con il testo grezzo per il registro.
pub trait CivPort {
    fn exchange(&mut self, body: &[u8]) -> Result<(Answer, String), String>;
}

/// Il risultato della prova riuscita: quale selezione porta sulla banda di trasmissione e quale riporta su quella di ricezione.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    pub to_tx: u8,
    pub to_rx: u8,
    /// Frequenze lette durante la prova: banda di ricezione e banda di trasmissione.
    pub rx_hz: u64,
    pub tx_band_hz: u64,
}

/// Sotto questo scarto (Hz) due letture nella stessa banda sono la stessa frequenza che si e' mossa (Doppler, manopola), non due VFO.
pub const SAME_BAND_DRIFT_HZ: u64 = 100_000;

/// La frequenza e' sulla banda alta (430 MHz)?
pub fn is_uhf(hz: u64) -> bool {
    hz >= 300_000_000
}

fn close(a: u64, b: u64) -> bool {
    a.abs_diff(b) <= TOLERANCE_HZ
}

/// La radio arrotonda ai chilohertz (passo di sintonia in FM): rilegge un multiplo di 1 kHz entro un chilohertz da quello scritto
/// (pacchetto di Vladimir, 2026-11-29: scritto 145.963895, riletto 145.963000). Con la manopola girata la radio passa a un passo piu' largo
/// (stesso pacchetto, 14:42: scritto 145.957868, riletto 145.956000; 145.974595 -> 145.972000): fino a 5 kHz di scarto, purche' sia un multiplo di 1 kHz.
/// Oltre i 5 kHz resta una scrittura sbagliata; la scrittura seguente, a passo tornato fine, corregge.
fn rounded_by_radio(read: u64, wrote: u64) -> bool {
    read % 1000 == 0 && read.abs_diff(wrote) < 5000
}

fn sel_name(code: u8) -> &'static str {
    if code == SEL_SUB { "07 D1" } else { "07 D0" }
}

fn mhz(hz: u64) -> String {
    format!("{:.6} MHz", hz as f64 / 1e6)
}

/// L'inizio dell'errore di una trama arrivata rovinata (collisione sul bus CI-V).
const GARBLED: &str = "risposta non leggibile";

/// Una risposta che prova il metodo di lettura (eco piu' risposta o sola risposta): una risposta capita e valida. Una trama tagliata o
/// rovinata (`Other`) no: letta col metodo sbagliato (la sola risposta quando c'e' l'eco) viene sempre cosi' e, se si ricordasse quel
/// metodo, ogni lettura successiva fallirebbe allo stesso modo (pacchetto 80BCBBE2, 2026-11-29: «risposta non leggibile» ogni 16 secondi).
pub fn proves_transport(answer: &Answer) -> bool {
    matches!(answer, Answer::Freq(_) | Answer::Ack | Answer::Nak)
}

/// Il trasporto che dice davvero quello che e' arrivato, non quello con cui si e' chiesto: se i byte cominciano con l'eco della trama mandata,
/// la radio (o l'interfaccia) rimanda l'eco e il conteggio giusto e' «eco + risposta», anche se la risposta e' stata raccolta da una lettura
/// «sola risposta». Il caso reale (pacchetto 7FB0E866, IC-820H, 2026-12-14): la lettura con eco va in timeout perche' la radio e' occupata
/// (manopola girata), la risposta arriva in ritardo e la prende la lettura seguente da 11 byte; ricordarla come «sola risposta» sfasava
/// ogni lettura dopo (11 byte su 17) e il Doppler della trasmissione restava spento fino alla riconnessione.
pub fn transport_seen(body: &[u8], got: &[u8], asked: Transport) -> Transport {
    if got.starts_with(&frame_bytes(body)) { Transport::EchoAndReply } else if got.starts_with(&[0xFE, 0xFE, CTRL_ADDR, RADIO_ADDR]) { Transport::ReplyOnly } else { asked }
}

/// Legge la frequenza della banda selezionata (`03`).
fn read(port: &mut dyn CivPort, log: &mut Vec<String>, what: &str) -> Result<u64, String> {
    match port.exchange(&[0x03]) {
        Ok((Answer::Freq(hz), raw)) => {
            log.push(format!("03 ({what}): {} [{raw}]", mhz(hz)));
            Ok(hz)
        }
        Ok((Answer::Nak, raw)) => {
            log.push(format!("03 ({what}): FA [{raw}]"));
            Err(format!("la radio risponde FA (rifiutato) alla lettura 03 ({what})"))
        }
        Ok((Answer::Nothing, raw)) => {
            log.push(format!("03 ({what}): nessuna risposta [{raw}]"));
            Err(format!("nessuna risposta della radio alla lettura 03 ({what}): solo l'eco o niente"))
        }
        Ok((other, raw)) => {
            log.push(format!("03 ({what}): risposta non leggibile {other:?} [{raw}]"));
            Err(format!("{GARBLED} alla lettura 03 ({what})"))
        }
        Err(e) => {
            log.push(format!("03 ({what}): errore {e}"));
            Err(format!("lettura 03 ({what}) non riuscita: {e}"))
        }
    }
}

/// Seleziona una banda (`07 D0`/`07 D1`): serve `FB`.
fn select(port: &mut dyn CivPort, log: &mut Vec<String>, code: u8) -> Result<(), String> {
    let name = sel_name(code);
    match port.exchange(&[0x07, code]) {
        Ok((Answer::Ack, raw)) => {
            log.push(format!("{name}: FB [{raw}]"));
            Ok(())
        }
        Ok((Answer::Nak, raw)) => {
            log.push(format!("{name}: FA [{raw}]"));
            Err(format!("la radio risponde FA (rifiutato) a {name}"))
        }
        Ok((Answer::Nothing, raw)) => {
            log.push(format!("{name}: nessuna risposta [{raw}]"));
            Err(format!("nessuna risposta della radio a {name}: solo l'eco o niente"))
        }
        Ok((other, raw)) => {
            log.push(format!("{name}: risposta inattesa {other:?} [{raw}]"));
            Err(format!("risposta inattesa a {name}"))
        }
        Err(e) => {
            log.push(format!("{name}: errore {e}"));
            Err(format!("{name} non riuscito: {e}"))
        }
    }
}

/// Tentativo di ritorno sulla banda di ricezione dopo un errore della prova (le selezioni non sono ancora note): `07 D0`, e se la
/// lettura non e' nella banda di partenza anche `07 D1`. Solo selezioni e letture, nessuna scrittura. Senza conferma si rimanda `07 D0`.
fn restore_unknown(port: &mut dyn CivPort, log: &mut Vec<String>, rx_hz: u64) {
    for code in [SEL_MAIN, SEL_SUB] {
        if select(port, log, code).is_ok() && read(port, log, "ritorno").is_ok_and(|hz| is_uhf(hz) == is_uhf(rx_hz)) {
            return;
        }
    }
    let _ = select(port, log, SEL_MAIN);
    log.push("ritorno sulla banda di ricezione non confermato: controlla la radio".into());
}

/// La prova di sicurezza, senza scrivere frequenze: legge la banda selezionata (quella di ricezione), passa all'altra e controlla che la
/// lettura sia nell'altra banda, torna e controlla che la ricezione sia rimasta com'era. Prima prova `07 D1` per andare e `07 D0` per
/// tornare; se `07 D1` lascia la radio sulla stessa banda (modo satellite «al contrario»), prova la coppia inversa.
pub fn probe(port: &mut dyn CivPort, log: &mut Vec<String>) -> Result<Probe, String> {
    let rx = read(port, log, "banda selezionata, prima")?;
    let mut same_band = Vec::new();
    for (to_tx, to_rx) in [(SEL_SUB, SEL_MAIN), (SEL_MAIN, SEL_SUB)] {
        if let Err(e) = select(port, log, to_tx) {
            restore_unknown(port, log, rx);
            return Err(e);
        }
        let other = match read(port, log, &format!("dopo {}", sel_name(to_tx))) {
            Ok(hz) => hz,
            Err(e) => {
                restore_unknown(port, log, rx);
                return Err(e);
            }
        };
        if is_uhf(other) == is_uhf(rx) {
            if other.abs_diff(rx) <= SAME_BAND_DRIFT_HZ {
                // stessa banda (la frequenza puo' essersi mossa di poco: Doppler o manopola girata mentre si prova): questa selezione non porta
                // all'altra banda, si prova la coppia inversa
                same_band.push(sel_name(to_tx));
                continue;
            }
            restore_unknown(port, log, rx);
            return Err(format!("dopo {} la frequenza e' cambiata ({} -> {}) ma la banda e' la stessa: non e' la banda secondaria", sel_name(to_tx), mhz(rx), mhz(other)));
        }
        if let Err(e) = select(port, log, to_rx) {
            restore_unknown(port, log, rx);
            return Err(e);
        }
        let back = match read(port, log, &format!("dopo {}", sel_name(to_rx))) {
            Ok(hz) => hz,
            Err(e) => {
                restore_unknown(port, log, rx);
                return Err(e);
            }
        };
        if !close(back, rx) {
            restore_unknown(port, log, rx);
            return Err(format!("dopo il ritorno con {} la banda di ricezione legge {} invece di {}", sel_name(to_rx), mhz(back), mhz(rx)));
        }
        return Ok(Probe { to_tx, to_rx, rx_hz: rx, tx_band_hz: other });
    }
    Err(format!("{} non cambiano banda: la frequenza letta resta {}", same_band.join(" e "), mhz(rx)))
}

/// Il risultato di una scrittura riuscita: frequenza di trasmissione riletta e frequenza di ricezione riletta dopo il ritorno.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Written {
    pub tx_hz: u64,
    pub rx_hz: u64,
}

/// Scrive la frequenza di trasmissione sulla banda secondaria: lettura della ricezione, selezione dell'altra banda, lettura di controllo
/// (deve essere nella banda della trasmissione e diversa da quella di ricezione), `05`, rilettura di conferma, ritorno, rilettura della
/// ricezione. Qualunque passo fallito rimanda il ritorno e restituisce l'errore (il chiamante spegne il ripiego).
pub fn write_tx(port: &mut dyn CivPort, log: &mut Vec<String>, probe: &Probe, tx_hz: u64) -> Result<Written, String> {
    if is_uhf(tx_hz) != is_uhf(probe.tx_band_hz) {
        return Err(format!("la trasmissione {} non e' nella banda secondaria (la prova l'ha letta a {}): niente scritto", mhz(tx_hz), mhz(probe.tx_band_hz)));
    }
    let Some(bcd) = encode_freq(tx_hz) else {
        return Err(format!("frequenza di trasmissione non valida: {tx_hz} Hz"));
    };
    // la prima lettura non ha ancora cambiato nulla: una trama rovinata da una collisione sul bus (FC, la radio che manda la propria frequenza
    // mentre si gira la manopola, #83) si riprova una volta invece di spegnere il ripiego; senza risposta (radio spenta) non si riprova
    let rx = match read(port, log, "ricezione, prima") {
        Ok(hz) => hz,
        Err(e) if e.starts_with(GARBLED) => read(port, log, "ricezione, prima, di nuovo")?,
        Err(e) => return Err(e),
    };
    if is_uhf(rx) == is_uhf(tx_hz) {
        return Err(format!("la banda selezionata ({}) e' quella della trasmissione: niente scritto", mhz(rx)));
    }
    let back = |port: &mut dyn CivPort, log: &mut Vec<String>| {
        if select(port, log, probe.to_rx).is_err() {
            let _ = select(port, log, probe.to_rx);
        }
    };
    if let Err(e) = select(port, log, probe.to_tx) {
        back(port, log);
        return Err(e);
    }
    let here = match read(port, log, "banda di trasmissione, controllo") {
        Ok(hz) => hz,
        Err(e) => {
            back(port, log);
            return Err(e);
        }
    };
    if is_uhf(here) != is_uhf(tx_hz) || close(here, rx) {
        back(port, log);
        return Err(format!("dopo {} la radio legge {}: non e' la banda di trasmissione, niente scritto", sel_name(probe.to_tx), mhz(here)));
    }
    let mut body = vec![0x05];
    body.extend_from_slice(&bcd);
    let wrote = match port.exchange(&body) {
        Ok((Answer::Ack, raw)) => {
            log.push(format!("05 {}: FB [{raw}]", mhz(tx_hz)));
            Ok(())
        }
        Ok((answer, raw)) => {
            log.push(format!("05 {}: {answer:?} [{raw}]", mhz(tx_hz)));
            Err(format!("la radio non conferma la scrittura 05 ({answer:?})"))
        }
        Err(e) => {
            log.push(format!("05 {}: errore {e}", mhz(tx_hz)));
            Err(format!("scrittura 05 non riuscita: {e}"))
        }
    };
    if let Err(e) = wrote {
        back(port, log);
        return Err(e);
    }
    let confirmed = match read(port, log, "trasmissione, conferma") {
        Ok(hz) => hz,
        Err(e) => {
            back(port, log);
            return Err(e);
        }
    };
    if !close(confirmed, tx_hz) && !rounded_by_radio(confirmed, tx_hz) {
        back(port, log);
        return Err(format!("la trasmissione riletta e' {} invece di {}", mhz(confirmed), mhz(tx_hz)));
    }
    if let Err(e) = select(port, log, probe.to_rx) {
        // un secondo tentativo: la radio non deve restare sulla banda di trasmissione
        if select(port, log, probe.to_rx).is_err() {
            return Err(format!("{e}: la radio potrebbe essere rimasta sulla banda di trasmissione, controlla il display"));
        }
    }
    let rx_after = read(port, log, "ricezione, dopo il ritorno")?;
    // la manopola girata durante il ciclo sposta la ricezione di qualche chilohertz (pacchetto di Vladimir, 2026-11-29: 435,615 -> 435,616):
    // e' un ritorno riuscito sulla stessa banda, non un guasto; sbagliare banda resta un errore
    let knob_moved = is_uhf(rx_after) == is_uhf(rx) && rx_after.abs_diff(rx) <= SAME_BAND_DRIFT_HZ;
    if !close(rx_after, rx) && !knob_moved {
        return Err(format!("dopo il ritorno la ricezione legge {} invece di {}", mhz(rx_after), mhz(rx)));
    }
    Ok(Written { tx_hz: confirmed, rx_hz: rx_after })
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_conferma_ammette_l_arrotondamento_della_radio_ma_non_un_chilohertz() {
        // pacchetti di Vladimir (2026-11-22): scritto 432148836 e riletto 432148850, scritto 432151597 e riletto 432151630
        assert!(close(432_148_836, 432_148_850));
        assert!(close(432_151_597, 432_151_630));
        assert!(close(145_946_471, 145_946_690), "219 Hz: la radio che segue la manopola");
        assert!(!close(432_151_597, 432_152_597), "un chilohertz di scarto e' una scrittura sbagliata");
    }

    use super::*;

    /// Radio finta: risponde in ordine alle trame (letture `03` con le frequenze date, il resto con FB).
    struct Scripted {
        reads: Vec<u64>,
    }

    impl CivPort for Scripted {
        fn exchange(&mut self, body: &[u8]) -> Result<(Answer, String), String> {
            if body == [0x03] {
                let hz = self.reads.remove(0);
                Ok((Answer::Freq(hz), String::new()))
            } else {
                Ok((Answer::Ack, String::new()))
            }
        }
    }

    #[test]
    fn la_radio_che_arrotonda_ai_chilohertz_non_e_una_scrittura_sbagliata() {
        // pacchetto di Vladimir: scritto 145.963895, riletto 145.963000
        assert!(rounded_by_radio(145_963_000, 145_963_895));
        // passo largo con la manopola girata: scritto 145.957868, riletto 145.956000
        assert!(rounded_by_radio(145_956_000, 145_957_868));
        // oltre i 5 kHz o una lettura non arrotondata restano errori
        assert!(!rounded_by_radio(145_950_000, 145_957_868));
        assert!(!rounded_by_radio(145_964_895, 145_963_895));
        assert!(!rounded_by_radio(145_963_500, 145_963_895));
        let probe = Probe { to_tx: SEL_SUB, to_rx: 0xD0, rx_hz: 435_615_000, tx_band_hz: 145_992_000 };
        let mut port = Scripted { reads: vec![435_615_000, 145_992_000, 145_963_000, 435_615_000] };
        let out = write_tx(&mut port, &mut Vec::new(), &probe, 145_963_895).expect("radio che arrotonda");
        assert_eq!(out.tx_hz, 145_963_000);
    }

    /// Radio finta che rovina le prime `garbled` letture `03` (collisione FC sul bus), poi risponde come `Scripted`.
    struct Colliding {
        garbled: usize,
        inner: Scripted,
    }

    impl CivPort for Colliding {
        fn exchange(&mut self, body: &[u8]) -> Result<(Answer, String), String> {
            if body == [0x03] && self.garbled > 0 {
                self.garbled -= 1;
                return Ok((Answer::Other(vec![0x03]), String::new()));
            }
            self.inner.exchange(body)
        }
    }

    #[test]
    fn una_collisione_alla_prima_lettura_si_riprova_una_volta() {
        let probe = Probe { to_tx: SEL_SUB, to_rx: 0xD0, rx_hz: 435_615_000, tx_band_hz: 145_992_000 };
        let reads = || Scripted { reads: vec![435_615_000, 145_992_000, 145_993_000, 435_615_000] };
        let mut log = Vec::new();
        let mut port = Colliding { garbled: 1, inner: reads() };
        let out = write_tx(&mut port, &mut log, &probe, 145_993_000).expect("collisione riprovata");
        assert_eq!(out.tx_hz, 145_993_000);
        assert!(log.iter().any(|l| l.contains("di nuovo")));
        // due trame rovinate di fila: errore, come prima
        let mut port = Colliding { garbled: 2, inner: reads() };
        assert!(write_tx(&mut port, &mut Vec::new(), &probe, 145_993_000).is_err());
    }

    #[test]
    fn la_manopola_girata_durante_il_ciclo_non_spegne_il_ripiego() {
        let probe = Probe { to_tx: SEL_SUB, to_rx: 0xD0, rx_hz: 435_615_000, tx_band_hz: 145_992_000 };
        // prima 435,615; controllo TX 145,992; conferma 145,993; dopo il ritorno la manopola ha portato la ricezione a 435,616
        let mut port = Scripted { reads: vec![435_615_000, 145_992_000, 145_993_000, 435_616_000] };
        let out = write_tx(&mut port, &mut Vec::new(), &probe, 145_993_000).expect("manopola girata: ritorno riuscito");
        assert_eq!(out.rx_hz, 435_616_000);
        // ritorno sulla banda sbagliata: resta un errore
        let mut port = Scripted { reads: vec![435_615_000, 145_992_000, 145_993_000, 145_993_000] };
        assert!(write_tx(&mut port, &mut Vec::new(), &probe, 145_993_000).is_err());
    }

    #[test]
    fn the_frequency_goes_to_bcd_and_back() {
        let bcd = encode_freq(145_950_000).unwrap();
        assert_eq!(bcd, [0x00, 0x00, 0x95, 0x45, 0x01]);
        assert_eq!(decode_freq(&bcd), Some(145_950_000));
        for hz in [0, 1, 437_790_123, 1_296_000_000, 9_999_999_999] {
            assert_eq!(decode_freq(&encode_freq(hz).unwrap()), Some(hz));
        }
        assert_eq!(encode_freq(10_000_000_000), None);
        assert_eq!(decode_freq(&[0x0A, 0, 0, 0, 0]), None);
    }

    #[test]
    fn the_byte_counts_cover_echo_and_reply() {
        assert_eq!(Transport::EchoAndReply.count(&[0x03]), 17);
        assert_eq!(Transport::ReplyOnly.count(&[0x03]), 11);
        assert_eq!(Transport::EchoAndReply.count(&[0x07, 0xD1]), 13);
        assert_eq!(Transport::EchoAndReply.count(&[0x05, 0, 0, 0, 0, 0]), 17);
        assert_eq!(hex(&frame_bytes(&[0x03])), "FE FE 42 E0 03 FD");
    }

    #[test]
    fn the_frame_text_is_the_one_rigctld_wants() {
        assert_eq!(frame_text(&[0x07, 0xD1]), "\\0xFE\\0xFE\\0x42\\0xE0\\0x07\\0xD1\\0xFD");
    }

    #[test]
    fn the_echo_is_skipped_and_the_radio_answer_is_read() {
        let echo_only = parse_bytes(&["Reply: \\0xFE\\0xFE\\0x42\\0xE0\\0x07\\0xD1\\0xFD 7".into()]);
        assert_eq!(classify(&echo_only), Answer::Nothing);
        let ack = parse_bytes(&["Reply: \\0xFE\\0xFE\\0x42\\0xE0\\0x07\\0xD1\\0xFD\\0xFE\\0xFE\\0xE0\\0x42\\0xFB\\0xFD 13".into()]);
        assert_eq!(classify(&ack), Answer::Ack);
        let nak = parse_bytes(&["0xFE 0xFE 0xE0 0x42 0xFA 0xFD".into()]);
        assert_eq!(classify(&nak), Answer::Nak);
        let freq = parse_bytes(&["\\0xFE\\0xFE\\0x42\\0xE0\\0x03\\0xFD 6".into(), "\\0xFE\\0xFE\\0xE0\\0x42\\0x03\\0x00\\0x00\\0x95\\0x45\\0x01\\0xFD 11".into()]);
        assert_eq!(classify(&freq), Answer::Freq(145_950_000));
        assert_eq!(classify(&[]), Answer::Nothing);
    }

    #[test]
    fn una_trama_tagliata_non_prova_il_metodo_di_lettura() {
        // pacchetto 80BCBBE2: l'eco piu' soli 5 byte di risposta (FE FE E0 42 03), letta come «sola risposta»
        let cut = [0xFE, 0xFE, 0x42, 0xE0, 0x03, 0xFD, 0xFE, 0xFE, 0xE0, 0x42, 0x03];
        assert_eq!(classify(&cut), Answer::Other(vec![0x03]));
        assert!(!proves_transport(&classify(&cut)));
        assert!(!proves_transport(&Answer::Nothing));
        assert!(proves_transport(&Answer::Freq(145_950_000)));
        assert!(proves_transport(&Answer::Ack));
        assert!(proves_transport(&Answer::Nak));
    }

    /// Pacchetto 7FB0E866: la lettura con eco va in timeout, la risposta in ritardo la prende la lettura da 11 byte; i byte hanno l'eco, quindi il
    /// trasporto resta «eco + risposta» e non diventa «sola risposta».
    #[test]
    fn la_risposta_in_ritardo_non_cambia_il_trasporto() {
        let got = [0xFE, 0xFE, 0x42, 0xE0, 0x03, 0xFD, 0xFE, 0xFE, 0xE0, 0x42, 0x03, 0x20, 0x81, 0x60, 0x35, 0x04, 0xFD];
        assert_eq!(transport_seen(&[0x03], &got, Transport::ReplyOnly), Transport::EchoAndReply);
        // senza eco (interfaccia che non la rimanda) resta «sola risposta»
        assert_eq!(transport_seen(&[0x03], &got[6..], Transport::ReplyOnly), Transport::ReplyOnly);
        assert_eq!(transport_seen(&[0x03], &got[6..], Transport::EchoAndReply), Transport::ReplyOnly);
        assert_eq!(transport_seen(&[0x03], &[], Transport::EchoAndReply), Transport::EchoAndReply);
    }
}
