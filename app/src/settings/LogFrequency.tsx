import { useQuery, useQueryClient } from '@tanstack/react-query';
import { getControls, postControl } from '../api/client';
import { useT } from '../i18n';
import { toast } from '../lib/toast';
import { Help } from './common';
import { Cells, Field, Group, Notes } from './layout';

/**
 * «Nel log scrivi solo la frequenza della radio» (#248, Impostazioni › Log, cluster e servizi › File ADIF): spento di fabbrica il log porta la
 * frequenza vera del segnale (radio + tono audio, come JTDX: 7.075); acceso, quella della radio (7.074). Vale per FT8 e gli altri modi del motore
 * proprio e per la pagina Digimodi. I QSO gia' scritti restano come sono.
 */
export function LogFrequencyGroup() {
  const t = useT();
  const client = useQueryClient();
  const controls = useQuery({ queryKey: ['controls'], queryFn: getControls, refetchInterval: 3000, retry: false });
  const on = controls.data?.log_dial_only === true;
  const change = (next: boolean) => {
    void postControl('log_dial_only', next)
      .then(() => client.invalidateQueries({ queryKey: ['controls'] }))
      .catch(() => toast(t('logf.error'), 'error'));
  };
  return (
    <Group title={t('logf.title')} span={3}>
      <Cells min={18}>
        <Field label={t('logf.dialOnly')} hint={t('tip.logf.dialOnly')} wide>
          <input type="checkbox" checked={on} disabled={controls.isError} onChange={(e) => change(e.target.checked)} aria-label={t('logf.dialOnly')} />
        </Field>
      </Cells>
      <Notes span={2}>
        <Help>{t('logf.help')}</Help>
      </Notes>
    </Group>
  );
}
