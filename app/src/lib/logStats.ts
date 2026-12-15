/** Calcoli della scheda «Statistiche del log»: ordine delle bande, percentuali, livelli della mappa oraria, nomi di mesi e giorni. */

/** Le bande dalla piu' lunga alla piu' corta (le altre in fondo, in ordine alfabetico). */
const BAND_ORDER = ['2190m', '630m', '160m', '80m', '60m', '40m', '30m', '20m', '17m', '15m', '12m', '10m', '6m', '4m', '2m', '1.25m', '70cm', '33cm', '23cm', '13cm', '9cm', '6cm', '3cm'];

export function sortBands(bands: readonly string[]): string[] {
  const at = (b: string) => {
    const i = BAND_ORDER.indexOf(b.toLowerCase());
    return i < 0 ? BAND_ORDER.length : i;
  };
  return [...bands].sort((a, b) => at(a) - at(b) || a.localeCompare(b));
}

/** Percentuale intera di `n` su `total` (0 se il totale e' 0). */
export function percent(n: number, total: number): number {
  return total > 0 ? Math.round((n / total) * 100) : 0;
}

/** Livello di colore di una casella della mappa oraria: 0 (nessun QSO) .. 4 (il massimo). */
export function heatLevel(n: number, max: number): number {
  if (n <= 0 || max <= 0) return 0;
  return Math.min(4, Math.max(1, Math.ceil((n / max) * 4)));
}

/** I nomi brevi dei 12 mesi nella lingua scelta. */
export function monthNames(lang: string): string[] {
  const f = new Intl.DateTimeFormat(lang, { month: 'short', timeZone: 'UTC' });
  return Array.from({ length: 12 }, (_, m) => f.format(new Date(Date.UTC(2026, m, 1))));
}

/** I nomi brevi dei giorni da lunedi' a domenica nella lingua scelta. */
export function weekdayNames(lang: string): string[] {
  const f = new Intl.DateTimeFormat(lang, { weekday: 'short', timeZone: 'UTC' });
  // 2026-01-05 e' un lunedi'
  return Array.from({ length: 7 }, (_, d) => f.format(new Date(Date.UTC(2026, 0, 5 + d))));
}

/** Vero se il sistema chiede meno movimento. */
export function reducedMotion(): boolean {
  return typeof window !== 'undefined' && typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}
