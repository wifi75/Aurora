# SNR FT8: Aurora (stile JTDX) contro WSJT-X (#207)

Riferimento: WSJT-X 3.3.0-beta6, `lib/ft8/ft8b.f90` righe 480-502 e `lib/ft8_decode.f90` riga 298 (sorgenti del tag in `D:\MCP-Server\wsjtx-3.3.0-beta6\sorgenti`). Nel `jt9.exe` della stessa versione ci sono le costanti float 3.0e6 e 27.0 (ricerca di byte); REA non era collegato, decompilazione non fatta.

## Formule

WSJT-X (passata normale, `nagain` falso):

    xsig  = somma_i s8(tono_i, i)^2                      (79 simboli)
    xbase = 10^((sbase(f1/3.125) - 40)/10)               (linea di base dello spettro, sync8/get_spectrum_baseline)
    SNR   = 10 log10( max(xsig/(xbase*3e6) - 1 ; 0.001 se <=0.1) ) - 27,  minimo -25,  nint
    (con nagain vero: denominatore = somma dei bin "opposti" mod(tono+4,7), non la linea di base)

Aurora `jtdx_snr` (`core/crates/ft8/src/filters.rs`):

    r_i   = xsig_i / media(altri 7 bin del simbolo i)    (1.01 se il rumore supera il segnale)
    SNR   = 10 log10( media(r_i) - 1 ) - 26.5, poi espansione sopra +7, correzione sotto -17, minimo -23/-24

## Dove nasce la differenza

Il denominatore. WSJT-X divide per il rumore di fondo dello spettro, che non contiene il segnale: la scala resta lineare anche a +20 dB. Aurora divide per gli altri 7 bin dello stesso simbolo, che a segnale forte contengono la dispersione del segnale stesso (finestra rettangolare, errori di frequenza/tempo, fading): il rapporto satura verso 1/L e l'SNR si schiaccia. L'espansione sopra +7 di JTDX non viene quasi mai raggiunta.

## Esempio (rapporto vero per bin rho, dispersione supposta L = 1% del segnale in ogni altro bin)

| WSJT-X | rho (dB) | Aurora |
|---|---|---|
| -20 | 7 | -21 (circa -20.6) |
| -10 | 17 | -11 |
| -5 | 22 | -9 |
| 0 | 27 | -7 |
| +10 | 37 | -7 |

Il valore di L e' un'ipotesi (dipende da deriva e fading): conta l'andamento, cioe' il tetto intorno a -7/-5 dB riferito da F5DQK.

## Opzione «SNR come WSJT-X» (realizzata il 2026-12-15: `ft8/src/snr.rs`, voce `SnrWsjtx`; sotto le note di partenza)

- Serve la linea di base: porting di `get_spectrum_baseline` (in `sync8`) nel crate `ft8` (oggi non esiste, vedi nota in `a7.rs`), passata fino a `decode.rs` righe 1228 e 1290; nuova funzione `wsjtx_snr(xsig, xbase)`.
- `jtdx_snr` resta per i filtri: `MessageCheck.snr` e soglie in `filters.rs` (-20.5, -19, -10 in `grid_is_false`) sono tarate sulla scala JTDX. Cambiare solo `Decoded.snr_db`.
- Il rapporto trasmesso nel QSO deriva dal valore mostrato: con l'opzione accesa diventa quello WSJT-X (coerente con chi vede l'utente), va verificato in `engine-native` che lista, rapporto inviato e log usino lo stesso numero.
- FT4 (`ft4/src/decode.rs` 399) e' gia' la formula WSJT-X (`10log10(snr)-14.8`, minimo -21): nessuna modifica.
- a7/a8 hanno stime proprie: da allineare o lasciare.
- Stima: 1-2 giorni (porting della linea di base, opzione, 7 lingue, prova con WAV contro jt9). Rischi: taratura di 3e6/-40 dipende dalla scala di `dd` (Aurora deve avere la stessa normalizzazione di jt9), filtri da non toccare.
