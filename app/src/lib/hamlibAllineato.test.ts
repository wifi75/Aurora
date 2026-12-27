import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

/**
 * Hamlib sempre allineato fra Windows e Linux (#246): la versione sta in UN solo file (desktop/hamlib-version.env) che leggono sia lo script di
 * Windows sia il flusso di Linux. Se qualcuno scrive di nuovo una versione a mano da una parte, questa prova lo ferma.
 */
const repo = (p: string) => readFileSync(`../${p}`, 'utf8');
const env = Object.fromEntries(
  repo('desktop/hamlib-version.env')
    .split('\n')
    .map((l) => /^\s*([A-Z0-9_]+)\s*=\s*(\S+)\s*$/.exec(l))
    .filter((m): m is RegExpExecArray => m !== null)
    .map((m) => [m[1], m[2]]),
);

describe('Hamlib allineato fra Windows e Linux', () => {
  it('il file della versione ha versione e due hash validi', () => {
    expect(env.HAMLIB_VERSION).toMatch(/^\d+\.\d+\.\d+$/);
    expect(env.HAMLIB_WINDOWS_ZIP_SHA256).toMatch(/^[0-9a-f]{64}$/);
    expect(env.HAMLIB_SOURCE_SHA256).toMatch(/^[0-9a-f]{64}$/);
  });

  it('Windows legge la versione e l\'hash dal file e non ne scrive di sue', () => {
    const ps1 = repo('scripts/prepara-hamlib.ps1');
    expect(ps1).toContain('hamlib-version.env');
    expect(ps1).toContain("$cfg['HAMLIB_VERSION']");
    expect(ps1).toContain("$cfg['HAMLIB_WINDOWS_ZIP_SHA256']");
    expect(ps1).not.toMatch(/\$HamlibVersione\s*=\s*'/);
    expect(ps1).not.toMatch(/\$HamlibSha256\s*=\s*'/);
  });

  it('Linux compila Hamlib dal sorgente della versione del file e non usa piu\' il pacchetto di Ubuntu', () => {
    const yml = repo('.github/workflows/linux.yml');
    expect(yml).toContain('desktop/hamlib-version.env');
    expect(yml).toContain('hamlib-${HAMLIB_VERSION}.tar.gz');
    expect(yml).toContain('${HAMLIB_SOURCE_SHA256}');
    expect(yml).not.toMatch(/apt-get install[^\n]*libhamlib-utils/);
    // la versione del rigctld compilato deve coincidere con quella del file, altrimenti la compilazione si ferma
    expect(yml).toContain('grep -q "${HAMLIB_VERSION}"');
  });

  it('nessun altro file del flusso scrive a mano un numero di versione di Hamlib da scaricare', () => {
    for (const f of ['.github/workflows/linux.yml', '.github/workflows/windows.yml', '.github/workflows/macos.yml']) {
      expect(repo(f), f).not.toMatch(/Hamlib\/Hamlib\/releases\/download\/\d/);
    }
  });
});
