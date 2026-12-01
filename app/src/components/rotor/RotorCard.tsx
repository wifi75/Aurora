import { Icon } from '../Icon';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';
import { ApiError, getDxcc, getRotator, rotatorGoto, rotatorStop, type RotatorStatus } from '../../api/client';
import { useT } from '../../i18n';
import { detachedItems, useGroups } from '../../lib/detached';
import { coreText } from '../../lib/coreText';
import { bearingDeg, gridCenter, type Point } from '../../lib/geo';
import { azimuthOfPoint, longPath, unwrapAngle } from '../../lib/rotator';
import { browserStorage } from '../../lib/theme';
import { useStatusPick } from '../../state/station';
import { DetachButton } from '../DetachButton';
import { SevenSegment } from '../radio-display/SevenSegment';
import '../../styles/rotor-card.css';

/**
 * Dove sta la scheda: `digi` (pagine PSK, RTTY e CW) e `station` (la Stazione di FT8, FT4, JT65, JT9, JT4, Q65, MSK144, FST4, Fox e Contest)
 * la mettono sopra la pagina, da spostare e ridimensionare; `window` (finestra a parte, secondo schermo) e `page` (la pagina Rotore) la
 * disegnano dentro il loro spazio, piu' grande.
 */
export type RotorPlace = 'digi' | 'station' | 'window' | 'page';
type Floating = 'digi' | 'station';

interface Props {
  /** Il nominativo e il locatore del DX: da li' si calcola la direzione (corta e lunga). */
  call: string;
  grid: string;
  place: RotorPlace;
  /** Dove parte la scheda sopra la pagina se non ne ha mai avuto una salvata (coordinate della pagina). */
  startAt?: { x: number; y: number };
}

/** Le chiavi dell'archivio di una scheda sopra la pagina: PSK/RTTY/CW e Stazione ricordano posto, misura e visibilita' ognuna per se'. */
function keysOf(place: Floating) {
  const p = place === 'digi' ? 'aurora.digi.rotor' : 'aurora.station.rotor';
  return { closed: `${p}.closed`, pos: `${p}.pos`, hidden: `${p}.hidden`, width: `${p}.w` };
}
/** La posizione di Park e' del rotore, non della pagina: una sola. */
const PARK_KEY = 'aurora.digi.rotor.park';
/** I preset di direzione (0, 45, 90...) stanno dietro il pulsante «Preset»: di base chiusi, la scelta resta salvata. */
const PRESETS_KEY = 'aurora.digi.rotor.presets';
const EVENT = 'aurora-rotor-card';
const MIN_W = 110;
const MAX_W = 760;

interface Pos {
  x: number;
  y: number;
}

function readPos(key: string): Pos | null {
  try {
    const v = JSON.parse(browserStorage()?.getItem(key) ?? 'null') as Partial<Pos> | null;
    return v && Number.isFinite(v.x) && Number.isFinite(v.y) ? { x: Number(v.x), y: Number(v.y) } : null;
  } catch {
    return null;
  }
}

function remember(key: string, value: string | null): void {
  try {
    if (value === null) browserStorage()?.removeItem(key);
    else browserStorage()?.setItem(key, value);
  } catch {
    // la scelta vale comunque finche' la pagina e' aperta
  }
}

/**
 * Accende o spegne la scheda sopra la pagina (PSK/RTTY/CW: menu Vista; Stazione: pagina Rotore e Impostazioni › Finestre). Nella Stazione,
 * finche' non la si sceglie, si vede quando il rotore e' acceso nelle Impostazioni.
 */
export function setRotorCardVisible(place: Floating, shown: boolean): void {
  remember(keysOf(place).hidden, shown ? '0' : '1');
  try {
    window.dispatchEvent(new Event(EVENT));
  } catch {
    // fuori dal browser (prove) non c'e' nessuno da avvisare
  }
}

/** La scheda e' mostrata? Si aggiorna anche quando la si cambia da un'altra finestra di Aurora. */
export function useRotorCardVisible(place: Floating = 'digi'): [boolean, (v: boolean) => void] {
  const key = keysOf(place).hidden;
  const read = () => browserStorage()?.getItem(key) ?? null;
  const [stored, setStored] = useState(read);
  const enabled = useQuery({ queryKey: ['rotator'], queryFn: getRotator, retry: false, staleTime: 30_000, enabled: place === 'station' && stored === null }).data?.config.enabled === true;
  useEffect(() => {
    const sync = () => setStored(read());
    window.addEventListener(EVENT, sync);
    window.addEventListener('storage', sync);
    return () => {
      window.removeEventListener(EVENT, sync);
      window.removeEventListener('storage', sync);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
  const shown = stored === '1' ? false : stored === '0' ? true : place === 'digi' || enabled;
  return [shown, (v) => setRotorCardVisible(place, v)];
}

type Preset = number | 'dx' | 'park';


/** I pulsanti: ogni 45 gradi; dopo i 315 il 360 (per i rotori che vanno oltre il giro) oppure il DX, e infine il Park. */
function presets(max: number, wide: boolean): Preset[] {
  const out: Preset[] = [0, 45, 90, 135, 180, 225, 270, 315];
  out.push(wide && max >= 360 ? 360 : 'dx');
  out.push('park');
  return out;
}

const R = 108;
const polar = (az: number, r: number) => {
  const a = (az * Math.PI) / 180;
  return { x: Math.sin(a) * r, y: -Math.cos(a) * r };
};
const EIGHT = [['N', 0], ['NE', 45], ['E', 90], ['SE', 135], ['S', 180], ['SW', 225], ['W', 270], ['NW', 315]] as const;

/** La lancetta segue il giro piu' corto da dove stava, cosi' passando dal nord non fa il giro intero. */
function useUnwrapped(az: number | null | undefined): number | null {
  const last = useRef<number | null>(null);
  if (az === null || az === undefined) return last.current;
  last.current = last.current === null ? az : unwrapAngle(last.current, az);
  return last.current;
}

/** La zona di sovrapposizione di un rotore che va oltre i 360 gradi: da li' si arriva da due angoli diversi. */
function ZoneArc({ from, to }: { from: number; to: number }) {
  const r = R - 1;
  const a = polar(from, r);
  const b = polar(to, r);
  return <path d={`M ${a.x} ${a.y} A ${r} ${r} 0 ${to - from > 180 ? 1 : 0} 1 ${b.x} ${b.y}`} fill="none" stroke="#ffb41f" strokeWidth={4} opacity={0.85} />;
}

/**
 * L'elevazione dell'antenna vista di lato: il perno in basso a sinistra, l'orizzonte (0 gradi) a destra e lo zenit (90 gradi) in alto. Quarto di cerchio
 * graduato (etichette ogni 30 gradi fuori dall'arco), lancetta, bersaglio (il satellite) e i gradi in cifre. Stessa misura e stesso stile della bussola
 * dell'azimut (`AzimuthMini`), cosi' i testi sotto i due stanno allineati. Senza lettura (rotore solo azimut) resta tenue.
 */
export function ElevationArc({ el, target, label, disabled }: { el: number | null | undefined; target?: number | null; label: string; disabled: boolean }) {
  const R2 = 168;
  const OX = -92;
  const OY = 92;
  const clamp = (e: number) => Math.max(0, Math.min(90, e));
  const at = (e: number, r: number) => ({ x: OX + r * Math.cos((clamp(e) * Math.PI) / 180), y: OY - r * Math.sin((clamp(e) * Math.PI) / 180) });
  const known = typeof el === 'number';
  const now = known ? clamp(el) : 0;
  const needle = at(now, R2 - 10);
  const tg = typeof target === 'number' && target >= 0 ? at(target, R2 - 22) : null;
  const end0 = at(0, R2);
  const end90 = at(90, R2);
  const minor = [0, 15, 30, 45, 60, 75, 90];
  return (
    <svg className={`rotor-el${disabled || !known ? ' rotor-el--off' : ''}`} viewBox="-120 -120 240 240" role="img" aria-label={label}>
      <defs>
        <radialGradient id="rotor-el-bg" gradientUnits="userSpaceOnUse" cx={OX} cy={OY} r={R2}>
          <stop offset="0" stopColor="rgba(40,70,120,0.55)" />
          <stop offset="1" stopColor="rgba(10,20,40,0.9)" />
        </radialGradient>
      </defs>
      <path d={`M ${OX} ${OY} L ${end0.x} ${end0.y} A ${R2} ${R2} 0 0 0 ${end90.x} ${end90.y} Z`} fill="url(#rotor-el-bg)" stroke="rgba(255,255,255,0.55)" strokeWidth={3} strokeLinejoin="round" />
      {minor.map((e) => {
        const a = at(e, R2 - 2);
        const b = at(e, R2 - (e % 30 === 0 ? 16 : 9));
        return <line key={e} x1={a.x} y1={a.y} x2={b.x} y2={b.y} stroke={e % 30 === 0 ? '#f2f2f2' : 'rgba(255,255,255,0.45)'} strokeWidth={e % 30 === 0 ? 2.4 : 1.2} />;
      })}
      {[0, 30, 60, 90].map((e) => {
        const l = at(e, R2 + 14);
        return (
          <text key={e} x={l.x} y={l.y} textAnchor="middle" dominantBaseline="central" fill="#dfe6f2" fontSize={15} fontFamily="var(--font-ui)">{e}°</text>
        );
      })}
      {tg ? <circle cx={tg.x} cy={tg.y} r={8} fill="none" stroke="#ffb41f" strokeWidth={3.2} /> : null}
      {known ? <line x1={OX} y1={OY} x2={needle.x} y2={needle.y} stroke="#e8d400" strokeWidth={5} strokeLinecap="round" /> : null}
      <circle cx={OX} cy={OY} r={9} fill="#9aa6bb" stroke="rgba(0,0,0,0.5)" strokeWidth={1.5} />
    </svg>
  );
}

/** L'azimut dell'antenna visto dall'alto: bussola con N, E, S, O, la lancetta dell'antenna e il bersaglio (il satellite); stessa misura di `ElevationArc`. */
export function AzimuthMini({ az, target, label, disabled, letters = ['N', 'E', 'S', 'O'] }: { az: number | null | undefined; target?: number | null; label: string; disabled: boolean; letters?: [string, string, string, string] }) {
  const R2 = 100;
  const p = (a: number, r: number) => ({ x: r * Math.sin((a * Math.PI) / 180), y: -r * Math.cos((a * Math.PI) / 180) });
  const known = typeof az === 'number';
  const tg = typeof target === 'number' ? p(target, R2 - 18) : null;
  return (
    <svg className={`rotor-azmini${disabled || !known ? ' rotor-azmini--off' : ''}`} viewBox="-120 -120 240 240" role="img" aria-label={label}>
      <defs>
        <radialGradient id="rotor-az-bg" cx="50%" cy="50%" r="50%">
          <stop offset="0" stopColor="rgba(40,70,120,0.55)" />
          <stop offset="1" stopColor="rgba(10,20,40,0.9)" />
        </radialGradient>
      </defs>
      <circle r={R2} fill="url(#rotor-az-bg)" stroke="rgba(255,255,255,0.55)" strokeWidth={3} />
      {Array.from({ length: 24 }, (_, k) => k * 15).map((a) => {
        const big = a % 90 === 0;
        const x1 = p(a, R2 - 2);
        const x2 = p(a, R2 - (big ? 16 : a % 45 === 0 ? 12 : 8));
        return <line key={a} x1={x1.x} y1={x1.y} x2={x2.x} y2={x2.y} stroke={big ? '#f2f2f2' : 'rgba(255,255,255,0.45)'} strokeWidth={big ? 2.4 : 1.2} />;
      })}
      {[0, 90, 180, 270].map((a, k) => {
        const q = p(a, R2 - 32);
        return (
          <text key={a} x={q.x} y={q.y} textAnchor="middle" dominantBaseline="central" fill="#dfe6f2" fontSize={20} fontFamily="var(--font-ui)">{letters[k]}</text>
        );
      })}
      {tg ? <circle cx={tg.x} cy={tg.y} r={8} fill="none" stroke="#ffb41f" strokeWidth={3.2} /> : null}
      {known ? (
        <g style={{ transform: `rotate(${az}deg)` }}>
          <path d="M0 -90 L5.5 0 L3 20 L-3 20 L-5.5 0 Z" fill="#e8d400" stroke="rgba(0,0,0,0.45)" strokeWidth={0.8} strokeLinejoin="round" />
        </g>
      ) : null}
      <circle r={9} fill="#9aa6bb" stroke="rgba(0,0,0,0.5)" strokeWidth={1.5} />
    </svg>
  );
}

interface DialProps {
  status: RotatorStatus | undefined;
  sp: number | null;
  lp: number | null;
  zone: readonly [number, number] | null;
  label: string;
  /** La scritta al centro: l'azienda del rotore scelto (Yaesu, ...). */
  brand: string;
  title: string;
  disabled: boolean;
  onPick(az: number): void;
}

/** La bussola: faccia nera, tacche fini, anello chiaro, lancetta arancio-gialla, mozzo metallico e la targhetta gialla con il bersaglio. */
function Dial({ status, sp, lp, zone, label, brand, title, disabled, onPick }: DialProps) {
  const [ghost, setGhost] = useState<number | null>(null);
  const last = useRef(0);
  // con il rotore spento si vede comunque una lancetta tenue (sul punto scelto col mouse, altrimenti sul nord)
  const real = useUnwrapped(status?.az);
  const now = disabled ? (ghost ?? real ?? 0) : real;
  const target = status?.target ?? null;
  const pick = (e: ReactPointerEvent<SVGSVGElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    const x = e.clientX - (box.left + box.width / 2);
    const y = e.clientY - (box.top + box.height / 2);
    if (Math.hypot(x, y) < box.width * 0.07) return;
    const az = azimuthOfPoint(x, y);
    // spento: nessun comando a vuoto, ma il puntatore tenue si sposta
    if (disabled) setGhost(az);
    else onPick(az);
  };
  const drag = (e: ReactPointerEvent<SVGSVGElement>) => {
    // trascinando il comando parte al massimo ogni 120 ms (e una volta in piu' al rilascio)
    if ((e.buttons & 1) === 0 || Date.now() - last.current < 120) return;
    last.current = Date.now();
    pick(e);
  };
  const ticks = Array.from({ length: 120 }, (_, i) => i * 3);
  const shownTarget = target ?? status?.az ?? null;
  return (
    <svg className={`rotor-dial${disabled ? ' rotor-dial--off' : ''}`} viewBox="-120 -120 240 240" role="img" aria-label={label} onPointerDown={(e) => { e.currentTarget.setPointerCapture?.(e.pointerId); last.current = Date.now(); pick(e); }} onPointerMove={drag} onPointerUp={pick}>
      <title>{title}</title>
      <defs>
        <linearGradient id="rotor-ring-grad" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#d4d4d4" />
          <stop offset="0.5" stopColor="#7d7d7d" />
          <stop offset="1" stopColor="#b8b8b8" />
        </linearGradient>
        <radialGradient id="rotor-hub-grad" cx="38%" cy="30%" r="80%">
          <stop offset="0" stopColor="#ffffff" />
          <stop offset="0.45" stopColor="#9d9d9d" />
          <stop offset="1" stopColor="#3b3b3b" />
        </radialGradient>
        <linearGradient id="rotor-needle-grad" gradientUnits="userSpaceOnUse" x1="0" y1="-96" x2="0" y2="24">
          <stop offset="0" stopColor="#ff8f6b" />
          <stop offset="0.45" stopColor="#d9b400" />
          <stop offset="1" stopColor="#e8d400" />
        </linearGradient>
      </defs>
      <circle r={R + 4} fill="#1a1a1a" />
      <circle r={R} fill="#161616" stroke="url(#rotor-ring-grad)" strokeWidth={7} />
      {zone ? <ZoneArc from={zone[0]} to={zone[1]} /> : null}
      {ticks.map((az) => {
        const big = az % 45 === 0;
        const mid = az % 15 === 0;
        const a = polar(az, R - 5);
        const b = polar(az, R - (big ? 17 : mid ? 13 : 9));
        return <line key={az} x1={a.x} y1={a.y} x2={b.x} y2={b.y} stroke={big ? '#f2f2f2' : mid ? '#c9c9c9' : '#9a9a9a'} strokeWidth={big ? 2.4 : mid ? 1.2 : 0.8} />;
      })}
      {EIGHT.map(([name, az]) => {
        const p = polar(az, R - 36);
        return (
          <text key={name} x={p.x} y={p.y} textAnchor="middle" dominantBaseline="central" fill="#d6d6d6" fontSize={az % 90 === 0 ? 17 : 15} fontFamily="var(--font-ui)">
            {name}
          </text>
        );
      })}
      <text x={0} y={-26} textAnchor="middle" fill="#c4c4c4" fontSize={17} fontFamily="var(--font-ui)">
        {brand}
      </text>
      {lp !== null ? <circle cx={polar(lp, R + 1).x} cy={polar(lp, R + 1).y} r={5} fill="#b8a1ff" stroke="#161616" strokeWidth={1.5} /> : null}
      {sp !== null ? <circle cx={polar(sp, R + 1).x} cy={polar(sp, R + 1).y} r={5.5} fill="#34d399" stroke="#161616" strokeWidth={1.5} /> : null}
      {target !== null ? <circle cx={polar(target, R - 20).x} cy={polar(target, R - 20).y} r={3.4} fill="#ffb41f" /> : null}
      {now !== null ? (
        <g className={`rotor-needle${disabled ? ' rotor-needle--ghost' : ''}`} style={{ transform: `rotate(${now}deg)` }}>
          <path d="M0 -97 L3.4 -2 L1.7 24 L-1.7 24 L-3.4 -2 Z" fill="url(#rotor-needle-grad)" stroke="#6b5a00" strokeWidth={0.6} strokeLinejoin="round" />
        </g>
      ) : null}
      <circle r={14} fill="url(#rotor-hub-grad)" stroke="#262626" strokeWidth={1.5} />
      {shownTarget !== null ? (
        <g transform="translate(0 67)">
          <rect x={-21} y={-11} width={42} height={22} rx={5.5} fill="#d4a900" stroke="#8c8c8c" strokeWidth={2.6} />
          <text x={0} y={0.5} textAnchor="middle" dominantBaseline="central" fill="#2a1d00" fontSize={15} fontWeight={600} fontFamily="var(--font-ui)">
            {Math.round(shownTarget)}
          </text>
        </g>
      ) : null}
    </svg>
  );
}


/**
 * La scheda del rotore, una sola per tutta Aurora (bussola nera, striscia gialla con le cifre a sette segmenti, GO e STOP,
 * griglia di pulsanti) ma con la lancetta che si muove piano mentre il rotore gira, la zona di sovrapposizione per i rotori oltre i 360 gradi,
 * lo stato, la direzione del DX (corta e lunga) e, sotto l'ingranaggio, i comandi in piu': gradi a mano, -10/-2/+2/+10, DX corto e lungo, Park.
 * Nelle pagine PSK/RTTY/CW e nella Stazione sta sopra la pagina (si sposta e si ridimensiona) e si stacca in una finestra a parte con ⧉;
 * nella finestra a parte e nella pagina Rotore riempie il suo spazio.
 */
export function RotorCard({ call, grid, place, startAt }: Props) {
  const t = useT();
  const client = useQueryClient();
  const floating = place === 'digi' || place === 'station';
  const keys = keysOf(place === 'station' ? 'station' : 'digi');
  const [closed, setClosedState] = useState(() => floating && browserStorage()?.getItem(keys.closed) === '1');
  const setClosed = (v: boolean) => {
    setClosedState(v);
    remember(keys.closed, v ? '1' : '0');
  };
  const [typed, setTyped] = useState('');
  const [presetsOpen, setPresetsOpen] = useState(() => {
    try {
      return browserStorage()?.getItem(PRESETS_KEY) === '1';
    } catch {
      return false;
    }
  });
  const togglePresets = () => {
    setPresetsOpen(!presetsOpen);
    remember(PRESETS_KEY, presetsOpen ? '0' : '1');
  };
  const [more, setMore] = useState(place === 'page');
  const card = useRef<HTMLElement>(null);
  const [pos, setPos] = useState<Pos | null>(() => (floating ? (readPos(keys.pos) ?? startAt ?? null) : null));
  const [width, setWidth] = useState<number | null>(() => {
    if (!floating) return null;
    const v = Number(browserStorage()?.getItem(keys.width));
    return Number.isFinite(v) && v >= MIN_W && v <= MAX_W ? v : null;
  });
  const [parkAz, setParkAz] = useState(() => {
    const v = Number(browserStorage()?.getItem(PARK_KEY));
    return Number.isFinite(v) ? v : 0;
  });
  const [visible, setVisible] = useRotorCardVisible(place === 'station' ? 'station' : 'digi');
  // staccata in una finestra a parte (secondo schermo): sopra la pagina non si mostra, niente doppioni
  const away = detachedItems(useGroups()).includes('rotator');

  // si legge solo quando la scheda si disegna (sopra la pagina: mostrata e non staccata); mentre il rotore gira piu' spesso, cosi' la lancetta
  // si muove di continuo; con il rotore spento nelle Impostazioni basta un giro ogni tanto, per accorgersi quando lo si accende
  const drawn = !floating || (visible && !away);
  const snap = useQuery({
    queryKey: ['rotator'],
    queryFn: getRotator,
    retry: false,
    enabled: drawn,
    refetchInterval: (q) => (q.state.data?.status.moving ? 400 : q.state.data && !q.state.data.config.enabled ? 10_000 : 1000),
  });
  // lo stato non si e' mai potuto leggere: si dice l'errore, non «spento»
  const loadFailed = snap.isError && !snap.data;
  const station = useStatusPick(['de_grid']);
  const status = snap.data?.status;
  const config = snap.data?.config;
  const min = config?.min_az ?? 0;
  const max = config?.max_az ?? 360;
  const wide = max - min > 360;
  const connected = status?.connected === true;
  const moving = status?.moving === true;
  const cleanCall = call.trim().toUpperCase();
  const cleanGrid = grid.trim();

  // la direzione del DX: dal suo locatore, altrimenti dal centro del suo paese
  const dxcc = useQuery({ queryKey: ['dxcc', cleanCall], queryFn: () => getDxcc(cleanCall), enabled: cleanCall.length >= 3 && cleanGrid === '', staleTime: 10 * 60_000, retry: false });
  const from = station?.de_grid ? gridCenter(station.de_grid) : null;
  const to: Point | null = gridCenter(cleanGrid) ?? (typeof dxcc.data?.lat === 'number' && typeof dxcc.data.lon === 'number' ? { lat: dxcc.data.lat, lon: dxcc.data.lon } : null);
  const sp = from && to ? bearingDeg(from, to) : null;
  const lp = sp === null ? null : longPath(sp);

  const refresh = (s: RotatorStatus) => client.setQueryData(['rotator'], (old: typeof snap.data) => (old ? { ...old, status: s } : old));
  // l'angolo si manda cosi' com'e': e' il core a scegliere, dentro il campo del rotore, quello piu' vicino
  const go = useMutation({ mutationFn: (az: number) => rotatorGoto(az), onSuccess: refresh });
  const stop = useMutation({
    mutationFn: rotatorStop,
    onSuccess: (s) => {
      refresh(s);
      // fermato davvero: l'errore di un GO precedente non vale piu'
      go.reset();
    },
  });
  const base = status?.target ?? status?.az ?? 0;
  const problem = go.error ?? stop.error;
  // senza un errore di GO/STOP si mostra l'ultimo errore del rotore (anche da collegato: letture non riuscite ogni tanto)
  const problemText = problem instanceof ApiError && problem.code === 'not_connected' ? t('rot.err.notConnected') : problem instanceof ApiError && problem.detail ? problem.detail : problem ? t('rot.err.failed') : coreText(snap.data?.status.error, t);
  const az = status?.az ?? null;
  // tre cifre (quattro solo con il segno meno o oltre il 999): cosi' le cifre restano grandi
  const lcdText = az === null ? '---' : String(Math.round(az));
  const lcd = lcdText.padStart(lcdText.length > 3 ? lcdText.length : 3, ' ');
  const nudge = (step: number) => go.mutate(Math.min(max, Math.max(min, Math.round(base) + step)));
  const typedNumber = Number(typed.replace(',', '.'));
  const typedOk = typed.trim() !== '' && Number.isFinite(typedNumber);
  // il nome salvato e' «Azienda Modello» (per esempio «Yaesu GS-232B»): al centro della bussola va l'azienda
  const brand = (config?.model_name ?? '').trim().split(' ')[0] || t('digi.tab.rotor');
  const help = `${t('rot.clickHint')}${wide ? ` ${t('rot.wide', { min, max })}` : ''}`;
  // la pallina: verde = collegato, rosso = spento o non collegato, ambra = collegamento in corso o errore (il testo del tooltip spiega lo stato)
  const waiting = status?.state === 'connecting' || status?.state === 'error' || loadFailed;
  const dotClass = connected ? (moving ? 'rotor-dot--on rotor-dot--moving' : 'rotor-dot--on') : waiting ? 'rotor-dot--warn' : 'rotor-dot--off';
  const dotTip = connected
    ? t('rot.dotOn', { az: status?.az === null || status?.az === undefined ? '—' : String(Math.round(status.az)), el: typeof status?.el === 'number' ? `, El ${Math.round(status.el)}°` : '' })
    : loadFailed || status?.state === 'error'
      ? t('rot.dotErr')
      : status?.state === 'connecting'
        ? t('rot.dotWait')
        : t('rot.dotOff');
  const stateKey = loadFailed ? 'rot.state.error' : !status ? 'rot.state.off' : status.state === 'connected' ? (moving ? 'rot.state.moving' : 'rot.state.connected') : (`rot.state.${status.state}` as const);

  // se la finestra si rimpicciolisce e la scheda resta fuori, torna al suo posto
  useEffect(() => {
    if (!floating) return;
    const fit = () => {
      if (pos && (pos.x + 40 > window.innerWidth || pos.y + 30 > window.innerHeight)) setPos(null);
    };
    window.addEventListener('resize', fit);
    return () => window.removeEventListener('resize', fit);
  }, [pos, floating]);

  /** Si sposta trascinando la barra del titolo; con il doppio clic torna al posto e alla misura di partenza. */
  const startDrag = (e: ReactPointerEvent) => {
    if ((e.target as HTMLElement).closest('button, .dock-detach-host')) return;
    const el = card.current;
    if (!el) return;
    e.preventDefault();
    const r = el.getBoundingClientRect();
    // con la dimensione del testo cambiata (zoom) le coordinate dello schermo e quelle della pagina non coincidono: si converte
    const scale = el.offsetWidth > 0 ? r.width / el.offsetWidth : 1;
    const start = { px: e.clientX, py: e.clientY, x: r.left / scale, y: r.top / scale };
    let last: Pos = { x: start.x, y: start.y };
    const move = (m: PointerEvent) => {
      const maxX = window.innerWidth / scale - el.offsetWidth;
      const maxY = window.innerHeight / scale - 30;
      last = { x: Math.min(Math.max(0, start.x + (m.clientX - start.px) / scale), Math.max(0, maxX)), y: Math.min(Math.max(0, start.y + (m.clientY - start.py) / scale), Math.max(0, maxY)) };
      setPos(last);
    };
    const up = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      remember(keys.pos, JSON.stringify(last));
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
  };
  const startResize = (e: ReactPointerEvent) => {
    const el = card.current;
    if (!el) return;
    e.preventDefault();
    e.stopPropagation();
    const r = el.getBoundingClientRect();
    const scale = el.offsetWidth > 0 ? r.width / el.offsetWidth : 1;
    const startX = e.clientX;
    const startW = el.offsetWidth;
    let last = startW;
    const move = (m: PointerEvent) => {
      const room = window.innerWidth / scale - (pos?.x ?? r.left / scale) - 4;
      last = Math.round(Math.min(Math.max(MIN_W, startW + (m.clientX - startX) / scale), Math.min(MAX_W, Math.max(MIN_W, room))));
      setWidth(last);
    };
    const up = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      remember(keys.width, String(last));
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
  };
  const resetPlace = () => {
    setWidth(null);
    remember(keys.width, null);
    setPos(null);
    remember(keys.pos, null);
  };

  if (floating && (!visible || away)) return null;

  const press = (p: Preset) => {
    if (p === 'dx') {
      if (sp !== null) go.mutate(sp);
    } else if (p === 'park') go.mutate(parkAz);
    else go.mutate(p);
  };
  const labelOf = (p: Preset) => (p === 'dx' ? 'DX' : p === 'park' ? 'Park' : String(p));

  return (
    <section
      ref={card}
      style={floating ? { ...(pos ? { left: pos.x, top: pos.y, right: 'auto', bottom: 'auto' } : {}), ...(width ? { width } : {}) } : undefined}
      className={`rotor-card rotor-card--${place}${moving ? ' rotor-card--moving' : ''}${connected ? '' : ' rotor-card--off'}`}
      aria-label={t('digi.tab.rotor')}
    >
      <div className="rotor-bar" onPointerDown={floating ? startDrag : undefined} onDoubleClick={floating ? resetPlace : undefined} title={floating ? t('rot.move') : undefined}>
        <span className={`rotor-dot ${dotClass}`} title={dotTip} />
        <strong>{t('digi.tab.rotor')}</strong>
        <span className="rotor-sr" role="status">
          {t(stateKey)}
        </span>
        <span className="rotor-bar-sp" />
        {/* a destra, in due gruppi: [Preset] [ingranaggio] | [staccare] [riduci] [chiudi] (gli ultimi tre solo sopra la pagina) */}
        <span className="rotor-bar-grp">
          <button type="button" className={`rotor-bar-btn rotor-bar-btn--presets${presetsOpen ? ' on' : ''}`} aria-pressed={presetsOpen} onClick={togglePresets} title={t('rot.presetTip')} aria-label={t('rot.presetTip')}>
            ≡
          </button>
          <button type="button" className={`rotor-bar-btn rotor-bar-btn--gear${more ? ' on' : ''}`} aria-expanded={more} onClick={() => setMore(!more)} title={t('rot.more')} aria-label={t('rot.more')}>
            <Icon name="gear" size="1em" />
          </button>
        </span>
        {floating ? (
          <span className="rotor-bar-grp rotor-bar-grp--end">
            <DetachButton item="rotator" className="dock-detach rotor-detach" />
            <button type="button" className="rotor-bar-btn rotor-bar-btn--fold" aria-expanded={!closed} onClick={() => setClosed(!closed)} title={closed ? t('rot.open') : t('rot.close')} aria-label={closed ? t('rot.open') : t('rot.close')}>
              {closed ? '▸' : '▾'}
            </button>
            <button type="button" className="rotor-bar-btn" onClick={() => setVisible(false)} title={t(place === 'station' ? 'rot.hideStation' : 'rot.hide')} aria-label={t(place === 'station' ? 'rot.hideStation' : 'rot.hide')}>
              ✕
            </button>
          </span>
        ) : null}
      </div>
      {closed ? null : (
        <>
          <div className="rotor-main">
            <div className="rotor-dial-box">
              <Dial status={status} sp={sp} lp={lp} zone={wide ? [min, max - 360] : null} label={t('digi.tab.rotor')} brand={brand} title={help} disabled={!connected} onPick={(a) => go.mutate(a)} />
            </div>
            <div className="rotor-side">
              <div className="rotor-lcd">
                <svg className="rotor-digits" viewBox={`0 0 ${12 + lcd.length * 39} 64`} role="img" aria-label={t('rot.heading')}>
                  <SevenSegment text={lcd} x={6} y={8} w={30} h={48} t={5.5} gap={9} skew={0.14} on="#2a1d00" offOpacity={0.12} />
                </svg>
              </div>
              <div className="rotor-lcd-btns">
                <button type="button" className="rotor-go" disabled={!connected || !typedOk} onClick={() => typedOk && go.mutate(typedNumber)} title={t('rot.degrees')}>
                  {t('rot.go')}
                </button>
                <button type="button" className="rotor-stop" disabled={!connected} onClick={() => stop.mutate()}>
                  {t('rot.stop')}
                </button>
              </div>
              <button type="button" className="rotor-help" title={help} aria-label="?">
                ?
              </button>
            </div>
          </div>
          {/* la stazione DX del QSO in corso: nominativo, locatore e le due direzioni (anche FT8, FT4, ... e PSK/RTTY/CW) */}
          {sp !== null ? (
            <div className="rotor-dx" title={t('rot.dx')}>
              <strong className="rotor-dx-call">{cleanCall || 'DX'}</strong>
              {cleanGrid ? <span className="rotor-dx-grid">{cleanGrid}</span> : null}
              <span className="rotor-dx-path rotor-dx-path--sp">
                {t('rot.sp')} {sp}°
              </span>
              <span className="rotor-dx-path rotor-dx-path--lp">
                {t('rot.lp')} {lp}°
              </span>
            </div>
          ) : null}
          {more ? (
            <div className="rotor-more">
              <div className="rotor-more-row">
                <button type="button" disabled={!connected} onClick={() => nudge(-10)}>
                  −10
                </button>
                <button type="button" disabled={!connected} onClick={() => nudge(-2)}>
                  −2
                </button>
                <input
                  type="number"
                  inputMode="numeric"
                  min={min}
                  max={max}
                  step={1}
                  value={typed}
                  placeholder={String(Math.round(base))}
                  aria-label={t('rot.degrees')}
                  onChange={(e) => setTyped(e.target.value)}
                  onKeyDown={(e) => (e.key === 'Enter' && typedOk && connected ? go.mutate(typedNumber) : undefined)}
                />
                <button type="button" disabled={!connected} onClick={() => nudge(2)}>
                  +2
                </button>
                <button type="button" disabled={!connected} onClick={() => nudge(10)}>
                  +10
                </button>
              </div>
              <div className="rotor-more-row">
                <button type="button" disabled={!connected || sp === null} onClick={() => sp !== null && go.mutate(sp)} title={t('rot.short')}>
                  {cleanCall || 'DX'} · {t('rot.sp')} {sp !== null ? `${sp}°` : '—'}
                </button>
                <button type="button" disabled={!connected || lp === null} onClick={() => lp !== null && go.mutate(lp)} title={t('rot.long')}>
                  {t('rot.lp')} {lp !== null ? `${lp}°` : '—'}
                </button>
              </div>
              <div className="rotor-more-row">
                <button
                  type="button"
                  disabled={az === null}
                  onClick={() => {
                    if (az === null) return;
                    const v = Math.round(az);
                    setParkAz(v);
                    remember(PARK_KEY, String(v));
                  }}
                >
                  {t('rot.parkSet', { az: parkAz })}
                </button>
              </div>
            </div>
          ) : null}
          {presetsOpen || !floating ? <div className="rotor-presets" role="group" aria-label={t('rot.steps')}>
            {presets(max, wide).map((p) => (
              <button key={String(p)} type="button" disabled={!connected || (p === 'dx' && sp === null)} onClick={() => press(p)} title={p === 'park' ? t('rot.parkGo', { az: parkAz }) : p === 'dx' && sp !== null ? `${t('rot.short')} ${sp}°` : undefined}>
                {labelOf(p)}
              </button>
            ))}
          </div> : null}
          {problemText ? (
            <p className="rotor-note rotor-note--err" role="alert">
              {problemText}
            </p>
          ) : null}
          {snap.data?.status.no_position ? (
            <p className="rotor-note rotor-note--err" role="status">
              {t('rot.err.noPosition')}
            </p>
          ) : null}
          {snap.data?.status.el_warning ? (
            <p className="rotor-note rotor-note--err" role="status">
              {snap.data.status.el_warning}
            </p>
          ) : null}
          {floating ? <span className="rotor-grip" role="separator" aria-orientation="vertical" title={t('rot.resize')} onPointerDown={startResize} /> : null}
        </>
      )}
    </section>
  );
}
