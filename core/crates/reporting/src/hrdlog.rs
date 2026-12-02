//! Invio diretto dei QSO a HRDLOG.NET.
//!
//! Richiesta POST codificata come un modulo a `https://robot.hrdlog.net/NewEntry.aspx` con `Callsign` (il nominativo del log), `Code` (il
//! codice di caricamento, «upload code», dalla pagina del profilo di HRDLOG.NET), `App` (il programma) e `ADIFData` (un record). La risposta
//! e' un breve XML: `<insert>N</insert>` con il numero di QSO inseriti, oppure `<error>testo</error>`.
//!
//! **Non verificato sulla documentazione ufficiale**: le pagine di aiuto di HRDLOG.NET non erano raggiungibili quando e' stato scritto
//! (vedi `docs/integrazioni-log.md`). Indirizzo e campi sono quelli usati da altri programmi di log; la lettura della risposta e' prudente
//! (un `<insert>0</insert>` senza errore si tratta come doppione, una risposta che non si capisce si riprova). HRDLOG.NET non ha una prova
//! documentata senza invio: «Prova» controlla solo che i dati ci siano.

use std::time::Duration;

use crate::upload::{Outcome, agent, network, short};

pub const URL: &str = "https://robot.hrdlog.net/NewEntry.aspx";

/// Attesa massima di una risposta: il server di HRDLOG.NET risponde in 0,5 s come in 30 s, con 20 s molti invii scadevano e restavano in coda.
pub const TIMEOUT: Duration = Duration::from_secs(45);

fn tag(body: &str, name: &str) -> Option<String> {
    let lower = body.to_ascii_lowercase();
    let open = format!("<{name}>");
    let close = format!("</{name}>");
    let start = lower.find(&open)? + open.len();
    let end = lower[start..].find(&close)? + start;
    Some(body[start..end].trim().to_string())
}

/// Come e' andato un invio.
pub fn read_reply(status: u16, body: &str) -> Outcome {
    read_reply_coded(status, body).0
}

/// Come [`read_reply`], con il codice stabile dell'esito e il valore `detail` per tradurlo nell'interfaccia:
/// - `hrdlog_sent`: QSO inserito (`detail` = quanti);
/// - `hrdlog_duplicate`: gia' presente (`detail` = testo di HRDLOG.NET, vuoto per `<insert>0</insert>`);
/// - `hrdlog_denied`: nominativo o codice di caricamento rifiutati (`detail` = testo di HRDLOG.NET); l'invio si ferma;
/// - `hrdlog_rejected`: QSO rifiutato con un errore di HRDLOG.NET (`detail` = il testo);
/// - `hrdlog_retry_http`: 408, 429 o 5xx (si riprova); `hrdlog_rejected_status`: ogni altro numero;
/// - `hrdlog_unreadable`: risposta che non si capisce (si riprova; `detail` = l'inizio della risposta).
pub fn read_reply_coded(status: u16, body: &str) -> (Outcome, &'static str, String) {
    if matches!(status, 408 | 429 | 500..=599) {
        return (Outcome::Retry(format!("HRDLOG.NET ha risposto {status}")), "hrdlog_retry_http", status.to_string());
    }
    if status != 200 {
        return (Outcome::Rejected(format!("risposta {status}")), "hrdlog_rejected_status", status.to_string());
    }
    if let Some(error) = tag(body, "error") {
        let reason = short(&error, 120);
        let lower = reason.to_lowercase();
        return if lower.contains("duplicat") || lower.contains("already") {
            (Outcome::Duplicate(reason.clone()), "hrdlog_duplicate", reason)
        } else if lower.contains("code") || lower.contains("token") || lower.contains("callsign") || lower.contains("auth") || lower.contains("user") {
            (Outcome::Blocked(format!("HRDLOG.NET ha rifiutato nominativo o codice ({reason})")), "hrdlog_denied", reason)
        } else {
            (Outcome::Rejected(reason.clone()), "hrdlog_rejected", reason)
        };
    }
    match tag(body, "insert").and_then(|n| n.parse::<u32>().ok()) {
        Some(0) => (Outcome::Duplicate("HRDLOG.NET non ha inserito il QSO (gia' presente)".into()), "hrdlog_duplicate", String::new()),
        Some(n) => (Outcome::Sent(format!("{n} QSO")), "hrdlog_sent", String::new()),
        None => {
            // l'inizio della risposta aiuta a capire cosa ha mandato HRDLOG.NET (pagina d'errore, manutenzione...)
            let start = short(body, 80);
            (Outcome::Retry(format!("risposta di HRDLOG.NET non leggibile ({start})")), "hrdlog_unreadable", start)
        }
    }
}

/// Invia un QSO (bloccante).
pub fn upload(url: &str, call: &str, code: &str, record: &str, timeout: Duration, user_agent: &str) -> Outcome {
    upload_coded(url, call, code, record, timeout, user_agent).0
}

/// Come [`upload`], con codice e `detail` dell'esito (vedi [`read_reply_coded`]); un errore di rete e' `hrdlog_retry_network` con la causa.
pub fn upload_coded(url: &str, call: &str, code: &str, record: &str, timeout: Duration, user_agent: &str) -> (Outcome, &'static str, String) {
    match agent(timeout, user_agent).post(url).send_form([("Callsign", call), ("Code", code), ("App", user_agent), ("ADIFData", record)]) {
        Ok(mut response) => {
            let status = response.status().as_u16();
            let text = response.body_mut().read_to_string().unwrap_or_default();
            read_reply_coded(status, &text)
        }
        Err(e) => {
            let outcome = network(&e);
            let cause = match &outcome {
                Outcome::Retry(m) => m.clone(),
                _ => String::new(),
            };
            (outcome, "hrdlog_retry_network", cause)
        }
    }
}

/// La prova: HRDLOG.NET non ha una verifica documentata senza invio, si controllano i dati.
pub fn check(call: &str, has_code: bool) -> Result<String, String> {
    if call.is_empty() {
        return Err("manca il nominativo del log".into());
    }
    if !has_code {
        return Err("manca il codice di caricamento".into());
    }
    Ok(format!("dati presenti per {call} (HRDLOG.NET non ha una prova senza invio: il codice si verifica al primo QSO)"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::{BufRead, BufReader, Read, Write}, net::TcpListener};

    #[test]
    fn waits_longer_than_the_generic_upload() {
        assert!(TIMEOUT > crate::upload::HTTP_TIMEOUT);
        assert_eq!(crate::Endpoints::default().hrdlog_timeout, TIMEOUT);
    }

    #[test]
    fn replies_are_read() {
        assert_eq!(read_reply(200, "<?xml version=\"1.0\"?><HRDLOG><insert>1</insert></HRDLOG>"), Outcome::Sent("1 QSO".into()));
        assert!(matches!(read_reply(200, "<insert>0</insert>"), Outcome::Duplicate(_)));
        assert!(matches!(read_reply(200, "<error>Invalid upload code</error>"), Outcome::Blocked(_)));
        assert!(matches!(read_reply(200, "<error>Duplicate QSO</error>"), Outcome::Duplicate(_)));
        assert!(matches!(read_reply(200, "<error>bad adif</error>"), Outcome::Rejected(_)));
        assert!(matches!(read_reply(503, ""), Outcome::Retry(_)));
        assert!(matches!(read_reply(200, "<html>"), Outcome::Retry(_)));
        assert_eq!(read_reply_coded(200, "<error>Invalid upload code</error>").1, "hrdlog_denied");
        assert_eq!(read_reply_coded(200, "<insert>1</insert>").1, "hrdlog_sent");
        assert_eq!(read_reply_coded(503, "").1, "hrdlog_retry_http");
        let (_, code, detail) = read_reply_coded(200, "<html><body>Service Unavailable</body></html>");
        assert_eq!((code, detail.as_str()), ("hrdlog_unreadable", "Service Unavailable"));
        assert!(check("IU3ABC", true).is_ok());
        assert!(check("IU3ABC", false).is_err());
    }

    #[test]
    fn the_form_reaches_a_fake_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/NewEntry.aspx", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut len = 0;
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
                if h == "\r\n" {
                    break;
                }
            }
            let mut body = vec![0; len];
            reader.read_exact(&mut body).unwrap();
            let reply = "<insert>1</insert>";
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
            String::from_utf8(body).unwrap()
        });
        let out = upload(&url, "IU3ABC", "abc123", "<CALL:6>IU3XYZ <EOR>", Duration::from_secs(5), "Aurora/test");
        assert_eq!(out, Outcome::Sent("1 QSO".into()));
        let form = server.join().unwrap();
        assert!(form.contains("Callsign=IU3ABC") && form.contains("Code=abc123") && form.contains("ADIFData="));
    }
}
