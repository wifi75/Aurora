import { useState } from 'react';
import { ApiError, chooseExtAdif } from '../api/client';
import { useT } from '../i18n';
import { Cells, Group, Message } from './layout';
import { SettingField, useDraft, useIsNative, useServiceTest, useSettings } from './NativeSettings';

/** Il file che si scrive nella cartella scelta, con il separatore che l'utente ha usato. */
export function adifCopyPath(folder: string): string {
  const dir = folder.trim().replace(/[\/]+$/, '');
  if (!dir) return '';
  return `${dir}${dir.includes('/') && !dir.includes('\\') ? '/' : '\\'}aurora_log.adi`;
}

/** «Salvataggio ADIF automatico» (Impostazioni › Log, cluster e servizi › File): copia di `aurora_log.adi` in una cartella a scelta, a ogni QSO. */
export function AdifAutoSaveGroup() {
  const t = useT();
  const native = useIsNative();
  const settings = useSettings();
  const draft = useDraft();
  if (!native || settings.isError || !settings.data) return null;
  const doc = settings.data;
  const on = (draft.changes.AdifAutoSave ?? doc.values.AdifAutoSave ?? 'false') === 'true';
  const folder = draft.changes.AdifFolder ?? doc.values.AdifFolder ?? '';
  const path = adifCopyPath(folder);
  return (
    <Group title={t('adifauto.title')} span={3}>
      <Message kind="muted">{t('adifauto.dataFile')}</Message>
      <Cells min={18}>
        <SettingField row={{ key: 'AdifAutoSave', kind: 'bool' }} label={t('ens.k.AdifAutoSave')} doc={doc} draft={draft} />
        <SettingField row={{ key: 'AdifFolder', kind: 'text' }} label={t('ens.k.AdifFolder')} doc={doc} draft={draft} locked={!on} />
      </Cells>
      {path ? <Message kind="muted">{t('adifauto.result', { path })}</Message> : null}
      {on && !folder.trim() ? <Message kind="alert">{t('adifauto.pick')}</Message> : null}
      <Message kind="muted">{t('adifauto.help')}</Message>
    </Group>
  );
}

/**
 * «Log di un altro programma» (#162, Impostazioni › Log, cluster e servizi › File): ogni QSO registrato si aggiunge anche in coda al file ADIF
 * scelto (per esempio il log di Log4OM, N1MM, HRD), senza riscrivere il resto e senza doppioni. Spento di fabbrica. «Scegli…» apre la finestra
 * dei file del PC (solo dal programma per Windows/Linux); «Prova» controlla che si possa scrivere, senza aggiungere QSO.
 */
export function ExtAdifGroup() {
  const t = useT();
  const native = useIsNative();
  const settings = useSettings();
  const draft = useDraft();
  const [note, setNote] = useState('');
  const savedOn = settings.data?.values.ExtAdifEnabled === 'true' && (settings.data?.values.ExtAdifFile ?? '').trim() !== '';
  // la Prova guarda il file salvato: con modifiche in bozza dice «salva prima»
  const check = useServiceTest('extadif', savedOn, 'tip.test.extadif', draft.changes.ExtAdifEnabled !== undefined || draft.changes.ExtAdifFile !== undefined);
  if (!native || settings.isError || !settings.data) return null;
  const doc = settings.data;
  const on = (draft.changes.ExtAdifEnabled ?? doc.values.ExtAdifEnabled ?? 'false') === 'true';
  const file = draft.changes.ExtAdifFile ?? doc.values.ExtAdifFile ?? '';
  const choose = async () => {
    setNote('');
    try {
      const r = await chooseExtAdif();
      if ('path' in r) draft.set('ExtAdifFile', r.path, doc.values.ExtAdifFile);
    } catch (e) {
      setNote(e instanceof ApiError && e.code === 'local_only' ? t('ens.err.local') : t('extadif.noDialog'));
    }
  };
  return (
    <Group
      title={
        <>
          {check.led}
          {t('extadif.title')}
        </>
      }
      span={3}
    >
      <Message kind="muted">{t('extadif.intro')}</Message>
      <Cells min={18}>
        <SettingField row={{ key: 'ExtAdifEnabled', kind: 'bool' }} label={t('ens.k.ExtAdifEnabled')} doc={doc} draft={draft} />
        <SettingField row={{ key: 'ExtAdifFile', kind: 'text' }} label={t('ens.k.ExtAdifFile')} doc={doc} draft={draft} locked={!on} />
      </Cells>
      <div className="ens-test">
        <button type="button" className="glass" disabled={!on} title={t('tip.extadif.choose')} onClick={() => void choose()}>
          {t('extadif.choose')}
        </button>
      </div>
      {note ? <Message kind="alert">{note}</Message> : null}
      {on && !file.trim() ? <Message kind="alert">{t('extadif.pick')}</Message> : null}
      {check.test}
      <Message kind="muted">{t('extadif.help')}</Message>
    </Group>
  );
}
