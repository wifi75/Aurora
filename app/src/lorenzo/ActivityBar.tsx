import { useQuery } from '@tanstack/react-query';
import { useMemo } from 'react';
import { getClusterSpots, getHistory, getOnline, getSolar } from '../api/client';
import { useT } from '../i18n';
import { bandActivity, busiestBands, dtOut, type AlertItem } from './model';

/**
 * La barra in basso di Lorenzo: stazioni attive per banda (decode dell'ultima ora dall'archivio storico e spot del cluster dell'ultima mezz'ora,
 * con le bande piu' attive nel suggerimento), indici solari (se il servizio «Sole» e' acceso nelle Impostazioni > Online) e scarto DT.
 */
export function ActivityBar({ items, dtMax, band, coord = '', utc = '' }: { items: ReadonlyMap<string, AlertItem>; dtMax: number; band: string | null; coord?: string; utc?: string }) {
  const t = useT();
  const history = useQuery({ queryKey: ['lorenzo-activity-history'], queryFn: () => getHistory({ q: '', band: '', mode: '', period: '1h' }, 0, 500), retry: false, refetchInterval: 60_000 });
  const spots = useQuery({ queryKey: ['lorenzo-activity-spots'], queryFn: () => getClusterSpots(500), retry: false, refetchInterval: 60_000 });
  const online = useQuery({ queryKey: ['online'], queryFn: getOnline, retry: false });
  const solar = useQuery({ queryKey: ['online-solar'], queryFn: getSolar, retry: false, refetchInterval: 300_000, enabled: online.data?.solar === true });
  const activity = useMemo(() => bandActivity(history.data?.rows ?? [], spots.data?.spots ?? [], Date.now()), [history.data, spots.data]);
  const top = busiestBands(activity);
  const max = Math.max(1, ...activity.map((a) => a.decoded + a.spotted));
  const tip = top.length > 0 ? top.map((a) => t('lor.act.row', { band: a.band, dec: a.decoded, spot: a.spotted })).join('\n') : t('lor.act.none');
  const dts = [...items.values()].map((a) => a.dt);
  const out = dts.filter((d) => dtOut(d, dtMax)).length;
  const avg = dts.length > 0 ? dts.reduce((x, y) => x + y, 0) / dts.length : null;
  const data = solar.data?.solar.data ?? null;
  return (
    <footer className="lor-foot lor-glass">
      <span className="lor-act" title={`${t('lor.act.title')}\n${tip}`} aria-label={t('lor.act.title')}>
        {activity.map((a) => {
          const n = a.decoded + a.spotted;
          return (
            <span key={a.band} className={`lor-act-band${a.band === band ? ' lor-act-band--on' : ''}`} title={t('lor.act.row', { band: a.band, dec: a.decoded, spot: a.spotted })}>
              <span className="lor-act-bar" style={{ '--h': `${Math.round((n / max) * 100)}%` } as React.CSSProperties} />
              <span className="lor-act-name">{a.band.replace('m', '')}</span>
            </span>
          );
        })}
      </span>
      <span className={`lor-foot-dt${out > 0 ? ' lor-dt--out' : ''}`} title={t('tip.lor.dt', { max: dtMax.toFixed(1) })}>
        {t('lor.dtStat', { out, n: dts.length, avg: avg === null ? '—' : avg.toFixed(1) })}
      </span>
      <span className="lor-solar" title={data?.updated ?? t('lor.solarOff')}>
        {data ? (
          <>
            SFI <b>{data.sfi ?? '—'}</b> · A <b>{data.a_index ?? '—'}</b> · K <b>{data.k_index ?? '—'}</b>
          </>
        ) : (
          t('lor.solarOff')
        )}
      </span>
      {coord ? <span className="lor-foot-coord">{coord}</span> : null}
      {utc ? <span className="lor-foot-utc">{utc} UTC</span> : null}
    </footer>
  );
}
