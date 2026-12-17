import { fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SstvImageEntry, SstvModeInfo } from '../../api/client';
import { saveSstvImage } from '../../api/client';

vi.mock('../../api/client', () => ({
  deleteSstvImage: vi.fn(() => Promise.resolve()),
  deleteSstvImages: vi.fn(() => Promise.resolve()),
  getSstvImageBlob: vi.fn(),
  getSstvImageCleanBlob: vi.fn(),
  saveSstvImage: vi.fn(() => Promise.resolve({ cancelled: false })),
  sstvImageCleanUrl: vi.fn((id: string, order: number, smooth: number) => `/clean/${id}?order=${order}&smooth=${smooth}`),
  sstvImageUrl: vi.fn((id: string) => `/img/${id}`),
}));
import { History } from './History';

const MODES: SstvModeInfo[] = [{ id: 'm1', name: 'Martin 1', width: 320, height: 256, vis: 44, seconds: 114, color: 'rgb' }];
const img = (id: string, direction: string, call: string): SstvImageEntry => ({ id, file: `${id}.png`, direction, mode: 'm1', width: 320, height: 256, time_ms: 1_700_000_000_000, complete: true, call });
const IMAGES = [img('a', 'rx', 'IU3ABC'), img('b', 'rx', 'IU3ABD'), img('c', 'rx', 'IU3ABE'), img('t', 'tx', 'IU3TXX')];

function first<T>(a: T[]): T {
  const x = a[0];
  if (x === undefined) throw new Error('vuoto');
  return x;
}

function draw() {
  return render(<History images={IMAGES} modes={MODES} onChanged={() => undefined} onReuse={() => undefined} />);
}

describe('History: strisce con freccette', () => {
  let scrollBy: ReturnType<typeof vi.fn>;
  beforeEach(() => {
    scrollBy = vi.fn();
    Object.defineProperty(HTMLElement.prototype, 'scrollBy', { configurable: true, value: scrollBy });
  });
  afterEach(() => {
    const proto = HTMLElement.prototype as unknown as Record<string, unknown>;
    delete proto.scrollBy;
    delete proto.scrollWidth;
    delete proto.clientWidth;
  });

  it('con tutto in vista le freccette sono spente', () => {
    draw();
    for (const b of screen.getAllByLabelText(/Scorri a (sinistra|destra)/)) expect((b as HTMLButtonElement).disabled).toBe(true);
  });

  it("se c'e' altro da scorrere la freccia destra e' accesa e scorre di una pagina", () => {
    Object.defineProperty(HTMLElement.prototype, 'scrollWidth', { configurable: true, value: 1000 });
    Object.defineProperty(HTMLElement.prototype, 'clientWidth', { configurable: true, value: 400 });
    draw();
    const prev = first(screen.getAllByLabelText(/Scorri a sinistra/)) as HTMLButtonElement;
    const next = first(screen.getAllByLabelText(/Scorri a destra/)) as HTMLButtonElement;
    expect(prev.disabled).toBe(true);
    expect(next.disabled).toBe(false);
    fireEvent.click(next);
    expect(scrollBy).toHaveBeenCalledWith({ left: 340, behavior: 'smooth' });
  });

  it('#221: una ricezione parziale recente resta al suo posto in testa alla striscia, con il segno «parziale»', () => {
    const complete = Array.from({ length: 30 }, (_, i) => ({ ...img(`c${i}`, 'rx', 'IU3ABC'), time_ms: 1_000 + i }));
    const partial = { ...img('p', 'rx', 'IU3ABC'), time_ms: 5_000, complete: false };
    const { container } = render(<History images={[partial, ...complete]} modes={MODES} onChanged={() => undefined} onReuse={() => undefined} />);
    const thumbs = container.querySelectorAll('.sstv-thumb');
    expect(thumbs[0]?.classList.contains('sstv-thumb--partial')).toBe(true);
    expect(container.querySelectorAll('.sstv-thumb--partial')).toHaveLength(1);
    expect(container.querySelector('.sstv-thumb-tag')).not.toBeNull();
  });

  it('le frecce della tastiera sulla striscia scorrono', () => {
    draw();
    fireEvent.keyDown(first(screen.getAllByRole('list')), { key: 'ArrowLeft' });
    expect(scrollBy).toHaveBeenCalled();
  });

  it('nella foto aperta in grande precedente e successiva, anche con i tasti', () => {
    draw();
    fireEvent.click(first(screen.getAllByRole('button', { name: /IU3ABD/ })));
    expect(screen.getByRole('dialog')).toBeTruthy();
    fireEvent.click(screen.getByLabelText(/Foto successiva/));
    expect(screen.getAllByText(/IU3ABE/).length).toBeGreaterThan(1);
    expect((screen.getByLabelText(/Foto successiva/) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.keyDown(window, { key: 'ArrowLeft' });
    fireEvent.keyDown(window, { key: 'ArrowLeft' });
    expect((screen.getByLabelText(/Foto precedente/) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByLabelText(/Foto successiva/) as HTMLButtonElement).disabled).toBe(false);
  });

  it('la foto trasmessa scorre solo fra le trasmesse', () => {
    draw();
    fireEvent.click(first(screen.getAllByRole('button', { name: /IU3TXX/ })));
    expect((screen.getByLabelText(/Foto successiva/) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByLabelText(/Foto precedente/) as HTMLButtonElement).disabled).toBe(true);
  });
});

describe('History: Salva nella foto aperta', () => {
  const open = () => {
    draw();
    fireEvent.click(first(screen.getAllByRole('button', { name: /IU3ABD/ })));
  };
  beforeEach(() => vi.mocked(saveSstvImage).mockClear());

  it("con «Pulita» il motore salva l'immagine pulita con i valori applicati, non l'originale", async () => {
    open();
    fireEvent.click(screen.getByRole('button', { name: 'Pulita' }));
    fireEvent.change(screen.getAllByRole('slider')[0] as HTMLElement, { target: { value: '5' } });
    // i cursori si applicano dopo una breve pausa
    await new Promise((r) => setTimeout(r, 450));
    fireEvent.click(screen.getByRole('button', { name: 'Salva' }));
    expect(saveSstvImage).toHaveBeenCalledWith('b', { order: 5, smooth: 0.4 });
  });

  it("con «Originale» salva l'originale", () => {
    open();
    fireEvent.click(screen.getByRole('button', { name: 'Salva' }));
    expect(saveSstvImage).toHaveBeenCalledWith('b', null);
  });

  it("se il motore non puo' aprire la finestra (browser, telefono) ripiega sul collegamento con l'indirizzo della pulita", async () => {
    vi.mocked(saveSstvImage).mockRejectedValueOnce(new Error('404'));
    let href = '';
    let name = '';
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
      href = this.getAttribute('href') ?? '';
      name = this.download;
    });
    open();
    fireEvent.click(screen.getByRole('button', { name: 'Pulita' }));
    fireEvent.click(screen.getByRole('button', { name: 'Salva' }));
    await vi.waitFor(() => expect(click).toHaveBeenCalled());
    expect(href).toBe('/clean/b?order=3&smooth=0.4');
    expect(name).toBe('b-pulita.png');
    click.mockRestore();
  });
});
