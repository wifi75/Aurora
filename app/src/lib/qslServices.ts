import type { LogQso, QslFlag, QslServiceKey, QslStatus } from '../api/client';

/** Un servizio di conferma: nome mostrato (nome proprio, uguale in tutte le lingue) e se ha la ricevuta. */
export interface QslServiceInfo {
  key: QslServiceKey;
  name: string;
  /** HamQTH, HRDLog e Club Log hanno solo l'invio (nessuno scarico delle conferme). */
  hasRcvd: boolean;
  /** Solo la QSL di carta ha la via (bureau, diretta, elettronica, manager) nell'ADIF. */
  hasVia: boolean;
}

export const QSL_SERVICES: readonly QslServiceInfo[] = [
  { key: 'qsl', name: 'QSL', hasRcvd: true, hasVia: true },
  { key: 'eqsl', name: 'eQSL', hasRcvd: true, hasVia: false },
  { key: 'lotw', name: 'LoTW', hasRcvd: true, hasVia: false },
  { key: 'qrz', name: 'QRZ.com', hasRcvd: true, hasVia: false },
  { key: 'hamqth', name: 'HamQTH', hasRcvd: false, hasVia: false },
  { key: 'hrdlog', name: 'HRDLog', hasRcvd: false, hasVia: false },
  { key: 'clublog', name: 'Club Log', hasRcvd: false, hasVia: false },
];

export const QSL_FLAGS: readonly QslFlag[] = ['', 'Y', 'N', 'R', 'Q', 'I'];
export const QSL_VIAS = ['B', 'D', 'E', 'M'] as const;

/** Uno stato letto dal log: uno dei valori ADIF, altrimenti vuoto. */
export function qslFlagOf(v: string | undefined): QslFlag {
  const t = (v ?? '').trim().toUpperCase();
  return (QSL_FLAGS as readonly string[]).includes(t) ? (t as QslFlag) : '';
}

/** Lo stato vuoto di un servizio. */
export function emptyStatus(service: QslServiceKey): QslStatus {
  return { service, sent: '', rcvd: '', sent_date: '', rcvd_date: '', sent_via: '', rcvd_via: '' };
}

/** I sette stati di un QSO, nell'ordine della scheda. Con un core vecchio (senza `services`) la carta viene da `qsl_sent`/`qsl_rcvd`. */
export function servicesOf(q: LogQso): QslStatus[] {
  return QSL_SERVICES.map(({ key }) => {
    const found = q.services?.find((s) => s.service === key);
    const s: QslStatus = found ? { ...emptyStatus(key), ...found, sent: qslFlagOf(found.sent), rcvd: qslFlagOf(found.rcvd) } : emptyStatus(key);
    if (key === 'qsl') {
      s.sent = qslFlagOf(q.qsl_sent ?? s.sent);
      s.rcvd = qslFlagOf(q.qsl_rcvd ?? s.rcvd);
    }
    return s;
  });
}

/** Il clic su una cella: Si' diventa No, tutto il resto diventa Si'. */
export function toggled(v: QslFlag): QslFlag {
  return v === 'Y' ? 'N' : 'Y';
}

/** Confermato se almeno una ricevuta `Y` tra QSL, eQSL, LoTW e QRZ.com (come il core); il valore del core vince se c'e'. */
export function isConfirmed(q: LogQso): boolean {
  if (typeof q.confirmed === 'boolean') return q.confirmed;
  return servicesOf(q).some((s) => ['qsl', 'eqsl', 'lotw', 'qrz'].includes(s.service) && s.rcvd === 'Y');
}

/** Priorita' della riga del log: ricevuta prima di inviata, e fra le ricevute LoTW, eQSL, QSL di carta, QRZ.com. */
const SHOWN_ORDER: readonly QslServiceKey[] = ['lotw', 'eqsl', 'qsl', 'qrz', 'clublog', 'hrdlog', 'hamqth'];

/** Il servizio da mostrare nella riga del log generale: quello con la conferma ricevuta, altrimenti quello inviato, altrimenti nessuno. */
export function shownService(q: LogQso): QslStatus | null {
  const list = servicesOf(q);
  const by = (k: QslServiceKey) => list.find((s) => s.service === k);
  for (const k of SHOWN_ORDER) {
    const s = by(k);
    if (s && s.rcvd === 'Y') return s;
  }
  for (const k of SHOWN_ORDER) {
    const s = by(k);
    if (s && s.sent === 'Y') return s;
  }
  return null;
}

/** Il nome del servizio. */
export function serviceName(key: QslServiceKey): string {
  return QSL_SERVICES.find((s) => s.key === key)?.name ?? key;
}

/** Una data `AAAAMMGG` come `AAAA-MM-GG` (vuota se manca). */
export function shownQslDate(d: string): string {
  return /^\d{8}$/.test(d) ? `${d.slice(0, 4)}-${d.slice(4, 6)}-${d.slice(6, 8)}` : '';
}

/** Una data `AAAA-MM-GG` come la vuole il core (`AAAAMMGG`). */
export function coreQslDate(d: string): string {
  return d.replace(/-/g, '');
}

/** La classe CSS di una cella: verde Si', giallo No, a parte richiesta/in coda e ignora. */
export function flagClass(v: QslFlag): string {
  switch (v) {
    case 'Y':
      return 'qsl-flag qsl-flag--yes';
    case 'N':
      return 'qsl-flag qsl-flag--no';
    case 'R':
    case 'Q':
      return 'qsl-flag qsl-flag--pending';
    case 'I':
      return 'qsl-flag qsl-flag--ignore';
    default:
      return 'qsl-flag';
  }
}

/** Gli stati cambiati rispetto a prima (niente = lista vuota). */
export function changedServices(before: readonly QslStatus[], after: readonly QslStatus[]): QslStatus[] {
  return after.filter((a) => {
    const b = before.find((x) => x.service === a.service);
    return !b || (Object.keys(a) as (keyof QslStatus)[]).some((k) => a[k] !== b[k]);
  });
}
