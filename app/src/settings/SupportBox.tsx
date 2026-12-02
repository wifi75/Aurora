import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { ApiError, getDiagnostics, openCrashFolder, prepareSupportBundle, revealSupportBundle, type SupportBundle } from '../api/client';
import { useLang, useT } from '../i18n';
import { ReportsBox } from './ReportsBox';
import { BackupBox } from './BackupBox';
import { CheckAllBox } from '../components/CheckAll';

/** Dove si apre una nuova segnalazione: l'assistenza passa solo da qui, non per email. */
const GITHUB_NEW_ISSUE = 'https://github.com/wifi75/Aurora/issues/new';

/** Scheda «Assistenza» delle Impostazioni (pagina a se'). */
export function SupportTab() {
  const diagnostics = useQuery({ queryKey: ['diagnostics'], queryFn: getDiagnostics, retry: false });
  return (
    <div className="sx-page">
      <BackupBox available={diagnostics.data?.support_bundle === true} />
      <SupportBox />
      {diagnostics.data?.crash_folder ? <CrashFolderBox /> : null}
      <CheckAllBox />
      <ReportsBox />
    </div>
  );
}

/** Riquadro «Assistenza»: prepara lo zip e apre la pagina di GitHub per la segnalazione (niente email). */
export function SupportBox() {
  const t = useT();
  const lang = useLang((s) => s.lang);
  const diagnostics = useQuery({ queryKey: ['diagnostics'], queryFn: getDiagnostics, retry: false });
  const [busy, setBusy] = useState(false);
  const [made, setMade] = useState<{ bundle: SupportBundle; at: number } | null>(null);
  const [failure, setFailure] = useState('');
  const available = diagnostics.data?.support_bundle === true;

  const prepare = async (): Promise<SupportBundle | null> => {
    setBusy(true);
    setFailure('');
    try {
      const bundle = await prepareSupportBundle(lang);
      setMade({ bundle, at: Date.now() });
      return bundle;
    } catch (error) {
      setFailure(t('sup.failed', { message: error instanceof ApiError ? error.code : '—' }));
      return null;
    } finally {
      setBusy(false);
    }
  };

  const reveal = () => {
    setFailure('');
    revealSupportBundle().catch((error: unknown) => setFailure(t('sup.failed', { message: error instanceof ApiError ? error.code : '—' })));
  };

  const openGithub = () => {
    window.open(GITHUB_NEW_ISSUE, '_blank');
  };

  return (
    <section className="about-fact about-support">
      <h3>{t('sup.title')}</h3>
      <p style={{ whiteSpace: 'pre-line' }}>{t('sup.intro')}</p>
      {available ? (
        <>
          <div className="about-support-actions">
            <button type="button" className="glass about-support-main" onClick={() => void prepare()} disabled={busy} title={t('tip.sup.prepare')}>
              {busy ? t('sup.working') : t('sup.prepare')}
            </button>
            {made ? (
              <button type="button" className="glass" onClick={reveal} title={t('tip.sup.openFolder')}>
                {t('sup.openFolder')}
              </button>
            ) : null}
          </div>
          {made ? <p className="about-support-ready">{t('sup.ready', { name: made.bundle.name })}</p> : null}
        </>
      ) : (
        <p className="about-support-note">{t('sup.onlyPc')}</p>
      )}
      <div className="about-support-actions">
        <button type="button" className="glass about-support-main" onClick={openGithub} title={t('tip.sup.github')}>
          {t('sup.github')}
        </button>
      </div>
      <p className="about-support-note">{t('sup.githubHint')}</p>
      {failure ? <p className="about-support-alert" role="alert">{failure}</p> : null}
      <p className="about-support-note">{t('sup.privacy')}</p>
    </section>
  );
}

/** Riquadro «Rapporti dei crash»: apre la cartella dove Windows e Aurora salvano i rapporti dei crash (spostato qui da Aggiornamenti). */
function CrashFolderBox() {
  const t = useT();
  const [failure, setFailure] = useState('');
  const open = () => {
    setFailure('');
    openCrashFolder().catch((error: unknown) => setFailure(t('diag.openFailed', { message: error instanceof ApiError ? error.code : '—' })));
  };
  return (
    <section className="about-fact about-support">
      <h3 title={t('tip.diag.crashFolder')}>{t('diag.crashFolder')}</h3>
      <p className="about-support-note">{t('tip.diag.crashFolder')}</p>
      <div className="about-support-actions">
        <button type="button" className="glass" onClick={open}>
          {t('diag.openCrashFolder')}
        </button>
      </div>
      {failure ? <p className="notice">{failure}</p> : null}
    </section>
  );
}
