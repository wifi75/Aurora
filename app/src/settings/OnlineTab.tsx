import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { getOnline, putOnline, type OnlineSettings } from '../api/client';
import { useT } from '../i18n';
import { Check, Help } from './common';
import { Cells, Field, Group, Message, Notes, Page } from './layout';
import { usePrefs } from '../lib/prefs';
import { SPOT_GROUPS, LOOKUP_GROUPS } from '../lib/engineSettingsLayout';
import { EngineGroups, useServiceTest } from './NativeSettings';

/** Lo spot su WSPRnet sta nella pagina Modi › WSPR · FST4W; gli altri spot restano nei Servizi online. */
const WSPRNET_GROUPS = SPOT_GROUPS.filter((g) => g.title === 'ens.g.wsprnet');
const OTHER_SPOT_GROUPS = SPOT_GROUPS.filter((g) => g.title !== 'ens.g.wsprnet');

/** Lo spot su WSPRnet da solo, per la pagina WSPR · FST4W (stessa bozza e stesso Applica degli altri). */
export function WsprnetGroup() {
  return <EngineGroups groups={WSPRNET_GROUPS} layout="rows" />;
}

/** Scheda Servizi online: PSK Reporter e propagazione, spenti finche' non si accendono; ognuno dice cosa vede il sito. WSPRnet sta con WSPR. */
export function OnlineTab() {
  const t = useT();
  const client = useQueryClient();
  const online = useQuery({ queryKey: ['online'], queryFn: getOnline, retry: false });
  const [note, setNote] = useState('');
  const prefs = usePrefs((s) => s.prefs);
  const save = useMutation({
    mutationFn: (settings: OnlineSettings) => putOnline(settings),
    onSuccess: () => {
      setNote(t('onl.saved'));
      void client.invalidateQueries({ queryKey: ['online'] });
      void client.invalidateQueries({ queryKey: ['online-psk'] });
      void client.invalidateQueries({ queryKey: ['online-solar'] });
      void client.invalidateQueries({ queryKey: ['online-dxped'] });
    },
    onError: () => setNote(t('onl.error')),
  });

  // «Prova» e spia di propagazione e calendario NG3K: una richiesta sola, a parte da quelle periodiche
  const solarTest = useServiceTest('solar', online.data?.solar === true, 'tip.test.solar');
  const dxpedTest = useServiceTest('ng3k', online.data?.dxped === true, 'tip.test.ng3k');

  if (online.isError) return <p className="notice">{t('set.loadError')}</p>;
  if (!online.data) return <p className="muted">{t('set.loading')}</p>;
  const settings = online.data;

  return (
    <Page>
      <Group title="PSK Reporter">
        <Cells min={12}>
          <Check label={t('onl.psk')} hint={t('tip.onl.psk')} checked={settings.psk} onChange={(psk) => save.mutate({ ...settings, psk })} />
          <Check
            label={t('onl.pskTls')}
            hint={t('tip.onl.pskTls')}
            checked={settings.psk_tls !== false}
            onChange={(psk_tls) => save.mutate({ ...settings, psk_tls })}
          />
        </Cells>
        <Help>{t('onl.psk.note')}</Help>
      </Group>
      <EngineGroups groups={[...OTHER_SPOT_GROUPS, ...LOOKUP_GROUPS]} layout="rows" />
      <Group
        title={
          <>
            {solarTest.led}
            {t('onl.grpSolar')}
          </>
        }
      >
        <Cells min={12}>
          <Check label={t('onl.solar')} hint={t('tip.onl.solar')} checked={settings.solar} onChange={(solar) => save.mutate({ ...settings, solar })} />
        </Cells>
        <Help>{t('onl.solar.note')}</Help>
        {solarTest.test}
      </Group>
      <Group
        title={
          <>
            {dxpedTest.led}
            {t('onl.grpDxped')}
          </>
        }
      >
        <Cells min={12}>
          <Check label={t('onl.dxped')} hint={t('tip.onl.dxped')} checked={settings.dxped === true} onChange={(dxped) => save.mutate({ ...settings, dxped })} />
          <Field label={t('onl.dxpedDays')} hint={t('tip.onl.dxpedDays')}>
            <input
              type="number"
              className="set-number"
              min={0}
              max={90}
              value={prefs.dxpedDays}
              onChange={(e) => {
                const n = Math.round(Number(e.target.value));
                if (Number.isFinite(n)) usePrefs.getState().set({ dxpedDays: Math.min(90, Math.max(0, n)) });
              }}
            />
          </Field>
        </Cells>
        <Help>{t('onl.dxped.note')}</Help>
        {dxpedTest.test}
      </Group>
      <Notes>
        <Help>{t('onl.intro')}</Help>
      </Notes>
      {note ? (
        <div className="sx-span-3">
          <Message>{note}</Message>
        </div>
      ) : null}
    </Page>
  );
}
