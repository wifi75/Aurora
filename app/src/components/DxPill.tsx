import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useRef, useState } from 'react';
import type { StationStatus } from '../api/schemas';
import { getDxcc, getLogQsos } from '../api/client';
import { useT } from '../i18n';
import { countryOfCall } from '../lib/dxCountry';
import { flagCode } from '../lib/flags';
import { bandOf } from '../lib/format';
import { dxQslStatus, type DxQslService } from '../lib/logStatus';
import { lotwDateToShow, useLotwView } from '../lib/lotw';
import { usePrefs } from '../lib/prefs';
import { senderOf } from '../lib/wishlist';
import { useStation } from '../state/station';
import { knownCallsign, readyListeners } from './CallsignTip';

/** La stazione DX attuale (nominativo, locatore, bandiera e paese) nell'etichetta gialla: sta nel riquadro Trasmissione. Senza stazione non mostra niente. */
export function DxPill({ status }: { status: StationStatus | null }) {
  const t = useT();
  const decodes = useStation((s) => s.decodes);
  const pendingDx = useStation((s) => s.pendingDx);
  const showQsl = usePrefs((s) => s.prefs.txDxQsl);
  // la stazione scelta col doppio clic compare subito, prima che il motore la riporti
  const dxCall = pendingDx || status?.dx_call || '';
  const heard = countryOfCall(decodes, dxCall);
  // la stazione scelta puo' non essere tra i messaggi recenti: allora il paese si cerca nel file dei prefissi
  const looked = useQuery({ queryKey: ['dxcc', dxCall], queryFn: () => getDxcc(dxCall), enabled: !heard && dxCall !== '', staleTime: Infinity, retry: false });
  const dxCountry = heard ?? looked.data?.country ?? null;
  const dxFlag = flagCode(dxCountry);
  if (!dxCall) return null;
  const qsl = showQsl ? <DxQslMarks call={dxCall} status={status} /> : null;
  return (
    <span className="pill data pill--dx" title={t('tip.status.dx')}>
      <span className="pill-dx-main">
        <span className="pill-dx-label">DX</span> <strong>{dxCall}</strong>
        {status?.dx_grid && !pendingDx ? <span className="muted"> {status.dx_grid}</span> : null}
      </span>
      {dxCountry || qsl ? (
        <span className="pill-dx-country">
          {dxFlag ? <span className={`fi fi-${dxFlag} pill-dx-flag`} aria-hidden="true" /> : null}
          {dxCountry}
          {qsl}
        </span>
      ) : null}
    </span>
  );
}

const SERVICE_LABEL: Record<DxQslService, string> = { lotw: 'LoTW', eqsl: 'eQSL', clublog: 'Club Log', qrz: 'QRZ' };

/**
 * Se il DX usa LoTW e cosa dice il log locale di lui su questa banda e questo modo (#187, opzione spenta di fabbrica): solo dati gia' in
 * casa, nessuna ricerca nuova. LoTW dall'elenco dell'ARRL arrivato con i messaggi (come la barra in Attivita' di banda) o da una ricerca
 * del nominativo gia' fatta; collegato e confermato dal log interno.
 */
function DxQslMarks({ call, status }: { call: string; status: StationStatus | null }) {
  const t = useT();
  const decodes = useStation((s) => s.decodes);
  const lotwView = useLotwView((s) => s.view);
  const key = call.toUpperCase();
  // le ricerche del nominativo che arrivano dopo (riquadro, precaricamento) aggiornano il segno senza chiedere niente in piu'
  const [, setTick] = useState(0);
  useEffect(() => {
    const f = () => setTick((n) => n + 1);
    readyListeners.add(f);
    return () => {
      readyListeners.delete(f);
    };
  }, []);
  // la data LoTW di un messaggio e' quella di chi lo TRASMETTE (core: `lotw_of` sul mittente): il DX nominato come destinatario
  // non la eredita (#187: «R3DIH UA9XYZ -10» con UA9XYZ su LoTW segnava LoTW anche su R3DIH)
  const fromDecode = decodes.find((d) => d.id >= 0 && d.lotw_last_upload && senderOf(d.text.replace(/[<>]/g, ''))?.call === key);
  const known = knownCallsign(key);
  // solo l'elenco ARRL con l'ultimo invio entro i mesi scelti, come Attivita' di banda e la scheda del nominativo: il «lotw: Y» di
  // QRZ.com dice solo che l'operatore dichiara di accettare LoTW, non che sia iscritto o attivo (#187)
  const lotw =
    lotwDateToShow(fromDecode?.lotw_last_upload, lotwView, new Date()) !== null ||
    lotwDateToShow(known?.lotw_last_upload ?? null, lotwView, new Date()) !== null;
  const band = status && status.dial_hz > 0 ? bandOf(status.dial_hz) : null;
  const mode = status?.mode ?? '';
  // il log si tiene per qualche minuto (niente riscaricamento a ogni cambio di DX) e si rilegge quando si registra un QSO o ne arriva
  // uno da un altro log (avviso `log_in`), come la pagina del log: cosi' «Collegato/✔» si aggiorna appena il QSO va a log
  const client = useQueryClient();
  const log = useQuery({ queryKey: ['log-qsos'], queryFn: getLogQsos, retry: false, refetchOnWindowFocus: false, staleTime: 5 * 60_000 });
  const loggedHere = useStation((s) => s.qsosLogged);
  const loggedElsewhere = useStation((s) => s.notices.log_in?.at ?? 0);
  const seen = useRef({ loggedHere, loggedElsewhere });
  useEffect(() => {
    if (seen.current.loggedHere === loggedHere && seen.current.loggedElsewhere === loggedElsewhere) return;
    seen.current = { loggedHere, loggedElsewhere };
    void client.invalidateQueries({ queryKey: ['log-qsos'] });
  }, [client, loggedHere, loggedElsewhere]);
  const state = useMemo(() => (log.data ? dxQslStatus(log.data.qsos, key, band, mode) : null), [log.data, key, band, mode]);
  if (!lotw && !state) return null;
  const where = `${band ?? ''} ${mode}`.trim();
  const via = state?.confirmedBy.map((s) => SERVICE_LABEL[s]).join(', ') ?? '';
  return (
    <span className="pill-dx-qsl">
      {lotw ? (
        <span className="pill-dx-badge" data-testid="dx-lotw" title={t('dxqsl.lotwTip')}>
          LoTW
        </span>
      ) : null}
      {state ? (
        <span
          className={`pill-dx-badge${via ? ' pill-dx-badge--ok' : ''}`}
          data-testid="dx-qsl-state"
          title={via ? t('dxqsl.confirmedTip', { where, via }) : t('dxqsl.workedTip', { where })}
        >
          {via ? `✔ ${via}` : t('dxqsl.worked')}
        </span>
      ) : null}
    </span>
  );
}
