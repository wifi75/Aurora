import { useEffect, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { getLogQsos, getOnline } from '../api/client';
import { exportActivation, PotaError } from '../api/pota';
import { useT } from '../i18n';
import { activationCounts, elapsedText, normalizePark, usePotaActivator, validPark } from '../lib/potaActivation';
import { PotaSpotNow } from './PotaSpotNow';
import '../styles/pota-activator.css';

/**
 * Il riquadro dell'attivatore POTA nella pagina FT8 (sopra il log), solo con l'opzione accesa (Impostazioni › Attivatore POTA).
 * Prima dell'inizio: il parco e «Inizia attivazione». Durante: il tempo passato, i QSO validi e totali (dal log di Aurora) e
 * «Chiudi ed esporta», che fa scrivere al core il file ADIF del periodo e mostra dove l'ha messo; con l'autospot acceso anche «Spotta ora».
 */
export function PotaActivatorPanel() {
  const t = useT();
  const prefs = usePotaActivator((s) => s.prefs);
  const save = usePotaActivator((s) => s.set);
  const active = prefs.enabled ? prefs.active : null;
  const [park, setPark] = useState(prefs.park);
  const [now, setNow] = useState(() => Date.now());
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null);

  useEffect(() => {
    if (!active) return;
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [active]);

  const log = useQuery({ queryKey: ['log-qsos', 'pota-activation'], queryFn: getLogQsos, enabled: !!active, retry: false, refetchInterval: 60_000 });
  // l'autospot (#176, spento di fabbrica): «Spotta ora» compare qui solo con un'attivazione in corso e l'invio acceso
  const online = useQuery({ queryKey: ['online'], queryFn: getOnline, enabled: !!active, retry: false });

  if (!prefs.enabled) return null;

  const parkOk = validPark(park);
  const start = () => {
    if (!parkOk) return;
    const ref = normalizePark(park);
    setResult(null);
    save({ ...prefs, park: ref, active: { park: ref, startMs: Date.now() } });
  };
  const close = async () => {
    if (!active || busy) return;
    setBusy(true);
    try {
      const r = await exportActivation(active.park, active.startMs);
      setResult({ ok: true, text: t('pact.saved', { count: r.count, path: r.path }) });
      save({ ...usePotaActivator.getState().prefs, active: null });
    } catch (e) {
      const code = e instanceof PotaError ? e.code : '';
      const text = code === 'no_folder' ? t('pact.noFolder') : code === 'local_only' ? t('pact.localOnly') : t('pact.failed', { why: e instanceof PotaError && e.detail ? e.detail : String(code || e) });
      setResult({ ok: false, text });
    } finally {
      setBusy(false);
    }
  };

  const counts = active && log.data ? activationCounts(log.data.qsos, active.startMs, now) : null;

  return (
    <section className="pact-panel" aria-label={t('pact.title')}>
      <div className="pact-head">
        <strong>{t('pact.title')}</strong>
        {active ? <span className="pact-park">{active.park}</span> : null}
      </div>
      {active ? (
        <>
          <div className="pact-stats">
            <span className="pact-clock">{t('pact.since', { time: elapsedText(now - active.startMs) })}</span>
            <span>
              {t('pact.valid')}: <strong>{counts ? counts.valid : '…'}</strong>
            </span>
            <span>
              {t('pact.total')}: <strong>{counts ? counts.total : '…'}</strong>
            </span>
          </div>
          <div className="pact-row">
            <button type="button" className="btn" title={t('tip.pact.close')} disabled={busy} onClick={() => void close()}>
              {t('pact.close')}
            </button>
          </div>
        </>
      ) : (
        <div className="pact-row">
          <label className="pact-field" title={t('tip.pact.park')}>
            <span>{t('pact.park')}</span>
            <input
              type="text"
              value={park}
              placeholder="IT-0001"
              maxLength={9}
              spellCheck={false}
              aria-invalid={park !== '' && !parkOk}
              onChange={(e) => setPark(e.target.value.toUpperCase())}
              onKeyDown={(e) => {
                if (e.key === 'Enter') start();
              }}
            />
          </label>
          <button type="button" className="btn" disabled={!parkOk} onClick={start}>
            {t('pact.start')}
          </button>
          {park !== '' && !parkOk ? <span className="pact-bad">{t('pact.badPark')}</span> : null}
        </div>
      )}
      {result ? <div className={result.ok ? 'pact-msg' : 'pact-msg pact-msg--bad'}>{result.text}</div> : null}
      {active ? <PotaSpotNow on={online.data?.pota_spot === true} park={active.park} className="pact-row" /> : null}
    </section>
  );
}
