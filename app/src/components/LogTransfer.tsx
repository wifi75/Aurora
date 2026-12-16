import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useRef, useState } from 'react';
import { ApiError, importLog, importLogChosen, logImportCapabilities, newLogInfo, startNewLog, type LogImportRejected, type LogImportResult, type NewLogInfo } from '../api/client';
import { useT } from '../i18n';
import { usePhone } from '../lib/phone';
import { NewLogDialog } from './NewLogDialog';

/** Porta alla pagina di esportazione del log interno (`#/esporta`) e ci importa un file ADIF senza doppioni. */
export function LogTransfer() {
  const t = useT();
  const client = useQueryClient();
  const phone = usePhone();
  const [note, setNote] = useState('');
  const [busy, setBusy] = useState(false);
  const [rejected, setRejected] = useState<LogImportResult | null>(null);
  const [listOpen, setListOpen] = useState(false);
  // «aggiorna le conferme dei QSO gia' presenti» (#213): spenta a ogni apertura, come di fabbrica
  const [updateConfirmations, setUpdateConfirmations] = useState(false);
  const input = useRef<HTMLInputElement | null>(null);

  // nel programma Windows (dal PC stesso) si usa la finestra «Apri file» di Windows: il selettore HTML nascosto nella WebView2
  // a volte non si apre (#200, #213). Si sa prima del clic, perche' dopo un'attesa il clic sull'<input> non apre piu' niente.
  const native = useQuery({ queryKey: ['log-import-capabilities'], queryFn: logImportCapabilities, retry: false, staleTime: Infinity }).data?.dialog === true;

  const pick = async (file: File | undefined) => {
    if (!file) return;
    await run(() => (updateConfirmations ? importLog(file, { updateConfirmations: true }) : importLog(file)));
  };

  const choose = async () => {
    await run(() => (updateConfirmations ? importLogChosen({ updateConfirmations: true }) : importLogChosen()));
  };

  const run = async (task: () => Promise<LogImportResult | { cancelled: true }>) => {
    setBusy(true);
    setNote(t('logio.import.busy'));
    setRejected(null);
    setListOpen(false);
    try {
      const r = await task();
      if ('cancelled' in r) {
        // annullata nella finestra: non e' un errore
        setNote('');
        return;
      }
      const done = t('logio.import.done', { added: r.added, duplicates: r.duplicates, skipped: r.skipped, read: r.read });
      setNote(r.confirmed ? `${done} ${t('logio.import.confirmed', { n: r.confirmed })}` : done);
      if (r.rejected && r.rejected.length > 0) setRejected(r);
      // il log e' cambiato: scheda DXCC e statistiche si rileggono
      await client.invalidateQueries({ queryKey: ['dxcc-matrix'] });
      await client.invalidateQueries({ queryKey: ['stats'] });
    } catch (error) {
      if (error instanceof ApiError && error.code === 'local_only') setNote(t('logio.import.local'));
      else if (error instanceof ApiError && error.code === 'empty_file') setNote(t('logio.import.empty'));
      else if (error instanceof ApiError && error.status === 413) setNote(t('logio.import.tooBig'));
      else setNote(error instanceof ApiError ? `${t('logio.import.error')} (${error.status} ${error.code})` : t('logio.import.error'));
    } finally {
      setBusy(false);
      if (input.current) input.current.value = '';
    }
  };

  return (
    <div className="log-transfer">
      <p className="muted settings-hint">{t('logio.intro')}</p>
      <div className="log-transfer-row">
        <a className="glass log-transfer-button" href="#/esporta" title={t('logio.export.tip')}>
          {t('logio.export')}
        </a>
      </div>
      <div className="log-transfer-row">
        <button type="button" className="glass log-transfer-button" disabled={busy} title={t('logio.import.tip')} onClick={() => (native ? void choose() : input.current?.click())}>
          {t('logio.import')}
        </button>
        <input ref={input} type="file" accept=".adi,.adif,.txt" className="visually-hidden" tabIndex={-1} aria-label={t('logio.import')} onChange={(e) => void pick(e.target.files?.[0])} />
      </div>
      <label className="sw-check" title={t('tip.logio.import.updateConfirmations')}>
        <input type="checkbox" checked={updateConfirmations} disabled={busy} onChange={(e) => setUpdateConfirmations(e.target.checked)} /> {t('logio.import.updateConfirmations')}
      </label>
      {note ? (
        <p className="live-note" role="status">
          {note}
        </p>
      ) : null}
      {rejected && !phone ? (
        <RejectedList
          report={rejected}
          open={listOpen}
          onToggle={() => setListOpen((v) => !v)}
          onClose={() => {
            setRejected(null);
            setListOpen(false);
            setNote('');
          }}
        />
      ) : null}
    </div>
  );
}

/** `AAAAMMGG` e `HHMMSS` (o `HHMM`) come «AAAA-MM-GG HH:MM:SS»; se non sono nella forma attesa, come sono nel file. */
function when(date: string, time: string): string {
  // una data impossibile (mese 13) resta com'e' nel file, per riconoscerla
  const d = /^\d{4}(0[1-9]|1[0-2])(0[1-9]|[12]\d|3[01])$/.test(date) ? `${date.slice(0, 4)}-${date.slice(4, 6)}-${date.slice(6, 8)}` : date;
  const tt = /^\d{4,6}$/.test(time) ? time.padEnd(6, '0') : '';
  const hms = tt ? `${tt.slice(0, 2)}:${tt.slice(2, 4)}:${tt.slice(4, 6)}` : time;
  return [d, hms].filter(Boolean).join(' ');
}

function reasonText(t: ReturnType<typeof useT>, r: LogImportRejected): string {
  if (r.reason === 'duplicate') {
    return r.existing_date ? t('logio.rej.r.dupOf', { when: when(r.existing_date, r.existing_time_on ?? '') }) : t('logio.rej.r.dup');
  }
  return r.reason === 'invalid_date' ? t('logio.rej.r.date') : t('logio.rej.r.missing');
}

/** Il CSV dell'elenco: punto e virgola e BOM, cosi' Excel lo apre con colonne e lettere accentate giuste. */
export function rejectedCsv(t: ReturnType<typeof useT>, rows: LogImportRejected[]): string {
  const cell = (v: string | number) => {
    const s = String(v);
    return /[";\r\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
  };
  const head = [t('logio.rej.c.index'), t('logio.rej.c.when'), t('logio.rej.c.call'), t('logio.rej.c.band'), t('logio.rej.c.mode'), t('logio.rej.c.reason')];
  const lines = [head, ...rows.map((r) => [r.index, when(r.date, r.time_on), r.call, r.band, r.mode, reasonText(t, r)])];
  return '﻿' + lines.map((l) => l.map(cell).join(';')).join('\r\n') + '\r\n';
}

function RejectedList({ report, open, onToggle, onClose }: { report: LogImportResult; open: boolean; onToggle: () => void; onClose: () => void }) {
  const t = useT();
  const rows = report.rejected ?? [];
  const total = report.duplicates + report.skipped;
  const save = () => {
    const url = URL.createObjectURL(new Blob([rejectedCsv(t, rows)], { type: 'text/csv;charset=utf-8' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = 'qso-non-importati.csv';
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  };
  return (
    <div className="log-rejected">
      <div className="log-transfer-row">
        <button type="button" className="glass log-transfer-button" aria-expanded={open} onClick={onToggle}>
          {t('logio.rej.show', { n: total })}
        </button>
        <button type="button" className="glass log-transfer-button" onClick={save}>
          {t('logio.rej.save')}
        </button>
        <button type="button" className="glass log-transfer-button" onClick={onClose}>
          {t('logio.rej.close')}
        </button>
      </div>
      {open ? (
        <div className="log-rejected-scroll" role="region" aria-label={t('logio.rej.title')} tabIndex={0}>
          <table className="log-rejected-table">
            <thead>
              <tr>
                <th scope="col">{t('logio.rej.c.index')}</th>
                <th scope="col">{t('logio.rej.c.when')}</th>
                <th scope="col">{t('logio.rej.c.call')}</th>
                <th scope="col">{t('logio.rej.c.band')}</th>
                <th scope="col">{t('logio.rej.c.mode')}</th>
                <th scope="col">{t('logio.rej.c.reason')}</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((r) => (
                <tr key={r.index}>
                  <td>{r.index}</td>
                  <td>{when(r.date, r.time_on)}</td>
                  <td>{r.call}</td>
                  <td>{r.band}</td>
                  <td>{r.mode}</td>
                  <td>{reasonText(t, r)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : null}
      {open && report.truncated ? <p className="muted settings-hint">{t('logio.rej.truncated', { n: rows.length })}</p> : null}
    </div>
  );
}

/** «Nuovo log vuoto» (Impostazioni › Log, cluster e servizi › Log e servizi): log attuale messo da parte o cancellato, con le conferme. */
export function NewLogBox() {
  const t = useT();
  const client = useQueryClient();
  const [note, setNote] = useState('');
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState<NewLogInfo | null>(null);
  const explain = (error: unknown, generic: string) => {
    if (error instanceof ApiError && error.code === 'local_only') return t('logio.import.local');
    if (error instanceof ApiError && (error.code === 'transmitting' || error.code === 'qso_in_progress')) return t('newlog.busy');
    return error instanceof ApiError ? `${generic} (${error.status} ${error.code})` : generic;
  };
  const askNewLog = async () => {
    setBusy(true);
    try {
      setAsking(await newLogInfo());
      setNote('');
    } catch (error) {
      setNote(explain(error, t('newlog.error')));
    } finally {
      setBusy(false);
    }
  };

  const newLog = async (choice: 'keep' | 'replace' | null) => {
    setAsking(null);
    if (!choice) return;
    setBusy(true);
    try {
      const r = await startNewLog(choice);
      setNote(choice === 'keep' ? t('newlog.doneKeep', { n: r.archived ?? 0, path: r.archive ?? '' }) : t('newlog.doneReplace', { n: r.deleted ?? 0 }));
      // tutto quello che legge il log (lavorati, DXCC, statistiche, mappa, elenco dei QSO) si rilegge dal log nuovo
      await client.invalidateQueries();
    } catch (error) {
      setNote(explain(error, t('newlog.error')));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="log-transfer">
      <p className="muted settings-hint">{t('newlog.intro')}</p>
      <div className="log-transfer-row">
        <button type="button" className="glass log-transfer-button" disabled={busy} title={t('newlog.tip')} onClick={() => void askNewLog()}>
          {t('newlog.button')}
        </button>
      </div>
      {asking ? <NewLogDialog info={asking} onAnswer={(c) => void newLog(c)} /> : null}
      {note ? (
        <p className="live-note" role="status">
          {note}
        </p>
      ) : null}
    </div>
  );
}
