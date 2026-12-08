import { useEffect, useRef } from 'react';
import {
  putSstv,
  sstvTransmitBsr,
  type SstvBandwidth,
  type SstvDigitalRx,
  type SstvDigitalSettings,
  type SstvFamily,
  type SstvInterleave,
  type SstvProtection,
  type SstvQam,
  type SstvReedSolomon,
  type SstvRobustness,
  type SstvSnapshot,
} from '../../api/client';
import { useT, type Key } from '../../i18n';
import { REMOTE_HOST } from '../../lib/phone';
import { toast } from '../../lib/toast';

/** SSTV digitale (HamDRM) nella pagina SSTV: scelta della famiglia, robustezza e banda, stato della ricezione. */

export const ROBUSTNESS: readonly SstvRobustness[] = ['A', 'B', 'E'];
export const BANDWIDTHS: readonly SstvBandwidth[] = ['narrow', 'wide'];
export const QAMS: readonly SstvQam[] = ['qam4', 'qam16', 'qam64'];
export const INTERLEAVES: readonly SstvInterleave[] = ['short', 'long'];
export const PROTECTIONS: readonly SstvProtection[] = ['high', 'normal'];
export const REED_SOLOMON: readonly SstvReedSolomon[] = ['none', 'rs1', 'rs2', 'rs3', 'rs4'];
const DEFAULT_DIGITAL: SstvDigitalSettings = { robustness: 'B', bandwidth: 'wide' };
/** Valori di fabbrica delle opzioni avanzate (come il trasmettitore quando mancano). */
const DEFAULT_ADVANCED = { qam: 'qam16', interleave: 'short', protection: 'high', rs: 'rs2' } as const;

const qamLabel = (q: SstvQam) => `${q.replace('qam', '')}-QAM`;

export function familyOf(snap: SstvSnapshot): SstvFamily {
  return snap.settings.family === 'digital' ? 'digital' : 'analog';
}

export function digitalOf(snap: SstvSnapshot): SstvDigitalSettings {
  return { ...DEFAULT_DIGITAL, ...snap.settings.digital };
}

/** Salva la famiglia o le impostazioni digitali (le altre impostazioni restano com'erano). */
export async function saveDigital(snap: SstvSnapshot, patch: { family?: SstvFamily; digital?: Partial<SstvDigitalSettings> }): Promise<void> {
  await putSstv({ ...snap.settings, ...(patch.family ? { family: patch.family } : {}), digital: { ...digitalOf(snap), ...patch.digital } });
}

/** Analogico | Digitale, nella testata della pagina. Il digitale non si riconosce da solo (HamDRM non ha VIS). */
export function FamilySwitch({ snap, onChanged, disabled }: { snap: SstvSnapshot; onChanged: () => void; disabled?: boolean }) {
  const t = useT();
  const family = familyOf(snap);
  const pick = (f: SstvFamily) => {
    if (f === family) return;
    saveDigital(snap, { family: f }).then(onChanged, () => toast(t('digi.saveError'), 'error'));
  };
  return (
    <div className="sstv-family-wrap">
      <div className="sstv-views sstv-family" role="radiogroup" aria-label={t('sstv.family.label')} title={t('sstv.family.tip')}>
        {(['analog', 'digital'] as const).map((f) => (
          <button key={f} type="button" role="radio" aria-checked={family === f} className={family === f ? 'on' : ''} disabled={disabled} onClick={() => pick(f)}>
            {t(`sstv.family.${f}`)}
          </button>
        ))}
      </div>
      {family === 'digital' ? <small className="sstv-family-sub">{t('sstv.family.compat')}</small> : null}
    </div>
  );
}

/** Robustezza e banda della trasmissione digitale, al posto dell'elenco dei modi analogici: due menu in linea (etichetta breve davanti), senza riquadro. */
export function DigitalModeFields({ snap, onChanged, disabled }: { snap: SstvSnapshot; onChanged: () => void; disabled?: boolean }) {
  const t = useT();
  const d = digitalOf(snap);
  const save = (patch: Partial<SstvDigitalSettings>) => saveDigital(snap, { digital: patch }).then(onChanged, () => toast(t('digi.saveError'), 'error'));
  return (
    <>
      <label className="sstv-field sstv-field--inline">
        <span>{t('sstv.dig.robustness')}</span>
        <select value={d.robustness} disabled={disabled} onChange={(e) => void save({ robustness: e.target.value as SstvRobustness })}>
          {ROBUSTNESS.map((r) => (
            <option key={r} value={r}>
              {t(`sstv.dig.rob.${r}` as Key)}
            </option>
          ))}
        </select>
      </label>
      <label className="sstv-field sstv-field--inline">
        <span>{t('sstv.dig.bandwidth')}</span>
        <select value={d.bandwidth} disabled={disabled} onChange={(e) => void save({ bandwidth: e.target.value as SstvBandwidth })}>
          {BANDWIDTHS.map((b) => (
            <option key={b} value={b}>
              {t(`sstv.dig.bw.${b}` as Key)}
            </option>
          ))}
        </select>
      </label>
    </>
  );
}

/** Il pulsante piccolo delle opzioni avanzate (si apre in un riquadro sotto la barra); dal telefono non c'e': stanno sul PC. */
export function DigitalAdvancedMenu({ snap, onChanged, disabled }: { snap: SstvSnapshot; onChanged: () => void; disabled?: boolean }) {
  const t = useT();
  const save = (patch: Partial<SstvDigitalSettings>) => saveDigital(snap, { digital: patch }).then(onChanged, () => toast(t('digi.saveError'), 'error'));
  return REMOTE_HOST ? null : <DigitalAdvanced snap={snap} save={save} disabled={disabled} />;
}

/** QAM, interleave, protezione e Reed-Solomon (di fabbrica come prima), consigli per HF e VHF e byte massimi dell'immagine. */
function DigitalAdvanced({ snap, save, disabled }: { snap: SstvSnapshot; save: (patch: Partial<SstvDigitalSettings>) => Promise<unknown>; disabled?: boolean }) {
  const t = useT();
  const d = { ...DEFAULT_ADVANCED, ...digitalOf(snap) };
  const bytes = snap.digital_capacity_bytes;
  const secs = snap.digital_max_seconds;
  const box = useRef<HTMLDetailsElement>(null);
  // il riquadro si chiude con un clic fuori o con Esc
  useEffect(() => {
    const close = (e: Event) => {
      const el = box.current;
      if (!el?.open) return;
      if (e instanceof KeyboardEvent ? e.key === 'Escape' : !el.contains(e.target as Node)) el.open = false;
    };
    document.addEventListener('pointerdown', close);
    document.addEventListener('keydown', close);
    return () => {
      document.removeEventListener('pointerdown', close);
      document.removeEventListener('keydown', close);
    };
  }, []);
  return (
    <details className="sstv-digital-adv" ref={box}>
      <summary className="glass sstv-btn" title={t('sstv.dig.advanced')} aria-label={t('sstv.dig.advanced')}>
        ⚙
      </summary>
      <div className="sstv-digital-adv-pop">
        <b className="sstv-digital-adv-title">{t('sstv.dig.advanced')}</b>
        <div className="sstv-digital-adv-fields">
        <label className="sstv-field">
          <span>{t('sstv.dig.qam')}</span>
          <select value={d.qam} disabled={disabled} onChange={(e) => void save({ qam: e.target.value as SstvQam })}>
            {QAMS.map((q) => (
              <option key={q} value={q}>
                {qamLabel(q)}
              </option>
            ))}
          </select>
        </label>
        <label className="sstv-field">
          <span>{t('sstv.dig.interleave')}</span>
          <select value={d.interleave} disabled={disabled} onChange={(e) => void save({ interleave: e.target.value as SstvInterleave })}>
            {INTERLEAVES.map((i) => (
              <option key={i} value={i}>
                {t(`sstv.dig.il.${i}` as Key)}
              </option>
            ))}
          </select>
        </label>
        <label className="sstv-field">
          <span>{t('sstv.dig.protection')}</span>
          <select value={d.protection} disabled={disabled} onChange={(e) => void save({ protection: e.target.value as SstvProtection })}>
            {PROTECTIONS.map((p) => (
              <option key={p} value={p}>
                {t(`sstv.dig.prot.${p}` as Key)}
              </option>
            ))}
          </select>
        </label>
        <label className="sstv-field">
          <span>{t('sstv.dig.rs')}</span>
          <select value={d.rs} disabled={disabled} onChange={(e) => void save({ rs: e.target.value as SstvReedSolomon })}>
            {REED_SOLOMON.map((r) => (
              <option key={r} value={r}>
                {r === 'none' ? t('sstv.dig.rs.none') : r.toUpperCase()}
              </option>
            ))}
          </select>
        </label>
        </div>
        <p className="sstv-hint">{t('sstv.dig.advice')}</p>
        {bytes != null && bytes > 0 && secs != null ? <p className="sstv-hint sstv-digital-capacity">{t('sstv.dig.capacity', { bytes: bytes.toLocaleString(), s: Math.round(secs) })}</p> : null}
      </div>
    </details>
  );
}

/** Una spia del sincronismo: accesa verde, spenta grigia (il testo resta leggibile in tutti e due i temi). */
function Lamp({ on, label }: { on: boolean; label: string }) {
  return (
    <span className={`sstv-lamp${on ? ' on' : ''}`} aria-label={`${label}: ${on ? 'OK' : '-'}`}>
      {label}
    </span>
  );
}

/** I segmenti noti del file: verde ricevuti, rosso mancanti. Solo se si conoscono tutti gli indici mancanti. */
export function SegmentGrid({ d }: { d: SstvDigitalRx }) {
  const t = useT();
  const known = Math.max(d.known ?? 0, d.total);
  const list = d.missing_list ?? [];
  if (known <= 0 || known > 2048 || list.length < (d.missing ?? 0)) return null;
  const missing = new Set(list);
  return (
    <div className="sstv-seg-grid" role="img" aria-label={t('sstv.dig.gridTip')} title={t('sstv.dig.gridTip')}>
      {Array.from({ length: known }, (_, i) => (
        <i key={i} className={missing.has(i) ? 'miss' : 'ok'} />
      ))}
    </div>
  );
}

/** Lo stato della ricezione digitale, al posto del riquadro di sintonia dell'analogico (che non serve: l'OFDM si aggancia da solo). */
export function DigitalRxPanel({ snap, onChanged }: { snap: SstvSnapshot; onChanged?: () => void }) {
  const t = useT();
  if (!snap.digital_rx_available) {
    return (
      <div className="sstv-digital-rx">
        <p className="notice" role="status">
          {t('sstv.dig.rxPending')}
        </p>
      </div>
    );
  }
  const d = snap.rx.digital;
  const quality = Math.round(Math.max(0, Math.min(1, d?.quality ?? 0)) * 100);
  const part = d && d.total > 0 ? Math.min(1, d.received / d.total) : 0;
  const level = snap.rx.level_db;
  // parametri del MSC letti dal FAC (solo con un motore che li manda)
  const params = d?.locked
    ? [
        d.qam ? qamLabel(d.qam) : null,
        d.protection ? `${t('sstv.dig.protection')}: ${t(`sstv.dig.prot.${d.protection}` as Key)}` : null,
        d.interleave ? `${t('sstv.dig.interleave')}: ${t(`sstv.dig.il.${d.interleave}` as Key)}` : null,
      ].filter(Boolean)
    : [];
  return (
    <div className="sstv-digital-rx" role="status">
      <p className="sstv-hint sstv-dig-intro">{t('sstv.dig.intro')}</p>
      {d?.locked ? (
        <p className="sstv-digital-state">
          {t('sstv.dig.locked', { rob: d.robustness ?? '?', bw: d.bandwidth ? t(`sstv.dig.bw.${d.bandwidth}` as Key) : '?' })}
          {params.length ? <span className="sstv-digital-params"> · {params.join(' · ')}</span> : null}
          {d.call ? <b> · {t('sstv.dig.from', { call: d.call })}</b> : null}
        </p>
      ) : (
        <p className="sstv-digital-state sstv-hint">{t('sstv.dig.waiting')}</p>
      )}
      <div className="sstv-digital-quality sstv-digital-sync" title={t('sstv.dig.syncTip')}>
        <span>{t('sstv.dig.sync')}</span>
        <Lamp on={!!d?.locked} label="TIME/FRAME" />
        <Lamp on={!!d?.locked && !!d.fac_ok} label="FAC" />
        <Lamp on={!!d?.locked && !!d.msc_ok} label="MSC" />
        {Number.isFinite(level) && level > -120 ? (
          <span className="sstv-digital-level">
            {t('sstv.dig.level')} <b>{Math.round(level)} dB</b>
          </span>
        ) : null}
      </div>
      {!d?.locked && d?.bsr_ready ? (
        <div className="sstv-digital-quality">
          <span title={(d.missing_list ?? []).slice(0, 40).join(', ')}>{t('sstv.dig.missing', { n: d.missing ?? 0, total: d.total })}</span>
          <button
            type="button"
            className="glass sstv-btn"
            title={t('sstv.dig.sendBsrTip')}
            disabled={!snap.can_transmit || !snap.digital_tx_available || snap.tx.state === 'sending'}
            onClick={() => sstvTransmitBsr().then(() => onChanged?.(), () => toast(t('sstv.dig.bsrError'), 'error'))}
          >
            {t('sstv.dig.sendBsr')}
          </button>
        </div>
      ) : null}
      {!d?.locked && d?.bsr_ready ? <SegmentGrid d={d} /> : null}
      {d?.locked ? (
        <>
          <div className="sstv-progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(part * 100)}>
            <span style={{ width: `${part * 100}%` }} />
            <em>{d.total > 0 ? t('sstv.dig.segments', { done: d.received, total: d.total }) : t('sstv.dig.segmentsOpen', { done: d.received })}</em>
          </div>
          <SegmentGrid d={d} />
          <div className="sstv-digital-quality" title={t('sstv.dig.qualityTip')}>
            <span>{t('sstv.dig.quality')}</span>
            <meter min={0} max={100} low={40} high={70} optimum={100} value={quality} />
            <b>{quality}%</b>
          </div>
        </>
      ) : null}
    </div>
  );
}

/** Lo stato della ricezione digitale in poche voci su una riga (dentro la barra di stato della pagina): sincronismo, livello, segmenti, qualita'. */
export function DigitalRxStatus({ snap, onChanged }: { snap: SstvSnapshot; onChanged?: () => void }) {
  const t = useT();
  if (!snap.digital_rx_available) {
    return (
      <span className="sstv-st-item" title={t('sstv.dig.rxPending')}>
        {t('sstv.status.notReady')}
      </span>
    );
  }
  const d = snap.rx.digital;
  const quality = Math.round(Math.max(0, Math.min(1, d?.quality ?? 0)) * 100);
  const level = snap.rx.level_db;
  return (
    <>
      {d?.locked ? (
        <span className="sstv-st-item">
          <b>{`${t('sstv.status.locked')} ${d.robustness ?? ''}`}</b>
          {d.call ? <b> · {d.call}</b> : null}
        </span>
      ) : null}
      <span className="sstv-st-item sstv-st-lamps" title={t('sstv.dig.syncTip')}>
        <Lamp on={!!d?.locked} label="TIME/FRAME" />
        <Lamp on={!!d?.locked && !!d.fac_ok} label="FAC" />
        <Lamp on={!!d?.locked && !!d.msc_ok} label="MSC" />
      </span>
      {Number.isFinite(level) && level > -120 ? (
        <span className="sstv-st-item">
          <em>{t('sstv.dig.level')}</em> <b>{Math.round(level)} dB</b>
        </span>
      ) : null}
      {d?.locked ? (
        <>
          <span className="sstv-st-item">{d.total > 0 ? t('sstv.dig.segments', { done: d.received, total: d.total }) : t('sstv.dig.segmentsOpen', { done: d.received })}</span>
          <span className="sstv-st-item" title={t('sstv.dig.qualityTip')}>
            <em>{t('sstv.dig.quality')}</em> <b>{quality}%</b>
          </span>
        </>
      ) : null}
      {!d?.locked && d?.bsr_ready ? (
        <span className="sstv-st-item">
          <span title={(d.missing_list ?? []).slice(0, 40).join(', ')}>{t('sstv.dig.missing', { n: d.missing ?? 0, total: d.total })}</span>{' '}
          <button
            type="button"
            className="sstv-st-btn"
            title={t('sstv.dig.sendBsrTip')}
            disabled={!snap.can_transmit || !snap.digital_tx_available || snap.tx.state === 'sending'}
            onClick={() => sstvTransmitBsr().then(() => onChanged?.(), () => toast(t('sstv.dig.bsrError'), 'error'))}
          >
            {t('sstv.dig.sendBsr')}
          </button>
        </span>
      ) : null}
    </>
  );
}
