import { digitSteps, TUNE_STEP_ATTR } from '../../lib/frequencyTuning';

/** Frequenza in testo (display moderni e compatto): ogni cifra porta il suo passo per la rotellina del mouse (#173), come SevenSegment. */
export function TuneDigits({ text }: { text: string }) {
  const steps = digitSteps(text);
  return (
    <>
      {[...text].map((c, i) => {
        const step = steps[i];
        return step ? (
          <span key={i} className="rd-tune-digit" {...{ [TUNE_STEP_ATTR]: step }}>
            {c}
          </span>
        ) : (
          <span key={i}>{c}</span>
        );
      })}
    </>
  );
}
