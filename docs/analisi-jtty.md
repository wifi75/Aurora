# JTTY di WSJT-X 3.3.0: analisi e piano per Aurora

Fonte: sorgenti di WSJT-X, tag `v3.3.0-beta8` (cartelle `lib/jtty`, `doc/user_guide/en/jtty.adoc`) e differenze fino al tag `v3.3.0-beta11` (pulsanti di stile, prefisso MyCall, etichette dei nominativi sulla cascata). Il programma di riferimento e' solo WSJT-X. Il codice di Aurora che ne deriva e' GPL 3 e va nei crediti come gli altri modi.

## Cos'e'

Modo da tastiera a tastiera, per scambi veloci in stile RTTY (contest, chiacchierata). Non ha periodi T/R: si trasmette quando si preme il PTT e per quanto c'e' da dire; a riposo si resta in ricezione. Ogni trasmissione e' una o piu' «trame» da 1,888 s. Il testo e' libero (lettere, cifre, spazio, punteggiatura) ma la codifica e' ottimizzata per i messaggi brevi dei contest. Rispetto all'RTTY a 45,45 baud ha molta piu' sensibilita' e molti meno errori.

## Trama e onda

- 4-GFSK, 31,25 baud (12000/384 campioni per simbolo, `nsps = 384`), distanza tra i toni 31,25 Hz, BT = 2,0; banda occupata (99 %) 127 Hz. La frequenza del segnale e' quella del tono piu' basso (tono 0).
- Una trama = 13 simboli di sincronismo `is13 = [0,2,2,3,0,0,3,2,1,3,1,2,0]` + 46 simboli di dati = 59 simboli (59 x 384 / 12000 = 1,888 s). Le trame si concatenano senza pause; la fase e' continua, le rampe di `nsps/8` campioni (coseno rialzato) stanno solo all'inizio e alla fine dell'intera trasmissione.
- Carico utile di una trama: 34 bit (32 di grammatica, bit 33 riservato = 0, bit 34 = fine messaggio EOM). Si aggiunge un CRC a 12 bit (polinomio `0x80F`, registro iniziale 0, MSB per primo, sui 34 bit) = 46 bit. Codice convoluzionale tail-biting, rate 1/2, K = 10, generatori ottali 1167 e 1545: 92 bit codificati = 46 simboli da 2 bit. Mappa Gray 00/01/11/10 -> toni 0/1/2/3. Il registro parte precaricato con gli ultimi 9 bit del blocco (tail-biting).
- Fino a 16 trame per messaggio. Con il PTT acceso e niente da dire si trasmettono trame «diddle» (riempitivo) per tenere il sincronismo; dopo circa un minuto di solo diddle il PTT cade da solo.

## Grammatica dei 32 bit (atomi)

Specifica completa in `lib/jtty/jtty_source_encoding.txt`. In sintesi, con `i2` = bit 31-32:

| i2 | contenuto |
| --- | --- |
| 0, 1 | nominativo da 28 bit (come `pack28` standard, senza `/`, senza Q iniziale) + `n2` (2 bit): `CQ x CQ`, `x`, `TU x CQ`, `x TU`, `x AGN?`, `TU NOW x`; 1.2 e 1.3 non validi |
| 2 | STRUCT30: corpo 27 bit + famiglia 3 bit: numerici (SERIAL, zone CQ/ITU, AGE, POWER, CHECK, anno di licenza, generico), localita' (stato, sezione, prefisso, QTH, codice), coppie (zona+localita', classe+sezione Field Day), numero+ora UTC, controllo (18 frasi: `AGN?`, `TU`, `QRZ?`...) e GRID4 |
| 3 | TEXT5: cinque caratteri da 6 bit, alfabeto `0-9A-Z +-./?!"#$%,&*()_'=[]{}<>|:;` |

Validita' dopo FEC e CRC: parola a 32 bit tutta zero non valida, campi riservati diversi da zero, tipi/famiglie/enumerazioni non assegnati e campi fuori campo scartano la trama prima di mostrarla. Il testo visualizzato e' la resa canonica degli atomi (ogni atomo strutturato porta uno spazio finale implicito, TEXT5 si accoda cosi' com'e', l'ultimo riempimento si toglie, visualizzazione troncata a 80 caratteri).

Trasmissione: il testo si normalizza (maiuscolo, spazi singoli, caratteri non ammessi = `#`) e un programma dinamico sulle posizioni sceglie la combinazione di atomi con il minor numero di trame che renda esattamente lo stesso testo (candidati: nominativi, frasi di controllo, numeri, GRID4, `599 <localita'>`, classe+sezione; ex aequo: atomo strutturato, poi span piu' lungo). Profili di scambio: sconosciuto, Field Day, RTTY Roundup (solo il terzo normalizza i seriali dopo `599`).

## Ricezione

Pipeline di `jtty_decode.f90`: segnale a 12 kHz -> analitico a 6 kHz (`ana64a`); ricerca del sincronismo a passi di un quarto di trama, correlando l'onda dei 13 simboli di sync e prendendo il picco nello spettro (FFT da 8192 a 6 kHz, 0,73 Hz); si accetta con piu' di 6 toni di sync giusti su 13 e SNR > 4,6; correlazione complessa dei 46 simboli con i 4 toni; decodifica tail-biting. WSJT-X usa una «scala» di decodificatori a lista (blocchi coerenti da 1, 2, 4 simboli, poi mezzo simbolo, 4 ipotesi, 2 passate circolari), filtrata da bit riservato, CRC e validita' della grammatica; un ricevitore continuo (`jtty_mdecode.f90`, 1686 righe) ricostruisce i messaggi trama per trama, fonde le trame adiacenti, sottrae i segnali decodificati e segue piu' stazioni in parallelo.

## Interfaccia (beta 8-11)

- Casella «Tx message» a scrittura libera, F9 = PTT, Esc = ferma e svuota, Invio manda il messaggio successivo. Testo: normale (modificabile), grigio (impegnato), giallo (gia' trasmesso, trama per trama). Etichetta con le trame inviate/totali; indicatore Tx (rosso), Diddle (arancio), Tx -> Rx (rosa), Rx (verde).
- 16 macro (F1-F8 e Maiusc+F1-F8) in insiemi: **Run**, **S&P**, **Chat** e propri. Pulsanti di stile Run / S&P / Chat (beta 8-11) al posto del menu. Segnaposto: `%M` mio nominativo, `%H` suo, `%Q` il prossimo, `%E` scambio del contest, `%N` seriale, `%G` locatore, `%R` rapporto, `%[` PTT on, `%]` invia tutto e PTT off, `%L` registra e avanza il seriale.
- Chat con prefisso MyCall facoltativo: all'inizio di ogni «giro» il testo che non nomina gia' la stazione parte con `MYCALL: `; il prefisso si da' una volta per giro (si riarma con PTT on o svuotando la casella; ogni invio con Invio fuori dal PTT e' un giro a se').
- Due riquadri di testo (tutte le decodifiche; frequenza QSO entro la tolleranza + proprie trasmissioni): ogni messaggio su una riga con l'ora UTC, che cresce trama per trama. Doppio clic su un nominativo = DX Call; Maiusc+doppio clic = scambio ricevuto; Ctrl+doppio clic = «Call next».
- Etichette dei nominativi sulla cascata: una fascia alta 32 px sopra lo spettro con due righe. Solo due forme danno un'etichetta: `CQ [DX] CALL ...` (primo nominativo dopo CQ) e `CALL: testo` (nominativo davanti ai due punti); un nominativo conta solo quando segue una parola o il messaggio ha smesso di crescere. Nominativo = 3-11 caratteri `A-Z 0-9 /` con almeno una cifra e una lettera, non un locatore a 4 caratteri ne' banda/potenza/rapporto. Priorita' Me (messaggio che nomina me) > Own (mia trasmissione) > Cq > Altri, a pari classe per prima comparsa; una etichetta per nominativo (la decodifica piu' recente); sparisce 60 s dopo l'ultimo aggiornamento; collocazione in due righe senza sovrapposizioni (spazio 4 px). Centro dell'etichetta = frequenza + 1,5 x 31,25 Hz. Clic sull'etichetta = frequenza Rx sul segnale e DX Call; opzionalmente anche la frequenza Tx; Maiusc+clic solo la frequenza.

## Cosa Aurora ha gia'

- `core/crates/jt`: modi JT65/JT9/JT4/Q65/MSK144/FST4/WSPR con FFT (`rustfft`), conversione a 6 kHz, onda GFSK (`ft8::modem::gfsk_pulse`), `pack28` dei nominativi standard (`ft8::message::pack28_standard` / `unpack28_standard`). Qui va il modulo `jt::jtty`.
- `core/crates/mode-digi`: RTTY e PSK a tastiera (testo continuo, macro, cascata) da cui riprendere il filo tastiera -> trasmissione e testo in ricezione.
- `engine-native` e `qso-native`: il motore e' a periodi (`Mode` con `slot`); JTTY e' asincrono e non va forzato nei periodi: va agganciato come i modi da tastiera.
- Cascata e etichette: la cascata WebGPU/WebGL2 dell'app, in `app/src`.

Non esiste un compilatore Fortran su questa macchina: i vettori di riferimento sono i 10 vettori a 34 bit della specifica (`jtty_source_encoding.txt`) e il file di prova di WSJT-X `samples/JTTY/261105_101915_567.wav`, decodificato dal ricevitore Rust (CRC, tail-biting, sincronismo, mappa dei toni e GFSK si controllano cosi' dall'inizio alla fine). Le prove di solo andata-e-ritorno da sole non bastano a provare la compatibilita'.

## Piano (passi atomici)

1. Questo documento.
2. Codec dei 32 bit (`jt::jtty::source`): atomi, pack/unpack con tutte le validita', resa canonica; prove sui vettori della specifica.
3. Impacchettatore dinamico del testo (profilo sconosciuto; poi Field Day e RTTY Roundup).
4. CRC-12 e codificatore TBCC; toni di una trama.
5. Onda 4-GFSK a piu' trame, concatenate in fase continua.
6. Ricevitore: sincronismo, correlazioni coerenti, WAVA a lista, controllo della grammatica; prova sul file reale. Sensibilita' ulteriore (scala coerente 1-2-4 e mezzo simbolo, fusione delle trame, sottrazione, piu' stazioni) in un secondo tempo.
7. Motore: modo da tastiera asincrono (coda del testo, diddle, PTT, ricezione continua a quarti di trama), eventi di testo verso l'interfaccia.
8. Interfaccia: casella Tx, macro Run / S&P / Chat, prefisso MyCall, riquadri di ricezione, doppio clic.
9. Etichette dei nominativi sulla cascata (regole sopra), clic che imposta DX Call e, a scelta, la frequenza Tx.
10. Guida, Novita', traduzioni (it, en, de, fr, es, pt, nl, ru), crediti, CHANGELOG, `docs/ripresa.md`.

Stato: vedi `docs/ripresa.md` (voce «JTTY»).

## Stato (2026-12-04)
Fatti tutti i passi del piano: codec, impacchettatore, CRC/TBCC, onda, ricezione, modo nel motore, interfaccia (modo tra i testuali, pulsanti Run / S&P / Chat, prefisso MyCall, righe di ricezione con l'ora, etichette dei nominativi sulla cascata con clic), Guida, crediti e traduzioni. Il ricevitore e' una versione semplificata: manca la scala di decodifica coerente a 1/2/4 simboli e la sottrazione del segnale decodificato. Da provare in onda.

### Limiti noti dopo la revisione
- La decodifica del ricevitore a flusso gira in un thread a parte (`jtty-decode`): se non tiene il passo, i blocchi vecchi si saltano e un avviso (al massimo uno ogni 30 s) lo dice.
- Il trasmettitore a flusso rigenera l'onda dell'intera trasmissione a ogni pezzo da 60 caratteri (costo quadratico con testi molto lunghi senza pause): l'onda e' una sola a fase continua e il filtro gaussiano copre tre simboli, quindi generare solo i toni nuovi richiede di portare la fase e il contorno fra un pezzo e l'altro. Alla prima pausa di battitura (`idle`) il testo si chiude e il costo riparte da zero; da fare solo se serve.
