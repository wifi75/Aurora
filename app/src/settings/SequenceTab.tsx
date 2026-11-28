import { useT } from '../i18n';
import { EngineValues } from './EngineValues';
import { ListBehaviorChecks, NativeSequence, NativeTxOptions } from './JtdxTabs';
import { SettingField, useDraft, useIsNative, useSettings } from './NativeSettings';
import { Help } from './common';
import { Cells, Group, Notes, Page } from './layout';

/**
 * Scheda Sequenza: come si svolge il QSO (la registrazione sta in Modi › Comune a tutti i modi). Le regole delle risposte automatiche stanno nella scheda Automazioni.
 * `part="fox"` mostra solo la verifica del Fox (Hound), che sta in Modi › Contest · Fox/Hound; la Sequenza normale la lascia fuori.
 */
export function SequenceTab({ part = 'all' }: { part?: 'all' | 'qso' | 'fox' } = {}) {
  const t = useT();
  const native = useIsNative();
  if (part === 'fox') {
    return native ? (
      <Page>
        <NativeTxOptions part="fox" />
      </Page>
    ) : null;
  }
  if (native) {
    return (
      <NativeSequence
        extra={
          <>
            <NativeTxOptions part={part === 'qso' ? 'nofox' : 'all'} />
            <CommandsGroup />
          </>
        }
        notes={<Help>{t('seq.intro')}</Help>}
      />
    );
  }
  return (
    <Page>
      <Group title={t('jx.title')}>
        <EngineValues group="sequence" />
      </Group>
      <CommandsGroup />
      <Notes span={3}>
        <Help>{t('seq.intro')}</Help>
      </Notes>
    </Page>
  );
}

/** «Comandi e avvio»: Esc, doppio clic, conferme e pulsanti dei comandi (preferenze del browser, valgono subito). */
function CommandsGroup() {
  const t = useT();
  const settings = useSettings();
  const draft = useDraft();
  const doc = settings.data;
  return (
    <Group title={t('gen.screen')} span={2}>
      <Cells min={13}>
        {/* voce del motore: va nella bozza unica e parte con «Applica» / «Salva» come le altre della pagina */}
        {doc ? <SettingField row={{ key: 'MonitorOFF', kind: 'bool' }} label={t('gen2.monitorOff')} doc={doc} draft={draft} /> : null}
        <ListBehaviorChecks />
      </Cells>
    </Group>
  );
}
