import { describe, expect, it } from 'vitest';
import { txAudioEdgeHz, txAudioWarning } from './txAudio';

describe('Tx audio frequency warning', () => {
  it('warns when the signal goes above 2700 Hz or starts below 200 Hz, counting the width of the mode', () => {
    expect(txAudioWarning(1500, 'FT8')).toBeNull();
    expect(txAudioWarning(2650, 'FT8')).toBeNull();
    expect(txAudioWarning(2680, 'FT8')).toBe('high');
    expect(txAudioWarning(2600, 'JT65A')).toBe('high');
    expect(txAudioWarning(150, 'FT8')).toBe('low');
    expect(txAudioWarning(200, 'FT8')).toBeNull();
  });

  it('tells where the signal really ends, so a Tx at 2673 Hz is not a wrong warning (#225)', () => {
    expect(txAudioWarning(2673, 'FT8')).toBe('high');
    expect(txAudioEdgeHz(2673, 'FT8', 'high')).toBe(2717);
    expect(txAudioEdgeHz(150, 'FT8', 'low')).toBe(150);
    // MSK144 e WSPR: la frequenza Tx e' il centro, il segnale comincia piu' in basso
    expect(txAudioEdgeHz(300, 'WSPR', 'low')).toBeLessThan(300);
  });

  it('says nothing without a frequency', () => {
    expect(txAudioWarning(null, 'FT8')).toBeNull();
    expect(txAudioWarning(Number.NaN, 'FT8')).toBeNull();
    expect(txAudioWarning(0, 'FT8')).toBeNull();
  });
});
