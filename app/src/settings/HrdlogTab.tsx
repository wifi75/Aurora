import { useT } from '../i18n';
import { HRDLOG_GROUPS } from '../lib/engineSettingsLayout';
import { Group, Message } from './layout';
import { NativeGroupsPage, useIsNative } from './NativeSettings';

/** Il sito del servizio (credito con il collegamento). */
const HRDLOG_SITE = 'https://www.hrdlog.net/';

/** Pagina «HRDLOG.net» delle Impostazioni: invio dei QSO, modifica e cancellazione dei QSO gia' inviati, stato «in onda», UDP per i contest. */
export function HrdlogTab() {
  const t = useT();
  const native = useIsNative();
  if (native === undefined) return <p className="muted">{t('set.loading')}</p>;
  if (!native) return <p className="muted">{t('ens.unavailable')}</p>;
  return (
    <NativeGroupsPage groups={HRDLOG_GROUPS} label={t('sw.pg.hrdlog')}>
      {() => (
        <Group title={t('sw.pg.hrdlog')} span={1}>
          <Message kind="muted">{t('hrdlog.devNote')}</Message>
          <p className="sx-message muted" data-testid="hrdlog-credit">
            <a href={HRDLOG_SITE} target="_blank" rel="noreferrer noopener">
              {t('hrdlog.credit')}
            </a>
          </p>
        </Group>
      )}
    </NativeGroupsPage>
  );
}
