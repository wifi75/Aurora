import { useCallback, useEffect, useState } from 'react';
import { useT } from '../i18n';
import {
  canChooseAlertOutput,
  listAlertOutputs,
  readAlertOutput,
  unlockOutputNames,
  type AlertOutput,
  type OutputChoice,
} from '../lib/alertOutput';
import { SOUNDS, previewSound, setAlertOutput } from '../lib/soundBank';
import { Actions, Field, Group, Message } from './layout';

/**
 * «Avvisi sonori e notifiche»: la scheda su cui suonano gli avvisi, separata da quella della radio. Gli avvisi suonano in questa finestra
 * (WebAudio), quindi la scelta e' di questo dispositivo e non passa dal motore. Senza scelta: uscita predefinita di Windows.
 */
export function AlertOutputGroup({ choice, onChoice }: { choice: AlertOutput | null; onChoice(next: AlertOutput | null): void }) {
  const t = useT();
  const supported = canChooseAlertOutput();
  const [outputs, setOutputs] = useState<OutputChoice[]>([]);
  const [named, setNamed] = useState(true);
  const [denied, setDenied] = useState(false);
  const [failed, setFailed] = useState(false);

  const refresh = useCallback(async () => {
    const found = await listAlertOutputs();
    setOutputs(found.outputs);
    setNamed(found.named);
  }, []);

  useEffect(() => {
    if (!supported) return undefined;
    void refresh();
    // una scheda USB collegata o tolta mentre la pagina e' aperta
    const devices = typeof navigator !== 'undefined' ? navigator.mediaDevices : undefined;
    devices?.addEventListener?.('devicechange', refresh);
    return () => devices?.removeEventListener?.('devicechange', refresh);
  }, [supported, refresh]);

  if (!supported) {
    return (
      <Group title={t('aud.alert.title')} span={1}>
        <Message kind="muted">{t('aud.alert.unsupported')}</Message>
      </Group>
    );
  }

  const pick = async (id: string) => {
    const next: AlertOutput | null = id === '' ? null : { id, label: outputs.find((o) => o.id === id)?.label ?? choice?.label ?? '' };
    const ok = await setAlertOutput(next);
    setFailed(!ok);
    onChoice(ok ? next : null);
  };

  const unlock = async () => {
    const ok = await unlockOutputNames();
    setDenied(!ok);
    if (ok) await refresh();
  };

  const known = choice === null || outputs.some((o) => o.id === choice.id);
  const test = SOUNDS[0]?.id;
  return (
    <Group title={t('aud.alert.title')} span={1}>
      <Field label={t('aud.alert.out')} hint={t('aud.alert.hint')} stack>
        <select id="aud-alert-out" value={choice?.id ?? ''} onChange={(e) => void pick(e.target.value)}>
          <option value="">{t('aud.defaultPlain')}</option>
          {outputs.map((o) => (
            <option key={o.id} value={o.id}>
              {o.label}
            </option>
          ))}
          {choice && !known ? <option value={choice.id}>{t('aud.alert.missing', { name: choice.label || '—' })}</option> : null}
        </select>
      </Field>
      <Message kind="note">{t('aud.alert.now', { name: choice?.label ? choice.label : t('aud.defaultPlain') })}</Message>
      {failed ? <Message kind="alert">{t('aud.alert.failed')}</Message> : null}
      {!named ? (
        <>
          <button type="button" className="glass" title={t('aud.alert.namesHint')} onClick={() => void unlock()}>
            {t('aud.alert.names')}
          </button>
          <Message kind="muted">{t('aud.alert.namesHint')}</Message>
        </>
      ) : null}
      {denied ? <Message kind="alert">{t('aud.alert.denied')}</Message> : null}
      <Actions>
        <button type="button" className="glass" disabled={!test} onClick={() => test && previewSound(test, 0.6)}>
          {t('aud.alert.test')}
        </button>
        <button type="button" className="glass" title={t('tip.aud.refresh')} onClick={() => void refresh()}>
          {t('aud.refresh')}
        </button>
      </Actions>
    </Group>
  );
}

/** La scelta salvata, per lo stato della pagina. */
export function savedAlertChoice(): AlertOutput | null {
  return readAlertOutput();
}
