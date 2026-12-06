import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { useT } from '../i18n';
import { ApiError, getLotwDownload, postLotwDownloadRun, postLotwDownloadTest, type LotwDownloadStatus } from '../api/client';
import { LOTW_DOWNLOAD_GROUPS } from '../lib/engineSettingsLayout';
import { Group } from './layout';
import { NativeGroupsPage, useIsNative } from './NativeSettings';

/** Data e ora locali di un tempo Unix in secondi. */
function when(secs: number): string {
  return new Date(secs * 1000).toLocaleString();
}

/** Ora e minuti locali di un tempo Unix in secondi. */
function hhmm(secs: number): string {
  return new Date(secs * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

/** L'ultimo scarico, «Scarica ora» e «Prova accesso». */
export function LotwDownloadPanel() {
  const t = useT();
  const client = useQueryClient();
  const status = useQuery({ queryKey: ['lotw-download'], queryFn: getLotwDownload, refetchInterval: 15_000 });
  const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
  const fail = (e: unknown) => setNote({ ok: false, text: e instanceof ApiError ? (e.detail ?? (e.code === 'local_only' ? t('ens.err.local') : e.code)) : t('ens.test.err') });
  const run = useMutation({
    mutationFn: postLotwDownloadRun,
    onSuccess: () => setNote({ ok: true, text: t('lotwdl.done') }),
    onError: fail,
    onSettled: () => {
      void client.invalidateQueries({ queryKey: ['lotw-download'] });
      // le tabelle del log e del QSL Manager mostrano le conferme nuove
      void client.invalidateQueries({ queryKey: ['log-qsos'] });
      void client.invalidateQueries({ queryKey: ['qsl-search'] });
    },
  });
  const test = useMutation({
    mutationFn: postLotwDownloadTest,
    onSuccess: () => setNote({ ok: true, text: t('lotwdl.testOk') }),
    onError: fail,
  });
  const s: LotwDownloadStatus | undefined = status.data;
  const wait = s?.manualWaitSecs ?? 0;
  const busy = run.isPending || test.isPending || s?.running === true;
  let last = t('lotwdl.never');
  if (s && s.lastAttempt > 0) {
    last =
      s.result === 'ok'
        ? t('lotwdl.lastOk', { when: when(s.lastAttempt), received: s.received, fresh: s.newConfirmed, unmatched: s.unmatched })
        : t('lotwdl.lastErr', { when: when(s.lastAttempt), why: s.message });
  }
  return (
    <Group title={t('lotwdl.panel')} span={2}>
      <p data-testid="lotwdl-last" className={s?.result && s.result !== 'ok' ? 'live-note' : undefined}>
        {t('lotwdl.last')}: {last}
      </p>
      {s?.auto && s.configured && s.nextAuto ? (
        <p className="muted" data-testid="lotwdl-next">
          {t('lotwdl.next', { time: hhmm(s.nextAuto) })}
        </p>
      ) : null}
      {s && s.lastOk > 0 && s.lastOk !== s.lastAttempt ? <p className="muted">{t('lotwdl.lastGood', { when: when(s.lastOk) })}</p> : null}
      {s && !s.configured ? <p className="muted">{t('lotwdl.needCreds')}</p> : null}
      <div className="ens-test">
        <button type="button" className="glass" disabled={busy || !s?.configured || wait > 0} title={wait > 0 ? t('lotwdl.wait', { min: Math.ceil(wait / 60) }) : t('tip.lotwdl.run')} onClick={() => run.mutate()} data-testid="lotwdl-run">
          {run.isPending || s?.running ? t('lotwdl.running') : t('lotwdl.run')}
        </button>{' '}
        <button type="button" className="glass" disabled={busy || !s?.configured} title={t('tip.lotwdl.test')} onClick={() => test.mutate()} data-testid="lotwdl-test">
          {test.isPending ? t('ens.test.running') : t('lotwdl.test')}
        </button>
        {wait > 0 ? <span className="muted"> {t('lotwdl.wait', { min: Math.ceil(wait / 60) })}</span> : null}
        {note ? (
          <span className={note.ok ? 'ens-test-ok' : 'live-note'} role="status" data-testid="lotwdl-note">
            {' '}
            {note.text}
          </span>
        ) : null}
      </div>
      <p className="muted">{t('lotwdl.privacy')}</p>
    </Group>
  );
}

/** Pagina «LoTW» delle Impostazioni: utente e password, scarico automatico (ogni 30 minuti, fisso); sotto, l'ultimo scarico e i pulsanti. */
export function LotwDownloadTab() {
  const t = useT();
  const native = useIsNative();
  if (native === undefined) return <p className="muted">{t('set.loading')}</p>;
  if (!native) return <p className="muted">{t('ens.unavailable')}</p>;
  return (
    <NativeGroupsPage groups={LOTW_DOWNLOAD_GROUPS} label={t('sw.pg.lotw')}>
      {() => <LotwDownloadPanel />}
    </NativeGroupsPage>
  );
}
