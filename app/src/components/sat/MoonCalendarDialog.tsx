import { useState, type KeyboardEvent } from 'react';
import { createPortal } from 'react-dom';
import { useQuery } from '@tanstack/react-query';
import { getSatMoonCalendar, type MoonDay } from '../../api/client';
import { useLang, useT } from '../../i18n';

/** Elevazione massima (gradi) da cui un giorno e' buono per l'EME, e sotto cui e' scarso. */
export const MOON_EL_HIGH = 30;
export const MOON_EL_LOW = 10;

/**
 * La griglia del mese in UTC, da lunedi' a domenica: `null` per le caselle vuote prima del primo giorno e dopo l'ultimo, poi i numeri dei
 * giorni. Le righe sono sempre complete (multipli di 7).
 */
export function monthGrid(year: number, month: number): (number | null)[] {
  const lead = (new Date(Date.UTC(year, month - 1, 1)).getUTCDay() + 6) % 7;
  const days = new Date(Date.UTC(year, month, 0)).getUTCDate();
  const cells: (number | null)[] = Array.from({ length: lead }, () => null);
  for (let d = 1; d <= days; d++) cells.push(d);
  while (cells.length % 7 !== 0) cells.push(null);
  return cells;
}

/** Il mese dopo (`step` 1) o prima (`step` -1), con il cambio d'anno. */
export function shiftMonth(year: number, month: number, step: number): [number, number] {
  const i = year * 12 + (month - 1) + step;
  return [Math.floor(i / 12), (i % 12) + 1];
}

/** Classe della casella secondo l'elevazione massima della Luna quel giorno. */
export function elevationBand(maxEl: number): 'high' | 'mid' | 'low' {
  return maxEl >= MOON_EL_HIGH ? 'high' : maxEl >= MOON_EL_LOW ? 'mid' : 'low';
}

function hhmm(unix: number | null | undefined): string {
  if (unix === null || unix === undefined) return '—';
  const d = new Date(unix * 1000);
  return `${String(d.getUTCHours()).padStart(2, '0')}:${String(d.getUTCMinutes()).padStart(2, '0')}`;
}

/** I nomi brevi dei giorni da lunedi' a domenica nella lingua data (dal lunedi' 1 gennaio 2024). */
export function weekdayNames(lang: string): string[] {
  const fmt = new Intl.DateTimeFormat(lang, { weekday: 'short', timeZone: 'UTC' });
  return Array.from({ length: 7 }, (_, i) => fmt.format(new Date(Date.UTC(2024, 0, 1 + i))));
}

/** «Dicembre 2026» nella lingua data, con l'iniziale maiuscola. */
export function monthTitle(lang: string, year: number, month: number): string {
  const s = new Intl.DateTimeFormat(lang, { month: 'long', year: 'numeric', timeZone: 'UTC' }).format(new Date(Date.UTC(year, month - 1, 15)));
  return s.charAt(0).toLocaleUpperCase(lang) + s.slice(1);
}

interface Props {
  onClose(): void;
}

/**
 * Il calendario del mese della Luna in una finestra a parte: per ogni giorno UTC sorgere, tramonto ed elevazione massima per il locatore
 * della stazione; i giorni con la Luna alta (buoni per l'EME) hanno lo sfondo piu' marcato. Frecce per cambiare mese, «Oggi» per tornare
 * al mese in corso, Esc o la X per chiudere.
 */
export function MoonCalendarDialog({ onClose }: Props) {
  const t = useT();
  const lang = useLang((s) => s.lang);
  const now = new Date();
  const today = { y: now.getUTCFullYear(), m: now.getUTCMonth() + 1, d: now.getUTCDate() };
  const [[year, month], setYm] = useState<[number, number]>([today.y, today.m]);
  const q = useQuery({ queryKey: ['sat-moon-cal', year, month], queryFn: () => getSatMoonCalendar(year, month), retry: false, staleTime: 3_600_000 });
  const byDay = new Map<number, MoonDay>((q.data ?? []).map((d) => [d.day, d]));
  const isThisMonth = year === today.y && month === today.m;
  const names = weekdayNames(lang);
  const title = monthTitle(lang, year, month);

  const keys = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      // l'Esc chiude la finestra e basta: non deve arrivare al tasto che ferma la trasmissione
      e.stopPropagation();
      onClose();
    }
  };

  return createPortal(
    <div className="digi-modal" role="dialog" aria-modal="true" aria-label={`${t('moon.cal.title')} · ${title}`} onKeyDown={keys} onClick={(e) => (e.target === e.currentTarget ? onClose() : undefined)}>
      <div className="digi-dialog mcal">
        <header className="mcal-head">
          <button type="button" className="moon-btn mcal-nav" aria-label={t('moon.cal.prev')} title={t('moon.cal.prev')} onClick={() => setYm(shiftMonth(year, month, -1))}>◀</button>
          <strong className="mcal-title" aria-live="polite">{title}</strong>
          <button type="button" className="moon-btn mcal-nav" aria-label={t('moon.cal.next')} title={t('moon.cal.next')} onClick={() => setYm(shiftMonth(year, month, 1))}>▶</button>
          <button type="button" className="moon-btn" disabled={isThisMonth} onClick={() => setYm([today.y, today.m])}>{t('moon.cal.today')}</button>
          <span className="mcal-utc">UTC</span>
          <button type="button" className="moon-btn mcal-close" autoFocus aria-label={t('moon.cal.close')} title={t('moon.cal.close')} onClick={onClose}>✕</button>
        </header>
        {q.data === null ? (
          <p className="moon-muted">{t('sat.moon.noGrid')}</p>
        ) : (
          <div className="mcal-scroll">
            <div className="mcal-grid" role="grid" aria-busy={q.isLoading}>
              {names.map((n, i) => (
                <div key={`h${i}`} className="mcal-wd" role="columnheader">{n}</div>
              ))}
              {monthGrid(year, month).map((d, i) => {
                if (d === null) return <div key={`e${i}`} className="mcal-day mcal-day--empty" aria-hidden="true" />;
                const info = byDay.get(d);
                const band = info ? elevationBand(Math.round(info.max_el_deg)) : null;
                const isToday = isThisMonth && d === today.d;
                return (
                  <div
                    key={d}
                    role="gridcell"
                    className={`mcal-day${band ? ` mcal-day--${band}` : ''}${isToday ? ' mcal-day--today' : ''}`}
                    aria-current={isToday ? 'date' : undefined}
                    title={info ? `${t('sat.moon.rise')} ${hhmm(info.rise_unix)} · ${t('sat.moon.set')} ${hhmm(info.set_unix)} UTC · ${t('moon.cal.maxEl')} ${info.max_el_deg.toFixed(0)}°` : undefined}
                  >
                    <span className="mcal-num">{d}</span>
                    {info ? (
                      <>
                        <span className="mcal-line">↑ {hhmm(info.rise_unix)}</span>
                        <span className="mcal-line">↓ {hhmm(info.set_unix)}</span>
                        <span className="mcal-el">{info.max_el_deg.toFixed(0)}°</span>
                      </>
                    ) : null}
                  </div>
                );
              })}
            </div>
          </div>
        )}
        <footer className="mcal-legend">
          <span><i className="mcal-swatch mcal-day--high" />{t('moon.cal.high', { el: MOON_EL_HIGH })}</span>
          <span><i className="mcal-swatch mcal-day--mid" />{t('moon.cal.mid', { lo: MOON_EL_LOW, hi: MOON_EL_HIGH })}</span>
          <span><i className="mcal-swatch mcal-day--low" />{t('moon.cal.low', { el: MOON_EL_LOW })}</span>
        </footer>
      </div>
    </div>,
    document.body,
  );
}
