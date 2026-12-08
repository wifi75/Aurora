import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { getOnline, putOnline, type OnlineSettings } from '../api/client';
import { PotaSpotNow } from '../components/PotaSpotNow';
import { useT } from '../i18n';
import { normalizePark, usePotaActivator } from '../lib/potaActivation';
import { validSpotPark } from '../lib/potaSelfSpot';
import { Check, Row } from './common';
import { Cells, Group, Message, Page } from './layout';

/**
 * Pagina «Attivatore POTA» (Modi › FT8 · FT4, richiesta #115): un interruttore, spento di fabbrica, che mostra il riquadro
 * dell'attivazione nella pagina FT8; sotto, cosa scrive il file ADIF, come si contano i QSO validi e l'autospot (richiesta #176).
 * L'interruttore vale per questo dispositivo; l'autospot (invio e reinvio, spenti di fabbrica) sta nel core con gli altri servizi online:
 * il parco e' quello dell'attivazione in corso, o l'ultimo scritto.
 */
export function PotaActivatorTab() {
  const t = useT();
  const client = useQueryClient();
  const prefs = usePotaActivator((s) => s.prefs);
  const save = usePotaActivator((s) => s.set);
  const online = useQuery({ queryKey: ['online'], queryFn: getOnline, retry: false });
  const putSpot = useMutation({
    mutationFn: (settings: OnlineSettings) => putOnline(settings),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: ['online'] });
      void client.invalidateQueries({ queryKey: ['online-pota'] });
    },
  });
  const setSpot = (pota_spot: boolean, pota_spot_auto: boolean) => {
    if (online.data) putSpot.mutate({ ...online.data, pota_spot, pota_spot_auto: pota_spot && pota_spot_auto });
  };
  const changeEnabled = (enabled: boolean) => {
    save({ ...prefs, enabled });
    // spegnendo l'attivatore si spegne anche l'autospot: niente invii nascosti
    if (!enabled && online.data && (online.data.pota_spot === true || online.data.pota_spot_auto === true)) putSpot.mutate({ ...online.data, pota_spot: false, pota_spot_auto: false });
  };

  const spotOn = prefs.enabled && online.data?.pota_spot === true;
  const park = normalizePark(prefs.active?.park ?? prefs.park);
  const parkOk = validSpotPark(park);
  return (
    <Page className="pact-page">
      <Group title={t('pact.title')} span={2}>
        <Message kind="muted">{t('pact.lead')}</Message>
        <Cells min={16}>
          <Check label={t('pact.enabled')} hint={t('tip.pact.enabled')} checked={prefs.enabled} onChange={changeEnabled} />
        </Cells>
      </Group>
      <Group title={t('pact.grpCount')}>
        <Message kind="muted">{t('pact.countLead')}</Message>
      </Group>
      <Group title={t('pact.grpFile')}>
        <Message kind="muted">{t('pact.fileLead')}</Message>
      </Group>
      <Group title={t('pact.grpSelfSpot')} span={2}>
        <Message kind="muted">{t('pact.selfSpotLead')}</Message>
        <Cells min={16}>
          <Check label={t('pact.selfSpot')} hint={t('tip.pact.selfSpot')} checked={spotOn} onChange={(v) => setSpot(v && prefs.enabled, online.data?.pota_spot_auto === true)} />
          <Check label={t('pact.selfSpotAuto')} hint={t('tip.pact.selfSpotAuto')} checked={spotOn && online.data?.pota_spot_auto === true} onChange={(v) => setSpot(spotOn, v)} />
          <Row name={t('pact.park')} hint={t('tip.pact.park')}>
            {prefs.active ? (
              <input type="text" value={park} readOnly aria-readonly="true" />
            ) : (
              <input
                type="text"
                maxLength={12}
                spellCheck={false}
                placeholder="IT-0001"
                aria-invalid={park !== '' && !parkOk}
                value={prefs.park}
                disabled={!prefs.enabled}
                onChange={(e) => save({ ...prefs, park: e.target.value.toUpperCase() })}
              />
            )}
          </Row>
        </Cells>
        {spotOn && park !== '' && !parkOk ? <Message kind="alert">{t('pact.parkInvalid')}</Message> : null}
        <PotaSpotNow on={spotOn} park={park} className="pact-row" />
      </Group>
    </Page>
  );
}
