/*
 * Pagina di sviluppo (non entra nella versione pubblicata): disegna i pezzi dell'interfaccia con i loro stili veri, con dati finti, e misura il
 * contrasto di ogni testo contro il suo sfondo nei due temi. Si apre con `npm run dev` su /colori.html; `window.verificaColori()` dice
 * quali testi hanno meno di 4,5:1 (3:1 se grandi). Serve a non scoprire i colori sbagliati uno alla volta dallo schermo del proprietario.
 */
import '@fontsource/ibm-plex-sans/400.css';
import '@fontsource/ibm-plex-sans/500.css';
import '@fontsource/jetbrains-mono/400.css';
import '@fontsource/jetbrains-mono/500.css';
import 'flag-icons/css/flag-icons.min.css';
import './styles/tokens.css';
import './styles/base.css';
import './styles/components.css';
import './styles/glass.css';
import './styles/onair.css';
import './styles/radiodisplay.css';
import './styles/bozze.css';
import './styles/appearance.css';
import './styles/pulsanti-tema-scuro.css';
import { createRoot } from 'react-dom/client';
import type { DecodedMessage } from './api/schemas';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import type { StationStatus } from './api/schemas';
import { CqStrip } from './components/CqStrip';
import { DecodeList } from './components/DecodeList';
import { Footer } from './components/Footer';
import { RxControls } from './components/RxControls';
import { StatusBar } from './components/StatusBar';
import { TxCommands } from './components/TxCommands';
import { TxPanel } from './components/TxPanel';
import { applyTheme } from './lib/theme';

document.documentElement.dataset.bozza = 'a';

const row = (id: number, text: string, tag: DecodedMessage['tag'], over: Partial<DecodedMessage> = {}): DecodedMessage => ({
  id, time_ms: 45_015_000 + id * 15_000, snr: -12, delta_time: 0.3, freq_hz: 1500 + id * 40, text, tag, country: 'Italy', ...over,
});
const TAGS = ['cq', 'new_dxcc', 'new_dxcc_band', 'new_zone', 'new_itu', 'new_grid', 'new_px', 'new_call', 'worked_call', 'auto'] as const;
const decodes: DecodedMessage[] = [
  ...TAGS.map((t, i) => row(i + 1, `CQ IZ${i}ABC JN70`, t, { country: i % 2 ? 'Finland' : 'Japan', unconfirmed: i === 3 })),
  row(20, 'IU3WJQ IZ8PPI R-12', null),
  row(21, 'IU3WJQ IZ8PPI JN70', null),
  row(22, 'IU3WJQ IZ8PPI RR73', null),
  row(23, 'IZ8PPI IU3WJQ -05', null),
  row(-1, 'IZ8PPI IU3WJQ R-12', null, { snr: 0 }),
];

const status: StationStatus = {
  dial_hz: 7_074_000, mode: 'FT8', tx_enabled: true, transmitting: true, decoding: false,
  de_call: 'IU3WJQ', de_grid: 'JN55', dx_call: 'IZ8PPI', dx_grid: 'JN70', report: '-10',
  tx_df: 1612, rx_df: 1612, tr_period: 15, tx_message: 'IZ8PPI IU3WJQ R-12',
};
const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });

function Prova() {
  return (
    <div style={{ padding: 12, display: 'grid', gap: 16 }}>
      <section style={{ height: 420 }}>
        <DecodeList decodes={decodes} onReply={() => undefined} myCall="IU3WJQ" myGrid="JN55" dxCall="IZ8PPI" columnsKey="colori.prova" allColumns />
      </section>
      <QueryClientProvider client={client}>
        <section style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
          <div style={{ height: 380 }}><TxPanel txAllowed status={status} decodes={decodes} /></div>
          <div style={{ height: 380 }}><TxPanel txAllowed status={{ ...status, transmitting: false, tx_message: null, dx_call: null }} decodes={[]} /></div>
        </section>
      </QueryClientProvider>
      <QueryClientProvider client={client}>
        <section style={{ display: 'grid', gap: 8 }}>
          <StatusBar status={status} connection="open" />
          <TxCommands txAllowed status={status} />
          <RxControls mode="FT8" />
          <Footer />
        </section>
      </QueryClientProvider>
      <section style={{ height: 120 }}><CqStrip decodes={decodes} onReply={() => undefined} /></section>
      <section style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
        <button type="button" className="glass chip">Chip</button>
        <button type="button" className="glass chip glass--on">Chip acceso</button>
        <button type="button" className="rd-tune">TUNE</button>
        <button type="button" className="rd-tune rd-tune--on">SPLIT</button>
      </section>
    </div>
  );
}

function luminance([r, g, b]: number[]): number {
  const f = (v: number) => { const c = v / 255; return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
  return 0.2126 * f(r!) + 0.7152 * f(g!) + 0.0722 * f(b!);
}
function parse(c: string): number[] {
  const cm = c.match(/color\(srgb ([^)]+)\)/);
  if (cm) {
    const q = cm[1]!.split(/[ /]+/).filter(Boolean).map(Number);
    return [(q[0] ?? 0) * 255, (q[1] ?? 0) * 255, (q[2] ?? 0) * 255, q[3] ?? 1];
  }
  const m = c.match(/rgba?\(([^)]+)\)/);
  if (!m) return [0, 0, 0, 0];
  const p = m[1]!.split(/[ ,/]+/).filter(Boolean).map(Number);
  return [p[0] ?? 0, p[1] ?? 0, p[2] ?? 0, p[3] ?? 1];
}
function over(top: number[], bottom: number[]): number[] {
  const a = top[3] ?? 1;
  return [0, 1, 2].map((i) => (top[i] ?? 0) * a + (bottom[i] ?? 0) * (1 - a)).concat([1]);
}
function backdrop(el: Element): number[] {
  let acc = [0, 0, 0, 0];
  const layers: number[][] = [];
  for (let e: Element | null = el; e; e = e.parentElement) {
    const cs = getComputedStyle(e);
    const bg = parse(cs.backgroundColor);
    if ((bg[3] ?? 0) > 0) layers.push(bg);
    // sfondi a gradiente: si prende il colore piu' lontano dal testo (caso peggiore) tra le tappe, come colore pieno
    if (cs.backgroundImage.includes('gradient')) {
      const stops = [...cs.backgroundImage.matchAll(/(?:rgba?|color)\([^)]+\)/g)].map((m) => parse(m[0]));
      if (stops.length) layers.push(stops.reduce((a, b) => ((a[3] ?? 1) >= (b[3] ?? 1) ? a : b)));
    }
    if ((bg[3] ?? 0) >= 1) break;
  }
  const page = getComputedStyle(document.body).backgroundColor;
  let base = parse(page);
  if ((base[3] ?? 0) === 0) base = [11, 14, 20, 1];
  acc = base;
  for (const l of layers.reverse()) acc = over(l, acc);
  return acc;
}
function ratio(a: number[], b: number[]): number {
  const la = luminance(a), lb = luminance(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

export interface Bassa { testo: string; classe: string; colore: string; sfondo: string; rapporto: number }
function misura(): Bassa[] {
  const out: Bassa[] = [];
  const seen = new Set<string>();
  const walker = document.createTreeWalker(document.getElementById('root')!, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const text = (n.textContent ?? '').trim();
    const el = n.parentElement;
    if (!text || !el) continue;
    const cs = getComputedStyle(el);
    if (cs.visibility === 'hidden' || cs.display === 'none') continue;
    const r = el.getBoundingClientRect();
    if (r.width === 0 || r.height === 0) continue;
    const fg0 = parse(cs.color);
    const bg = backdrop(el);
    const fg = over([fg0[0]!, fg0[1]!, fg0[2]!, (fg0[3] ?? 1) * Number(cs.opacity)], bg);
    const rr = ratio(fg, bg);
    const grande = parseFloat(cs.fontSize) >= 18 || (parseFloat(cs.fontSize) >= 14 && Number(cs.fontWeight) >= 700);
    if (rr < (grande ? 3 : 4.5)) {
      const key = `${el.className}|${cs.color}|${bg.join(',')}`;
      if (seen.has(key)) continue;
      seen.add(key);
      out.push({ testo: text.slice(0, 30), classe: String(el.className).slice(0, 60), colore: cs.color, sfondo: `rgb(${bg.slice(0, 3).map(Math.round).join(',')})`, rapporto: Math.round(rr * 100) / 100 });
    }
  }
  return out.sort((a, b) => a.rapporto - b.rapporto);
}
// senza transizioni: si misura il colore finale, non uno a meta' del passaggio da un tema all'altro
const noTransizioni = document.createElement('style');
noTransizioni.textContent = '*, *::before, *::after { transition: none !important; animation: none !important; }';
document.head.appendChild(noTransizioni);
(window as unknown as { verificaColori: (tema: 'dark' | 'light') => Promise<Bassa[]> }).verificaColori = async (tema) => {
  applyTheme(document.documentElement, tema);
  await new Promise((r) => setTimeout(r, 200));
  return misura();
};

createRoot(document.getElementById('root')!).render(<Prova />);
