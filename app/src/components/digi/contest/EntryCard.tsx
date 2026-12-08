import { useQuery } from '@tanstack/react-query';
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { useT } from '../../../i18n';
import { multLabel, multName } from '../ContestStatsDialog';
import type { Qso } from '../DigiLog';
import { SaveFailAlert } from '../SaveFailAlert';
import { getDxcc } from '../../../api/client';
import { browserStorage } from '../../../lib/theme';
import { ENTRY_FIELDS, formatEntryFreq, formatEntryStart, readEntryFields, writeEntryFields, isDoubleEsc, type EntryFieldId } from '../../../lib/entryFields';
import { EntryFieldsMenu } from './EntryFieldsMenu';
import { EXTRA_MAX, cleanExtra, extraLabelKey } from '../../../lib/contestSection';
import { windowNoticeInfo } from '../../../lib/textContest';
import type { ContestEntryState } from './useContestEntry';

export interface EntryCardProps {
  /** Cio' che si sa del nominativo scritto (`useContestEntry`). */
  entry: ContestEntryState;
  qso: Qso;
  rsts: string;
  rstr: string;
  /** Lo scambio che parte da solo se `Nr inviato` non e' stato scritto (progressivo o scambio fisso del contest). */
  nrsAuto: string;
  /** Il numero del QSO in corso nel contest (QSO a log del contest + 1). */
  qsoNr: number;
  contestName: string | null;
  windowNotice: boolean;
  onEditWindow(): void;
  onQso(patch: Partial<Qso>): void;
  onRst(patch: { rsts?: string; rstr?: string }): void;
  /** Registra il QSO (e azzera i campi). */
  onRegister(): void;
  /** Svuota tutti i campi non ancora registrati (pulsante «Pulisci» e doppio Esc); i QSO a log non si toccano. */
  onClear?(): void;
  band: string;
  /** Per i campi extra (solo con il riquadro intero): frequenza e modo con cui si registra, inizio del QSO (`null` = adesso). */
  freqHz?: number;
  modeName?: string;
  startAt?: Date | null;
  /** Perche' l'ultimo salvataggio e' stato rifiutato: l'avviso resta finche' non si cambia nominativo, si salva o si preme Esc. */
  saveError?: string | null;
  onDismissSaveError?(): void;
  /** Dentro una scheda spostabile: senza riquadro e titolo propri (li da' la scheda). */
  bare?: boolean;
  /** Il riquadro, per chi deve misurarlo (dove parte la finestra del rotore). */
  sectionRef?: React.RefObject<HTMLElement | null>;
}

/**
 * L'inserimento di un QSO (nominativo, numero inviato e ricevuto, casella extra dello scambio o nome e QTH senza contest, avvisi di doppio e
 * di moltiplicatore nuovo, suggerimenti, moltiplicatori e QSO precedenti del nominativo). Tab e Invio passano di campo, Invio nell'ultimo registra.
 */
export function EntryCard({ entry, qso, rsts, rstr, nrsAuto, qsoNr, contestName, windowNotice, onEditWindow, onQso, onRst, onRegister, onClear, band, freqHz = 0, modeName = '', startAt = null, saveError = null, onDismissSaveError, bare = false, sectionRef }: EntryCardProps) {
  const t = useT();
  const contestOn = contestName !== null;
  const callRef = useRef<HTMLInputElement>(null);
  const form = useRef<HTMLDivElement>(null);
  const { typed, known, c, showExtra, extraNow, suggestions, prevRows, callMults } = entry;
  // tre avvisi diversi: contest non ancora iniziato, scaduto, date non impostate
  const notice = entry.contest ? windowNoticeInfo(entry.contest, Date.now()) : null;
  useEffect(() => callRef.current?.focus(), []);
  // campi extra sotto la riga principale: la scelta e' per dispositivo
  const [fieldsOn, setFieldsOn] = useState<EntryFieldId[]>(() => readEntryFields(browserStorage()));
  const chooseFields = (ids: EntryFieldId[]) => {
    setFieldsOn(ids);
    writeEntryFields(browserStorage(), ids);
  };
  const extrasOn = !bare && fieldsOn.length > 0;
  const wantDxcc = extrasOn && (fieldsOn.includes('country') || fieldsOn.includes('cq') || fieldsOn.includes('itu'));
  const dxccX = useQuery({ queryKey: ['ssb-dxcc', typed], queryFn: () => getDxcc(typed), enabled: wantDxcc && typed.length >= 3, retry: false, staleTime: 300_000, refetchOnWindowFocus: false });
  const infoX = typed.length >= 3 && typed === qso.call.trim().toUpperCase() ? dxccX.data : undefined;
  // l'orologio dell'inizio si muove solo se il campo e' in vista e il QSO non ha ancora un'ora fissata
  const [now, setNow] = useState(() => new Date());
  const wantClock = extrasOn && fieldsOn.includes('start') && startAt === null;
  useEffect(() => {
    if (!wantClock) return;
    setNow(new Date());
    const id = window.setInterval(() => setNow(new Date()), 15_000);
    return () => window.clearInterval(id);
  }, [wantClock]);

  const register = () => {
    onRegister();
    callRef.current?.focus();
  };
  const lastEsc = useRef<number | null>(null);
  const onKey = (e: KeyboardEvent<HTMLElement>) => {
    if (e.key === 'Escape') {
      // un Esc fa quello di sempre (toglie l'avviso del salvataggio rifiutato); due di fila entro mezzo secondo svuotano i campi
      if (saveError) onDismissSaveError?.();
      const t0 = Date.now();
      if (onClear && isDoubleEsc(lastEsc.current, t0)) {
        lastEsc.current = null;
        onClear();
        callRef.current?.focus();
      } else lastEsc.current = t0;
    }
    if (e.key !== 'Enter') return;
    e.preventDefault();
    const fields = Array.from(form.current?.querySelectorAll<HTMLInputElement>('input:not([readonly]):not([data-skip])') ?? []);
    const i = fields.indexOf(e.target as HTMLInputElement);
    // Invio nell'ultimo campo registra; negli altri passa al successivo
    if (i < 0 || i >= fields.length - 1) register();
    else {
      fields[i + 1]?.focus();
      fields[i + 1]?.select();
    }
  };

  let alert: ReactNode = null;
  if (c) {
    if (c.doppio) {
      const p = c.precedente;
      const at = p ? new Date(p.time_ms).toISOString().slice(11, 16) : '';
      alert = (
        <p className="ssbc-alert ssbc-alert--dupe" role="alert">
          {p ? t('ssbc.dupeAt', { time: at, band: p.band }) : t('ssbc.dupe')}
        </p>
      );
    } else if (!c.ammesso) {
      alert = (
        <p className="ssbc-alert ssbc-alert--warn" role="alert">
          {c.motivo === 'band' ? t('ssbc.notBand') : t('ssbc.notValid')}
        </p>
      );
    } else if (c.nuovi.length > 0) {
      alert = (
        <p className="ssbc-alert ssbc-alert--mult" role="status">
          {t('ssbc.newMult', { mult: c.nuovi.map((m) => multLabel(t, m)).join(', ') })}
        </p>
      );
    } else {
      alert = (
        <p className="ssbc-alert ssbc-alert--ok" role="status">
          {t('ssbc.newCall', { n: c.punti })}
        </p>
      );
    }
  }

  const field = (label: string, input: ReactNode, cls: string) => (
    <label className={`ssbc-field ${cls}`}>
      <span>{label}</span>
      {input}
    </label>
  );

  /** Un campo extra: i modificabili escono dal giro di Invio (Invio vi registra), quelli da vedere sono di sola lettura. */
  const xField = (id: EntryFieldId, label: string, input: ReactNode) => (
    <label key={id} className={`ssbc-field ssbc-xf ssbc-xf--${id}`}>
      <span>{label}</span>
      {input}
    </label>
  );
  const xRead = (id: EntryFieldId, label: string, value: string) =>
    xField(id, label, <input className="ssbc-in ssbc-in--ro" value={value} title={value} readOnly tabIndex={-1} aria-label={label} />);
  const qslSelect = (id: 'qslSent' | 'qslRcvd', label: string, value: '' | 'Y' | 'N', patch: (v: '' | 'Y' | 'N') => Partial<Qso>) =>
    xField(
      id,
      label,
      <select className="ssbc-in ssbc-sel" data-skip="1" value={value} onChange={(e) => onQso(patch(e.target.value as '' | 'Y' | 'N'))}>
        <option value="">—</option>
        <option value="Y">{t('ssbc.f.yes')}</option>
        <option value="N">{t('ssbc.f.no')}</option>
      </select>,
    );
  const extra = (id: EntryFieldId): ReactNode => {
    const label = t(ENTRY_FIELDS.find((f) => f.id === id)?.label ?? 'ssbc.f.menu');
    switch (id) {
      case 'grid':
        return xField(id, label, <input className="ssbc-in" data-skip="1" value={qso.wwloc} maxLength={8} autoComplete="off" spellCheck={false} onChange={(e) => onQso({ wwloc: e.target.value.toUpperCase() })} />);
      case 'state':
        return xField(id, label, <input className="ssbc-in" data-skip="1" value={qso.state ?? ''} maxLength={3} autoComplete="off" spellCheck={false} onChange={(e) => onQso({ state: e.target.value.toUpperCase().replace(/[^A-Z0-9]/g, '') })} />);
      case 'comment':
        return xField(id, label, <input className="ssbc-in ssbc-in--text" data-skip="1" value={qso.notes} maxLength={200} autoComplete="off" onChange={(e) => onQso({ notes: e.target.value })} />);
      case 'freq':
        return xRead(id, label, formatEntryFreq(freqHz));
      case 'mode':
        return xRead(id, label, modeName);
      case 'start':
        return xRead(id, label, formatEntryStart(startAt ?? now));
      case 'country':
        return xRead(id, label, infoX?.country ?? qso.country ?? '');
      case 'cq':
        return xRead(id, label, infoX ? String(infoX.cq_zone) : '');
      case 'itu':
        return xRead(id, label, infoX ? String(infoX.itu_zone) : '');
      case 'qslSent':
        return qslSelect(id, label, qso.qslSent ?? '', (v) => ({ qslSent: v }));
      case 'qslRcvd':
        return qslSelect(id, label, qso.qslRcvd ?? '', (v) => ({ qslRcvd: v }));
    }
  };

  return (
    <section className={`ssbc-entry${bare ? ' ssbc-entry--card' : ''}`} ref={sectionRef} aria-label={t('ssbc.enter')}>
      {bare ? null : (
        <h3>
          {t('ssbc.enter')}
          <span className="ssbc-hint">· {t('ssbc.enterHint')}</span>
          <span className="ssbc-actions">
          <button type="button" className="ssbc-fieldsbtn ssbc-savebtn" tabIndex={-1} title={t('ssbc.saveTip')} onClick={register}>
            <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5" /></svg>
            <span>{t('ssbc.save')}</span>
          </button>
          {onClear ? (
            <button type="button" className="ssbc-fieldsbtn ssbc-clearbtn" tabIndex={-1} title={t('ssbc.clearTip')} onClick={() => { onClear(); callRef.current?.focus(); }}>
              <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M18 6 6 18M6 6l12 12" /></svg>
              <span>{t('ssbc.clear')}</span>
            </button>
          ) : null}
          <EntryFieldsMenu selected={fieldsOn} onChange={chooseFields} />
          </span>
        </h3>
      )}
      {bare ? null : <p className={`ssbc-bandnow${band === '' ? ' ssbc-bandnow--none' : ''}`}>{t('digi.log.bandNow', { band: band === '' ? '—' : band.replace(/^(\d+)m$/, '$1 m') })}</p>}
      {contestOn && windowNotice ? (
        <p className="ssbc-notice" role="status">
          {notice ? t(notice.key, { when: notice.when }) : t('ssbc.windowOff')}{' '}
          <button type="button" className="ssbc-link" onClick={onEditWindow}>
            {t('ssbc.windowSet')}
          </button>
        </p>
      ) : null}
      <div className="ssbc-form" ref={form} onKeyDown={onKey}>
      <div className="ssbc-row">
        {contestOn ? field(t('ssbc.qsoNr'), <input className="ssbc-in" value={String(qsoNr).padStart(3, '0')} readOnly tabIndex={-1} />, 'ssbc-field--qsonr') : null}
        {field(t('ssbc.call'), <input ref={callRef} className="ssbc-in ssbc-in--call" value={qso.call} maxLength={16} autoComplete="off" spellCheck={false} onChange={(e) => onQso({ call: e.target.value.toUpperCase() })} />, 'ssbc-field--call')}
        {contestOn ? (
          <>
            {field(t('ssbc.serialSent'), <input className="ssbc-in" data-skip="1" tabIndex={-1} value={qso.nrs || nrsAuto} maxLength={12} autoComplete="off" onChange={(e) => onQso({ nrs: e.target.value.toUpperCase() })} />, 'ssbc-field--nr')}
            {field(t('ssbc.serialRcvd'), <input className="ssbc-in" value={qso.nrr ?? ''} maxLength={12} autoComplete="off" onChange={(e) => onQso({ nrr: e.target.value.toUpperCase() })} />, 'ssbc-field--nrr')}
            {showExtra ? field(t(extraLabelKey(contestName)), <input className="ssbc-in" value={extraNow} maxLength={EXTRA_MAX} autoComplete="off" spellCheck={false} onChange={(e) => onQso({ extra: cleanExtra(e.target.value) })} />, 'ssbc-field--nrr ssbc-field--extra') : null}
          </>
        ) : (
          <>
            {field(t('ssbc.name'), <input className="ssbc-in" value={qso.name} title={qso.name} maxLength={30} autoComplete="off" onChange={(e) => onQso({ name: e.target.value })} />, 'ssbc-field--nrr ssbc-field--name')}
            {field(t('ssbc.qth'), <input className="ssbc-in" value={qso.qth} title={qso.qth} maxLength={40} autoComplete="off" onChange={(e) => onQso({ qth: e.target.value })} />, 'ssbc-field--nrr ssbc-field--qth')}
            {field(t('ssbc.rsts'), <input className="ssbc-in" value={rsts} maxLength={4} inputMode="numeric" autoComplete="off" onChange={(e) => onRst({ rsts: e.target.value })} />, 'ssbc-field--rst')}
            {field(t('ssbc.rstr'), <input className="ssbc-in" value={rstr} maxLength={4} inputMode="numeric" autoComplete="off" onChange={(e) => onRst({ rstr: e.target.value })} />, 'ssbc-field--rst')}
          </>
        )}
      </div>
      {extrasOn ? (
        <div className="ssbc-extras">
          {ENTRY_FIELDS.filter((f) => fieldsOn.includes(f.id)).map((f) => extra(f.id))}
        </div>
      ) : null}
      </div>
      {suggestions.length > 0 ? (
        <p className="ssbc-suggest">
          <span>{t('ssbc.suggest')}:</span>
          {suggestions.map((x) => (
            <button key={x.kind} type="button" tabIndex={-1} className="ssbc-chip on" onClick={() => onQso({ nrr: x.value })}>
              {t(x.kind === 'cq' ? 'ctest.f.sCq' : x.kind === 'itu' ? 'ctest.f.sItu' : 'ctest.f.sDxcc')} {x.value}
            </button>
          ))}
        </p>
      ) : null}
      <div className="ssbc-alertbox" aria-live="polite">
        {saveError ? <SaveFailAlert msg={saveError} /> : alert}
      </div>
      {callMults.length > 0 ? (
        <div className="ssbc-callmult" aria-label={t('ssbc.callMult', { call: typed })}>
          <span>{t('ssbc.callMult', { call: typed })}</span>
          {callMults.map((m) => (
            <b key={`${m.tipo}:${m.value}`} className={m.fresh ? 'is-new' : undefined}>
              {multName(t, m.tipo)} {m.value}: {m.fresh ? t('ssbc.cmNew') : t('ssbc.cmWorked')}
            </b>
          ))}
        </div>
      ) : null}
      {known ? (
        <table className="ssbc-prev" aria-label={t('ssbc.prevTitle', { call: typed })}>
          <caption>{t('ssbc.prevTitle', { call: typed })}</caption>
          <thead>
            <tr>
              <th>{t('ctest.c.band')}</th>
              <th>{t('ssbc.prevMode')}</th>
              <th>{t('ssbc.prevTime')}</th>
              <th>{t('ssbc.prevNr')}</th>
            </tr>
          </thead>
          <tbody>
            {prevRows.map((r) => (
              <tr key={r.band} className={r.qso ? 'is-worked' : undefined}>
                <td>{r.band.replace('m', '')}</td>
                <td>{r.qso?.mode ?? '-'}</td>
                <td title={r.qso ? new Date(r.qso.time_ms).toISOString().slice(0, 16).replace('T', ' ') : undefined}>{r.qso ? new Date(r.qso.time_ms).toISOString().slice(11, 16) : '-'}</td>
                <td>{r.qso ? r.qso.nr || '-' : '-'}</td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : null}
    </section>
  );
}

