# Studio di fattibilita': SSTV digitale HamDRM (DSSTV) in Aurora

Richiesta: issue #164 (ON7KEC), approvata dal proprietario. Stato: solo studio, nessun codice.
Data: 2026-12-07.

Legenda delle fonti: **[letto]** = verificato oggi su sorgente o pagina indicata; **[ricordo]** = conoscenza
non verificata in questa sessione, da controllare prima di scrivere codice.

---

## 1. Licenze

### Cosa ho letto

| Sorgente | File letto (via `gh api`) | Intestazione |
|---|---|---|
| Dream (`Drm-tools/dream`) | `src/DrmReceiver.cpp`, `src/MDI/MDIRSCI.cpp`; licenza del repo: GPL-2.0 | GPL «version 2 of the License, or (at your option) any later version» **[letto]** |
| QSSTV (`ON4QZ/QSSTV`) | `src/main.cpp`, `src/drmrx/sourcedecoder.cpp` (J. Maes) | GPL «version 2 ... or (at your option) any later version» **[letto]**; il file di licenza del repo e' GPL-3.0 (testo, non clausola) **[letto]** |
| QSSTV, ricevitore DRM | `src/drmrx/drm.cpp`, `getofdm.cpp` (PA0MBO, M. Bos, 2009, pacchetto RXAMADRM, «implements ... get_ofdm_symbol MATLAB routine from diorama-1.1.1») | «under the terms of the GNU General Public License», **senza numero di versione** **[letto]** |
| QSSTV, ricevitore DRM | `src/drmrx/viterbi_decode.cpp` (T. Schorr, 2004) | GPL 2 o successive **[letto]** |
| QSSTV, ricevitore DRM | `src/drmrx/lubksb.cpp` (e per nome `ludcmp.cpp`, `nrutil.cpp`) | «(C) Copr. 1986-92 Numerical Recipes Software» **[letto]** -> **non e' software libero** |
| QSSTV, trasmettitore | `src/drmtx/common/DRMSignalIO.cpp` (V. Fischer, Cesco HB9TLK = codice Dream) | GPL 2 o successive **[letto]** |
| QSSTV, dipendenze | `src/qsstv.pro`: `PKGCONFIG += libopenjp2 fftw3 ...` | OpenJPEG (BSD-2) e FFTW **[letto]** |

### Verdetto

- **Dream**: GPL-2.0-o-successive -> compatibile con GPL-3.0. Si puo' derivare (tradurre in Rust) con i crediti.
- **QSSTV (parte di J. Maes)**: GPL-2.0-o-successive nelle intestazioni, distribuito sotto GPL-3 -> compatibile.
- **Parti PA0MBO (RXAMADRM)**: GPL senza versione. Per la GPL stessa (sez. 9 della v2 / 14 della v3) un programma
  che non indica la versione puo' essere usato sotto *qualunque* versione pubblicata: quindi compatibile con
  GPL-3.0. Accettabile, ma va dichiarato nei crediti.
- **Viterbi di T. Schorr**: GPL 2+ -> compatibile.
- **Numerical Recipes (`lubksb`, `ludcmp`, `nrutil`)**: **NON derivare**. Licenza proprietaria, incompatibile con la
  GPL. In Rust la decomposizione LU (o, meglio, la stima del canale che la usa) va scritta da zero o presa da un
  crate libero (es. `nalgebra`, Apache-2.0/MIT) — e' un pezzo piccolo.
- **Specifica ETSI ES 201 980**: e' una norma pubblica scaricabile gratis da etsi.org; implementare da norma non
  pone problemi di licenza **[ricordo]**.

Conclusione: **via libera** a derivare la logica da Dream e da QSSTV (Maes, PA0MBO, Schorr), con crediti in
`THIRD-PARTY-NOTICES.md`; **esclusi** i tre file Numerical Recipes.

### Come Aurora gestisce gia' i crediti [letto]
`THIRD-PARTY-NOTICES.md` ha una tabella «progetto | autore | cosa e dove»; per QSSTV oggi c'e' la riga:
schema del decodificatore SSTV, conversioni di colore e demodulatore (`core/crates/mode-sstv`: `decoder.rs`,
`color.rs`, `demod.rs`). Per HamDRM si aggiungerebbero righe per Dream (V. Fischer, A. Pollet e altri), QSSTV DRM
(J. Maes ON4QZ), RXAMADRM (M. Bos PA0MBO), Viterbi (T. Schorr), con i file Rust corrispondenti. Coerente con la
regola di progetto «crediti obbligatori, riferimenti lasciati com'e'».

---

## 2. Librerie Rust per JPEG2000

Dati da crates.io API e README GitHub, letti il 2026-12-07 **[letto]**:

| Crate | Versione | Licenza | Download | Decodifica | Codifica | C? | Nota |
|---|---|---|---|---|---|---|---|
| `hayro-jpeg2000` | 0.5.0 | MIT/Apache-2.0 | ~9,8 M | si | **no** | Rust puro | usato da tanti per i PDF, maturo in lettura |
| `openjp2` (Neopallium) | 0.7.2 | BSD-2-Clause | ~320 k | si | **si** | Rust puro (port di OpenJPEG, con strumenti di parita' col C) | candidato principale |
| `jpeg2k` (Neopallium) | 0.11.0 | MIT/Apache-2.0 | ~340 k | si | si | Rust puro (sopra `openjp2`, backend C rimosso) | API comoda, si integra con `image` |
| `j2k` (frames-sg) | 0.15.0 | MIT/Apache-2.0 | ~13 k | si | si | Rust puro (CUDA/Metal facoltativi) | giovane, aggiornato il 2026-12-03 |
| `dicom-toolkit-jpeg2000` | 0.5.0 | MIT/Apache-2.0 | ~48 k | si | si (orientato DICOM) | Rust puro | pensato per immagini mediche |
| `rusty_jpx` | 0.1.2 | Apache-2.0 | 276 | si | no | Rust puro | troppo giovane |
| `openjpeg-sys` | 1.0.12 | BSD-2 | ~460 k | si | si | **C** (OpenJPEG) | evitare: complica Windows/ARM64 |
| `jpeg2000` | 0.3.0 | **GPL-3.0** | 7 k | — | — | C | abbandonato (2019) |

Raccomandazione: **`jpeg2k` (o direttamente `openjp2`) in Rust puro, per ricevere e trasmettere**, senza
dipendenze C, quindi Windows, Linux x86-64 e ARM64 senza fatica. `hayro-jpeg2000` come alternativa solo per la
ricezione se `openjp2` desse problemi su file di EasyPal. Da verificare con file veri: interoperabilita' con i JP2
prodotti da EasyPal/QSSTV (profilo, livelli, codestream J2K vs contenitore JP2).

Nota: in HamDRM il carico e' **un file qualunque** (QSSTV/EasyPal mandano tipicamente JP2, ma anche JPG o altro)
**[ricordo, coerente con `SetPicFileName(ba,name,format)` letto in `drmtransmitter.cpp`]**; serve anche il JPEG
normale (crate `image`/`jpeg-decoder`, gia' puri Rust).

---

## 3. Specifica tecnica

### Cosa ho letto in QSSTV (`src/drmtx/drmtransmitter.cpp`) [letto]
- Robustezza: modo A, B oppure E (indice 0/1/altro).
- Occupazione spettrale: `SO_0` o `SO_1` (due larghezze di banda).
- Interleaver: lungo o corto.
- Modulazione MSC: 4-QAM, 16-QAM, 64-QAM (`CS_1_SM`, `CS_2_SM`, `CS_3_SM`).
- Protezione MSC: alta o normale (`iPartB` 0/1).
- Etichetta del servizio = nominativo.
- Durata: numero di trame x 0,4 s (trama DRM da 400 ms).
- Il ricevitore QSSTV contiene un codificatore Reed-Solomon (`reedsolomoncoder.h` incluso in `sourcedecoder.cpp`).

### Cosa ricordo (da verificare su ES 201 980 e su Dream) [ricordo]
- HamDRM e' un sottoinsieme ridotto di DRM (ETSI ES 201 980) adattato da Cesco HB9TLK: OFDM in banda audio,
  ~2,3 kHz (SO_1) o ~2,5 kHz, nella SSB; frequenza di campionamento 48 kHz (QSSTV ricampiona a 12 kHz in RX).
- Strati: OFDM con piloti di tempo/frequenza/guadagno -> FAC (canale di controllo, parametri della trasmissione)
  -> MSC; HamDRM **non** usa l'SDC del DRM broadcast (FAC ridotto con nominativo).
- Correzione d'errore: codifica convoluzionale con puncturing e decodifica Viterbi (MLC del DRM), interleaving di
  bit e di celle, dispersione energetica; CRC su FAC.
- Trasporto del file: MOT (Multimedia Object Transfer) a pacchetti; EasyPal aggiunge Reed-Solomon a livello di
  file (BSR = «bad segment report», in QSSTV `bsrform`) per ricostruire segmenti persi e chiedere ripetizioni.

### Verificato sui sorgenti il 2026-12-07 (primo blocco di `core/crates/mode-dsstv`) [letto]
Letti in QSSTV `src/drmtx/common` (Dream adattato) e `src/drmrx` (PA0MBO):
- Campionamento: il trasmettitore lavora a 48 kHz (`SOUNDCRD_SAMPLE_RATE`), il ricevitore a 12 kHz (misure
  `drmdefs.h` divise per quattro). Modo A: FFT 1152, guardia 1/9, 15 simboli; B: 1024, 1/4, 15; E: 640, 1/2,
  20. Ogni trama dura 400 ms in tutti e tre. In `drmdefs.h` `Tg_C = 64` e' un refuso (Ts_C - Tu_C = 80).
- Posizione nell'audio: la portante 0 sta a **350 Hz** (`SetCarOffset(350)` agisce sul modulatore OFDM; la
  riga successiva che rimette 6000 tocca solo una copia nel trasmettitore). Portanti: A 2..54 (SO_0) / 2..58
  (SO_1), B 1..45 / 1..51, E 1..29 / 1..31: segnale fra circa 400 e 2770 Hz.
- Non c'e' SDC; il FAC di HamDRM e' di **48 bit** (non 72), 45 celle 4-QAM, codice 3/5, interleaver t0 = 21,
  dispersione di energia prima della codifica (anche sul CRC; il ricevitore di PA0MBO la toglie in
  `msdhardfac.cpp` con la stessa sequenza), CRC-8 x^8+x^4+x^3+x^2+1. Campi: identita' della trama,
  banda (1 bit), interleaver, modo MSC (bit 4 + bit 9 «esteso» per il 4-QAM), protezione, dati, pacchetto,
  tre caratteri del nominativo da 7 bit per trama (9 caratteri in una supertrama), 9 bit a zero, CRC.
- Il modo di robustezza non e' nel FAC: il ricevitore lo riconosce dal segnale (rapporto della guardia).
- Interleaver dei bit: Dream calcola s come «bit piu' alto + 1», cioe' il doppio per lunghezze potenza di due;
  PA0MBO e la norma usano 2^ceil(log2). Coincidono sempre in HamDRM: FAC lungo 90 e MSC lungo 2 x celle per
  trama, mai potenza di due in nessun modo e banda (prova `interleaver_msc_mai_su_potenze_di_due`).
- Non letti: la norma ETSI ES 201 980 e il Dream originale (`Drm-tools/dream`); tutto e' verificato sulla copia
  HamDRM di QSSTV e sul ricevitore di PA0MBO. Le frequenze del par. 4 restano da confrontare col band plan.
- Il Reed-Solomon a livello di file e il BSR: letti nel terzo blocco (sotto).

### Verificato sui sorgenti il 2026-12-07 (secondo blocco: MSC e sincronismo) [letto]
Letti in QSSTV `src/drmtx/common`: `mlc/MLC.cpp`, `mlc/ChannelCode.cpp`, `mlc/ConvEncoder.cpp`, `mlc/QAMMapping.cpp`,
`mlc/BitInterleaver.cpp`, `tables/TableMLC.h`, `interleaver/SymbolInterleaver.{cpp,h}`, `interleaver/BlockInterleaver.cpp`; in
`src/drmrx`: `channeldecode.cpp`.
- HamDRM usa solo la parte B del MSC (N1 = 0, nessuna gerarchia, nessun VSPP). Bit per livello: RX * floor((2N - 12) / RY),
  parametro della coda 2N per tutti i livelli; ogni livello produce esattamente 2N bit in tutti i modi e bande (prova).
- Velocita': 4-QAM codice 6 (3/5); 16-QAM {2, 7} protezione 0, {4, 9} protezione 1; 64-QAM {0, 4, 9} e {2, 7, 10}
  (la protezione nel FAC e' un bit: le righe 3 e 4 di `iCodRateCombMSC64SM` non si usano). Uguali a `RatesSM16/64` di PA0MBO.
- Interleaver dei bit: 4-QAM t0 = 21; 16-QAM livello 0 t0 = 13, livello 1 t0 = 21; 64-QAM livello 0 nessuno, 1 t0 = 13, 2 t0 = 21.
- Mappatura: in ogni livello i bit pari vanno sull'asse reale, i dispari sull'immaginario; livello 0 nel bit alto dell'indice.
  La mappatura e' a partizione d'insiemi (non Gray): il livello 0 va deciso per primo, poi gli altri sapendo i bit decisi.
- Lunghezze del 4-QAM di PA0MBO (`L[1]` = 768/837, 537/627, 399/435 per A/B/E e SO_0/SO_1) ritrovate esattamente.
- Interleaver delle celle: tabella t0 = 5 sulle N celle della trama, profondita' 1 (corto) o 5 (lungo); la cella i della trama
  trasmessa viene dalla trama logica di (i mod D) trame prima. Le trame MSC sono fette consecutive di N celle lungo la
  supertrama, con le celle fittizie in fondo: non coincidono con le trame OFDM, serve l'allineamento alla supertrama (FAC).
- Sincronismo e stima del canale scritti da capo (nessun file di `drmrx` usato; `lubksb`, `ludcmp`, `nrutil` mai aperti).
- Non letti ancora: `datadecoding/DABMOT.cpp`, `MOTSlideShow.cpp`, `DataDecoder.cpp` (prossimo passo: MOT e pacchetti).

### Cosa va scritto da zero in Rust (stima onesta, uno sviluppatore esperto di DSP)

| Pezzo | Contenuto | Stima |
|---|---|---|
| Parametri e tabelle | modi A/B/E, SO_0/SO_1, piloti, tabelle mappatura celle (da norma + Dream) | 1–2 settimane |
| Modulatore TX | MSC/FAC -> QAM -> mappatura celle -> IFFT -> prefisso ciclico -> audio 48 kHz | 2 settimane |
| Codifica canale TX | convoluzionale, puncturing, interleaver, dispersione energetica, CRC | 1–2 settimane |
| Trasporto TX | MOT, segmentazione, Reed-Solomon a livello di file come EasyPal | 1–2 settimane |
| Sincronismo RX | rilevamento modo, tempo, frequenza (errore SSB fino a decine di Hz), campionamento | 3–4 settimane (la parte piu' difficile) |
| Stima canale ed equalizzazione RX | interpolazione dai piloti (senza Numerical Recipes) | 2 settimane |
| Decodifica RX | demappatura soft, deinterleaver, Viterbi, FAC, MSC | 2–3 settimane |
| Riassemblaggio RX | MOT, RS, BSR, immagine parziale, salvataggio | 1–2 settimane |
| Interoperabilita' | prove incrociate con QSSTV/EasyPal, correzioni | 2–4 settimane |
| Integrazione | API, interfaccia, otto lingue, Guida, Novita' | 1–2 settimane |

**Totale realistico: 4–6 mesi-persona**, con rischio di slittamento soprattutto su sincronismo e compatibilita'
con EasyPal (codice chiuso: il suo comportamento si verifica solo con registrazioni e, se serve, con REA).

---

## 4. Frequenze [ricordo, da confermare sul band plan IARU R1 dell'ARI gia' adottato dal progetto]

Il band plan IARU R1 indica centri di attivita' per «immagini» (SSTV/fax) in fonia; l'SSTV digitale usa le stesse
zone, spesso qualche kHz accanto all'analogico:
- 80 m: 3,735 MHz (centro immagini), DSSTV spesso 3,733
- 40 m: 7,165 MHz (centro immagini), DSSTV spesso 7,173
- 20 m: 14,230 MHz (centro immagini), analogico 14,230; DSSTV spesso 14,233
- 15 m: 21,340 MHz
- 10 m: 28,680 MHz
Sempre USB, modo «immagine» a larghezza ~2,5 kHz. Prima di metterle nell'elenco frequenze di Aurora vanno
confrontate con il band plan ARI di riferimento del progetto e con le pagine dei gruppi DSSTV.

---

## 5. Prove

Senza radio (tutte automatizzabili in `cargo test`, a un thread):
1. **Anello chiuso**: immagine -> TX Aurora -> audio in memoria -> RX Aurora -> stesso file bit per bit, per ogni
   combinazione modo/banda/QAM/protezione.
2. **Canale simulato**: rumore bianco a vari SNR, spostamento di frequenza (±50 Hz), deriva del clock (±100 ppm),
   multipath/Watterson semplice; misura del tasso di segmenti persi.
3. **Interoperabilita' con file WAV**: registrare QSSTV (Linux, libero) che trasmette su file/scheda virtuale,
   decodificare in Aurora; e viceversa WAV di Aurora decodificati da QSSTV. Questo e' il test decisivo.
4. **Registrazioni reali**: chiedere a ON7KEC WAV di trasmissioni EasyPal ricevute (allegati alla #164).
   Non ho trovato oggi un archivio pubblico di WAV HamDRM verificato **[non cercato a fondo]**.
5. Regressione: i test esistenti di `mode-sstv` non devono cambiare.

Con stazione vera (proprietario):
- ricezione di trasmissioni EasyPal/QSSTV reali su 20 m e 80 m (14,233 / 3,733);
- trasmissione verso un corrispondente con EasyPal (es. ON7KEC) e verifica dell'immagine ricevuta e del BSR;
- livelli audio e ALC (OFDM ha alto rapporto picco/medio: potenza ridotta, nessuna compressione);
- controllo che PTT e CAT rispettino le regole gia' in vigore (nessuna trasmissione senza operatore).

---

## 6. Piano a passi piccoli

1. **Nuovo crate `core/crates/mode-dsstv`** (non dentro `mode-sstv`, per tenerlo separato e opzionale):
   moduli `params`, `ofdm`, `coding`, `mot`, `tx`, `rx`, `image`. Edition 2024, niente `unwrap()`, errori `Result`.
2. Passo 1: tabelle + modulatore TX + anello chiuso con un demodulatore «ideale» (sincronismo noto).
3. Passo 2: codifica di canale e MOT; WAV di Aurora decodificato da QSSTV (prima prova di compatibilita').
4. Passo 3: ricevitore completo con sincronismo; decodifica di WAV di QSSTV/EasyPal.
5. Passo 4: JPEG2000 con `jpeg2k`/`openjp2` (Rust puro), JPEG con `image`; scelta qualita'/dimensione file.
6. Passo 5: API (`remote-api`): avvio/arresto RX, invio immagine, stato (modo, SNR, segmenti), immagini ricevute;
   eventi verso l'interfaccia come per l'SSTV analogico.
7. Passo 6: interfaccia (`app/`): scheda DSSTV accanto all'SSTV, scelta modo (A/B/E, banda, QAM, protezione),
   barra dei segmenti, galleria; solo PC (il telefono resta semplice).
8. Passo 7: testi in it/en/de/fr/es/pt nelle tabelle + nl nel dizionario; Guida e Novita'; crediti in
   `THIRD-PARTY-NOTICES.md`; frequenze nell'elenco.
9. Passo 8: BSR (richiesta di ripetizione dei segmenti persi) come ultima cosa: e' cio' che rende utile il modo
   con EasyPal, ma e' il protocollo meno documentato.

### Rischi
- **Compatibilita' con EasyPal** (chiuso): dettagli di MOT/RS/BSR noti solo tramite QSSTV; rischio alto.
- **Sincronismo e stima del canale**: lavoro DSP delicato; senza registrazioni reali si rischia un modo che
  funziona solo in laboratorio.
- **JPEG2000**: crate in Rust puro ancora giovani in codifica; possibili differenze di profilo con EasyPal.
- **Licenze**: evitare con cura i file Numerical Recipes di QSSTV; tutto il resto e' compatibile.
- **Tempo**: 4–6 mesi-persona; conviene pubblicare prima la sola ricezione (passi 1–4) come anteprima.

### Raccomandazione
Fattibile e legalmente pulito. Procedere **prima con la sola ricezione** (decodifica di WAV QSSTV/EasyPal), poi la
trasmissione, poi il BSR. Chiedere subito a ON7KEC registrazioni WAV di trasmissioni EasyPal.

### Terzo blocco: trasporto, file e ricezione a flusso (2026-12-07) [letto e provato]
Letti in QSSTV: `drmtx/common/datadecoding/DataDecoder.cpp` e `DABMOT.cpp` (Dream, GPL-2+), `drmrx/sourcedecoder.cpp`
e `crc16_bytewise.cpp` (Maes GPL-2+, Schorr GPL-2+), `utils/reedsolomoncoder.cpp` e `drmtx/drmtx.cpp` (senza
intestazione: GPL-3 del repository), `utils/rs.cpp` (Phil Karn, «GNU public license» senza versione: vale qualunque
versione, quindi anche la 3). Crediti in `THIRD-PARTY-NOTICES.md`.
- **Pacchetti** (`packet.rs`): un pacchetto per trama logica, `input_bits/8` byte (intestazione, dati, CRC-16
  X.25 con complemento, verificato con «123456789» = 0xD64E e con il controllo di PA0MBO). Dream scrive i byte utili
  del pacchetto riempito in 8 bit: oltre 255 resta il byte basso (anche QSSTV legge solo quello); Aurora scrive come
  Dream e in ricezione sceglie la lunghezza n + 256k che fa tornare il CRC del gruppo.
- **MOT** (`mot.rs`): segmento del corpo = byte del pacchetto - 14 (un segmento per trama); intestazione a 98
  byte per segmento, ContentName per ultimo (il ricevitore di QSSTV legge il parametro PLI=3 male e prende il nome
  fino in fondo: va per ultimo); identificativo di trasporto dal nome (xor e somma, `<= 2` -> `+ lunghezza`); ordine di
  invio di QSSTV (run-in 24, intestazione ogni 50, run-out 10). Nella ripetizione dei segmenti Dream usa un contatore
  fermo per l'intestazione: qui ogni 30.
- **Reed-Solomon** (`rs.rs`): RS(255, 224/192/160/128), GF(256) 0x11D, B0 = 1; il blocco [dati, parita'] e' una
  rotazione ciclica della parola del codificatore di Karn, quindi valida per il suo decodificatore. Intestazione di 7
  byte; QSSTV calcola la misura del file con `blocchi*k - eccedenza`, giusta solo in certi casi (poi taglia): qui si
  ricava la sola misura coerente con eccedenza e blocchi (provato a tutte le misure di confine).
- **BSR** (`bsr.rs`): formato di `storeBSR`/`processFIX`; QSSTV chiude una serie con il numero successivo (chiede
  segmenti in piu'), Aurora scrive l'ultimo della serie; il lettore accetta entrambe le forme.
- **JPEG2000** (`image.rs`): `openjp2` 0.7.2 senza funzioni predefinite: nessun codice C, nessuno script di
  compilazione, niente `rayon` (`cargo tree` verificato). Codifica JP2 a tre strati (9/7, MCT), decodifica non
  stretta con limiti (4096 px, 256 MB): un file tagliato a meta' da' ancora l'immagine (PSNR > 18 dB nella prova).
- **Ricezione a flusso** (`stream.rs`, nostro): banda base a blocchi uguale campione per campione a quella del blocco
  intero; aggancio su 3 s con `rx::acquire`; poi per ogni supertrama campioni presi con interpolazione cubica a passo
  variabile e oscillatore a fase assoluta, errore di tempo e residuo di frequenza dalla guardia, anello
  proporzionale-integrale sul passo; stima del canale con una trama di contesto prima e dopo; ritorno alla ricerca
  dopo due supertrame senza FAC o se cambiano i parametri; file completi e immagine (anche parziale per i file senza RS).
- **Prove** (`tests/catena_file.rs`, ricevitore a flusso con blocchi di misura casuale): immagine -> JP2 -> `.rs2` ->
  audio con eco 1 ms, +23 Hz, deriva da -100 a +200 ppm, 18 dB -> file identico byte per byte; trasmissione di 55 s con
  deriva da -700 a +700 ppm, eco, +61 Hz, 16 dB; trame perse ricostruite dal RS; troppe trame perse -> BSR con i
  segmenti giusti -> ripetizione dei soli segmenti -> file completo; due trasmissioni separate da 5 s su frequenze
  diverse -> due file con riaggancio. Anche il ricevitore a blocco unico regge la deriva variabile provata (guardia
  larga del modo B): il vantaggio del flusso e' la memoria limitata, i blocchi e il riaggancio.
- **Non fatto / rischi**: nessun file vero di EasyPal/QSSTV (MOT, RS e BSR provati contro se stessi e contro il codice
  letto); profilo JPEG2000 di EasyPal non verificato; inseguimento non provato con evanescenza ne' con frequenza che
  cambia durante la trasmissione; la decodifica RS si ritenta a ogni supertrama (costo con file grandi).

### Quarto blocco: trasmissione vera (2026-12-07, `tx.rs`) [letto e provato]
Letti in QSSTV `drmtx/common/util/Utilities.cpp` (`CDRMBandpassFilt`, V. Fischer, GPL-2+),
`drmtx/common/matlib/MatlibSigProToolbox.cpp` (`FirLP`, `Nuttallwin`) e `drmtx/common/DRMSignalIO.cpp`.
- **Filtro di Dream**: sinc a finestra di Nuttall lungo un simbolo, banda `rBPFiltBW` a due lati, spostato col coseno,
  applicato con la FFT. In QSSTV `BPFilter` e' solo inizializzato e mai applicato **[letto]**: il trasmettitore
  radioamatoriale di QSSTV non filtra, Aurora si'. La tabella SO_0 di PA0MBO (450-2450 Hz) taglierebbe le ultime
  portanti di A (2600 Hz) ed E (2525 Hz): i bordi si ricavano dalle portanti vere (`bandpass_edges_hz`: portanti
  estreme + mezza spaziatura + 4 righe della finestra + 25 Hz, sempre sotto 3,1 kHz); coseno centrato, guadagno 1.
  Che `Sinc` di matlib sia sin(pi x)/(pi x) come in Matlab e' **[ricordo]** (la definizione non e' nei file letti).
- **Cresta**: taglio del modulo dell'inviluppo complesso di ogni simbolo e ripulitura delle portanti non usate
  (quattro giri), poi passa-banda, guadagno fisso (soglia di taglio = 0,8 del picco) e limite di sicurezza a `peak`
  con contatore (nelle prove sempre zero). Cresta di fabbrica 7/8/9,5 dB per 4/16/64-QAM. Misure: cresta reale da
  12-14 dB a 8,3-10,1 dB, MER del MSC dopo il taglio 17,8 / 21,7 / 29,4 dB; potenza fuori banda (oltre i bordi +-300 Hz)
  da circa -27 dB senza filtro (salti fra i simboli) a meno di -110 dB col filtro; valore efficace uguale in tutti i
  modi a parita' di cresta (normalizzazione con la potenza media per simbolo, come `rAvPowPerSymbol` di Dream).
- **API per il collegamento** (commento di modulo in `core/crates/mode-dsstv/src/tx.rs`):
  - `TxConfig` (robustezza, banda, interleaver, QAM, protezione, nominativo, `rs: Option<RsType>`, `passes`,
    `run_in`/`run_out`, `crest_db`, `peak`, `bandpass`; `Default` = B, SO_1, corto, 16-QAM, RS2, 24/10, picco 0,8);
  - `estimate_seconds(&cfg, nome, byte)` durata senza codificare; `cfg.bits_per_second()`;
  - `TxPlan::from_image(&cfg, "IU3ABC", &RgbImage, &ImageLimits)`: riduce alla misura massima (media delle aree),
    cerca la compressione JPEG2000 sulla durata misurata (ricerca binaria sui byte, al massimo 8 codifiche per misura,
    poi misura ridotta di un quarto fino a quattro volte), `TxError::TooLong` se non entra; `TxPlan::from_file` per
    file qualunque; `seconds()`/`total_samples()` esatti, filtro compreso; `image()` misura e JP2 scelti;
  - `plan.start()` -> `TxStream`: `next_block()` (un simbolo OFDM, 20-27 ms) o `fill(&mut [f32])` di qualunque
    misura, `progress()`, `clamped()`; interrompere = lasciar cadere il generatore; audio 48 kHz mono in `[-peak, peak]`;
  - uscita a 12 kHz (tratto `DigitalBackend`): dopo il passa-banda basta un campione ogni quattro;
  - `plan.repeat(testo_bsr)`: soli segmenti chiesti, stessi byte e parametri, run-in/out al massimo 8/4; rifiuta
    BSR con altro identificativo di trasporto o altra misura dei segmenti (`bsr::Request.segment_size`, nuovo).
- **Prove** (`tests/catena_tx.rs`, `tx::tests`): immagine 120x90 -> piano in 30 s (64x48) -> generatore a blocchi
  casuali -> eco, sintonia, rumore -> ricevitore a flusso -> JP2 identico per A/SO_0/4-QAM 12 dB, B/SO_1/16-QAM 18 dB,
  E/SO_1/64-QAM 26 dB; spettro, cresta, livello e lettura senza errori del 64-QAM limitato; tre secondi di silenzio ->
  BSR -> nuovo invio -> file completo; due passate richiudono lo stesso buco senza BSR; durata stimata = durata vera.
- **Rischi**: soglie di cresta scelte sulle prove sintetiche (da verificare con un trasmettitore vero: ALC e
  compressori della radio); niente prove con evanescenza; la scelta della compressione dipende da `layer_rate` di
  openjp2 (approssimato, compensato dalla misura).

### Quinto blocco: adattatore del servizio (2026-12-07, crate `sstv-hamdrm`) [provato]
- **Dove**: crate a parte (`core/crates/sstv-hamdrm`, dipende da `mode-sstv` e `mode-dsstv`), installato in
  `core/crates/aurora/src/lib.rs` con `sstv.set_digital_backend(Box::new(HamDrmBackend::new()))`. `mode-dsstv` non e' toccato.
- **12 -> 48 kHz**: tre zeri fra due campioni e guadagno 4. Il ricevitore non ha un ingresso pubblico a 12 kHz; il suo
  primo stadio (`stream::Baseband`, 511 prese Blackman, banda 150-3050 Hz audio) fa da filtro d'interpolazione: le
  immagini cadono sopra 6 kHz, nella banda oscura. **48 -> 12 kHz**: un campione ogni quattro, passa-banda acceso.
- **Trasmissione**: `TxConfig` di fabbrica (16-QAM, corto, RS2, run-in/out 24/10) con robustezza e banda delle
  impostazioni, `ImageLimits` con 120 s (non c'e' una scelta del tempo nelle impostazioni; sotto i 330 s della catena di
  Aurora); nome del file `NOMINATIVO_ssssss.jp2` diverso a ogni invio (l'identificativo di trasporto nasce dal nome);
  senza nominativo della stazione la trasmissione si rifiuta (serve al FAC). L'onda si calcola tutta e parte con
  `start_wave` del servizio: stessa catena, PTT, Abilita Tx (`check_tx_allowed`), Stop e avanzamento dell'analogico.
  Il BSR si trasmette come file `bsr.bin` senza RS.
- **Ricezione**: eventi dal confronto dello stato fra un blocco e l'altro; qualita' = pacchetti buoni sui pacchetti dall'ultimo
  avanzamento (media mobile); alla perdita dell'aggancio con il file incompleto: immagine parziale (solo file senza RS,
  quindi di rado con RS2) e `Incomplete` con i segmenti mancanti e il testo BSR. Un `bsr.bin` ricevuto si annota nel registro.
- **Lock**: `snapshot()` legge le disponibilita' da variabili atomiche; la codifica usa un `DigitalEncoder` preso con un
  lock breve. Il mutex del ricevitore lo tiene solo il thread di ricezione.
- **Prove** (`cargo test -j 2 -p sstv-hamdrm -- --test-threads=1`): anello trasmissione -> 16 dB di rumore -> servizio ->
  immagine `hamdrm` completa in cronologia col nominativo; tre secondi persi -> segmenti mancanti, BSR pronto e trasmesso;
  in `mode-sstv` lo stato che risponde in meno di 100 ms con il ricevitore fermo in un calcolo.
- **Manca**: ripetizione dei segmenti chiesti da un BSR ricevuto (`TxPlan::repeat` c'e', serve un comando dell'operatore
  nella pagina); scelta del tempo massimo e del QAM nelle impostazioni; prove in aria con EasyPal e QSSTV.

### Prima prova con registrazioni vere (2026-12-07) [provato]

Due registrazioni fatte in radio da un radioamatore (WAV mono 16 bit a 44,1 kHz, circa 249 e 255 s, trasmissioni
normali di una foto ciascuna). I file restano fuori dal repository; gli output in una cartella di prova locale.

- **Strumenti**: `mode_dsstv::resample::Resampler` (polifase razionale, sinc con finestra di Kaiser, 44,1 -> 48 kHz =
  160/147, prova del tono a oltre 60 dB) e l'esempio `cargo run -j 2 --release -p mode-dsstv --example prova_wav --
  <file.wav> <cartella>` (stato ogni secondo, file ricevuti, immagine PPM).
- **Spettro**: segnale continuo per tutta la durata, occupato da circa 350 a 2500 Hz, con i piloti di frequenza
  visibili circa 25-28 Hz sotto i valori nominali (sintonia del ricevitore); ronzio di rete a 50 Hz e armoniche, pendenza
  di circa 8 dB verso gli acuti. E' HamDRM, non c'e' traccia del modo «ibrido» (rimando a un server) in questi due file.
- **Ricevitore a flusso**: aggancio dopo 3 s alla prima finestra, un solo aggancio per file (nessuna perdita fino alla
  fine del segnale); FAC: modo B, SO_0, nominativo presente (qui IU3ABC); oggetti MOT `.rs4` (Reed-Solomon 4) di 597
  segmenti, nome con data e titolo come li scrive EasyPal/QSSTV.
  - file 1: trame buone/cattive circa 392/219 a fine registrazione; file `.jp2` di 15800 byte ricostruito dal
    Reed-Solomon a 211 s con circa 320 segmenti su 597; immagine 720x480 corretta.
  - file 2: 557/63; file di 15831 byte ricostruito a 133 s; immagine 856x480 corretta.
- **Cosa non torna**: la deriva stimata (`clock_ppm`) oscilla fra circa -250 e +300 ppm nel giro di pochi secondi,
  troppo per una scheda audio vera: l'anello di tempo e' rumoroso (guadagni da rivedere su segnali veri, con la media
  come fa Dream). Nel file 1 quasi due trame su cinque hanno il CRC sbagliato: non si e' ancora capito se per il
  canale (evanescenze) o per l'inseguimento; il Reed-Solomon le copre. MER non misurato (lo stato non lo espone).
- **Non provato**: modo ibrido, modi A ed E, SO_1, interleaver lungo, 64-QAM, file non JPEG2000, BSR verso EasyPal.

---

## Fonti
- https://github.com/Drm-tools/dream — `src/DrmReceiver.cpp`, `src/MDI/MDIRSCI.cpp`, licenza del repo **[letto]**
- https://github.com/ON4QZ/QSSTV — `src/main.cpp`, `src/qsstv.pro`, `src/drmrx/{drm,getofdm,sourcedecoder,lubksb,viterbi_decode}.cpp`,
  `src/drmtx/drmtransmitter.cpp`, `src/drmtx/common/DRMSignalIO.cpp`, elenchi `src/drmrx`, `src/drmtx` **[letto]**
- https://github.com/xdsopl/qsstv — non letto in dettaglio (fork con la stessa base)
- crates.io API: `hayro-jpeg2000`, `openjp2`, `jpeg2k`, `j2k`, `dicom-toolkit-jpeg2000`, `rusty_jpx`, `openjpeg-sys`, `jpeg2000`, `jp2k` **[letto]**
- README: https://github.com/Neopallium/openjp2, https://github.com/Neopallium/jpeg2k, https://github.com/frames-sg/j2k **[letto]**
- ETSI ES 201 980 (DRM), band plan IARU R1 **[ricordo, non riletti oggi]**
- Repository Aurora: `AGENTS.md`, `THIRD-PARTY-NOTICES.md`, elenco `core/crates` **[letto]**
