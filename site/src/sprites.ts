/**
 * Zero-WebGL pre-rendered sprite-sheet store & bounded 1-cell `<canvas>` sprite player.
 *
 * Why a bounded 1-cell `<canvas>` + `createImageBitmap()` instead of a 400%×400% `<img>`?
 * - A 4×4 sprite `<img>` inside `overflow: hidden` with `will-change: transform` forces
 *   the compositor to rasterize & upload ALL 16 cells (e.g. 2700×2580 px at 1.5× DPR) on
 *   every sheet swap, causing 120-170ms spikes on software/integrated GPUs.
 * - A bounded 1-cell `<canvas>` is only ~360×344 px (Stage), ~120×114 px (Cursor), or
 *   ~192×184 px (Playground) — up to 56× smaller — and `createImageBitmap()` decodes the
 *   WebP completely off the main thread before blitting ONLY the single active cell!
 */

export interface SheetMeta {
  file: string;
  cols: number;
  rows: number;
  cellW: number;
  cellH: number;
  frames: number;
}

export interface SpriteManifest {
  counts: {
    characters: number;
    outfits: number;
    sets: number;
    idleMoves: number;
    acts: number;
    demoCharacters: number;
    demoLooks: number;
    demoCoats: number;
  };
  characters: Array<{
    id: string;
    zh: string;
    en: string;
    category: string;
    printShape: string;
  }>;
  looks: Array<{
    id: string;
    zh: string;
    en: string;
    tagZh: string;
    tagEn: string;
  }>;
  coats: Array<{
    id: string;
    zh: string;
    en: string;
    swatch: string;
  }>;
  sheets: Record<string, SheetMeta>;
}

interface LoadedSheet {
  id: string;
  meta: SheetMeta;
  source: ImageBitmap | HTMLImageElement;
}

function decodeBase64ToBlob(b64: string, mime: string): Blob {
  const bin = atob(b64.trim());
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) {
    bytes[i] = bin.charCodeAt(i);
  }
  return new Blob([bytes], { type: mime });
}

async function decodeBlobToSource(blob: Blob): Promise<ImageBitmap | HTMLImageElement> {
  if (typeof createImageBitmap === 'function') {
    try {
      return await createImageBitmap(blob);
    } catch {
      // Fallback to HTMLImageElement below
    }
  }
  const url = URL.createObjectURL(blob);
  const img = new Image();
  img.decoding = 'async';
  img.src = url;
  if (typeof img.decode === 'function') {
    await img.decode();
  } else {
    await new Promise<void>((res, rej) => {
      img.onload = () => res();
      img.onerror = () => rej(new Error('Image decode failed'));
    });
  }
  return img;
}

export class SpriteStore {
  readonly manifest: SpriteManifest;
  private readonly loaded = new Map<string, LoadedSheet>();
  private readonly inflight = new Map<string, Promise<LoadedSheet | null>>();
  private readonly basePath: string;

  constructor(manifest: SpriteManifest, basePath = './sprites/') {
    this.manifest = manifest;
    this.basePath = basePath;
  }

  static async load(): Promise<SpriteStore> {
    const inlineEl = document.getElementById('deskpaw-sprites-manifest');
    if (inlineEl && inlineEl.textContent) {
      const manifest = JSON.parse(inlineEl.textContent) as SpriteManifest;
      return new SpriteStore(manifest, './sprites/');
    }
    const resp = await fetch('./sprites/manifest.json');
    if (!resp.ok) {
      throw new Error(`Failed to load sprites manifest (${resp.status})`);
    }
    const manifest = (await resp.json()) as SpriteManifest;
    return new SpriteStore(manifest, './sprites/');
  }

  has(id: string): boolean {
    return Object.prototype.hasOwnProperty.call(this.manifest.sheets, id);
  }

  getLoaded(id: string): LoadedSheet | null {
    return this.loaded.get(id) ?? null;
  }

  get loadedCount(): number {
    return this.loaded.size;
  }

  preload(id: string, highPriority = false): Promise<LoadedSheet | null> {
    const existing = this.loaded.get(id);
    if (existing) return Promise.resolve(existing);
    const pending = this.inflight.get(id);
    if (pending) return pending;
    const meta = this.manifest.sheets[id];
    if (!meta) return Promise.resolve(null);

    const promise = (async (): Promise<LoadedSheet | null> => {
      try {
        let blob: Blob;
        const inlineScript = document.querySelector<HTMLScriptElement>(
          `script[data-sprite="${id}"]`,
        );
        if (inlineScript && inlineScript.textContent) {
          const mime = meta.file.endsWith('.webp') ? 'image/webp' : 'image/png';
          blob = decodeBase64ToBlob(inlineScript.textContent, mime);
        } else {
          const fetchOpts: RequestInit & { priority?: string } = highPriority ? { priority: 'high' } : {};
          const resp = await fetch(`${this.basePath}${meta.file}`, fetchOpts);
          if (!resp.ok) return null;
          blob = await resp.blob();
        }
        const source = await decodeBlobToSource(blob);
        const entry: LoadedSheet = { id, meta, source };
        this.loaded.set(id, entry);
        return entry;
      } catch {
        return null;
      } finally {
        this.inflight.delete(id);
      }
    })();

    this.inflight.set(id, promise);
    return promise;
  }

  prefetchIdle(ids: string[]): void {
    const todo = ids.filter((id) => this.has(id) && !this.loaded.has(id) && !this.inflight.has(id));
    if (todo.length === 0) return;
    // Stagger prefetches gently (1 at a time) so background decodes never bunch up
    let i = 0;
    const next = () => {
      if (i >= todo.length) return;
      const id = todo[i++];
      void this.preload(id, false).then(() => {
        if (i < todo.length) window.setTimeout(next, 45);
      });
    };
    const ric = (window as Window & { requestIdleCallback?: (cb: () => void, opts?: { timeout: number }) => void })
      .requestIdleCallback;
    if (typeof ric === 'function') {
      ric(next, { timeout: 500 });
    } else {
      window.setTimeout(next, 50);
    }
  }
}

/**
 * Bounded 1-cell `<canvas>` sprite player.
 * Draws ONLY when sheet or frame index actually changes; transforms are GPU-composited.
 */
export class PetSprite {
  readonly root: HTMLElement;
  private readonly canvas: HTMLCanvasElement;
  private readonly ctx: CanvasRenderingContext2D;
  private readonly store: SpriteStore;
  private current: LoadedSheet | null = null;
  private desiredSheetId = '';
  private frame = -1;
  private lastTransform = '';
  private lastOpacity = '';
  private lastVisible = true;
  private swapSeq = 0;
  private readonly maxW: number;
  private readonly maxH: number;
  private cw = 0;
  private ch = 0;

  constructor(root: HTMLElement, store: SpriteStore, pixelW: number, pixelH: number) {
    this.root = root;
    this.store = store;
    const existing = root.querySelector<HTMLCanvasElement>('canvas.pet-cell-canvas');
    if (existing) {
      this.canvas = existing;
    } else {
      this.canvas = document.createElement('canvas');
      this.canvas.className = 'pet-cell-canvas';
      root.appendChild(this.canvas);
    }
    this.maxW = Math.max(64, Math.round(pixelW));
    this.maxH = Math.max(64, Math.round(pixelH));
    this.cw = this.maxW;
    this.ch = this.maxH;
    this.canvas.width = this.cw;
    this.canvas.height = this.ch;
    const ctx = this.canvas.getContext('2d', { alpha: true, willReadFrequently: true });
    if (!ctx) throw new Error('2D canvas unavailable');
    this.ctx = ctx;
    this.ctx.imageSmoothingEnabled = true;
    this.ctx.imageSmoothingQuality = 'high';
  }

  get activeSheetId(): string {
    return this.current?.id ?? '';
  }

  setSheet(id: string, highPriority = false): void {
    if (this.desiredSheetId === id) return;
    if (!this.store.has(id)) return;
    this.desiredSheetId = id;
    const ready = this.store.getLoaded(id);
    if (ready) {
      this.applyLoaded(ready);
      return;
    }
    const seq = ++this.swapSeq;
    void this.store.preload(id, highPriority).then((loaded) => {
      if (!loaded || seq !== this.swapSeq || this.desiredSheetId !== id) return;
      this.applyLoaded(loaded);
    });
  }

  private applyLoaded(loaded: LoadedSheet): void {
    this.current = loaded;
    // Match exact source cell dimensions up to maxW/maxH so 1:1 blits avoid intermediate scaling.
    const nextW = Math.min(this.maxW, loaded.meta.cellW);
    const nextH = Math.min(this.maxH, loaded.meta.cellH);
    if (nextW !== this.cw || nextH !== this.ch) {
      this.cw = nextW;
      this.ch = nextH;
      this.canvas.width = nextW;
      this.canvas.height = nextH;
      this.ctx.imageSmoothingEnabled = true;
      this.ctx.imageSmoothingQuality = 'high';
    }
    const f = this.frame < 0 ? 0 : this.frame % loaded.meta.frames;
    this.frame = -1;
    this.setFrame(f);
  }

  setFrame(index: number): void {
    const sheet = this.current;
    if (!sheet) return;
    const total = sheet.meta.frames;
    const clamped = ((Math.floor(index) % total) + total) % total;
    if (clamped === this.frame) return;
    this.frame = clamped;

    const col = clamped % sheet.meta.cols;
    const row = Math.floor(clamped / sheet.meta.cols);
    const sx = col * sheet.meta.cellW;
    const sy = row * sheet.meta.cellH;
    this.ctx.clearRect(0, 0, this.cw, this.ch);
    this.ctx.drawImage(
      sheet.source,
      sx,
      sy,
      sheet.meta.cellW,
      sheet.meta.cellH,
      0,
      0,
      this.cw,
      this.ch,
    );
  }

  setTransform(transform: string): void {
    if (transform === this.lastTransform) return;
    this.lastTransform = transform;
    this.root.style.transform = transform;
  }

  setOpacity(opacity: number): void {
    const val = opacity >= 0.995 ? '1' : opacity <= 0.005 ? '0' : opacity.toFixed(3);
    if (val === this.lastOpacity) return;
    this.lastOpacity = val;
    this.root.style.opacity = val;
  }

  setVisible(visible: boolean): void {
    if (visible === this.lastVisible) return;
    this.lastVisible = visible;
    this.root.style.visibility = visible ? 'visible' : 'hidden';
  }
}

export function resolvePetSheetId(petId: string, lookId: string, coatId: string): string {
  if (coatId && coatId !== 'default') {
    return `${petId}__coat_${coatId}`;
  }
  return `${petId}__${lookId || 'default'}`;
}
