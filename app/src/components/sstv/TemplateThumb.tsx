import { useEffect, useRef } from 'react';
import type { Composition } from '../../lib/sstv';
import { loadImageFile, renderComposition, type BgSource } from '../../lib/sstvRender';
import type { TokenContext } from '../../lib/sstv';

/** Miniatura di un modello SSTV: la composizione disegnata in piccolo, con la sua foto di sfondo se c'e' (#243). */
export function TemplateThumb({ composition, background, tokens }: { composition: Composition; background?: string; tokens: TokenContext }) {
  const ref = useRef<HTMLCanvasElement | null>(null);
  useEffect(() => {
    const canvas = ref.current;
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx) return;
    canvas.width = 160;
    canvas.height = 120;
    let alive = true;
    const draw = (bg: BgSource | null) => {
      if (alive) renderComposition(ctx, composition, bg, tokens);
    };
    draw(null);
    if (background) {
      void fetch(background)
        .then((r) => r.blob())
        .then((b) => loadImageFile(b))
        .then((img) => draw(img))
        .catch(() => undefined);
    }
    return () => {
      alive = false;
    };
  }, [composition, background, tokens]);
  return <canvas ref={ref} className="sstv-tpl-thumb" aria-hidden="true" />;
}
