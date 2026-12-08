import { useEffect, useState } from 'react';
import type { AwardStats } from '../api/client';
import { applyTheme } from '../lib/theme';
import { LorenzoWindow } from './LorenzoWindow';
import { ALERT_KINDS, type AlertItem, type AlertKind } from './model';

/**
 * PROVA A SCHERMO di Lorenzo con DATI FINTI (`/?demo=1#/finestra/lorenzo`): la finestra vera, senza radio e senza chiamate al motore.
 * Non e' raggiungibile dai menu.
 */

const HOME = 'IO91wm';

/** Stazioni finte: nominativi di prova sul modello di IU3ABC, paesi e locatori sparsi nel mondo. */
const FAKE: ReadonlyArray<{ call: string; country: string; grid: string }> = [
  { call: 'JA1ABC', country: 'Japan', grid: 'PM95' },
  { call: 'VK2ABC', country: 'Australia', grid: 'QF56' },
  { call: 'ZL1ABC', country: 'New Zealand', grid: 'RF72' },
  { call: 'PY2ABC', country: 'Brazil', grid: 'GG66' },
  { call: 'LU1ABC', country: 'Argentina', grid: 'GF05' },
  { call: 'W1ABC', country: 'United States', grid: 'FN42' },
  { call: 'K6ABC', country: 'United States', grid: 'CM87' },
  { call: 'VE3ABC', country: 'Canada', grid: 'FN03' },
  { call: 'ZS6ABC', country: 'South Africa', grid: 'KG44' },
  { call: '5Z4ABC', country: 'Kenya', grid: 'KI88' },
  { call: 'VU2ABC', country: 'India', grid: 'MK82' },
  { call: 'HS0ABC', country: 'Thailand', grid: 'OK03' },
  { call: 'BY1ABC', country: 'China', grid: 'OM89' },
  { call: 'UA0ABC', country: 'Asiatic Russia', grid: 'NO26' },
  { call: 'TF3ABC', country: 'Iceland', grid: 'HP94' },
  { call: 'OX3ABC', country: 'Greenland', grid: 'GP47' },
  { call: 'KH6ABC', country: 'Hawaii', grid: 'BL11' },
  { call: 'CE3ABC', country: 'Chile', grid: 'FF46' },
  { call: '9M2ABC', country: 'West Malaysia', grid: 'OJ03' },
  { call: 'A61ABC', country: 'United Arab Emirates', grid: 'LL75' },
  { call: 'EA8ABC', country: 'Canary Islands', grid: 'IL18' },
  { call: 'VP8ABC', country: 'Falkland Islands', grid: 'GD18' },
  { call: 'FK8ABC', country: 'New Caledonia', grid: 'RG37' },
  { call: '3B8ABC', country: 'Mauritius', grid: 'LG89' },
];
const BANDS = ['20m', '17m', '15m', '40m', '10m'];

function rnd<T>(list: readonly T[]): T {
  return list[Math.floor(Math.random() * list.length)]!;
}

let nextId = 1;
function fakeItem(now: number): AlertItem {
  const s = rnd(FAKE);
  const top = rnd<AlertKind>(['wanted', 'dxcc', 'dxccBand', 'zone', 'itu', 'grid', 'grid', 'px', 'pota', 'callBand']);
  const kinds = [...new Set([top, ...(Math.random() < 0.3 ? [rnd<AlertKind>(['grid', 'px', 'zone'])] : [])])].sort((a, b) => ALERT_KINDS.indexOf(a) - ALERT_KINDS.indexOf(b));
  const band = rnd(BANDS);
  return {
    call: s.call,
    kinds,
    top: kinds[0]!,
    country: s.country,
    grid: s.grid,
    band,
    mode: 'FT8',
    freqHz: 14_074_000 + Math.floor(Math.random() * 2500),
    snr: Math.round(-24 + Math.random() * 30),
    timeMs: now % 86_400_000,
    since: now,
    decodeId: nextId++,
    text: `CQ ${s.call} ${s.grid}`,
    cq: Math.random() < 0.7,
    lotw: Math.random() < 0.5 ? '2026-11-30' : null,
    continent: null,
    state: null,
    dt: Math.round((Math.random() * 3 - 1) * 10) / 10,
    lastQso: Math.random() < 0.3 ? '2026-10-02' : null,
    closing: false,
  };
}

function fakeBatch(n: number): Map<string, AlertItem> {
  const m = new Map<string, AlertItem>();
  const now = Date.now();
  while (m.size < n) {
    const it = fakeItem(now - Math.floor(Math.random() * 600_000));
    m.set(it.call, it);
  }
  return m;
}

const STATS: AwardStats = {
  qsos: 4821,
  dxcc_worked: 187,
  was_worked: 41,
  was_confirmed: 33,
  was_total: 50,
  ve_worked: 9,
  ve_confirmed: 6,
  ve_total: 13,
  dxcc_total: 340,
  cq_zones_worked: 34,
  cq_zones_total: 40,
  itu_zones_worked: 61,
  itu_zones_total: 90,
  grids: 412,
  prefixes: 1290,
  calls: 3610,
  bands: [
    { band: '40m', dxcc: 98, qsos: 900 },
    { band: '20m', dxcc: 162, qsos: 2100 },
    { band: '17m', dxcc: 88, qsos: 400 },
    { band: '15m', dxcc: 120, qsos: 800 },
    { band: '10m', dxcc: 74, qsos: 600 },
  ],
};

/** La finestra vera con dati finti (stazioni che arrivano ogni 4 secondi), per vedere la grafica senza radio. */
export function LorenzoDemo() {
  const [theme, setTheme] = useState<'dark' | 'light'>(() => (document.documentElement.dataset.theme === 'light' ? 'light' : 'dark'));
  const [items, setItems] = useState(() => fakeBatch(9));
  const [auto, setAuto] = useState(true);
  useEffect(() => applyTheme(document.documentElement, theme), [theme]);
  const addOne = () =>
    setItems((prev) => {
      const next = new Map(prev);
      const it = fakeItem(Date.now());
      next.delete(it.call);
      next.set(it.call, it);
      if (next.size > 16) next.delete([...next.values()].sort((a, b) => a.since - b.since)[0]!.call);
      return next;
    });
  useEffect(() => {
    if (!auto) return;
    const id = window.setInterval(addOne, 4000);
    return () => window.clearInterval(id);
  }, [auto]);
  return (
    <>
      <LorenzoWindow demo={{ items, stats: STATS, home: HOME }} />
      <div className="lor-demo-bar">
        <b>DEMO</b>
        <button type="button" className="lor-btn" onClick={addOne}>+1</button>
        <button type="button" className="lor-btn" onClick={() => setItems(fakeBatch(10))}>↻</button>
        <label className="lor-check"><input type="checkbox" checked={auto} onChange={(e) => setAuto(e.target.checked)} /> auto</label>
        <button type="button" className="lor-btn" onClick={() => setTheme((x) => (x === 'dark' ? 'light' : 'dark'))}>{theme === 'dark' ? '☀' : '☾'}</button>
      </div>
    </>
  );
}
