# aurora-rapporti

Il Worker Cloudflare che riceve i rapporti degli errori di Aurora. Nel programma i rapporti sono **facoltativi e spenti di
fabbrica** (Impostazioni → Assistenza → «Rapporti degli errori»); cosa contengono e cosa no è scritto in
[`docs/privacy.md`](../../docs/privacy.md).

| Rotta | Chi la usa | Cosa fa |
| --- | --- | --- |
| `POST /v1/report` | Aurora (livello 2) | rapporto breve JSON, max 32 KB → R2 `report/AAAA-MM-GG/<uuid>.json` + indice D1 |
| `POST /v1/bundle` | Aurora (dopo un crash, scheda Assistenza) | zip senza dati personali, max 10 MB → R2 `bundle/AAAA-MM-GG/<uuid>.zip` + codice breve in D1 |
| `GET /v1/summary` | tu | errori più frequenti per versione (segreto `ADMIN_TOKEN`) |
| `GET /v1/bundle/<codice>` | tu | scarica il pacchetto con il codice che l'utente ti ha detto (segreto `ADMIN_TOKEN`) |

Le richieste di Aurora devono avere `X-Aurora-Key` uguale a `CHIAVE_INGRESSO` di `wrangler.toml`: è una chiave **pubblica**
(sta anche nel codice di Aurora), serve solo a scartare il rumore. C'è un limite di 30 richieste al minuto per mittente;
l'indirizzo IP si usa solo come chiave di quel contatore e non si registra né si salva (i log del Worker sono spenti).
Ogni notte alle 03:17 UTC un Cron Trigger cancella file e righe più vecchi di 90 giorni (`GIORNI_CONSERVAZIONE`).

## Mettere online (una volta)

Dalla cartella `servizi/rapporti`:

```powershell
npm install
npx wrangler login
npx wrangler r2 bucket create aurora-rapporti
npx wrangler d1 create aurora-rapporti
```

`d1 create` stampa un `database_id`: incollalo in `wrangler.toml` al posto di `INCOLLA-QUI-L-ID-DEL-DATABASE`. Poi:

```powershell
npx wrangler d1 execute aurora-rapporti --remote --file=schema.sql
npx wrangler secret put ADMIN_TOKEN
npx wrangler deploy
```

`secret put` chiede il valore: scegli una stringa lunga e casuale (almeno 16 caratteri, per esempio l'uscita di
`[guid]::NewGuid().ToString('N')` in PowerShell) e tienila solo per te; non va mai nel repository.

`deploy` stampa l'indirizzo, del tipo `https://aurora-rapporti.<sottodominio>.workers.dev`. Mettilo in
`core/crates/aurora/src/rapporti.rs`, costante `INDIRIZZO` (finché c'è il segnaposto `SOTTODOMINIO` Aurora non manda niente e
nasconde il pulsante «Manda il pacchetto a chi sviluppa Aurora»), e fai una versione nuova.

## Leggere il riepilogo

```powershell
$t = 'IL-TUO-ADMIN_TOKEN'
$u = 'https://aurora-rapporti.<sottodominio>.workers.dev'
Invoke-RestMethod "$u/v1/summary?giorni=7" -Headers @{ Authorization = "Bearer $t" } | ConvertTo-Json -Depth 5
Invoke-RestMethod "$u/v1/summary?giorni=30&versione=0.11.96" -Headers @{ Authorization = "Bearer $t" }
# un pacchetto dal codice che ti ha detto l'utente
Invoke-WebRequest "$u/v1/bundle/1A2B3C4D" -Headers @{ Authorization = "Bearer $t" } -OutFile aurora-1A2B3C4D.zip
```

I rapporti singoli si vedono anche nella dashboard di Cloudflare (R2 → `aurora-rapporti`) o con
`npx wrangler r2 object get aurora-rapporti/report/AAAA-MM-GG/<uuid>.json --remote`.

## Antivirus (dalla 0.11.276)

Quali antivirus hanno le installazioni e quali tolgono file di Aurora (dalla cartella `servizi/rapporti`):

```powershell
# installazioni per antivirus
npx wrangler d1 execute aurora-rapporti --remote --command "SELECT antivirus, COUNT(*) n FROM installazioni WHERE antivirus IS NOT NULL GROUP BY antivirus ORDER BY n DESC"
# file tolti dall'antivirus, per giorno e antivirus
npx wrangler d1 execute aurora-rapporti --remote --command "SELECT giorno, antivirus, COUNT(*) installazioni, SUM(rapporti) rapporti, MAX(esempio) esempio FROM antivirus_errori GROUP BY giorno, antivirus ORDER BY giorno DESC"
```

Lo stesso conteggio e' nel campo `antivirus` di `/v1/summary`.

## Controllo del codice

```powershell
npx tsc --noEmit
```

## Totale delle installazioni (dal 2026-11-05)

`GET /v1/attivi` restituisce anche `totale` (tutte le installazioni che hanno usato Aurora dall'inizio) e `nuove_per_giorno`.
Lo storico non si cancella mai: il totale vive nella tabella `installazioni` (identificativo, primo e ultimo giorno), e prima che
la pulizia tolga le righe di `attivi` (90 giorni) i conteggi di ogni giorno per versione e sistema passano alla tabella `storico`
(`storico_per_giorno` nella risposta).

Per metterlo online, una volta, dalla cartella `servizi/rapporti`:

```powershell
npx wrangler d1 execute aurora-rapporti --remote --file=schema.sql
npx wrangler d1 execute aurora-rapporti --remote --command "INSERT INTO installazioni (installazione, prima, ultima) SELECT installazione, MIN(giorno), MAX(giorno) FROM attivi GROUP BY installazione ON CONFLICT (installazione) DO NOTHING"
npx wrangler deploy
```

Dal 2026-11-05 l'elenco ha anche la nazione (`paese`, la sigla di due lettere che Cloudflare da' a ogni richiesta) e
`GET /v1/attivi` restituisce `per_paese`. Su un database gia' creato la colonna si aggiunge una volta con:

```powershell
npx wrangler d1 execute aurora-rapporti --remote --command "ALTER TABLE installazioni ADD COLUMN paese TEXT"
```

Dal 2026-11-07 i pacchetti hanno anche `riassunto` (l'inizio del file del crash, ripulito da Aurora come il resto): si legge
dall'indice senza scaricare lo zip. Su un database gia' creato: `ALTER TABLE pacchetti ADD COLUMN riassunto TEXT`.

Il secondo comando riempie l'elenco con le installazioni gia' viste negli ultimi 90 giorni (il conteggio e' partito il 2026-11-04).

## Antivirus (dal 2026-11-16, Aurora 0.11.276)

Aurora manda il nome dell'antivirus del PC (letto dal Centro sicurezza di Windows) con ogni rapporto, con i pacchetti e con il segnale
giornaliero `/v1/attivo`: la colonna `installazioni.antivirus` dice quali antivirus hanno le installazioni attive. Gli errori dell'area
`antivirus` (file di Aurora tolti dall'antivirus dopo un aggiornamento, o mancanti all'avvio) si contano anche nella tabella
`antivirus_errori`. `GET /v1/summary` restituisce `antivirus`: per ogni prodotto, quante installazioni hanno segnalato file tolti, quanti
rapporti e quante installazioni attive lo usano (un PC con due prodotti conta per entrambi). Sul database gia' creato, PRIMA del deploy:

```powershell
npx wrangler d1 execute aurora-rapporti --remote --file=migrations/0003_antivirus.sql
npx wrangler deploy
```

## Cache delle risposte pesanti (dal 2026-11-27)

D1 gratuito concede 5.000.000 di righe LETTE al giorno (azzeramento a mezzanotte UTC); oltre, battiti e rapporti falliscono. Le due risposte
dell'amministratore che scansionano piu' tabelle, `GET /v1/utilizzo?giorni=N` e `GET /v1/attivi`, passano da `conCache` (`src/index.ts`): la
risposta si salva come JSON nella tabella `cache_risposte` (chiave, scadenza, corpo) e vale 20 minuti (`utilizzo`) o 30 (`attivi`); una
richiesta nel frattempo legge UNA riga. La chiave contiene la data UTC, quindi a mezzanotte si ricalcola. Se la tabella manca o D1 sbaglia,
il Worker calcola come prima, senza cache. `GET /v1/utilizzo` include `per_paese_totale`: `[{paese, installazioni, prima}]` su TUTTE le installazioni (tabella `installazioni`, `XX` se il paese non si sa), non solo chi ha aperto oggi come `per_paese`. Il portale (sito del progetto) scarica questi dati ogni 30 minuti, non a ogni visita.
Sul database gia' creato, PRIMA del deploy (fatto il 2026-11-27):

```powershell
npx wrangler d1 execute aurora-rapporti --remote --file=migrations/0006_cache.sql
npx wrangler deploy
```
