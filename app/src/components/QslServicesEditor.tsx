import { useState } from 'react';
import type { QslFlag, QslServiceKey, QslStatus } from '../api/client';
import { useT } from '../i18n';
import { coreQslDate, flagClass, QSL_FLAGS, QSL_SERVICES, QSL_VIAS, qslFlagOf, shownQslDate, toggled } from '../lib/qslServices';

/** Il testo di uno stato nei menu. */
function useFlagLabel() {
  const t = useT();
  return (v: QslFlag): string => {
    switch (v) {
      case 'Y':
        return t('exp.qsl.yes');
      case 'N':
        return t('exp.qsl.no');
      case 'R':
        return t('exp.qsl.req');
      case 'Q':
        return t('exp.qsl.queued');
      case 'I':
        return t('exp.qsl.ignore');
      default:
        return '—';
    }
  };
}

/** Il menu di uno stato (Si', No, Richiesta, In coda, Ignora, —). */
function FlagSelect({ label, value, onChange }: { label: string; value: QslFlag; onChange(v: QslFlag): void }) {
  const flagLabel = useFlagLabel();
  return (
    <label>
      {label}
      <select aria-label={label} value={value} onChange={(e) => onChange(qslFlagOf(e.target.value))}>
        {QSL_FLAGS.map((f) => (
          <option key={f} value={f}>
            {flagLabel(f)}
          </option>
        ))}
      </select>
    </label>
  );
}

/** Una data facoltativa: la spunta la accende (oggi) o la toglie. */
function DateField({ label, value, onChange }: { label: string; value: string; onChange(v: string): void }) {
  const t = useT();
  const on = value !== '';
  const today = new Date().toISOString().slice(0, 10).replace(/-/g, '');
  return (
    <label>
      {label}
      <span className="qsl-date">
        <input type="checkbox" aria-label={`${label}: ${t('exp.qsl.useDate')}`} checked={on} onChange={(e) => onChange(e.target.checked ? today : '')} />
        <input type="date" aria-label={label} value={shownQslDate(value)} disabled={!on} onChange={(e) => onChange(coreQslDate(e.target.value))} />
      </span>
    </label>
  );
}

function ViaSelect({ label, value, onChange }: { label: string; value: string; onChange(v: string): void }) {
  const t = useT();
  return (
    <label>
      {label}
      <select aria-label={label} value={value} onChange={(e) => onChange(e.target.value)}>
        <option value="">—</option>
        {QSL_VIAS.map((v) => (
          <option key={v} value={v}>
            {t(`exp.qsl.via.${v}`)}
          </option>
        ))}
      </select>
    </label>
  );
}

/**
 * La scheda QSL del QSO, come in Log4OM: tabella servizi x Inviata/Ricevuta (verde Si', giallo No, clic per cambiare) e, scelto un servizio da
 * «Gestisci conferma», inviata/ricevuta, data e via di quel servizio. `services` sono i sette stati nell'ordine della tabella.
 */
export function QslServicesEditor({ services, onChange }: { services: QslStatus[]; onChange(next: QslStatus[]): void }) {
  const t = useT();
  const flagLabel = useFlagLabel();
  const [current, setCurrent] = useState<QslServiceKey>('qsl');
  const put = (key: QslServiceKey, patch: Partial<QslStatus>) => onChange(services.map((s) => (s.service === key ? { ...s, ...patch } : s)));
  const info = QSL_SERVICES.find((s) => s.key === current) ?? QSL_SERVICES[0];
  const sel = services.find((s) => s.service === current);
  const cell = (s: QslStatus, kind: 'sent' | 'rcvd', name: string) => {
    const v = s[kind];
    return (
      <td>
        <button
          type="button"
          className={flagClass(v)}
          aria-label={`${name}: ${t(kind === 'sent' ? 'exp.qsl.sent' : 'exp.qsl.rcvd')} ${flagLabel(v)}`}
          title={t('tip.exp.qslCell')}
          onClick={() => put(s.service, { [kind]: toggled(v) })}
        >
          {v === '' ? '—' : v}
        </button>
      </td>
    );
  };
  return (
    <fieldset className="qsl-editor log-edit-wide">
      <legend title={t('tip.exp.qslTable')}>{t('exp.qsl.title')}</legend>
      <table className="qsl-table">
        <thead>
          <tr>
            <th scope="col">{t('exp.qsl.service')}</th>
            <th scope="col">{t('exp.qsl.sent')}</th>
            <th scope="col">{t('exp.qsl.rcvd')}</th>
          </tr>
        </thead>
        <tbody>
          {QSL_SERVICES.map((svc) => {
            const s = services.find((x) => x.service === svc.key);
            if (!s) return null;
            return (
              <tr key={svc.key} className={svc.key === current ? 'qsl-row--current' : undefined}>
                <th scope="row">
                  <button type="button" className="qsl-svc" onClick={() => setCurrent(svc.key)}>
                    {svc.name}
                  </button>
                </th>
                {cell(s, 'sent', svc.name)}
                {svc.hasRcvd ? cell(s, 'rcvd', svc.name) : <td className="muted">—</td>}
              </tr>
            );
          })}
        </tbody>
      </table>
      <div className="qsl-manage">
        <label>
          {t('exp.qsl.manage')}
          <select aria-label={t('exp.qsl.manage')} value={current} onChange={(e) => setCurrent(e.target.value as QslServiceKey)}>
            {QSL_SERVICES.map((s) => (
              <option key={s.key} value={s.key}>
                {s.name}
              </option>
            ))}
          </select>
        </label>
        {sel && info ? (
          <>
            <FlagSelect label={t('exp.qsl.sentOf', { svc: info.name })} value={sel.sent} onChange={(sent) => put(current, { sent })} />
            <DateField label={t('exp.qsl.dateSent')} value={sel.sent_date} onChange={(sent_date) => put(current, { sent_date })} />
            {info.hasVia ? <ViaSelect label={t('exp.qsl.viaSent')} value={sel.sent_via} onChange={(sent_via) => put(current, { sent_via })} /> : null}
            {info.hasRcvd ? (
              <>
                <FlagSelect label={t('exp.qsl.rcvdOf', { svc: info.name })} value={sel.rcvd} onChange={(rcvd) => put(current, { rcvd })} />
                <DateField label={t('exp.qsl.dateRcvd')} value={sel.rcvd_date} onChange={(rcvd_date) => put(current, { rcvd_date })} />
                {info.hasVia ? <ViaSelect label={t('exp.qsl.viaRcvd')} value={sel.rcvd_via} onChange={(rcvd_via) => put(current, { rcvd_via })} /> : null}
              </>
            ) : null}
          </>
        ) : null}
      </div>
    </fieldset>
  );
}
