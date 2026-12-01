import { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { addLogQso, getSatMoon, getSatMoonCalendar } from '../../api/client';
import { useT } from '../../i18n';
import { bandOf } from '../../lib/format';
import { replyErrorMessage } from '../../lib/replyError';
import { toast } from '../../lib/toast';
import { useStation } from '../../state/station';

const FREQ_KEY = 'aurora.moon.freqMhz';
/** Le frequenze EME piu' usate (MHz); se ne puo' scrivere un'altra. */
export const MOON_FREQS_MHZ = [50, 144, 432, 1296, 2320, 3400, 5760, 10368];
/** I modi da menu per il QSO EME; di base quello attivo sulla radio se e' fra questi. */
export const MOON_MODES = ['Q65', 'JT65', 'JT4', 'FT8', 'MSK144', 'CW', 'SSB'];

function readFreq(): number {
  try {
    const v = Number(localStorage.getItem(FREQ_KEY));
    return Number.isFinite(v) && v >= 1 && v <= 300_000 ? v : 144;
  } catch {
    return 144;
  }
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

/** Il modo di partenza del log: quello attivo se e' nel menu, altrimenti Q65. */
export function defaultMoonMode(active: string | undefined): string {
  const m = (active ?? '').toUpperCase();
  return MOON_MODES.includes(m) ? m : 'Q65';
}

const signed = (v: number) => `${v >= 0 ? '+' : ''}${Math.round(v)}`;

/**
 * La scheda Luna (si sceglie al posto dell'elenco dei satelliti): posizione di Luna e Sole, distanza, perdita del percorso EME, diametro
 * apparente, Doppler della propria eco alla frequenza scelta, sorgere e tramonto; il log del QSO EME (modo da menu, `PROP_MODE=EME`)
 * con azimut, elevazione e Doppler verso il corrispondente appena c'e' il suo locatore; il calendario del mese.
 * Il Doppler si mostra soltanto: la radio non viene toccata.
 */
export function MoonCard() {
  const t = useT();
  const [freqMhz, setFreqMhz] = useState(readFreq);
  const [showCal, setShowCal] = useState(false);
  const dialHz = useStation((x) => x.status?.dial_hz ?? 0);
  const activeMode = useStation((x) => x.status?.mode);
  const empty = { call: '', sent: '', rcvd: '', name: '', qth: '', grid: '', note: '', freq: '', time: '', mode: '' };
  const [f, setF] = useState(empty);
  const [busy, setBusy] = useState(false);
  const dxGrid = usableGrid(f.grid) ? f.grid.trim() : '';
  const moon = useQuery({ queryKey: ['sat-moon', freqMhz, dxGrid], queryFn: () => getSatMoon(freqMhz * 1e6, dxGrid || undefined), retry: false, refetchInterval: 5_000 }).data ?? null;
  const now = new Date();
  const [calYear, calMonth] = [now.getUTCFullYear(), now.getUTCMonth() + 1];
  const cal = useQuery({ queryKey: ['sat-moon-cal', calYear, calMonth], queryFn: () => getSatMoonCalendar(calYear, calMonth), enabled: showCal, retry: false, staleTime: 3_600_000 }).data ?? null;

  const pickFreq = (v: number) => {
    if (!Number.isFinite(v) || v < 1 || v > 300_000) return;
    setFreqMhz(v);
    try {
      localStorage.setItem(FREQ_KEY, String(v));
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
        mode: f.mode || defaultMoonMode(activeMode),
        rst_sent: f.sent.trim(),
        rst_rcvd: f.rcvd.trim(),
        grid: f.grid.trim(),
        name: f.name.trim(),
        qth: f.qth.trim(),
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

  return (
    <div className="moon-card">
      <label className="sat-field moon-freq">
        <span>{t('moon.freq')}</span>
        <input type="number" list="moon-freqs" min={1} max={300000} step="any" value={freqMhz} data-tip={t('moon.freqTip')} onChange={(e) => pickFreq(Number(e.target.value))} />
        <datalist id="moon-freqs">{MOON_FREQS_MHZ.map((v) => <option key={v} value={v} />)}</datalist>
      </label>
      {moon === null ? (
        <p className="sat-muted">{t('sat.moon.noGrid')}</p>
      ) : (
        <table className="moon-table">
          <tbody>
            <tr><th>{t('sat.moon.title')}</th><td>{t('sat.ant.az')} <b>{moon.az_deg.toFixed(1)}°</b></td><td>{t('sat.ant.el')} <b>{moon.el_deg.toFixed(1)}°</b></td></tr>
            <tr><th>{t('moon.sun')}</th><td>{t('sat.ant.az')} {moon.sun_az_deg.toFixed(1)}°</td><td>{t('sat.ant.el')} {moon.sun_el_deg.toFixed(1)}°</td></tr>
            <tr><th>{t('sat.moon.distance')}</th><td colSpan={2}>{Math.round(moon.distance_km).toLocaleString()} km</td></tr>
            <tr><th data-tip={t('moon.lossTip')}>{t('moon.loss')}</th><td colSpan={2}>{moon.path_loss_db.toFixed(1)} dB</td></tr>
            <tr><th>{t('moon.diameter')}</th><td colSpan={2}>{moon.diameter_deg.toFixed(3)}°</td></tr>
            <tr><th data-tip={t('moon.selfDopTip')}>{t('moon.selfDop')}</th><td colSpan={2}>{signed(moon.self_doppler_hz)} Hz</td></tr>
            <tr><th>{t('sat.moon.rise')} / {t('sat.moon.set')}</th><td colSpan={2}>{hhmm(moon.rise_unix)} / {hhmm(moon.set_unix)} UTC</td></tr>
            {moon.dx ? (
              <>
                <tr><th>{t('moon.dx', { grid: moon.dx.grid })}</th><td>{t('sat.ant.az')} {moon.dx.az_deg.toFixed(1)}°</td><td>{t('sat.ant.el')} {moon.dx.el_deg.toFixed(1)}°</td></tr>
                <tr><th data-tip={t('moon.dxDopTip')}>{t('moon.dxDop')}</th><td colSpan={2}>{signed(moon.dx.doppler_hz)} Hz</td></tr>
              </>
            ) : null}
          </tbody>
        </table>
      )}
      {moon && moon.el_deg < 0 ? <p className="sat-status warn">{t('sat.moon.below')}</p> : null}

      <section className="sstv-log moon-log" aria-label={t('moon.log.title')}>
        <div className="sstv-log-title">{t('moon.log.title')}</div>
        <label className="sstv-log-f sstv-log-call">
          <span>{t('sstv.log.call')}</span>
          <input value={f.call} onChange={(e) => set('call', e.target.value.toUpperCase())} autoCapitalize="characters" spellCheck={false} />
        </label>
        <label className="sstv-log-f"><span>{t('sstv.log.his')}</span><input value={f.sent} onChange={(e) => set('sent', e.target.value)} maxLength={8} /></label>
        <label className="sstv-log-f"><span>{t('sstv.log.my')}</span><input value={f.rcvd} onChange={(e) => set('rcvd', e.target.value)} maxLength={8} /></label>
        <label className="sstv-log-f"><span>{t('sstv.log.name')}</span><input value={f.name} onChange={(e) => set('name', e.target.value)} /></label>
        <label className="sstv-log-f"><span>{t('sstv.log.qth')}</span><input value={f.qth} onChange={(e) => set('qth', e.target.value)} /></label>
        <label className="sstv-log-f"><span>{t('sstv.log.grid')}</span><input value={f.grid} onChange={(e) => set('grid', e.target.value)} spellCheck={false} maxLength={8} /></label>
        <label className="sstv-log-f">
          <span>{t('moon.log.mode')}</span>
          <select value={f.mode || defaultMoonMode(activeMode)} onChange={(e) => set('mode', e.target.value)}>
            {MOON_MODES.map((m) => <option key={m} value={m}>{m}</option>)}
          </select>
        </label>
        <label className="sstv-log-f" data-tip={t('moon.log.freqTip')}>
          <span>{t('moon.log.freq')}</span>
          <input value={f.freq} placeholder={dialHz > 0 ? (dialHz / 1e6).toFixed(6) : ''} onChange={(e) => set('freq', e.target.value)} inputMode="decimal" />
        </label>
        <label className="sstv-log-f" data-tip={t('moon.log.timeTip')}>
          <span>{t('moon.log.time')}</span>
          <input value={f.time} placeholder={now.toISOString().slice(11, 16)} onChange={(e) => set('time', e.target.value)} maxLength={5} />
        </label>
        <label className="sstv-log-f sstv-log-note"><span>{t('sstv.log.note')}</span><input value={f.note} onChange={(e) => set('note', e.target.value)} /></label>
        <div className="sstv-log-btns">
          <button type="button" className="sstv-btn sstv-btn--primary" disabled={busy} onClick={() => void save()}>{t('sstv.log.save')}</button>
          <button type="button" className="sstv-btn" onClick={() => setF(empty)}>{t('sstv.log.clear')}</button>
        </div>
      </section>

      <button type="button" className="glass sstv-btn" aria-expanded={showCal} onClick={() => setShowCal((v) => !v)}>{t('moon.cal.title')}</button>
      {showCal && cal ? (
        <table className="moon-table moon-cal">
          <thead><tr><th>{t('moon.cal.day')}</th><th>{t('sat.moon.rise')}</th><th>{t('sat.moon.set')}</th><th>{t('moon.cal.maxEl')}</th></tr></thead>
          <tbody>
            {cal.map((d) => (
              <tr key={d.day} className={d.day === now.getUTCDate() ? 'moon-today' : undefined}>
                <td>{d.day}</td><td>{hhmm(d.rise_unix)}</td><td>{hhmm(d.set_unix)}</td><td>{d.max_el_deg.toFixed(0)}°</td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : null}
    </div>
  );
}
