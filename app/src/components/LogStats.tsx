import { useEffect, useState, type CSSProperties } from 'react';
import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { getLogStats, type LogStatsCount, type LogStatsFilter, type LogStatsResponse } from '../api/client';
import { useT } from '../i18n';
import { useLang } from '../i18n/lang';
import { heatLevel, monthNames, percent, reducedMotion, sortBands, weekdayNames } from '../lib/logStats';

/** I numeri delle carte salgono da zero al valore in circa mezzo secondo (fermi se il sistema chiede meno movimento). */
export function useCountUp(target: number, runKey: string, ms = 500): number {
  const [shown, setShown] = useState(target);
  useEffect(() => {
    if (reducedMotion() || target <= 0 || typeof requestAnimationFrame !== 'function') {
      setShown(target);
      return;
    }
    let frame = 0;
    const start = performance.now();
    const step = (now: number) => {
      const k = Math.min(1, (now - start) / ms);
      setShown(Math.round(target * (1 - (1 - k) ** 3)));
      if (k < 1) frame = requestAnimationFrame(step);
    };
    setShown(0);
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [target, runKey, ms]);
  return shown;
}

/**
 * Statistiche del log interno (solo PC): filtri, carte, QSO per mese, per banda e per modo, diplomi, conferme e mappa oraria. I conti li fa
 * il core (`GET /api/v1/log/stats`): il browser non scarica il log. All'apertura e a ogni filtro le barre crescono e i numeri salgono.
 */
export function LogStats() {
  const t = useT();
  const [filter, setFilter] = useState<LogStatsFilter>({});
  const query = useQuery({ queryKey: ['log-stats', filter], queryFn: () => getLogStats(filter), retry: false, placeholderData: keepPreviousData });
  const data = query.data;
  // la chiave riparte a ogni filtro e a ogni risposta nuova: le animazioni CSS ripartono da capo
  const runKey = `${filter.year ?? ''}|${filter.band ?? ''}|${filter.mode ?? ''}|${data?.total ?? '-'}|${query.dataUpdatedAt}`;

  return (
    <section className="panel stats-card lstats" aria-busy={query.isFetching}>
      <header className="lstats-head">
        <h2 className="panel-title">{t('lstats.title')}</h2>
        <Filters data={data} filter={filter} onChange={setFilter} />
      </header>
      {query.isError ? (
        <p className="notice">{t('lstats.unavailable')}</p>
      ) : !data ? (
        <p className="muted">{t('set.loading')}</p>
      ) : (
        <Body key={runKey} data={data} filter={filter} runKey={runKey} />
      )}
    </section>
  );
}

function Filters({ data, filter, onChange }: { data?: LogStatsResponse; filter: LogStatsFilter; onChange: (f: LogStatsFilter) => void }) {
  const t = useT();
  const select = (key: keyof LogStatsFilter, label: string, options: readonly string[]) => (
    <label className="lstats-filter">
      <span className="muted">{label}</span>
      <select value={filter[key] ?? ''} onChange={(e) => onChange({ ...filter, [key]: e.target.value || undefined })}>
        <option value="">{t('lstats.all')}</option>
        {options.map((o) => (
          <option key={o} value={o}>
            {o}
          </option>
        ))}
      </select>
    </label>
  );
  return (
    <div className="lstats-filters">
      {select('year', t('lstats.year'), (data?.years ?? []).map(String))}
      {select('band', t('stats.band'), sortBands(data?.bands ?? []))}
      {select('mode', t('lstats.mode'), data?.modes ?? [])}
    </div>
  );
}

function Body({ data, filter, runKey }: { data: LogStatsResponse; filter: LogStatsFilter; runKey: string }) {
  const t = useT();
  if (data.total === 0) return <p className="muted">{t('lstats.empty')}</p>;
  return (
    <div className="lstats-body">
      <Cards data={data} runKey={runKey} />
      <Months data={data} allYears={!filter.year} />
      <div className="lstats-pair">
        <HBars title={t('stats.byBand')} items={sortBands(data.by_band.map((c) => c.key)).map((k) => data.by_band.find((c) => c.key === k) as LogStatsCount)} />
        <HBars title={t('lstats.byMode')} items={data.by_mode} />
      </div>
      <div className="lstats-pair">
        <Awards data={data} />
        <Confirms data={data} />
      </div>
      <Heat data={data} />
    </div>
  );
}

function Card({ label, value, runKey, suffix, sub }: { label: string; value: number; runKey: string; suffix?: string; sub?: string }) {
  const shown = useCountUp(value, runKey);
  return (
    <div className="stats-tile lstats-card">
      <strong className="data">
        {shown.toLocaleString()}
        {suffix ? <small className="muted">{suffix}</small> : null}
      </strong>
      <span className="muted">{label}</span>
      {sub ? <span className="muted lstats-sub">{sub}</span> : null}
    </div>
  );
}

function Cards({ data, runKey }: { data: LogStatsResponse; runKey: string }) {
  const t = useT();
  return (
    <div className="stats-tiles lstats-cards">
      <Card label={t('lstats.total')} value={data.total} runKey={runKey} />
      {data.dxcc ? <Card label={t('lstats.countries')} value={data.dxcc.worked} runKey={runKey} suffix={` / ${data.dxcc.total}`} /> : null}
      <Card label={t('lstats.confirmed')} value={percent(data.confirmed, data.total)} runKey={runKey} suffix=" %" sub={t('stats.of', { n: data.confirmed.toLocaleString(), total: data.total.toLocaleString() })} />
      {data.farthest ? (
        <Card label={t('lstats.farthest')} value={data.farthest.km} runKey={runKey} suffix=" km" sub={`${data.farthest.call} · ${data.farthest.grid}`} />
      ) : null}
    </div>
  );
}

function Months({ data, allYears }: { data: LogStatsResponse; allYears: boolean }) {
  const t = useT();
  const lang = useLang((s) => s.lang);
  const names = monthNames(lang);
  const max = Math.max(1, ...data.by_month);
  return (
    <div className="lstats-box">
      <h3 className="lstats-h">
        {t('lstats.byMonth')}
        {allYears ? <span className="muted"> · {t('lstats.allYears')}</span> : null}
      </h3>
      <div className="lstats-months" role="list">
        {data.by_month.map((n, i) => (
          <div key={i} className="lstats-month" role="listitem" title={`${names[i]}: ${n.toLocaleString()} QSO`}>
            <span className="lstats-month-n data">{n > 0 ? n.toLocaleString() : ''}</span>
            <span className="lstats-month-track">
              <i className="lstats-vbar" style={{ height: `${(n / max) * 100}%`, '--i': i } as CSSProperties} />
            </span>
            <span className="lstats-month-l muted">{names[i]}</span>
          </div>
        ))}
      </div>
    </div>
  );
}

function HBars({ title, items, total }: { title: string; items: readonly LogStatsCount[]; total?: number }) {
  const max = total ?? Math.max(1, ...items.map((c) => c.qsos));
  return (
    <div className="lstats-box">
      <h3 className="lstats-h">{title}</h3>
      <ul className="lstats-hbars">
        {items.map((c, i) => (
          <li key={c.key}>
            <span className="lstats-hbar-l data">{c.key}</span>
            <span className="stats-progress lstats-hbar-track">
              <i className="lstats-hbar" style={{ width: `${max > 0 ? Math.min(100, (c.qsos / max) * 100) : 0}%`, '--i': i } as CSSProperties} />
            </span>
            <span className="lstats-hbar-n data">{c.qsos.toLocaleString()}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

function Awards({ data }: { data: LogStatsResponse }) {
  const t = useT();
  const rows: Array<{ key: string; worked: number; total: number }> = [];
  if (data.dxcc) rows.push({ key: 'DXCC', ...data.dxcc });
  if (data.waz) rows.push({ key: 'WAZ', ...data.waz });
  if (data.was) rows.push({ key: 'WAS', ...data.was });
  if (rows.length === 0) return null;
  return (
    <div className="lstats-box">
      <h3 className="lstats-h">{t('lstats.awards')}</h3>
      <ul className="lstats-hbars">
        {rows.map((r, i) => (
          <li key={r.key}>
            <span className="lstats-hbar-l data">{r.key}</span>
            <span className="stats-progress lstats-hbar-track">
              <i className="lstats-hbar" style={{ width: `${Math.min(100, (r.worked / r.total) * 100)}%`, '--i': i } as CSSProperties} />
            </span>
            <span className="lstats-hbar-n data">
              {r.worked}/{r.total}
            </span>
          </li>
        ))}
      </ul>
    </div>
  );
}

function Confirms({ data }: { data: LogStatsResponse }) {
  const t = useT();
  const names: Record<string, string> = { lotw: 'LoTW', qrz: 'QRZ.com', eqsl: 'eQSL', qsl: t('lstats.paper') };
  const order = ['lotw', 'qrz', 'eqsl', 'qsl'];
  const items = order.flatMap((k) => data.confirmed_by.filter((c) => c.key === k).map((c) => ({ key: names[k] ?? k, qsos: c.qsos })));
  return <HBars title={t('lstats.confirms')} items={items} total={data.total} />;
}

function Heat({ data }: { data: LogStatsResponse }) {
  const t = useT();
  const lang = useLang((s) => s.lang);
  const days = weekdayNames(lang);
  const max = Math.max(0, ...data.by_hour.flat());
  return (
    <div className="lstats-box">
      <h3 className="lstats-h" title={t('lstats.whenTip')}>
        {t('lstats.when')} <span className="muted">· {t('lstats.whenTip')}</span>
      </h3>
      <div className="lstats-heat" role="table">
        <span />
        {Array.from({ length: 24 }, (_, h) => (
          <span key={h} className="lstats-heat-h muted data">
            {h % 3 === 0 ? String(h).padStart(2, '0') : ''}
          </span>
        ))}
        {data.by_hour.map((row, d) => (
          <div key={d} className="lstats-heat-row" role="row">
            <span className="lstats-heat-d muted">{days[d]}</span>
            {row.map((n, h) => (
              <i
                key={h}
                className={`lstats-cell lstats-cell--${heatLevel(n, max)}`}
                style={{ '--i': d * 24 + h } as CSSProperties}
                title={t('lstats.cell', { day: days[d] ?? '', hour: String(h).padStart(2, '0'), n: n.toLocaleString() })}
              />
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}
