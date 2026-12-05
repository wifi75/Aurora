import { useEffect, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { addLogQso, getSatMoon } from '../../api/client';
import { useT } from '../../i18n';
import { bandOf } from '../../lib/format';
import { mmss, moonSequence, sideAgainst, type MoonSide } from '../../lib/moonSequence';
import { replyErrorMessage } from '../../lib/replyError';
import { toast } from '../../lib/toast';
import { useStation } from '../../state/station';
import '../../styles/moon.css';
import { MoonCalendarDialog } from './MoonCalendarDialog';
import { stateTyped } from '../LogEditDialog';

const FREQ_KEY = 'aurora.moon.freqMhz';
const MODE_KEY = 'aurora.moon.logMode';
const SIDE_KEY = 'aurora.moon.side';
/** Le frequenze EME piu' usate (MHz); se ne puo' scrivere un'altra. */
export const MOON_FREQS_MHZ = [50, 144, 432, 1296, 2320, 3400, 5760, 10368];
/** I modi del QSO EME nel menu del log (la propagazione resta sempre EME). */
export const MOON_MODES = ['Q65', 'JT65', 'MSK144', 'JT4', 'CW', 'SSB'];

function readFreq(): number {
  try {
    const v = Number(localStorage.getItem(FREQ_KEY));
    return Number.isFinite(v) && v >= 1 && v <= 300_000 ? v : 144;
  } catch {
    return 144;
  }
}

/** L'ultimo modo scelto nel menu del log, se e' fra quelli da EME; altrimenti Q65. */
export function readMoonMode(raw: string | null): string {
  const m = (raw ?? '').toUpperCase();
  return MOON_MODES.includes(m) ? m : 'Q65';
}

function loadMoonMode(): string {
  try {
    return readMoonMode(localStorage.getItem(MODE_KEY));
  } catch {
    return 'Q65';
  }
}

/** Il modo EME del modo in uso sul motore (`Q65-60A` -> Q65, `JT65B` -> JT65, `JT4F` -> JT4); null se non e' un modo da EME. */
export function emeModeOf(active: string | undefined): string | null {
  const up = (active ?? '').toUpperCase().trim();
  if (up.startsWith('Q65')) return 'Q65';
  if (up.startsWith('JT65')) return 'JT65';
  if (up.startsWith('JT4')) return 'JT4';
  if (up === 'MSK144') return 'MSK144';
  return null;
}

function hhmm(unix: number | null | undefined): string {
  if (unix === null || unix === undefined) return '—';
  const d = new Date(unix * 1000);
  return `${String(d.getUTCHours()).padStart(2, '0')}:${String(d.getUTCMinutes()).padStart(2, '0')}`;
}

/** Il locatore e' abbastanza lungo per calcolare la Luna del corrispondente. */
export function usableGrid(g: string): boolean {
  return /^[A-R]{2}\d{2}([A-X]{2})?$/i.test(g.trim());
}

type SideChoice = 'auto' | MoonSide;

function loadSide(): SideChoice {
  try {
    const v = localStorage.getItem(SIDE_KEY);
    return v === 'east' || v === 'west' ? v : 'auto';
  } catch {
    return 'auto';
  }
}

/** Il timer della sequenza RX/TX: segue l'orologio del PC (UTC), non tocca la radio. */
function MoonSequenceBlock({ myLon, dxLon }: { myLon: number; dxLon: number | null }) {
  const t = useT();
  const [choice, setChoice] = useState<SideChoice>(loadSide);
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(id);
  }, []);
  const side: MoonSide = choice === 'auto' ? (dxLon === null ? 'east' : sideAgainst(myLon, dxLon)) : choice;
  const seq = moonSequence(now, side);
  const pick = (v: string) => {
    const c: SideChoice = v === 'east' || v === 'west' ? v : 'auto';
    setChoice(c);
    try {
      localStorage.setItem(SIDE_KEY, c);
    } catch {
      /* solo comodita' */
    }
  };
  const iso = new Date(now).toISOString();
  return (
    <section className="moon-seq" aria-label={t('moon.seq.title')} data-tip={t('moon.seq.tip')}>
      <div className={seq.tx ? 'moon-seq-state moon-seq-state--tx' : 'moon-seq-state'} role="status">
        <strong>{seq.tx ? t('moon.seq.tx') : t('moon.seq.rx')}</strong>
        <span>{t('moon.seq.change', { t: mmss(seq.secondsLeft) })}</span>
      </div>
      <div className="moon-seq-meta">
        <label className="moon-f">
          <span>{t('moon.seq.side')}</span>
          <select value={choice} onChange={(e) => pick(e.target.value)}>
            <option value="auto">{t('moon.seq.auto')}</option>
            <option value="east">{t('moon.seq.east')}</option>
            <option value="west">{t('moon.seq.west')}</option>
          </select>
        </label>
        <span className="moon-seq-clock" data-tip={t('moon.pcTime')}>{iso.slice(11, 19)} UTC</span>
        <span className="moon-muted">{t('moon.seq.cycle', { t: mmss(seq.cycleLeft) })}</span>
      </div>
    </section>
  );
}

const deg = (v: number) => `${v.toFixed(2)}°`;
const signed = (v: number) => `${v >= 0 ? '+' : ''}${Math.round(v)}`;

interface Props {
  /**
   * Vero nella pagina dei modi VHF/EME: il modo del log e' quello in uso sul motore (se e' un modo da EME); falso nella pagina Satelliti,
   * dove il modo si sceglie dal menu (si ricorda l'ultimo, di base Q65).
   */
  stationMode?: boolean;
}

/**
 * La scheda Luna: posizione di Luna e Sole, distanza, perdita del percorso EME, diametro apparente, Doppler della propria eco alla
 * frequenza scelta, sorgere e tramonto; il calendario del mese (in una finestra a parte); il log del QSO EME (`PROP_MODE=EME`) con azimut, elevazione e Doppler
 * verso il corrispondente appena c'e' il suo locatore. Il Doppler si mostra soltanto: la radio non viene toccata.
 * Si usa nella pagina Satelliti (al posto dell'elenco) e nella pagina dei modi VHF/EME (scheda facoltativa accanto alla coda).
 */
export function MoonCard({ stationMode = false }: Props) {
  const t = useT();
  const [freqMhz, setFreqMhz] = useState(readFreq);
  const [showCal, setShowCal] = useState(false);
  const dialHz = useStation((x) => x.status?.dial_hz ?? 0);
  const activeMode = useStation((x) => x.status?.mode);
  const empty = { call: '', sent: '', rcvd: '', name: '', qth: '', state: '', grid: '', note: '', freq: '', time: '' };
  const [f, setF] = useState(empty);
  // il modo del menu sta fuori dal modulo: «Pulisci» e il salvataggio non lo riportano indietro
  const [menuMode, setMenuMode] = useState(loadMoonMode);
  const stationEme = stationMode ? emeModeOf(activeMode) : null;
  const mode = stationEme ?? menuMode;
  const [busy, setBusy] = useState(false);
  const dxGrid = usableGrid(f.grid) ? f.grid.trim() : '';
  const moon = useQuery({ queryKey: ['sat-moon', freqMhz, dxGrid], queryFn: () => getSatMoon(freqMhz * 1e6, dxGrid || undefined), retry: false, refetchInterval: 5_000 }).data ?? null;
  const now = new Date();

  const pickFreq = (v: number) => {
    if (!Number.isFinite(v) || v < 1 || v > 300_000) return;
    setFreqMhz(v);
    try {
      localStorage.setItem(FREQ_KEY, String(v));
    } catch {
      /* solo comodita' */
    }
  };
  const pickMode = (v: string) => {
    const m = readMoonMode(v);
    setMenuMode(m);
    try {
      localStorage.setItem(MODE_KEY, m);
    } catch {
      /* solo comodita' */
    }
  };
  const set = (k: keyof typeof empty, v: string) => setF((p) => ({ ...p, [k]: v }));

  const save = async () => {
    const call = f.call.trim().toUpperCase();
    if (!call) {
      toast(t('sstv.log.needCall'), 'error');
      return;
    }
    const at = new Date();
    const freqHz = f.freq.trim() !== '' ? Math.round(Number(f.freq.replace(',', '.')) * 1e6) : dialHz;
    const time = /^\d{2}:\d{2}$/.test(f.time.trim()) ? f.time.trim() : at.toISOString().slice(11, 16);
    if (!Number.isFinite(freqHz) || freqHz <= 0) {
      toast(t('moon.log.needFreq'), 'error');
      return;
    }
    setBusy(true);
    try {
      await addLogQso({
        call,
        date: at.toISOString().slice(0, 10),
        time,
        band: bandOf(freqHz) ?? '',
        freq_hz: freqHz,
        mode,
        rst_sent: f.sent.trim(),
        rst_rcvd: f.rcvd.trim(),
        grid: f.grid.trim(),
        name: f.name.trim(),
        qth: f.qth.trim(),
        state: f.state,
        comment: f.note.trim(),
        prop_mode: 'EME',
      });
      toast(t('sstv.log.saved', { call }), 'ok');
      setF(empty);
    } catch (error) {
      toast(replyErrorMessage(error, t), 'error');
    } finally {
      setBusy(false);
    }
  };

  const az = t('sat.ant.az');
  const el = t('sat.ant.el');
  const stat = (label: string, value: string, tip?: string, wide = false) => (
    <div className={wide ? 'moon-stat moon-stat--wide' : 'moon-stat'} data-tip={tip}>
      <dt>{label}</dt>
      <dd>{value}</dd>
    </div>
  );

  return (
    <div className="moon-card" data-grow="">
      <div className="moon-top">
        <label className="moon-freq">
          <span>{t('moon.freq')}</span>
          <input type="number" list="moon-freqs" min={1} max={300000} step="any" value={freqMhz} data-tip={t('moon.freqTip')} onChange={(e) => pickFreq(Number(e.target.value))} />
          <datalist id="moon-freqs">{MOON_FREQS_MHZ.map((v) => <option key={v} value={v} />)}</datalist>
        </label>
        <button type="button" className="moon-btn" aria-haspopup="dialog" data-tip={t('moon.cal.tip')} onClick={() => setShowCal(true)}>{t('moon.cal.title')}</button>
      </div>

      {moon === null ? (
        <p className="moon-muted">{t('sat.moon.noGrid')}</p>
      ) : (
        <>
          <dl className="moon-stats">
            {stat(t('sat.moon.title'), `${az} ${moon.az_deg.toFixed(1)}° · ${el} ${moon.el_deg.toFixed(1)}°`, undefined, true)}
            {stat(t('moon.sun'), `${az} ${moon.sun_az_deg.toFixed(1)}° · ${el} ${moon.sun_el_deg.toFixed(1)}°`, undefined, true)}
            {stat(t('moon.selfDop'), `${signed(moon.self_doppler_hz)} Hz`, t('moon.selfDopTip'))}
            {stat(`${t('sat.moon.rise')} / ${t('sat.moon.set')}`, `${hhmm(moon.rise_unix)} / ${hhmm(moon.set_unix)} UTC`)}
            {stat(t('sat.moon.distance'), `${Math.round(moon.distance_km).toLocaleString()} km`)}
            {stat(t('moon.loss'), `${moon.path_loss_db.toFixed(1)} dB`, t('moon.lossTip'))}
            {stat(t('moon.diameter'), `${moon.diameter_deg.toFixed(3)}°`)}
            {moon.dx ? (
              <>
                {stat(t('moon.dx', { grid: moon.dx.grid }), `${az} ${moon.dx.az_deg.toFixed(1)}° · ${el} ${moon.dx.el_deg.toFixed(1)}°`, undefined, true)}
                {stat(t('moon.dxRiseSet'), `${hhmm(moon.dx.rise_unix)} / ${hhmm(moon.dx.set_unix)} UTC`)}
                {stat(t('moon.dxDop'), `${signed(moon.dx.doppler_hz)} Hz`, t('moon.dxDopTip'))}
                {stat(t('moon.recDop'), `${signed(-moon.dx.reciprocal_doppler_hz)} Hz`, t('moon.recDopTip'))}
                {stat(t('moon.pol'), `${moon.dx.polarization_offset_deg >= 0 ? '+' : ''}${moon.dx.polarization_offset_deg.toFixed(0)}°`, t('moon.polTip'))}
              </>
            ) : null}
          </dl>
          <div className="moon-coords" aria-label={t('moon.coords.title')} data-tip={t('moon.coordsTip')}>
            <div className="moon-coords-title">{t('moon.coords.title')}</div>
            <dl className="moon-stats">
              {stat(t('moon.geo'), `RA ${deg(moon.coords.geo_ra_deg)} · DEC ${deg(moon.coords.geo_dec_deg)} · GHA ${deg(moon.coords.gha_deg)}`, undefined, true)}
              {stat(t('moon.topo'), `RA ${deg(moon.coords.topo_ra_deg)} · DEC ${deg(moon.coords.topo_dec_deg)} · LHA ${deg(moon.coords.lha_deg)}`, undefined, true)}
            </dl>
          </div>
          <MoonSequenceBlock myLon={moon.lon_deg} dxLon={moon.dx ? moon.dx.lon_deg : null} />
          {moon.el_deg < 0 ? <p className="moon-warn">{t('sat.moon.below')}</p> : null}
        </>
      )}

      {showCal ? <MoonCalendarDialog onClose={() => setShowCal(false)} /> : null}

      <section className="moon-log" aria-label={t('moon.log.title')}>
        <div className="moon-log-title">{t('moon.log.title')}</div>
        <div className="moon-log-grid">
          <label className="moon-f moon-f--call">
            <span>{t('sstv.log.call')}</span>
            <input value={f.call} onChange={(e) => set('call', e.target.value.toUpperCase())} autoCapitalize="characters" spellCheck={false} />
          </label>
          <label className="moon-f"><span>{t('sstv.log.his')}</span><input value={f.sent} onChange={(e) => set('sent', e.target.value)} maxLength={8} /></label>
          <label className="moon-f"><span>{t('sstv.log.my')}</span><input value={f.rcvd} onChange={(e) => set('rcvd', e.target.value)} maxLength={8} /></label>
          <label className="moon-f"><span>{t('sstv.log.grid')}</span><input value={f.grid} onChange={(e) => set('grid', e.target.value)} spellCheck={false} maxLength={8} /></label>
          <label className="moon-f" data-tip={stationEme ? t('moon.log.modeStationTip') : t('moon.log.modeTip')}>
            <span>{t('moon.log.mode')}</span>
            <select value={mode} disabled={stationEme !== null} onChange={(e) => pickMode(e.target.value)}>
              {MOON_MODES.map((m) => <option key={m} value={m}>{m}</option>)}
            </select>
          </label>
          <label className="moon-f"><span>{t('sstv.log.name')}</span><input value={f.name} onChange={(e) => set('name', e.target.value)} /></label>
          <label className="moon-f"><span>{t('sstv.log.qth')}</span><input value={f.qth} onChange={(e) => set('qth', e.target.value)} /></label>
          <label className="moon-f" title={t('tip.exp.state')}><span>{t('exp.f.state')}</span><input value={f.state} onChange={(e) => set('state', stateTyped(e.target.value))} maxLength={3} spellCheck={false} autoComplete="off" /></label>
          <label className="moon-f" data-tip={t('moon.log.freqTip')}>
            <span>{t('moon.log.freq')}</span>
            <input value={f.freq} placeholder={dialHz > 0 ? (dialHz / 1e6).toFixed(6) : ''} onChange={(e) => set('freq', e.target.value)} inputMode="decimal" />
          </label>
          <label className="moon-f" data-tip={t('moon.log.timeTip')}>
            <span>{t('moon.log.time')}</span>
            <input value={f.time} placeholder={now.toISOString().slice(11, 16)} onChange={(e) => set('time', e.target.value)} maxLength={5} />
          </label>
          <label className="moon-f moon-f--note"><span>{t('sstv.log.note')}</span><input value={f.note} onChange={(e) => set('note', e.target.value)} /></label>
        </div>
        <div className="moon-log-btns">
          <button type="button" className="moon-btn" onClick={() => setF(empty)}>{t('sstv.log.clear')}</button>
          <button type="button" className="moon-btn moon-btn--primary" disabled={busy} onClick={() => void save()}>{t('sstv.log.save')}</button>
        </div>
      </section>
    </div>
  );
}
