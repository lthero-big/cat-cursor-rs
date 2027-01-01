/**
 * Zero-WebGL pre-rendered sprite-sheet store & compositor-only sprite player.
 *
 * - First paint loads ONLY the Hero sheet (`marmalade__default`).
 * - Upcoming beats and Playground variants lazy-load and `img.decode()` ahead of
 *   time so switching animals/outfits never stalls or flashes.
 * - Single-file (`file://`) preview embeds each WebP lazily inside
 *   `<script type="text/plain" data-sprite="id">` and decodes only on demand.
 * - Frame changes update ONLY GPU-composited `transform: translate3d(...)` on a
 *   bounded `<img>` inside `overflow: hidden` — zero full-viewport canvases.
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
  url: string;
  meta: SheetMeta;
  img: HTMLImageElement;
}

function decodeBase64ToBlobUrl(b64: string, mime: string): string {
  const bin = atob(b64.trim());
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) {
    bytes[i] = bin.charCodeAt(i);
  }
  return URL.createObjectURL(new Blob([bytes], { type: mime }));
}

export class SpriteStore {
  readonly manifest: SpriteManifest;
  private readonly loaded = new Map<string, LoadedSheet>();
  private readonly inflight = new Map<string, Promise<LoadedSheet | null>>();
  private readonly inlineCache = new Map<string, string>();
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

  private resolveUrl(id: string, meta: SheetMeta): string {
    const cached = this.inlineCache.get(id);
    if (cached) return cached;
    const inlineScript = document.querySelector<HTMLScriptElement>(
      `script[data-sprite="${id}"]`,
    );
    if (inlineScript && inlineScript.textContent) {
      const mime = meta.file.endsWith('.webp') ? 'image/webp' : 'image/png';
      const url = decodeBase64ToBlobUrl(inlineScript.textContent, mime);
      this.inlineCache.set(id, url);
      return url;
    }
    return `${this.basePath}${meta.file}`;
  }

  preload(id: string, highPriority = false): Promise<LoadedSheet | null> {
    const existing = this.loaded.get(id);
    if (existing) return Promise.resolve(existing);
    const pending = this.inflight.get(id);
    if (pending) return pending;
    const meta = this.manifest.sheets[id];
    if (!meta) return Promise.resolve(null);

    const url = this.resolveUrl(id, meta);
    const promise = new Promise<LoadedSheet | null>((resolve) => {
      const img = new Image();
      img.decoding = 'async';
      if (highPriority && 'fetchPriority' in img) {
        (img as HTMLImageElement & { fetchPriority: string }).fetchPriority = 'high';
      }
      img.src = url;
      const done = () => {
        const entry: LoadedSheet = { id, url, meta, img };
        this.loaded.set(id, entry);
        this.inflight.delete(id);
        resolve(entry);
      };
      if (typeof img.decode === 'function') {
        img.decode().then(done).catch(() => {
          if (img.complete && img.naturalWidth > 0) done();
          else {
            this.inflight.delete(id);
            resolve(null);
          }
        });
      } else {
        img.onload = done;
        img.onerror = () => {
          this.inflight.delete(id);
          resolve(null);
        };
      }
    });
    this.inflight.set(id, promise);
    return promise;
  }

  prefetchIdle(ids: string[]): void {
    const todo = ids.filter((id) => this.has(id) && !this.loaded.has(id) && !this.inflight.has(id));
    if (todo.length === 0) return;
    const run = () => {
      for (const id of todo) {
        void this.preload(id, false);
      }
    };
    const ric = (window as Window & { requestIdleCallback?: (cb: () => void, opts?: { timeout: number }) => void })
      .requestIdleCallback;
    if (typeof ric === 'function') {
      ric(run, { timeout: 600 });
    } else {
      window.setTimeout(run, 60);
    }
  }
}

/**
 * Bounded GPU-composited sprite element.
 * Skips DOM writes whenever sheet, frame, opacity, or transform is unchanged.
 */
export class PetSprite {
  readonly root: HTMLElement;
  private readonly img: HTMLImageElement;
  private readonly store: SpriteStore;
  private sheetId = '';
  private desiredSheetId = '';
  private cols = 4;
  private rows = 4;
  private frame = -1;
  private lastTransform = '';
  private lastOpacity = '';
  private lastVisible = true;
  private swapSeq = 0;

  constructor(root: HTMLElement, store: SpriteStore) {
    this.root = root;
    this.store = store;
    const existing = root.querySelector<HTMLImageElement>('img.pet-sheet');
    if (existing) {
      this.img = existing;
    } else {
      this.img = document.createElement('img');
      this.img.className = 'pet-sheet';
      this.img.alt = '';
      this.img.decoding = 'async';
      this.img.draggable = false;
      root.appendChild(this.img);
    }
  }

  get activeSheetId(): string {
    return this.sheetId;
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
    this.sheetId = loaded.id;
    if (this.cols !== loaded.meta.cols || this.rows !== loaded.meta.rows) {
      this.cols = loaded.meta.cols;
      this.rows = loaded.meta.rows;
      this.img.style.width = `${this.cols * 100}%`;
      this.img.style.height = `${this.rows * 100}%`;
    }
    if (this.img.src !== loaded.url) {
      this.img.src = loaded.url;
    }
    // Re-apply current frame clamped to the new sheet's frame count
    const f = this.frame < 0 ? 0 : this.frame % loaded.meta.frames;
    this.frame = -1;
    this.setFrame(f);
  }

  setFrame(index: number): void {
    const total = this.cols * this.rows;
    const clamped = ((Math.floor(index) % total) + total) % total;
    if (clamped === this.frame) return;
    this.frame = clamped;
    const col = clamped % this.cols;
    const row = Math.floor(clamped / this.cols);
    const tx = -(col * 100) / this.cols;
    const ty = -(row * 100) / this.rows;
    this.img.style.transform = `translate3d(${tx}%, ${ty}%, 0)`;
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
