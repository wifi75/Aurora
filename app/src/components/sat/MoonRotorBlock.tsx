import { useEffect, useRef, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { getSatMoon, rotatorGoto, type MoonNow } from '../../api/client';
import { useT } from '../../i18n';

/** Ogni quanto «Segui la Luna» ricontrolla la posizione (la Luna si sposta di circa mezzo grado ogni 2 minuti). */
export const MOON_FOLLOW_MS = 5_000;
/** Scarto minimo (gradi) fra l'ultimo comando e la Luna perche' il rotore riceva un nuovo comando: niente martellamento. */
export const MOON_FOLLOW_MIN_DEG = 0.5;

/** Differenza fra due azimut nell'intervallo 0..180. */
function azGap(a: number, b: number): number {
  const d = Math.abs(a - b) % 360;
  return d > 180 ? 360 - d : d;
}

/** Se mandare un nuovo comando: mai con la Luna sotto l'orizzonte; sempre la prima volta; poi solo oltre lo scarto minimo. */
export function moonNeedsMove(last: { az: number; el: number } | null, moon: Pick<MoonNow, 'az_deg' | 'el_deg'>): boolean {
  if (moon.el_deg < 0) return false;
  if (last === null) return true;
  return azGap(last.az, moon.az_deg) >= MOON_FOLLOW_MIN_DEG || Math.abs(last.el - moon.el_deg) >= MOON_FOLLOW_MIN_DEG;
}

function hhmm(unix: number | null): string {
  if (unix === null) return '—';
  const d = new Date(unix * 1000);
  return `${String(d.getUTCHours()).padStart(2, '0')}:${String(d.getUTCMinutes()).padStart(2, '0')}`;
}

/**
 * La Luna nella scheda Rotore: posizione per il locatore della stazione, «Punta alla Luna» (un solo comando) e «Segui la Luna»
 * (spento a ogni avvio: lo stato vive solo nella pagina). Con la Luna sotto l'orizzonte il rotore non si muove. Spento anche mentre il
 * rotore segue i satelliti, per non dare due comandi diversi allo stesso rotore.
 */
export function MoonRotorBlock({ rotorConnected, satTracking }: { rotorConnected: boolean; satTracking: boolean }) {
  const t = useT();
  const [follow, setFollow] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const last = useRef<{ az: number; el: number } | null>(null);
  const moon = useQuery({ queryKey: ['sat-moon'], queryFn: () => getSatMoon(), retry: false, refetchInterval: MOON_FOLLOW_MS }).data ?? null;
  const usable = rotorConnected && !satTracking;

  const send = async (m: MoonNow) => {
    try {
      await rotatorGoto(m.az_deg, m.el_deg);
      last.current = { az: m.az_deg, el: m.el_deg };
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  // «Segui la Luna»: a ogni nuova lettura (ogni 5 s) un comando solo se la Luna e' sopra l'orizzonte e si e' spostata abbastanza
  useEffect(() => {
    if (!follow || !usable || moon === null) return;
    if (moonNeedsMove(last.current, moon)) void send(moon);
  }, [follow, usable, moon]);

  useEffect(() => {
    if (!usable) setFollow(false);
  }, [usable]);

  if (moon === null) return <section className="sat-block"><p className="sat-muted">{t('sat.moon.noGrid')}</p></section>;
  const below = moon.el_deg < 0;
  return (
    <section className="sat-block" aria-label={t('sat.moon.title')}>
      <h4 className="sat-block-title">{t('sat.moon.title')}</h4>
      <dl className="sat-data sat-data--small">
        <div><dt>{t('sat.ant.az')}</dt><dd><b>{moon.az_deg.toFixed(1)}°</b></dd></div>
        <div><dt>{t('sat.ant.el')}</dt><dd><b>{moon.el_deg.toFixed(1)}°</b></dd></div>
        <div><dt>{t('sat.moon.distance')}</dt><dd>{Math.round(moon.distance_km).toLocaleString()} km</dd></div>
        <div><dt>{t('sat.moon.rise')}</dt><dd>{hhmm(moon.rise_unix)} UTC</dd></div>
        <div><dt>{t('sat.moon.set')}</dt><dd>{hhmm(moon.set_unix)} UTC</dd></div>
      </dl>
      {below ? <p className="sat-status warn">{t('sat.moon.below')}</p> : null}
      <button type="button" className="glass sstv-btn" disabled={!usable || below} data-tip={t('sat.moon.pointTip')} onClick={() => void send(moon)}>
        {t('sat.moon.point')}
      </button>
      <label className="sat-field sat-field--check" data-tip={t('sat.moon.followTip')}>
        <input type="checkbox" checked={follow} disabled={!usable} onChange={(e) => { last.current = null; setFollow(e.target.checked); }} />
        <span>{t('sat.moon.follow')}</span>
      </label>
      {satTracking ? <p className="sat-muted">{t('sat.moon.satBusy')}</p> : null}
      {error ? <p className="sat-status warn">{error}</p> : null}
    </section>
  );
}
