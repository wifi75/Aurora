import { useT } from '../i18n';
import { usePotaActivator } from '../lib/potaActivation';
import { Check } from './common';
import { Cells, Group, Message, Page } from './layout';

/**
 * Pagina «Attivatore POTA» (Modi › FT8 · FT4, richiesta #115): un solo interruttore, spento di fabbrica, che mostra il riquadro
 * dell'attivazione nella pagina FT8; sotto, cosa scrive il file ADIF, come si contano i QSO validi e lo spot (in preparazione).
 * Vale per questo dispositivo e si applica subito, come gli altri avvisi.
 */
export function PotaActivatorTab() {
  const t = useT();
  const prefs = usePotaActivator((s) => s.prefs);
  const save = usePotaActivator((s) => s.set);
  return (
    <Page className="pact-page">
      <Group title={t('pact.title')} span={2}>
        <Message kind="muted">{t('pact.lead')}</Message>
        <Cells min={16}>
          <Check label={t('pact.enabled')} hint={t('tip.pact.enabled')} checked={prefs.enabled} onChange={(enabled) => save({ ...prefs, enabled })} />
        </Cells>
      </Group>
      <Group title={t('pact.grpCount')}>
        <Message kind="muted">{t('pact.countLead')}</Message>
      </Group>
      <Group title={t('pact.grpFile')}>
        <Message kind="muted">{t('pact.fileLead')}</Message>
      </Group>
      <Group title={t('pact.grpSpot')} aside={<span className="pill">{t('scq.soon')}</span>}>
        <Message kind="muted">{t('pact.spotLead')}</Message>
      </Group>
    </Page>
  );
}
