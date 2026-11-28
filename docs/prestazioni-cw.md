# Costo della CW e di BIGScan sul processore

Misura del 2026-11-28 su AMD Ryzen 7 5700X (8 core, 16 thread, 3,4 GHz), compilazione release, un solo thread, audio a 12 kHz a
blocchi di 100 ms come nel servizio, 60 s per prova, segnali a +3 dB in 500 Hz. **Fattore** = secondi di CPU per secondo di audio
(1,0 = un core intero sempre occupato). Misura solo i decodificatori: cascata, audio della scheda, CAT e interfaccia (WebView) sono a parte.

```
cd core
CARGO_BUILD_JOBS=2 nice cargo test --release -j 2 -p mode-digi --test prestazioni_cw -- --ignored --nocapture --test-threads=1
CARGO_BUILD_JOBS=2 nice cargo test --release -j 2 -p mode-digi --test prestazioni -- --ignored --nocapture --test-threads=1
```

| ricevitore | fattore | quota di un core |
|---|---|---|
| CW canale, preciso, filtro 150 Hz | 0,010 | 1,0% |
| CW canale, veloce (`CwHybrid`), filtro 150 Hz | 0,020 | 2,0% |
| CW canale, veloce, filtro 1000 Hz | 0,018 | 1,8% |
| CW veloce, filtro 1000 Hz, 3 stazioni nel filtro | 0,022 | 2,2% |
| BIGScan CW, 1 segnale | 0,005 | 0,5% |
| BIGScan CW, 10 segnali (40 canali al massimo) | 0,047 | 4,7% |
| BIGScan CW, 30 segnali, 40 canali al massimo | 0,141 | 14,1% |
| BIGScan CW, 30 segnali, 16 canali al massimo | 0,074 | 7,4% |
| BIGScan CW, 30 segnali, sensibilita' Bassa | 0,141 | 14,1% |
| BIGScan PSK31, 30 segnali (40 / 16 canali) | 0,012 / 0,007 | 1,2% / 0,7% |
| BIGScan RTTY, 8 segnali | 0,032 | 3,2% |
| PSK31 / RTTY / CW canale singolo (`prestazioni`) | 0,0004 / 0,003 / 0,010 | 0,04% / 0,3% / 1,0% |

Cosa se ne ricava:

- Il filtro da 1000 Hz di per se' non costa di piu' del 150 Hz: il carico della «panoramica» viene da BIGScan con molte stazioni in
  banda, che cresce con il numero di canali aperti (circa 0,5% di core per canale su questo processore).
- Il limite di canali e' la manopola che conta: con 30 segnali passare da 40 a 16 canali dimezza il costo. La sensibilita' Bassa sposta
  la soglia di apertura ma, con segnali sopra il rumore, non cambia il costo.
- Il thread di BIGScan ha gia' un tetto: oltre un quarto di core chiude i canali piu' deboli (`core/crates/mode-digi/src/band.rs`).
- Un PC vecchio di fascia bassa (2 core, 1,5-2 GHz) e' stimato da 4 a 6 volte piu' lento per thread: BIGScan CW con banda piena
  arriverebbe intorno al 60-85% di un core, piu' il resto del programma. Stima, non misurata: in corso di verifica.
