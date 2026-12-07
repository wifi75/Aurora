import { putSstv, sstvTransmitBsr, type SstvBandwidth, type SstvDigitalSettings, type SstvFamily, type SstvRobustness, type SstvSnapshot } from '../../api/client';
import { useT, type Key } from '../../i18n';
import { toast } from '../../lib/toast';

/** SSTV digitale (HamDRM) nella pagina SSTV: scelta della famiglia, robustezza e banda, stato della ricezione. */

export const ROBUSTNESS: readonly SstvRobustness[] = ['A', 'B', 'E'];
export const BANDWIDTHS: readonly SstvBandwidth[] = ['narrow', 'wide'];
const DEFAULT_DIGITAL: SstvDigitalSettings = { robustness: 'B', bandwidth: 'wide' };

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
    <div className="sstv-views sstv-family" role="radiogroup" aria-label={t('sstv.family.label')} title={t('sstv.family.tip')}>
      {(['analog', 'digital'] as const).map((f) => (
        <button key={f} type="button" role="radio" aria-checked={family === f} className={family === f ? 'on' : ''} disabled={disabled} onClick={() => pick(f)}>
          {t(`sstv.family.${f}`)}
        </button>
      ))}
    </div>
  );
}

/** Robustezza e banda della trasmissione digitale, al posto dell'elenco dei modi analogici. */
export function DigitalModeFields({ snap, onChanged, disabled }: { snap: SstvSnapshot; onChanged: () => void; disabled?: boolean }) {
  const t = useT();
  const d = digitalOf(snap);
  const save = (patch: Partial<SstvDigitalSettings>) => saveDigital(snap, { digital: patch }).then(onChanged, () => toast(t('digi.saveError'), 'error'));
  return (
    <fieldset className="sstv-digital-fields">
      <legend>{t('sstv.dig.group')}</legend>
      <label className="sstv-field">
        <span>{t('sstv.dig.robustness')}</span>
        <select value={d.robustness} disabled={disabled} onChange={(e) => void save({ robustness: e.target.value as SstvRobustness })}>
          {ROBUSTNESS.map((r) => (
            <option key={r} value={r}>
              {t(`sstv.dig.rob.${r}` as Key)}
            </option>
          ))}
        </select>
      </label>
      <label className="sstv-field">
        <span>{t('sstv.dig.bandwidth')}</span>
        <select value={d.bandwidth} disabled={disabled} onChange={(e) => void save({ bandwidth: e.target.value as SstvBandwidth })}>
          {BANDWIDTHS.map((b) => (
            <option key={b} value={b}>
              {t(`sstv.dig.bw.${b}` as Key)}
            </option>
          ))}
        </select>
      </label>
    </fieldset>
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
  return (
    <div className="sstv-digital-rx" role="status">
      {d?.locked ? (
        <p className="sstv-digital-state">
          {t('sstv.dig.locked', { rob: d.robustness ?? '?', bw: d.bandwidth ? t(`sstv.dig.bw.${d.bandwidth}` as Key) : '?' })}
          {d.call ? <b> · {t('sstv.dig.from', { call: d.call })}</b> : null}
        </p>
      ) : (
        <p className="sstv-digital-state sstv-hint">{t('sstv.dig.waiting')}</p>
      )}
      {!d?.locked && d?.bsr_ready ? (
        <div className="sstv-digital-quality">
          <span title={(d.missing_list ?? []).join(', ')}>{t('sstv.dig.missing', { n: d.missing ?? 0, total: d.total })}</span>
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
      {d?.locked ? (
        <>
          <div className="sstv-progress" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(part * 100)}>
            <span style={{ width: `${part * 100}%` }} />
            <em>{d.total > 0 ? t('sstv.dig.segments', { done: d.received, total: d.total }) : t('sstv.dig.segmentsOpen', { done: d.received })}</em>
          </div>
          <div className="sstv-digital-quality">
            <span>{t('sstv.dig.quality')}</span>
            <meter min={0} max={100} low={40} high={70} optimum={100} value={quality} />
            <b>{quality}%</b>
          </div>
        </>
      ) : null}
    </div>
  );
}
