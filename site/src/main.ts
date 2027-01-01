import initWasm, { DeskPawEngine, catalog_json } from './pkg/deskpaw_web.js';
import {
  CATEGORY_LABELS,
  COAT_SWATCHES,
  COLOR_SLOT_EN,
  COLOR_SLOT_LABEL_EN,
  COPY,
  DEFAULT_COUNTS,
  DETAIL_SWATCHES,
  GARMENT_NAME_EN,
  GARMENT_SWATCHES,
  HEAD_GROUP_LABELS,
  IDLE_MOVE_EN,
  SECTION_RANGES,
  SET_NAME_EN,
  SLOT_LABELS,
  STAGE_BEATS,
  type CatalogCounts,
  type CoatMap,
  type Lang,
  type OutfitMap,
  type StageBeat,
  type StageSection,
} from './data';
import { FxOverlay, type FootprintEvent, type PlaygroundFxState, type TrackStyle } from './fx';

declare global {
  interface Window {
    __DESKPAW_INLINE_WASM_B64__?: string;
    __DESKPAW_FALLBACKS__?: Record<string, string>;
    __DESKPAW_DEBUG__?: () => Record<string, unknown>;
  }
}

interface CatalogCategory {
  key: string;
  name: string;
}

interface CatalogColorSlot {
  key: string;
  label: string;
  default: string;
}

interface CatalogCharacter {
  id: string;
  name: string;
  zh_name: string;
  category: string;
  category_name: string;
  word: string;
  dressable: boolean;
  footprint: string;
  default_outfit: OutfitMap;
  color_slots: CatalogColorSlot[];
}

interface CatalogGarment {
  id: string;
  name: string;
  slot: string;
  group: string;
  hides_ears: boolean;
  uses_extras: boolean;
  requires: { slot: string; default: string | null } | null;
  colors: string[];
}

interface CatalogSet {
  id: string;
  name: string;
  outfit: OutfitMap;
}

interface CatalogIdleMove {
  id: string;
  name: string;
  group: string;
  duration: number;
}

interface FullCatalog {
  character_count: number;
  outfit_count: number;
  set_count: number;
  idle_move_count: number;
  act_count: number;
  categories: CatalogCategory[];
  slots: string[];
  characters: CatalogCharacter[];
  outfits: CatalogGarment[];
  sets: CatalogSet[];
  idle_moves: CatalogIdleMove[];
}

interface PlaygroundState {
  character: string;
  outfit: OutfitMap;
  coat: CoatMap;
  ball: { present: boolean; x: number; y: number; spin: number; grabbed: boolean };
  food: { present: boolean; x?: number; y?: number; age?: number; eating_t?: number | null };
  pet: { x: number; y: number; act: string };
}

interface StageLayout {
  visible: boolean;
  cx: number;
  feetY: number;
  scale: number;
  clipTop: number;
  heroT: number;
}

interface StartupTimings {
  textPaintMs: number | null;
  staticCatMs: number | null;
  wasmLoadMs: number | null;
  shaderCompileMs: number | null;
  liveCatMs: number | null;
}

function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

function smoothstep(x: number): number {
  const t = Math.max(0, Math.min(1, x));
  return t * t * (3 - 2 * t);
}

function parseHexRgb(hex: string): [number, number, number] {
  const h = hex.replace(/^#/, '');
  const n = parseInt(h, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function lerpHex(a: string, b: string, t: number): string {
  const ca = parseHexRgb(a);
  const cb = parseHexRgb(b);
  const r = Math.round(lerp(ca[0], cb[0], t));
  const g = Math.round(lerp(ca[1], cb[1], t));
  const bl = Math.round(lerp(ca[2], cb[2], t));
  return `#${r.toString(16).padStart(2, '0')}${g.toString(16).padStart(2, '0')}${bl.toString(16).padStart(2, '0')}`.toUpperCase();
}

function lerpCoatMap(from: CoatMap, to: CoatMap, t: number): CoatMap {
  const out: CoatMap = {};
  for (const key of Object.keys(to)) {
    const start = from[key] ?? to[key];
    out[key] = lerpHex(start, to[key], t);
  }
  return out;
}

function nextTask(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

function waitForFirstPaint(): Promise<void> {
  return new Promise((resolve) => {
    let settled = false;
    const finish = () => {
      if (settled) return;
      settled = true;
      requestAnimationFrame(() => setTimeout(resolve, 0));
    };

    if (typeof performance !== 'undefined' && typeof performance.getEntriesByType === 'function') {
      const existing = performance.getEntriesByType('paint');
      if (existing.some((e) => e.name === 'first-contentful-paint')) {
        finish();
        return;
      }
    }

    let obs: PerformanceObserver | null = null;
    if (typeof PerformanceObserver !== 'undefined') {
      try {
        obs = new PerformanceObserver((list) => {
          if (list.getEntries().some((e) => e.name === 'first-contentful-paint')) {
            obs?.disconnect();
            finish();
          }
        });
        obs.observe({ type: 'paint', buffered: true });
      } catch {
        obs = null;
      }
    }

    setTimeout(() => {
      obs?.disconnect();
      finish();
    }, 1500);
  });
}

async function decodeWasmBase64Async(b64: string): Promise<ArrayBuffer> {
  try {
    const res = await fetch(`data:application/wasm;base64,${b64}`);
    return await res.arrayBuffer();
  } catch {
    const bin = atob(b64);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) {
      out[i] = bin.charCodeAt(i);
    }
    return out.buffer;
  }
}

function safeStorageGet(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}

function safeStorageSet(key: string, val: string): void {
  try {
    window.localStorage.setItem(key, val);
  } catch {
    // Ignore storage failures on restricted file:// origins.
  }
}

function fallbackUrl(id: string): string {
  if (window.__DESKPAW_FALLBACKS__ && window.__DESKPAW_FALLBACKS__[id]) {
    return window.__DESKPAW_FALLBACKS__[id];
  }
  return `./fallbacks/${id}.png`;
}

function setTextIfChanged(el: Element | null, text: string): boolean {
  if (el && el.textContent !== text) {
    el.textContent = text;
    return true;
  }
  return false;
}

function sideProfileHeading(baseHeading: number): number {
  return baseHeading > -Math.PI * 0.5 ? -0.38 : -Math.PI + 0.38;
}

function normalizeHexInput(raw: string): string | null {
  const cleaned = raw.trim().replace(/^#/, '');
  if (!/^[0-9a-fA-F]{6}$/.test(cleaned)) return null;
  return `#${cleaned.toUpperCase()}`;
}

class LandingApp {
  private lang: Lang = 'zh';
  private counts: CatalogCounts = { ...DEFAULT_COUNTS };
  private catalog: FullCatalog | null = null;
  private engine: DeskPawEngine | null = null;
  private fx: FxOverlay | null = null;
  private webglFailed = false;
  private liveEngineReady = false;
  private cursorEnabled = true;
  private isCoarsePointer = window.matchMedia('(pointer: coarse)').matches;
  private reducedMotionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
  private reducedMotion = this.reducedMotionQuery.matches;
  private debugOverlayEnabled = new URLSearchParams(window.location.search).has('debug');

  /** Active beat index across all 17 unified sticky-stage beats (0..6 animals, 7..11 outfits, 12..16 actions). */
  private activeIndex = 0;
  private activeSection: StageSection = 'animals';
  private renderedPillsSection: StageSection | null = null;
  private lastScrollY = -1;
  private lastScrollChangeMs = 0;
  private stageWalking = false;
  private stillTracked = false;
  private stillAnimalId = STAGE_BEATS[0].characterId;
  private lastStillStyleKey = '';
  private lastUiStateKey = '';
  private lastWipeStateKey = '';
  private currentStage: StageLayout = {
    visible: true,
    cx: window.innerWidth * 0.5,
    feetY: window.innerHeight * 0.55,
    scale: 1.8,
    clipTop: 0,
    heroT: 0,
  };

  // Playground UI state
  private pgTab: 'animals' | 'wardrobe' | 'coat' = 'animals';
  private pgCategory = 'all';
  private pgSlot = 'head';
  private pgHeadGroup = 'all';
  private pgCoatSlotIdx = 0;
  private pgGarmentColorIdx = 0;
  private pgState: PlaygroundState = {
    character: 'marmalade',
    outfit: {},
    coat: {},
    ball: { present: false, x: 0, y: 0, spin: 0, grabbed: false },
    food: { present: false },
    pet: { x: 200, y: 200, act: 'Idle' },
  };
  private pgArenaRect: { visible: boolean; left: number; top: number; width: number; height: number } = {
    visible: false,
    left: 0,
    top: 0,
    width: 400,
    height: 360,
  };
  private pgDragging = false;
  private pgThumbActivated = false;
  private pgOwnsCursor = false;

  // Lazy WebRigRenderer thumbnail cache + sequential render queue
  private thumbCache = new Map<string, string>();
  private thumbQueue: Array<{ key: string; kind: 'character' | 'garment' | 'set'; id: string; slot: string }> = [];
  private thumbQueuedKeys = new Set<string>();
  private thumbRunning = false;
  private thumbCanvas: HTMLCanvasElement | null = null;
  private thumbCtx: CanvasRenderingContext2D | null = null;

  private rafId: number | null = null;
  private lastFrameMs = 0;
  private frameTimes: number[] = [];
  private backendInfo = '';
  private timings: StartupTimings = {
    textPaintMs: null,
    staticCatMs: null,
    wasmLoadMs: null,
    shaderCompileMs: null,
    liveCatMs: null,
  };
  private debugEl: HTMLDivElement | null = null;

  // Cached DOM references
  private readonly canvas = document.getElementById('pet-canvas') as HTMLCanvasElement;
  private readonly fxCanvas = document.getElementById('fx-canvas') as HTMLCanvasElement;
  private readonly backdropWipe = document.getElementById('color-backdrop-wipe') as HTMLDivElement;
  private readonly pointerDot = document.getElementById('pointer-dot') as HTMLDivElement;
  private readonly themeMeta = document.getElementById('theme-color-meta') as HTMLMetaElement;
  private readonly topBar = document.querySelector('.top-bar') as HTMLElement;
  private readonly heroAnchor = document.getElementById('hero-stage-anchor') as HTMLDivElement;
  private readonly showcaseSticky = document.querySelector('.showcase-sticky') as HTMLDivElement;
  private readonly showcaseAnchor = document.getElementById('showcase-stage-anchor') as HTMLDivElement;
  private readonly showcaseStageWrap = document.querySelector('.showcase-stage-wrap') as HTMLDivElement;
  private readonly showcaseTop = document.querySelector('.showcase-top') as HTMLDivElement;
  private readonly showcaseTrack = document.getElementById('animals') as HTMLElement;
  private readonly showcaseTitle = document.getElementById('showcase-title') as HTMLHeadingElement;
  private readonly showcaseTitleWipe = document.getElementById('showcase-title-wipe') as HTMLDivElement;
  private readonly stagePills = document.getElementById('animal-pills') as HTMLElement;
  private readonly trackSwitcher = document.getElementById('track-switcher') as HTMLDivElement;
  private readonly cursorToggle = document.getElementById('cursor-toggle') as HTMLButtonElement;
  private readonly langToggle = document.getElementById('lang-toggle') as HTMLButtonElement;
  private readonly hopBtn = document.getElementById('hop-btn') as HTMLButtonElement;
  private readonly modeNotice = document.getElementById('mode-notice') as HTMLParagraphElement;
  private readonly heroFallbackImg = document.getElementById('hero-fallback-img') as HTMLImageElement;
  private readonly showcaseFallbackImg = document.getElementById('showcase-fallback-img') as HTMLImageElement;

  // Playground DOM references
  private readonly pgSection = document.getElementById('playground') as HTMLElement;
  private readonly pgArena = document.getElementById('pg-arena') as HTMLDivElement;
  private readonly pgFallbackImg = document.getElementById('pg-fallback-img') as HTMLImageElement;
  private readonly pgActivePetName = document.getElementById('pg-active-pet-name') as HTMLSpanElement;
  private readonly pgFeedBtn = document.getElementById('pg-feed-btn') as HTMLButtonElement;
  private readonly pgBallBtn = document.getElementById('pg-ball-btn') as HTMLButtonElement;
  private readonly pgRandomBtn = document.getElementById('pg-random-btn') as HTMLButtonElement;
  private readonly pgClearBtn = document.getElementById('pg-clear-btn') as HTMLButtonElement;
  private readonly pgMovesList = document.getElementById('pg-moves-list') as HTMLDivElement;
  private readonly pgCategoryFilters = document.getElementById('pg-category-filters') as HTMLDivElement;
  private readonly pgAnimalGrid = document.getElementById('pg-animal-grid') as HTMLDivElement;
  private readonly pgSlotFilters = document.getElementById('pg-slot-filters') as HTMLDivElement;
  private readonly pgHeadGroupFilters = document.getElementById('pg-head-group-filters') as HTMLDivElement;
  private readonly pgGarmentGrid = document.getElementById('pg-garment-grid') as HTMLDivElement;
  private readonly pgGarmentColorEditor = document.getElementById('pg-garment-color-editor') as HTMLDivElement;
  private readonly pgCoatEditor = document.getElementById('pg-coat-editor') as HTMLDivElement;

  constructor() {
    const savedLang = safeStorageGet('deskpaw-lang');
    if (savedLang === 'en' || savedLang === 'zh') {
      this.lang = savedLang;
    } else if (navigator.language && !navigator.language.toLowerCase().startsWith('zh')) {
      this.lang = 'en';
    }
    try {
      this.fx = new FxOverlay(this.fxCanvas);
    } catch {
      this.fx = null;
    }
    this.observeFirstPaint();
  }

  private observeFirstPaint(): void {
    const existing = performance.getEntriesByType('paint').find((e) => e.name === 'first-contentful-paint');
    if (existing) {
      this.timings.textPaintMs = Math.round(existing.startTime);
    }
    if (typeof PerformanceObserver !== 'undefined') {
      try {
        const obs = new PerformanceObserver((list) => {
          for (const entry of list.getEntries()) {
            if (entry.name === 'first-contentful-paint') {
              this.timings.textPaintMs = Math.round(entry.startTime);
              this.renderDebugPanel();
              obs.disconnect();
            }
          }
        });
        obs.observe({ type: 'paint', buffered: true });
      } catch {
        // Ignore unsupported buffered paint observer.
      }
    }
  }

  private trackStaticHeroCatPaint(): void {
    const markDecoded = () => {
      const done = () => {
        requestAnimationFrame(() => {
          if (this.timings.staticCatMs === null) {
            this.timings.staticCatMs = Math.round(performance.now());
            this.renderDebugPanel();
          }
        });
      };
      if (typeof this.heroFallbackImg.decode === 'function') {
        this.heroFallbackImg.decode().then(done, done);
      } else {
        done();
      }
    };

    if (window.__DESKPAW_FALLBACKS__?.marmalade && this.heroFallbackImg.src !== window.__DESKPAW_FALLBACKS__.marmalade) {
      this.heroFallbackImg.src = window.__DESKPAW_FALLBACKS__.marmalade;
    }
    if (this.heroFallbackImg.complete && this.heroFallbackImg.naturalWidth > 0) {
      markDecoded();
    } else {
      this.heroFallbackImg.addEventListener('load', markDecoded, { once: true });
    }
  }

  async start(): Promise<void> {
    this.buildSectionPills('animals');
    this.applyLanguage();
    this.applyCursorClass();
    this.applyReducedMotionState();
    this.bindEvents();
    this.exposeDebug();
    this.trackStaticHeroCatPaint();
    this.lastScrollY = window.scrollY;
    this.updateShowcaseFromScroll();
    if (this.debugOverlayEnabled) {
      this.createDebugPanel();
    }

    await waitForFirstPaint();

    try {
      const wasmStart = performance.now();
      const inlineWasm =
        window.__DESKPAW_INLINE_WASM_B64__ ??
        document.getElementById('deskpaw-wasm-b64')?.textContent?.trim();
      if (inlineWasm) {
        const bytes = await decodeWasmBase64Async(inlineWasm);
        await nextTask();
        await initWasm({ module_or_path: bytes });
      } else {
        const resp = await fetch('./pkg/deskpaw_web_bg.wasm');
        if (!resp.ok) {
          throw new Error(`WASM HTTP ${resp.status}`);
        }
        await initWasm({ module_or_path: resp });
      }
      this.timings.wasmLoadMs = Math.round(performance.now() - wasmStart);
      this.renderDebugPanel();

      const rawCatalog = JSON.parse(catalog_json()) as FullCatalog;
      this.catalog = rawCatalog;
      const nextCounts: CatalogCounts = {
        characters: rawCatalog.character_count,
        outfits: rawCatalog.outfit_count,
        sets: rawCatalog.set_count,
        idleMoves: rawCatalog.idle_move_count,
        acts: rawCatalog.act_count,
      };
      const countsChanged =
        nextCounts.characters !== this.counts.characters ||
        nextCounts.outfits !== this.counts.outfits ||
        nextCounts.sets !== this.counts.sets ||
        nextCounts.idleMoves !== this.counts.idleMoves ||
        nextCounts.acts !== this.counts.acts;
      this.counts = nextCounts;
      if (countsChanged) {
        this.applyLanguage();
      }
      this.renderPlaygroundControls();

      await nextTask();

      this.resizeCanvas();
      this.engine = await DeskPawEngine.create(this.canvas);
      this.backendInfo = this.engine.backend_info();
      this.timings.shaderCompileMs = Math.round(this.engine.shader_compile_ms());
      this.renderDebugPanel();

      this.engine.resize(window.innerWidth, window.innerHeight, window.devicePixelRatio || 1);
      this.engine.set_reduced_motion(this.reducedMotion);
      this.engine.set_cursor_enabled(this.cursorEnabled);
      this.pgState = JSON.parse(this.engine.playground_state_json()) as PlaygroundState;
      this.syncPlaygroundUiState();
      this.updateShowcaseFromScroll();

      if (!this.isCoarsePointer) {
        const ix = Math.min(window.innerWidth - 96, window.innerWidth * 0.74);
        const iy = Math.max(110, window.innerHeight * 0.36);
        this.engine.pointer_move(ix, iy, false);
      }

      await nextTask();
      this.scheduleNextFrame();
    } catch (err) {
      console.warn('DeskPaw WebGL/WebGPU fallback activated:', err);
      this.activateFallback();
    }
  }

  private restoreStaticStillToHeroAnchor(): void {
    if (!this.stillTracked) return;
    this.stillTracked = false;
    this.lastStillStyleKey = '';
    this.heroFallbackImg.classList.remove('still-stage-tracked');
    this.heroFallbackImg.style.left = '';
    this.heroFallbackImg.style.top = '';
    this.heroFallbackImg.style.width = '';
    this.heroFallbackImg.style.height = '';
    this.heroFallbackImg.style.clipPath = '';
    this.heroFallbackImg.style.display = '';
    if (this.heroFallbackImg.parentElement !== this.heroAnchor) {
      this.heroAnchor.appendChild(this.heroFallbackImg);
    }
    this.stillAnimalId = STAGE_BEATS[0].characterId;
    this.heroFallbackImg.src = fallbackUrl(STAGE_BEATS[0].characterId);
  }

  private updateStaticStillPosition(stage: StageLayout, animalId: string, hop: number): void {
    if (this.liveEngineReady || this.webglFailed) return;
    if (this.reducedMotion) {
      this.restoreStaticStillToHeroAnchor();
      return;
    }
    if (!this.stillTracked && window.scrollY <= 0.5) {
      return;
    }

    if (!this.stillTracked) {
      this.stillTracked = true;
      this.heroFallbackImg.classList.add('still-stage-tracked');
      if (this.heroFallbackImg.parentElement !== document.body) {
        document.body.insertBefore(this.heroFallbackImg, this.canvas);
      }
    }

    const width = 240 * stage.scale;
    const height = 220 * stage.scale;
    const hopLiftPx = hop * 38 * stage.scale;
    const left = stage.cx - 120 * stage.scale;
    const top = stage.feetY - hopLiftPx - 162 * stage.scale;
    const clipInset = stage.clipTop > top ? Math.max(0, stage.clipTop - top) : 0;
    const clipPath = clipInset > 0.5 ? `inset(${clipInset.toFixed(1)}px 0 0 0)` : 'none';
    const display = stage.visible ? 'block' : 'none';
    const styleKey = `${display}|${left.toFixed(1)}|${top.toFixed(1)}|${width.toFixed(1)}|${height.toFixed(1)}|${clipPath}`;

    if (styleKey !== this.lastStillStyleKey) {
      this.lastStillStyleKey = styleKey;
      this.heroFallbackImg.style.display = display;
      this.heroFallbackImg.style.left = `${left.toFixed(2)}px`;
      this.heroFallbackImg.style.top = `${top.toFixed(2)}px`;
      this.heroFallbackImg.style.width = `${width.toFixed(2)}px`;
      this.heroFallbackImg.style.height = `${height.toFixed(2)}px`;
      this.heroFallbackImg.style.clipPath = clipPath;
    }

    if (animalId !== this.stillAnimalId) {
      this.stillAnimalId = animalId;
      this.heroFallbackImg.src = fallbackUrl(animalId);
      const found = STAGE_BEATS.find((b) => b.characterId === animalId);
      if (found) {
        this.heroFallbackImg.alt = found[this.lang].name;
      }
    }
  }

  private activateFallback(): void {
    this.webglFailed = true;
    this.cursorEnabled = false;
    this.restoreStaticStillToHeroAnchor();
    this.heroFallbackImg.src = fallbackUrl(STAGE_BEATS[0].characterId);
    this.showcaseFallbackImg.src = fallbackUrl(STAGE_BEATS[this.activeIndex]?.characterId ?? 'marmalade');
    this.pgFallbackImg.src = fallbackUrl(this.pgState.character);
    document.body.classList.add('webgl-fallback');
    this.applyCursorClass();
    this.cursorToggle.disabled = true;
    this.cursorToggle.setAttribute('aria-checked', 'false');
    this.hopBtn.disabled = true;
    const syncBadge = document.getElementById('pg-sync-badge');
    if (syncBadge) syncBadge.hidden = true;
    this.pgFeedBtn.disabled = true;
    this.pgBallBtn.disabled = true;
    this.pgRandomBtn.disabled = true;
    this.pgClearBtn.disabled = true;
    this.applyLanguage();
    this.renderPlaygroundControls();
    this.syncFallbackPlaygroundControls();
    this.updateShowcaseFromScroll();
    this.renderDebugPanel();
  }

  private syncFallbackPlaygroundControls(): void {
    if (!this.webglFailed) return;
    const deckFallback = document.getElementById('pg-deck-fallback');
    if (deckFallback) {
      deckFallback.textContent = COPY[this.lang].playground.deckFallbackHint;
      deckFallback.hidden = false;
    }
    this.pgSection
      .querySelectorAll<HTMLButtonElement | HTMLInputElement>(
        '.pg-btn, .move-chip, .deck-tab, .filter-chip, .sub-chip, .thumb-card, .part-pill, .swatch-btn, .coat-reset-btn, input',
      )
      .forEach((el) => {
        el.disabled = true;
      });
  }

  private buildSectionPills(section: StageSection): boolean {
    if (this.renderedPillsSection === section && this.stagePills.children.length > 0) {
      return false;
    }
    this.renderedPillsSection = section;
    const { start, end } = SECTION_RANGES[section];
    this.stagePills.innerHTML = '';
    for (let idx = start; idx <= end; idx++) {
      const beat = STAGE_BEATS[idx];
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'animal-pill';
      btn.dataset.index = String(idx);
      btn.dataset.beat = beat.id;
      const isCurrent = idx === this.activeIndex;
      btn.setAttribute('aria-current', isCurrent ? 'true' : 'false');
      btn.classList.toggle('is-active', isCurrent);
      btn.innerHTML = `<span class="pill-num">${beat.indexLabel}</span><span class="pill-name">${beat[this.lang].name}</span>`;
      btn.addEventListener('click', () => this.selectBeat(idx));
      this.stagePills.appendChild(btn);
    }
    return true;
  }

  private selectBeat(index: number): void {
    const clamped = Math.max(0, Math.min(STAGE_BEATS.length - 1, index));
    if (this.reducedMotion) {
      this.activeIndex = clamped;
      this.applyWipeState(clamped, clamped, 0, clamped);
      this.pushShowcaseToEngine(STAGE_BEATS[clamped], 0, 0, STAGE_BEATS[clamped].coat);
      return;
    }
    const trackTop = this.showcaseTrack.offsetTop;
    const scrollable = Math.max(1, this.showcaseTrack.offsetHeight - window.innerHeight);
    const targetY = trackTop + (clamped / (STAGE_BEATS.length - 1)) * scrollable;
    window.scrollTo({ top: targetY, behavior: 'smooth' });
  }

  private bindEvents(): void {
    this.cursorToggle.addEventListener('click', () => {
      if (this.webglFailed) return;
      this.cursorEnabled = !this.cursorEnabled;
      this.engine?.set_cursor_enabled(this.cursorEnabled);
      this.applyCursorClass();
      this.applyLanguage();
    });

    this.langToggle.addEventListener('click', () => {
      this.lang = this.lang === 'zh' ? 'en' : 'zh';
      safeStorageSet('deskpaw-lang', this.lang);
      this.applyLanguage();
      this.renderPlaygroundControls();
      this.updateShowcaseFromScroll();
      this.renderDebugPanel();
    });

    this.hopBtn.addEventListener('click', () => {
      this.engine?.trigger_stage_hop();
    });

    // Top-bar chapter jump buttons
    document.querySelectorAll<HTMLButtonElement>('#chapter-nav button[data-jump]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const sec = btn.dataset.jump as StageSection;
        if (sec && SECTION_RANGES[sec]) {
          this.selectBeat(SECTION_RANGES[sec].start);
        }
      });
    });

    // Footprint style switcher in Actions chapter
    this.trackSwitcher.querySelectorAll<HTMLButtonElement>('.track-chip').forEach((btn) => {
      btn.addEventListener('click', () => {
        const style = btn.dataset.track as TrackStyle;
        if (!style || !this.fx) return;
        this.fx.setTrackStyle(style);
        this.trackSwitcher.querySelectorAll<HTMLButtonElement>('.track-chip').forEach((b) => {
          b.classList.toggle('is-active', b.dataset.track === style);
        });
      });
    });

    // Playground deck tabs
    document.querySelectorAll<HTMLButtonElement>('.deck-tab').forEach((tabBtn) => {
      tabBtn.addEventListener('click', () => {
        const next = tabBtn.dataset.tab as 'animals' | 'wardrobe' | 'coat';
        if (!next || next === this.pgTab) return;
        this.pgTab = next;
        document.querySelectorAll<HTMLButtonElement>('.deck-tab').forEach((b) => {
          const on = b.dataset.tab === next;
          b.classList.toggle('is-active', on);
          b.setAttribute('aria-selected', on ? 'true' : 'false');
        });
        document.getElementById('panel-animals')!.hidden = next !== 'animals';
        document.getElementById('panel-wardrobe')!.hidden = next !== 'wardrobe';
        document.getElementById('panel-coat')!.hidden = next !== 'coat';
        this.pgThumbActivated = true;
        this.queueVisibleThumbnails();
      });
    });

    // Playground action buttons
    this.pgFeedBtn.addEventListener('click', () => {
      if (!this.engine) return;
      this.engine.set_playground_owns_cursor(true);
      const x = this.pgArenaRect.width * (0.28 + Math.random() * 0.44);
      const y = this.pgArenaRect.height * (0.62 + Math.random() * 0.18);
      this.engine.playground_feed(x, y);
      this.pgState = JSON.parse(this.engine.playground_state_json()) as PlaygroundState;
      this.syncPlaygroundUiState();
    });

    this.pgBallBtn.addEventListener('click', () => {
      if (!this.engine) return;
      this.engine.set_playground_owns_cursor(true);
      const active = this.engine.playground_toggle_ball(performance.now() + Math.random() * 9999);
      this.pgBallBtn.setAttribute('aria-pressed', active ? 'true' : 'false');
      this.pgState = JSON.parse(this.engine.playground_state_json()) as PlaygroundState;
      this.syncPlaygroundUiState();
    });

    this.pgRandomBtn.addEventListener('click', () => {
      if (!this.engine) return;
      this.engine.set_playground_owns_cursor(true);
      const seed = Date.now() + Math.random() * 1_000_000;
      this.pgState = JSON.parse(this.engine.playground_random_outfit(seed)) as PlaygroundState;
      this.syncPlaygroundUiState();
    });

    this.pgClearBtn.addEventListener('click', () => {
      if (!this.engine) return;
      this.engine.set_playground_owns_cursor(true);
      this.pgState = JSON.parse(this.engine.playground_clear_outfit()) as PlaygroundState;
      this.syncPlaygroundUiState();
    });

    // Playground arena pointer events (grab/pet/drag pet or grab/fling yarn ball)
    const forwardArenaPointer = (e: PointerEvent, leftDown: boolean, justPressed: boolean) => {
      if (!this.engine) return;
      const rect = this.pgArena.getBoundingClientRect();
      const ax = e.clientX - rect.left;
      const ay = e.clientY - rect.top;
      this.engine.playground_pointer(ax, ay, leftDown, justPressed);
    };

    this.pgArena.addEventListener('pointerdown', (e: PointerEvent) => {
      if (e.button !== 0 && e.pointerType !== 'touch') return;
      this.pgDragging = true;
      this.engine?.set_playground_owns_cursor(true);
      forwardArenaPointer(e, true, true);
    });

    window.addEventListener(
      'pointermove',
      (e: PointerEvent) => {
        if (this.pgDragging) {
          forwardArenaPointer(e, true, false);
        } else if (this.pgArenaRect.visible) {
          const r = this.pgArenaRect;
          if (e.clientX >= r.left && e.clientX <= r.left + r.width && e.clientY >= r.top && e.clientY <= r.top + r.height) {
            forwardArenaPointer(e, false, false);
          }
        }
        if (e.pointerType === 'touch') return;
        this.isCoarsePointer = false;
        this.applyCursorClass();
        const overText = this.isOverSelectableText(e.target);
        const overInteractive = this.isOverInteractive(e.target);
        this.pointerDot.style.transform = `translate3d(${e.clientX}px, ${e.clientY}px, 0)`;
        this.pointerDot.classList.toggle('is-hovering', overInteractive);
        document.body.classList.add('pointer-visible');
        this.engine?.pointer_move(e.clientX, e.clientY, overText || overInteractive);
      },
      { passive: true },
    );

    window.addEventListener('pointerdown', (e: PointerEvent) => {
      if (e.pointerType === 'touch') {
        this.isCoarsePointer = true;
        this.applyCursorClass();
        this.engine?.touch_tap(e.clientX, e.clientY);
        return;
      }
      this.pointerDot.classList.add('is-pressing');
      const small = this.isOverSelectableText(e.target) || this.isOverInteractive(e.target);
      this.engine?.pointer_move(e.clientX, e.clientY, small);
      this.engine?.pointer_button(e.button, true);
    });

    window.addEventListener('pointerup', (e: PointerEvent) => {
      if (this.pgDragging) {
        this.pgDragging = false;
        forwardArenaPointer(e, false, false);
      }
      if (e.pointerType === 'touch') return;
      this.pointerDot.classList.remove('is-pressing');
      this.engine?.pointer_button(e.button, false);
    });

    document.addEventListener('pointerleave', () => {
      document.body.classList.remove('pointer-visible');
    });

    window.addEventListener('resize', () => {
      this.resizeCanvas();
      this.engine?.resize(window.innerWidth, window.innerHeight, window.devicePixelRatio || 1);
      this.updateShowcaseFromScroll();
    });

    window.addEventListener(
      'scroll',
      () => {
        if (window.scrollY !== this.lastScrollY) {
          this.lastScrollY = window.scrollY;
          this.lastScrollChangeMs = performance.now();
        }
        this.updateShowcaseFromScroll();
      },
      { passive: true },
    );

    document.addEventListener('visibilitychange', () => {
      if (document.hidden) {
        if (this.rafId !== null) {
          cancelAnimationFrame(this.rafId);
          this.rafId = null;
        }
      } else if (this.engine && this.rafId === null) {
        this.lastFrameMs = performance.now();
        this.scheduleNextFrame();
      }
    });

    const onReducedChange = (e: MediaQueryListEvent) => {
      this.reducedMotion = e.matches;
      this.engine?.set_reduced_motion(this.reducedMotion);
      this.applyReducedMotionState();
      this.updateShowcaseFromScroll();
    };
    this.reducedMotionQuery.addEventListener('change', onReducedChange);

    window.addEventListener(
      'wheel',
      (e: WheelEvent) => {
        this.engine?.wheel(e.deltaY);
      },
      { passive: true },
    );
  }

  private isOverSelectableText(target: EventTarget | null): boolean {
    if (!(target instanceof Element)) return false;
    return Boolean(target.closest('p, h1, h2, h3, li, input, textarea'));
  }

  private isOverInteractive(target: EventTarget | null): boolean {
    if (!(target instanceof Element)) return false;
    return Boolean(target.closest('a, button, summary, input, [role="switch"], [role="tab"]'));
  }

  private applyCursorClass(): void {
    const active = this.cursorEnabled && !this.webglFailed && !this.isCoarsePointer;
    document.body.classList.toggle('pet-cursor-active', active);
    this.cursorToggle.setAttribute('aria-checked', String(this.cursorEnabled && !this.webglFailed));
  }

  private applyReducedMotionState(): void {
    document.body.classList.toggle('reduced-motion', this.reducedMotion);
    this.updateNotices();
  }

  private updateNotices(): void {
    const t = COPY[this.lang];
    if (this.webglFailed) {
      this.modeNotice.textContent = t.fallbackNotice;
      this.modeNotice.hidden = false;
    } else if (this.reducedMotion) {
      this.modeNotice.textContent = t.reducedNotice;
      this.modeNotice.hidden = false;
    } else if (this.isCoarsePointer && this.cursorEnabled) {
      this.modeNotice.textContent = t.touchHint;
      this.modeNotice.hidden = false;
    } else {
      this.modeNotice.hidden = true;
    }
  }

  private applyLanguage(): void {
    const t = COPY[this.lang];
    document.documentElement.lang = this.lang === 'zh' ? 'zh-CN' : 'en';
    document.documentElement.dataset.lang = this.lang;
    document.title = t.pageTitle;

    const setText = (id: string, text: string) => setTextIfChanged(document.getElementById(id), text);

    setText('skip-link', this.lang === 'zh' ? '跳到主要内容' : 'Skip to main content');
    setText('brand-text', t.brand);
    setText('nav-animals', t.navAnimals);
    setText('nav-outfits', t.navOutfits);
    setText('nav-actions', t.navActions);
    setText('nav-playground', t.navPlayground);
    setText('nav-details', t.navDetails);

    setText('cursor-toggle-text', this.cursorEnabled && !this.webglFailed ? t.cursorOn : t.cursorOff);
    this.cursorToggle.setAttribute('aria-label', t.cursorLabel);
    setText('lang-toggle', t.langSwitch);

    setText('hero-eyebrow', t.heroEyebrow);
    setText('hero-line-1', t.heroLines[0]);
    setText('hero-line-2', t.heroLines[1]);
    setText('hero-line-3', t.heroLines[2]);
    setText('hero-lead', t.heroLead(this.counts));
    setText('download-btn-text', t.downloadSoon);
    setText('download-note', t.downloadNote);
    setText('explore-btn-text', t.exploreBtn);
    setText('playground-jump-text', t.playgroundJumpBtn);

    setText('hop-btn-text', t.hopBtn);
    setText('track-snow', t.trackLabels.snow);
    setText('track-wet', t.trackLabels.wet);
    setText('track-mud', t.trackLabels.mud);

    // Playground static copy
    setText('pg-eyebrow', t.playground.eyebrow);
    setText('pg-title', t.playground.title);
    setText('pg-lead', t.playground.lead(this.counts));
    setText('pg-sync-text', t.playground.syncBadge);
    setText('pg-arena-hint', this.webglFailed ? t.playground.arenaFallbackHint : t.playground.arenaHint);
    const deckFallback = document.getElementById('pg-deck-fallback');
    if (deckFallback) {
      deckFallback.textContent = t.playground.deckFallbackHint;
      deckFallback.hidden = !this.webglFailed;
    }
    setText('pg-feed-btn', t.playground.feedBtn);
    setText('pg-ball-btn', this.pgState.ball.present ? t.playground.stowBallBtn : t.playground.tossBallBtn);
    setText('pg-random-btn', t.playground.randomBtn);
    setText('pg-clear-btn', t.playground.clearOutfitBtn);
    setText('pg-moves-label', t.playground.quickMovesLabel);
    setText('tab-animals', t.playground.tabAnimals);
    setText('tab-wardrobe', t.playground.tabWardrobe);
    setText('tab-coat', t.playground.tabCoat);
    setText('pg-wardrobe-hint', t.playground.emptySlotHint);

    // Ending sections (Features, Privacy, System Requirements, Download, FAQ)
    setText('features-eyebrow', t.ending.featuresEyebrow);
    setText('features-title', t.ending.featuresTitle);
    const featureGrid = document.getElementById('feature-grid');
    if (featureGrid) {
      featureGrid.innerHTML = t.ending
        .features(this.counts)
        .map(
          (f) => `
          <article class="info-card">
            <span class="card-tag">${f.tag}</span>
            <h3 class="card-title">${f.title}</h3>
            <p class="card-body">${f.body}</p>
          </article>`,
        )
        .join('');
    }

    setText('privacy-eyebrow', t.ending.privacyEyebrow);
    setText('privacy-title', t.ending.privacyTitle);
    const privacyGrid = document.getElementById('privacy-grid');
    if (privacyGrid) {
      privacyGrid.innerHTML = t.ending.privacyCards
        .map(
          (p, i) => `
          <article class="privacy-card">
            <span class="card-num">0${i + 1}</span>
            <h3 class="card-title">${p.title}</h3>
            <p class="card-body">${p.body}</p>
          </article>`,
        )
        .join('');
    }

    setText('sys-eyebrow', t.ending.sysEyebrow);
    setText('sys-title', t.ending.sysTitle);
    const sysList = document.getElementById('sys-list');
    if (sysList) {
      sysList.innerHTML = t.ending.sysList.map((item) => `<li>${item}</li>`).join('');
    }
    setText('download-card-title', t.ending.downloadCardTitle);
    setText('download-card-body', t.ending.downloadCardBody);
    setText('ending-download-btn-text', t.downloadSoon);
    setText('ending-repo-link', t.footerRepoLink);

    setText('faq-eyebrow', t.ending.faqEyebrow);
    setText('faq-title', t.ending.faqTitle);
    const faqList = document.getElementById('faq-list');
    if (faqList) {
      faqList.innerHTML = t.ending
        .faq(this.counts)
        .map(
          (item, i) => `
          <details class="faq-item"${i === 0 ? ' open' : ''}>
            <summary class="faq-q">${item.q}</summary>
            <p class="faq-a">${item.a}</p>
          </details>`,
        )
        .join('');
    }

    // Footer
    setText('footer-title', t.footerTitle);
    setText('footer-stats', t.footerStats(this.counts));
    setText('footer-privacy', t.footerPrivacy);
    setText('footer-notice-heading', t.footerNoticeHeading);
    setText('footer-notice-body', t.footerNoticeBody);
    setText('footer-license-heading', t.footerLicenseHeading);
    setText('footer-license-body', t.footerLicenseBody);
    setText('footer-audio-heading', t.footerAudioHeading);
    setText('footer-audio-body', t.footerAudioBody);
    setText('footer-fonts-heading', t.footerFontsHeading);
    setText('footer-fonts-body', t.footerFontsBody);
    setText('footer-repo-link', t.footerRepoLink);

    // Update current section pill labels
    this.stagePills.querySelectorAll<HTMLButtonElement>('.animal-pill').forEach((btn) => {
      const idx = Number(btn.dataset.index);
      const nameSpan = btn.querySelector('.pill-name');
      if (nameSpan && STAGE_BEATS[idx]) {
        nameSpan.textContent = STAGE_BEATS[idx][this.lang].name;
      }
    });

    this.lastUiStateKey = '';
    this.syncActiveBeatUi(this.activeIndex);
    this.updateNotices();
  }

  /**
   * Updates all beat-dependent DOM elements (eyebrow, counter, chips, blurb, pills, track switcher).
   * Returns `true` if any layout-affecting DOM node changed so the caller can immediately
   * recompute `.showcase-anchor` geometry (fixing the RHEA-1056 instant-jump offset bug!).
   */
  private syncActiveBeatUi(index: number): boolean {
    this.activeIndex = index;
    const beat = STAGE_BEATS[index] ?? STAGE_BEATS[0];
    this.activeSection = beat.section;
    const uiKey = `${this.lang}|${index}|${this.counts.characters}|${this.counts.outfits}|${this.counts.idleMoves}|${this.webglFailed ? 1 : 0}|${this.reducedMotion ? 1 : 0}`;
    if (uiKey === this.lastUiStateKey) {
      return false;
    }
    this.lastUiStateKey = uiKey;

    let layoutChanged = false;
    const loc = beat[this.lang];
    const t = COPY[this.lang];
    const range = SECTION_RANGES[beat.section];
    const posInSec = index - range.start + 1;
    const totalInSec = range.end - range.start + 1;

    if (setTextIfChanged(document.getElementById('showcase-eyebrow'), t.sectionEyebrows[beat.section])) {
      layoutChanged = true;
    }
    const counterText =
      beat.section === 'animals'
        ? t.sectionCounters.animals(posInSec, totalInSec, this.counts.characters)
        : beat.section === 'outfits'
          ? t.sectionCounters.outfits(posInSec, totalInSec, this.counts.outfits)
          : t.sectionCounters.actions(posInSec, totalInSec, this.counts.idleMoves);
    if (setTextIfChanged(document.getElementById('showcase-counter'), counterText)) {
      layoutChanged = true;
    }
    if (setTextIfChanged(document.getElementById('animal-species'), loc.chip1)) {
      layoutChanged = true;
    }
    if (setTextIfChanged(document.getElementById('animal-move'), loc.chip2)) {
      layoutChanged = true;
    }
    if (setTextIfChanged(document.getElementById('animal-blurb'), loc.blurb)) {
      layoutChanged = true;
    }
    const hintText = this.reducedMotion ? t.sectionHintReduced : t.sectionHints[beat.section];
    if (setTextIfChanged(document.getElementById('showcase-hint'), hintText)) {
      layoutChanged = true;
    }

    const showTracks = beat.section === 'actions';
    if (this.trackSwitcher.hidden !== !showTracks) {
      this.trackSwitcher.hidden = !showTracks;
      layoutChanged = true;
    }

    if (this.buildSectionPills(beat.section)) {
      layoutChanged = true;
    }

    this.stagePills.querySelectorAll<HTMLButtonElement>('.animal-pill').forEach((btn) => {
      const isCurrent = Number(btn.dataset.index) === index;
      const ariaVal = isCurrent ? 'true' : 'false';
      if (btn.getAttribute('aria-current') !== ariaVal) {
        btn.setAttribute('aria-current', ariaVal);
      }
      btn.classList.toggle('is-active', isCurrent);
    });

    if (this.webglFailed) {
      const nextSrc = fallbackUrl(beat.characterId);
      if (this.showcaseFallbackImg.src !== nextSrc) {
        this.showcaseFallbackImg.src = nextSrc;
      }
    }
    if (this.showcaseFallbackImg.alt !== loc.name) {
      this.showcaseFallbackImg.alt = loc.name;
    }

    return layoutChanged;
  }

  private computeStageLayout(): StageLayout {
    const vw = window.innerWidth || 1;
    const vh = window.innerHeight || 1;
    const scrollY = window.scrollY;
    const heroRect = this.heroAnchor.getBoundingClientRect();
    const showRect = this.showcaseAnchor.getBoundingClientRect();
    const stickyRect = this.showcaseSticky.getBoundingClientRect();
    const topBarBottom = this.topBar ? this.topBar.getBoundingClientRect().bottom + 4 : 0;

    const FEET_RATIO = 162 / 220;

    if (this.reducedMotion) {
      const trackRect = this.showcaseTrack.getBoundingClientRect();
      const inShowcase = trackRect.top <= vh * 0.45 && trackRect.bottom > vh * 0.12;
      const rect = inShowcase ? showRect : heroRect;
      return {
        visible: rect.bottom > -40 && rect.top < vh + 40,
        cx: rect.left + rect.width * 0.5,
        feetY: rect.top + rect.height * FEET_RATIO,
        scale: rect.width / 240,
        clipTop: rect.top < topBarBottom ? topBarBottom : 0,
        heroT: inShowcase ? 1 : 0,
      };
    }

    const heroHomeCx = heroRect.left + heroRect.width * 0.5;
    const heroHomeFeetY = heroRect.top + scrollY + heroRect.height * FEET_RATIO;
    const heroHomeScale = heroRect.width / 240;

    const showHomeCx = showRect.left + showRect.width * 0.5;
    const showHomeFeetY = showRect.top - stickyRect.top + showRect.height * FEET_RATIO;
    const showHomeScale = showRect.width / 240;

    const trackTop = Math.max(1, this.showcaseTrack.offsetTop);
    const scrollable = Math.max(1, this.showcaseTrack.offsetHeight - vh);
    const trackBottom = trackTop + scrollable;

    if (scrollY < trackTop) {
      const heroT = Math.max(0, Math.min(1, scrollY / trackTop));
      const s = smoothstep(heroT);
      const arc = Math.sin(heroT * Math.PI);
      const cx = lerp(heroHomeCx, showHomeCx, s) + arc * Math.min(68, vw * 0.048);
      const feetY = lerp(heroHomeFeetY, showHomeFeetY, s) - arc * Math.min(22, vh * 0.028);
      const scale = lerp(heroHomeScale, showHomeScale, s);
      return { visible: true, cx, feetY, scale, clipTop: 0, heroT };
    }

    if (scrollY <= trackBottom) {
      return {
        visible: true,
        cx: showHomeCx,
        feetY: showHomeFeetY,
        scale: showHomeScale,
        clipTop: 0,
        heroT: 1,
      };
    }

    const over = scrollY - trackBottom;
    const feetY = showHomeFeetY - over;
    const topEdge = feetY - showHomeScale * 162;
    const visible = feetY + showHomeScale * 65 > 0;
    const clipTop = topEdge < topBarBottom ? topBarBottom : 0;
    return {
      visible,
      cx: showHomeCx,
      feetY,
      scale: showHomeScale,
      clipTop,
      heroT: 1,
    };
  }

  private applyWipeGeometry(loIdx: number, hiIdx: number, r: number): void {
    const cx = this.currentStage.cx;
    const cy = this.currentStage.feetY;
    if (r <= 0.5 || loIdx === hiIdx) {
      this.backdropWipe.style.clipPath = `circle(0px at ${cx.toFixed(1)}px ${cy.toFixed(1)}px)`;
      this.showcaseTitleWipe.style.clipPath = 'circle(0px at 50% 50%)';
      this.showcaseTitle.style.maskImage = 'none';
      this.showcaseTitle.style.webkitMaskImage = 'none';
    } else {
      const wrapRect = this.showcaseStageWrap.getBoundingClientRect();
      const localX = cx - wrapRect.left;
      const localY = cy - wrapRect.top;
      this.backdropWipe.style.clipPath = `circle(${r.toFixed(1)}px at ${cx.toFixed(1)}px ${cy.toFixed(1)}px)`;
      this.showcaseTitleWipe.style.clipPath = `circle(${r.toFixed(1)}px at ${localX.toFixed(1)}px ${localY.toFixed(1)}px)`;
      const cutout = `radial-gradient(circle at ${localX.toFixed(1)}px ${localY.toFixed(1)}px, transparent ${r.toFixed(1)}px, #000 ${(r + 0.5).toFixed(1)}px)`;
      this.showcaseTitle.style.maskImage = cutout;
      this.showcaseTitle.style.webkitMaskImage = cutout;
    }
  }

  private applyWipeState(
    loIdx: number,
    hiIdx: number,
    wipeT: number,
    activeIdxOverride?: number,
  ): { r: number; swapReached: boolean; uiChanged: boolean } {
    const lo: StageBeat = STAGE_BEATS[loIdx] ?? STAGE_BEATS[0];
    const hi: StageBeat = STAGE_BEATS[hiIdx] ?? lo;

    const vw = window.innerWidth || 1;
    const vh = window.innerHeight || 1;
    const stage = this.currentStage;
    const cx = stage.cx;
    const cy = stage.feetY;
    const maxR = Math.hypot(Math.max(cx, vw - cx), Math.max(cy, vh - cy)) + 16;
    const radiusFrac = wipeT <= 0.001 ? 0 : wipeT >= 0.999 ? 1 : Math.pow(wipeT, 1.48);
    const r = radiusFrac * maxR;
    const titleCoverRadius = Math.min(vw, vh) * 0.28;
    const swapReached = loIdx !== hiIdx && r >= titleCoverRadius;
    const activeIdx = activeIdxOverride ?? (swapReached ? hiIdx : loIdx);
    const active: StageBeat = STAGE_BEATS[activeIdx] ?? lo;

    const topRect = this.showcaseTop.getBoundingClientRect();
    const distToTopEdge = Math.hypot(
      Math.max(cx - topRect.left, topRect.right - cx) * 0.72,
      Math.max(0, cy - (topRect.top + topRect.height * 0.5)),
    );
    const topTheme = r >= distToTopEdge && loIdx !== hiIdx ? hi : lo;
    const bottomTheme = swapReached ? hi : lo;

    const wipeKey = `${this.lang}|${loIdx}|${hiIdx}|${activeIdx}|${r.toFixed(1)}|${cx.toFixed(1)}|${cy.toFixed(1)}|${topTheme.bg}|${bottomTheme.ink}|${this.counts.characters}`;
    if (wipeKey === this.lastWipeStateKey) {
      return { r, swapReached, uiChanged: false };
    }
    this.lastWipeStateKey = wipeKey;

    const root = document.documentElement.style;
    root.setProperty('--stage-bg', lo.bg);
    root.setProperty('--stage-wipe-bg', hi.bg);
    root.setProperty('--stage-display', lo.display);
    root.setProperty('--stage-wipe-display', hi.display);

    setTextIfChanged(this.showcaseTitle, lo[this.lang].poster);
    setTextIfChanged(this.showcaseTitleWipe, hi[this.lang].poster);

    this.applyWipeGeometry(loIdx, hiIdx, r);

    this.showcaseTop.style.setProperty('--stage-ink', topTheme.ink);

    root.setProperty('--stage-ink', bottomTheme.ink);
    root.setProperty('--stage-ink-soft', bottomTheme.inkSoft);
    root.setProperty('--stage-pill-bg', active.pillBg);
    root.setProperty('--stage-pill-fg', active.pillFg);
    root.setProperty('--stage-shadow', active.shadow);
    root.setProperty('--stage-chip-bg', bottomTheme.darkBg ? 'rgba(255, 255, 255, 0.16)' : 'rgba(255, 255, 255, 0.34)');
    root.setProperty('--stage-chip-border', bottomTheme.darkBg ? 'rgba(255, 255, 255, 0.42)' : 'rgba(7, 32, 61, 0.28)');

    if (this.themeMeta.content !== topTheme.bg) {
      this.themeMeta.content = topTheme.bg;
    }
    const uiChanged = this.syncActiveBeatUi(activeIdx);
    return { r, swapReached, uiChanged };
  }

  private pushShowcaseToEngine(beat: StageBeat, yaw: number, hop: number, coatOverride?: CoatMap): void {
    if (!this.engine) return;
    const outfitJson = beat.outfit ? JSON.stringify(beat.outfit) : '';
    const coat = coatOverride ?? beat.coat;
    const coatJson = coat ? JSON.stringify(coat) : '';
    this.engine.set_showcase_state(
      beat.characterId,
      this.reducedMotion ? '' : beat.idleMove,
      yaw,
      hop,
      beat.heading,
      outfitJson,
      coatJson,
    );
  }

  private updatePlaygroundLayout(): void {
    const vh = window.innerHeight || 1;
    const rect = this.pgArena.getBoundingClientRect();
    const visible = rect.bottom > 10 && rect.top < vh - 10 && rect.width > 40 && rect.height > 40;
    this.pgArenaRect = {
      visible,
      left: rect.left,
      top: rect.top,
      width: rect.width,
      height: rect.height,
    };
    const scale = Math.max(0.82, Math.min(1.55, Math.min(rect.width / 340, rect.height / 270)));
    this.engine?.set_playground_layout(visible, rect.left, rect.top, rect.width, rect.height, scale);

    // Lazily kick off visible playground thumbnail rendering ONLY once user approaches Playground
    if (!this.pgThumbActivated && rect.top < vh * 1.45 && this.engine) {
      this.pgThumbActivated = true;
      this.queueVisibleThumbnails();
    }

    // Hand cursor pet ownership smoothly to Playground once Playground enters center of screen
    const secRect = this.pgSection.getBoundingClientRect();
    const inPlaygroundOrBelow = secRect.top <= vh * 0.62;
    this.engine?.set_playground_owns_cursor(inPlaygroundOrBelow);
    if (inPlaygroundOrBelow !== this.pgOwnsCursor) {
      this.pgOwnsCursor = inPlaygroundOrBelow;
      if (inPlaygroundOrBelow && this.engine) {
        this.pgState = JSON.parse(this.engine.playground_state_json()) as PlaygroundState;
        this.syncPlaygroundUiState();
      }
    }
  }

  private syncTopNav(): void {
    const vh = window.innerHeight || 1;
    const detailsEl = document.getElementById('details');
    const inDetails = detailsEl ? detailsEl.getBoundingClientRect().top <= vh * 0.45 : false;
    const activeNavKey = inDetails ? 'details' : this.pgOwnsCursor ? 'playground' : this.activeSection;
    document.querySelectorAll<HTMLElement>('#chapter-nav .nav-chip').forEach((el) => {
      const key = el.dataset.jump ?? (el.getAttribute('href') || '').replace(/^#/, '');
      el.classList.toggle('is-active', key === activeNavKey);
    });
  }

  private updateShowcaseFromScroll(): void {
    this.updatePlaygroundLayout();

    this.currentStage = this.computeStageLayout();
    this.engine?.set_stage_layout(
      this.currentStage.visible,
      this.currentStage.cx,
      this.currentStage.feetY,
      this.currentStage.scale,
      this.currentStage.clipTop,
    );

    if (this.reducedMotion) {
      const beat = STAGE_BEATS[this.activeIndex];
      const { uiChanged } = this.applyWipeState(this.activeIndex, this.activeIndex, 0, this.activeIndex);
      if (uiChanged) {
        this.currentStage = this.computeStageLayout();
        this.engine?.set_stage_layout(
          this.currentStage.visible,
          this.currentStage.cx,
          this.currentStage.feetY,
          this.currentStage.scale,
          this.currentStage.clipTop,
        );
      }
      this.stageWalking = false;
      this.updateStaticStillPosition(this.currentStage, beat.characterId, 0);
      this.engine?.set_stage_walk(false, 0);
      this.engine?.set_stage_patrol(false);
      this.engine?.set_cursor_footprints(false);
      this.pushShowcaseToEngine(beat, 0, 0, beat.coat);
      this.syncTopNav();
      return;
    }

    // Region A: Hero -> "01 橘猫" continuous walk
    if (this.currentStage.heroT < 0.999) {
      const hT = this.currentStage.heroT;
      const { uiChanged } = this.applyWipeState(0, 0, 0, 0);
      if (uiChanged) {
        this.currentStage = this.computeStageLayout();
        this.engine?.set_stage_layout(
          this.currentStage.visible,
          this.currentStage.cx,
          this.currentStage.feetY,
          this.currentStage.scale,
          this.currentStage.clipTop,
        );
      }
      const recentlyScrolled = performance.now() - this.lastScrollChangeMs < 260;
      const midWalk = hT > 0.015 && hT < 0.985 && recentlyScrolled;
      this.stageWalking = midWalk;
      const walkYaw = Math.sin(hT * Math.PI) * 0.42;
      const walkHop = Math.sin(hT * Math.PI) * 0.06;
      this.updateStaticStillPosition(this.currentStage, STAGE_BEATS[0].characterId, walkHop);
      this.engine?.set_stage_walk(midWalk, hT * 2.8);
      this.engine?.set_stage_patrol(false);
      this.engine?.set_cursor_footprints(false);
      this.pushShowcaseToEngine(STAGE_BEATS[0], walkYaw, walkHop);
      this.syncTopNav();
      return;
    }

    this.stageWalking = false;
    this.engine?.set_stage_walk(false, 0);

    const vh = window.innerHeight || 1;
    const trackRect = this.showcaseTrack.getBoundingClientRect();
    const scrollable = Math.max(1, this.showcaseTrack.offsetHeight - vh);
    const scrolledInTrack = Math.max(0, Math.min(scrollable, -trackRect.top));
    const progress = (scrolledInTrack / scrollable) * (STAGE_BEATS.length - 1);

    const lo = Math.min(STAGE_BEATS.length - 2, Math.max(0, Math.floor(progress)));
    const hi = Math.min(STAGE_BEATS.length - 1, lo + 1);
    const frac = Math.max(0, Math.min(1, progress - lo));

    const wipeT = smoothstep((frac - 0.18) / 0.64);
    const { r, swapReached, uiChanged } = this.applyWipeState(lo, hi, wipeT);

    // FIX FOR RHEA-1056 INSTANT-JUMP OFFSET BUG:
    // If changing the beat's blurb/chips/pills altered `.showcase-bottom` line height,
    // immediately re-measure `.showcase-anchor` and push exact coordinates in this same pass!
    if (uiChanged) {
      this.currentStage = this.computeStageLayout();
      this.engine?.set_stage_layout(
        this.currentStage.visible,
        this.currentStage.cx,
        this.currentStage.feetY,
        this.currentStage.scale,
        this.currentStage.clipTop,
      );
      this.applyWipeGeometry(lo, hi, r);
    }

    const activeIdx = swapReached ? hi : lo;
    const active = STAGE_BEATS[activeIdx];
    const loBeat = STAGE_BEATS[lo];
    const hiBeat = STAGE_BEATS[hi];

    // Transition animation:
    // - Different character: side-profile leap handoff
    // - Same character (Dress-Up / Actions): lively celebratory mini-hop + subtle turn!
    const sameChar = loBeat.characterId === hiBeat.characterId;
    let transitionYaw = 0;
    let hop = 0;
    if (!sameChar) {
      if (frac > 0.20 && !swapReached) {
        const u = Math.min(1, (frac - 0.20) / 0.30);
        const side = sideProfileHeading(loBeat.heading);
        transitionYaw = (side - loBeat.heading) * smoothstep(u);
        hop = Math.sin(u * Math.PI * 0.5);
      } else if (swapReached && frac < 0.80) {
        const v = Math.max(0, Math.min(1, (frac - 0.48) / 0.32));
        const side = sideProfileHeading(hiBeat.heading);
        transitionYaw = (side - hiBeat.heading) * (1 - smoothstep(v));
        hop = Math.cos(v * Math.PI * 0.5);
      }
    } else if (frac > 0.20 && frac < 0.80) {
      const mid = (frac - 0.20) / 0.60;
      const bell = Math.sin(mid * Math.PI);
      hop = bell * 0.42;
      transitionYaw = lerp(loBeat.heading, hiBeat.heading, smoothstep(mid)) - active.heading;
    }

    // Smooth continuous coat-color interpolation when scrolling into/out of Beat 11 (`dress-coat`)
    let coatOverride: CoatMap | undefined = active.coat;
    if (hiBeat.coatLerpFrom && hiBeat.coat) {
      coatOverride = lerpCoatMap(hiBeat.coatLerpFrom, hiBeat.coat, wipeT);
    }

    // Enable stage patrol walk + footprints in Actions chapter
    const inActions = active.section === 'actions' && this.currentStage.visible;
    const patrol = Boolean(active.patrol && inActions && hop <= 0.08);
    this.engine?.set_stage_patrol(patrol);
    this.engine?.set_cursor_footprints(inActions);
    if (!inActions) {
      this.fx?.clearStagePrints();
    }

    this.updateStaticStillPosition(this.currentStage, active.characterId, hop);
    this.pushShowcaseToEngine(active, transitionYaw, hop, coatOverride);
    this.syncTopNav();
  }

  // ─── DATA-DRIVEN PLAYGROUND UI ────────────────────────────────────────────

  private characterLabel(c: CatalogCharacter): string {
    return this.lang === 'zh' ? c.zh_name : c.name;
  }

  private garmentLabel(g: CatalogGarment): string {
    if (this.lang === 'zh') return g.name;
    return GARMENT_NAME_EN[g.id] ?? g.name;
  }

  private setLabel(s: CatalogSet): string {
    if (this.lang === 'zh') return s.name;
    return SET_NAME_EN[s.id] ?? s.name;
  }

  private renderPlaygroundControls(): void {
    const cat = this.catalog;
    if (!cat) return;

    // 1. Quick idle moves bar (from cat-core IdleMove::SPECS)
    this.pgMovesList.innerHTML = '';
    for (const mv of cat.idle_moves) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'move-chip';
      btn.dataset.move = mv.id;
      btn.textContent = this.lang === 'zh' ? mv.name : (IDLE_MOVE_EN[mv.id] ?? mv.name);
      btn.addEventListener('click', () => {
        this.engine?.set_playground_owns_cursor(true);
        this.engine?.playground_try_idle_move(mv.id);
      });
      this.pgMovesList.appendChild(btn);
    }

    // 2. Category filter chips (only categories that have >= 1 character in catalog + "all")
    this.pgCategoryFilters.innerHTML = '';
    const activeCats = new Set(cat.characters.map((c) => c.category));
    const catList = [
      { key: 'all', name: CATEGORY_LABELS.all[this.lang] },
      ...cat.categories
        .filter((c) => activeCats.has(c.key))
        .map((c) => ({
          key: c.key,
          name: this.lang === 'zh' ? c.name : (CATEGORY_LABELS[c.key]?.en ?? c.name),
        })),
    ];
    if (!catList.some((c) => c.key === this.pgCategory)) {
      this.pgCategory = 'all';
    }
    for (const item of catList) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'filter-chip' + (item.key === this.pgCategory ? ' is-active' : '');
      btn.dataset.category = item.key;
      btn.textContent = item.name;
      btn.addEventListener('click', () => {
        this.pgCategory = item.key;
        this.renderAnimalGrid();
        this.pgCategoryFilters.querySelectorAll<HTMLButtonElement>('.filter-chip').forEach((b) => {
          b.classList.toggle('is-active', b.dataset.category === this.pgCategory);
        });
        this.queueVisibleThumbnails();
      });
      this.pgCategoryFilters.appendChild(btn);
    }
    this.renderAnimalGrid();

    // 3. Wardrobe slot filters (from cat.slots + "sets")
    this.pgSlotFilters.innerHTML = '';
    const slotKeys = [...cat.slots, 'sets'];
    for (const key of slotKeys) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'filter-chip' + (key === this.pgSlot ? ' is-active' : '');
      btn.dataset.slot = key;
      btn.textContent = SLOT_LABELS[key]?.[this.lang] ?? key;
      btn.addEventListener('click', () => {
        this.pgSlot = key;
        this.pgGarmentColorIdx = 0;
        this.pgSlotFilters.querySelectorAll<HTMLButtonElement>('.filter-chip').forEach((b) => {
          b.classList.toggle('is-active', b.dataset.slot === this.pgSlot);
        });
        this.renderWardrobeGrid();
        this.renderGarmentColorEditor();
        this.queueVisibleThumbnails();
      });
      this.pgSlotFilters.appendChild(btn);
    }

    // Head sub-group filter chips
    this.pgHeadGroupFilters.innerHTML = '';
    for (const gkey of ['all', 'hat', 'hood', 'theme']) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'sub-chip' + (gkey === this.pgHeadGroup ? ' is-active' : '');
      btn.dataset.group = gkey;
      btn.textContent = HEAD_GROUP_LABELS[gkey]?.[this.lang] ?? gkey;
      btn.addEventListener('click', () => {
        this.pgHeadGroup = gkey;
        this.pgHeadGroupFilters.querySelectorAll<HTMLButtonElement>('.sub-chip').forEach((b) => {
          b.classList.toggle('is-active', b.dataset.group === this.pgHeadGroup);
        });
        this.renderWardrobeGrid();
        this.queueVisibleThumbnails();
      });
      this.pgHeadGroupFilters.appendChild(btn);
    }

    this.renderWardrobeGrid();
    this.renderGarmentColorEditor();
    this.renderCoatEditor();
    this.syncPlaygroundUiState();
    this.syncFallbackPlaygroundControls();
    if (this.pgThumbActivated) {
      this.queueVisibleThumbnails();
    }
  }

  private renderAnimalGrid(): void {
    const cat = this.catalog;
    if (!cat) return;
    this.pgAnimalGrid.innerHTML = '';
    const chars =
      this.pgCategory === 'all' ? cat.characters : cat.characters.filter((c) => c.category === this.pgCategory);

    for (const c of chars) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'thumb-card' + (this.pgState.character === c.id ? ' is-selected' : '');
      btn.dataset.charId = c.id;
      btn.setAttribute('aria-pressed', this.pgState.character === c.id ? 'true' : 'false');

      const thumbKey = `character:${c.id}:`;
      const cached = this.thumbCache.get(thumbKey);
      const swatch = c.color_slots[0]?.default ?? '#E2E8F0';
      btn.innerHTML = `
        <span class="thumb-box${cached ? ' has-thumb' : ''}" style="--thumb-tint: ${swatch}">
          <img class="thumb-img${cached ? ' is-loaded' : ''}" data-thumb-key="${thumbKey}" data-kind="character" data-id="${c.id}" data-slot="" alt="" width="96" height="96"${cached ? ` src="${cached}"` : ''} />
        </span>
        <span class="thumb-name">${this.characterLabel(c)}</span>
      `;
      btn.addEventListener('click', () => {
        if (!this.engine) return;
        this.engine.set_playground_owns_cursor(true);
        this.pgCoatSlotIdx = 0;
        this.pgState = JSON.parse(this.engine.playground_set_character(c.id)) as PlaygroundState;
        this.syncPlaygroundUiState();
      });
      this.pgAnimalGrid.appendChild(btn);
    }
  }

  private renderWardrobeGrid(): void {
    const cat = this.catalog;
    if (!cat) return;
    this.pgHeadGroupFilters.hidden = this.pgSlot !== 'head';
    this.pgGarmentGrid.innerHTML = '';

    if (this.pgSlot === 'sets') {
      for (const s of cat.sets) {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'thumb-card';
        btn.dataset.setId = s.id;
        const thumbKey = `set:${s.id}:`;
        const cached = this.thumbCache.get(thumbKey);
        btn.innerHTML = `
          <span class="thumb-box${cached ? ' has-thumb' : ''}">
            <img class="thumb-img${cached ? ' is-loaded' : ''}" data-thumb-key="${thumbKey}" data-kind="set" data-id="${s.id}" data-slot="" alt="" width="96" height="96"${cached ? ` src="${cached}"` : ''} />
          </span>
          <span class="thumb-name">${this.setLabel(s)}</span>
        `;
        btn.addEventListener('click', () => {
          if (!this.engine) return;
          this.engine.set_playground_owns_cursor(true);
          this.pgState = JSON.parse(this.engine.playground_apply_set(s.id)) as PlaygroundState;
          this.syncPlaygroundUiState();
        });
        this.pgGarmentGrid.appendChild(btn);
      }
      return;
    }

    const items = cat.outfits.filter((g) => {
      if (g.slot !== this.pgSlot) return false;
      if (this.pgSlot === 'head' && this.pgHeadGroup !== 'all' && g.group !== this.pgHeadGroup) return false;
      return true;
    });
    const wornInSlot = this.pgState.outfit[this.pgSlot]?.item ?? null;

    for (const g of items) {
      const selected = wornInSlot === g.id;
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'thumb-card' + (selected ? ' is-selected' : '');
      btn.dataset.garmentId = g.id;
      btn.setAttribute('aria-pressed', selected ? 'true' : 'false');

      const thumbKey = `garment:${g.id}:${g.slot}`;
      const cached = this.thumbCache.get(thumbKey);
      const swatch = g.colors[0] ?? '#CBD5E1';
      btn.innerHTML = `
        <span class="thumb-box${cached ? ' has-thumb' : ''}" style="--thumb-tint: ${swatch}">
          <img class="thumb-img${cached ? ' is-loaded' : ''}" data-thumb-key="${thumbKey}" data-kind="garment" data-id="${g.id}" data-slot="${g.slot}" alt="" width="96" height="96"${cached ? ` src="${cached}"` : ''} />
        </span>
        <span class="thumb-name">${this.garmentLabel(g)}</span>
      `;
      btn.addEventListener('click', () => {
        if (!this.engine) return;
        this.engine.set_playground_owns_cursor(true);
        this.pgGarmentColorIdx = 0;
        this.pgState = JSON.parse(this.engine.playground_toggle_garment(g.slot, g.id)) as PlaygroundState;
        this.syncPlaygroundUiState();
      });
      this.pgGarmentGrid.appendChild(btn);
    }
  }

  private renderGarmentColorEditor(): void {
    const cat = this.catalog;
    const editor = this.pgGarmentColorEditor;
    if (!cat || this.pgSlot === 'sets') {
      editor.hidden = true;
      return;
    }
    const worn = this.pgState.outfit[this.pgSlot];
    const garment = worn ? cat.outfits.find((g) => g.id === worn.item) : null;
    if (!worn || !garment || garment.colors.length === 0) {
      editor.hidden = true;
      return;
    }
    editor.hidden = false;
    const t = COPY[this.lang].playground;
    const idx = Math.min(this.pgGarmentColorIdx, garment.colors.length - 1);
    const currentHex = (worn.colors && worn.colors[idx]) || garment.colors[idx];

    editor.innerHTML = '';
    const head = document.createElement('div');
    head.className = 'editor-row-head';
    head.innerHTML = `<span class="editor-label">${t.garmentColorTitle} · ${this.garmentLabel(garment)}</span>`;
    if (garment.colors.length > 1) {
      const partWrap = document.createElement('div');
      partWrap.className = 'part-pills';
      garment.colors.forEach((defCol, i) => {
        const col = (worn.colors && worn.colors[i]) || defCol;
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 'part-pill' + (i === idx ? ' is-active' : '');
        b.innerHTML = `<span class="color-dot" style="background:${col}"></span>${i === 0 ? t.primaryColor : t.secondaryColor}`;
        b.addEventListener('click', () => {
          this.pgGarmentColorIdx = i;
          this.renderGarmentColorEditor();
        });
        partWrap.appendChild(b);
      });
      head.appendChild(partWrap);
    }
    editor.appendChild(head);

    const swatchRow = document.createElement('div');
    swatchRow.className = 'swatch-row';
    const applyHex = (hex: string) => {
      if (!this.engine) return;
      this.engine.set_playground_owns_cursor(true);
      this.pgState = JSON.parse(this.engine.playground_set_garment_color(this.pgSlot, idx, hex)) as PlaygroundState;
      this.renderGarmentColorEditor();
    };
    for (const sw of GARMENT_SWATCHES) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'swatch-btn' + (sw.toUpperCase() === currentHex.toUpperCase() ? ' is-active' : '');
      b.style.background = sw;
      b.setAttribute('aria-label', sw);
      b.addEventListener('click', () => applyHex(sw));
      swatchRow.appendChild(b);
    }

    const customWrap = document.createElement('div');
    customWrap.className = 'hex-input-wrap';
    const picker = document.createElement('input');
    picker.type = 'color';
    picker.className = 'native-color';
    picker.value = currentHex;
    picker.setAttribute('aria-label', t.hexLabel);
    picker.addEventListener('input', () => applyHex(picker.value));

    const hexInput = document.createElement('input');
    hexInput.type = 'text';
    hexInput.className = 'hex-input';
    hexInput.value = currentHex.toUpperCase();
    hexInput.maxLength = 7;
    hexInput.setAttribute('aria-label', t.hexLabel);
    hexInput.addEventListener('change', () => {
      const parsed = normalizeHexInput(hexInput.value);
      if (parsed) applyHex(parsed);
      else hexInput.value = currentHex.toUpperCase();
    });

    customWrap.append(picker, hexInput);
    swatchRow.appendChild(customWrap);
    editor.appendChild(swatchRow);
  }

  private renderCoatEditor(): void {
    const cat = this.catalog;
    const host = this.pgCoatEditor;
    if (!cat) return;
    const t = COPY[this.lang].playground;
    const activeChar = cat.characters.find((c) => c.id === this.pgState.character) ?? cat.characters[0];
    host.innerHTML = '';

    if (!activeChar || activeChar.color_slots.length === 0) {
      host.innerHTML = `<p class="deck-hint">${t.coatUnsupported}</p>`;
      return;
    }

    const activeIdx = Math.min(this.pgCoatSlotIdx, activeChar.color_slots.length - 1);
    const activeSlot = activeChar.color_slots[activeIdx];
    const currentHex = (this.pgState.coat[activeSlot.key] ?? activeSlot.default).toUpperCase();

    const slotBar = document.createElement('div');
    slotBar.className = 'coat-slot-bar';
    activeChar.color_slots.forEach((slot, i) => {
      const col = (this.pgState.coat[slot.key] ?? slot.default).toUpperCase();
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'part-pill' + (i === activeIdx ? ' is-active' : '');
      const label = this.lang === 'zh' ? slot.label : (COLOR_SLOT_LABEL_EN[slot.label] ?? COLOR_SLOT_EN[slot.key] ?? slot.label);
      b.innerHTML = `<span class="color-dot" style="background:${col}"></span>${label}`;
      b.addEventListener('click', () => {
        this.pgCoatSlotIdx = i;
        this.renderCoatEditor();
      });
      slotBar.appendChild(b);
    });

    const resetBtn = document.createElement('button');
    resetBtn.type = 'button';
    resetBtn.className = 'coat-reset-btn';
    resetBtn.textContent = t.coatResetBtn;
    resetBtn.disabled = Object.keys(this.pgState.coat).length === 0;
    resetBtn.addEventListener('click', () => {
      if (!this.engine) return;
      this.engine.set_playground_owns_cursor(true);
      this.pgState = JSON.parse(this.engine.playground_reset_coat()) as PlaygroundState;
      this.renderCoatEditor();
    });
    slotBar.appendChild(resetBtn);
    host.appendChild(slotBar);

    const swatches = activeSlot.key === 'inner' || activeSlot.key === 'nose' ? DETAIL_SWATCHES : COAT_SWATCHES;
    const swatchRow = document.createElement('div');
    swatchRow.className = 'swatch-row';

    const applyCoat = (hex: string) => {
      if (!this.engine) return;
      this.engine.set_playground_owns_cursor(true);
      this.pgState = JSON.parse(this.engine.playground_set_coat_color(activeSlot.key, hex)) as PlaygroundState;
      this.renderCoatEditor();
    };

    for (const sw of swatches) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'swatch-btn' + (sw.toUpperCase() === currentHex ? ' is-active' : '');
      b.style.background = sw;
      b.setAttribute('aria-label', sw);
      b.addEventListener('click', () => applyCoat(sw));
      swatchRow.appendChild(b);
    }

    const customWrap = document.createElement('div');
    customWrap.className = 'hex-input-wrap';
    const picker = document.createElement('input');
    picker.type = 'color';
    picker.className = 'native-color';
    picker.value = currentHex;
    picker.setAttribute('aria-label', t.hexLabel);
    picker.addEventListener('input', () => applyCoat(picker.value));

    const hexInput = document.createElement('input');
    hexInput.type = 'text';
    hexInput.className = 'hex-input';
    hexInput.value = currentHex;
    hexInput.maxLength = 7;
    hexInput.setAttribute('aria-label', t.hexLabel);
    hexInput.addEventListener('change', () => {
      const parsed = normalizeHexInput(hexInput.value);
      if (parsed) applyCoat(parsed);
      else hexInput.value = currentHex;
    });

    customWrap.append(picker, hexInput);
    swatchRow.appendChild(customWrap);
    host.appendChild(swatchRow);
  }

  private syncPlaygroundUiState(): void {
    const t = COPY[this.lang].playground;
    const c = this.catalog?.characters.find((x) => x.id === this.pgState.character);
    if (c) {
      setTextIfChanged(this.pgActivePetName, this.characterLabel(c));
    }
    this.pgBallBtn.textContent = this.pgState.ball.present ? t.stowBallBtn : t.tossBallBtn;
    this.pgBallBtn.setAttribute('aria-pressed', this.pgState.ball.present ? 'true' : 'false');

    // Sync animal grid selection
    this.pgAnimalGrid.querySelectorAll<HTMLButtonElement>('.thumb-card').forEach((btn) => {
      const sel = btn.dataset.charId === this.pgState.character;
      btn.classList.toggle('is-selected', sel);
      btn.setAttribute('aria-pressed', sel ? 'true' : 'false');
    });

    // Sync garment grid selection
    const wornInSlot = this.pgState.outfit[this.pgSlot]?.item ?? null;
    this.pgGarmentGrid.querySelectorAll<HTMLButtonElement>('.thumb-card').forEach((btn) => {
      if (!btn.dataset.garmentId) return;
      const sel = btn.dataset.garmentId === wornInSlot;
      btn.classList.toggle('is-selected', sel);
      btn.setAttribute('aria-pressed', sel ? 'true' : 'false');
    });

    this.renderGarmentColorEditor();
    this.renderCoatEditor();

    if (this.webglFailed) {
      this.pgFallbackImg.src = fallbackUrl(this.pgState.character);
    }
  }

  private queueVisibleThumbnails(): void {
    if (!this.engine || this.webglFailed) return;
    const panelId =
      this.pgTab === 'animals' ? 'panel-animals' : this.pgTab === 'wardrobe' ? 'panel-wardrobe' : null;
    if (!panelId) return;
    const panel = document.getElementById(panelId);
    if (!panel) return;
    // Prioritize the currently visible tab/slot by replacing stale off-tab jobs
    this.thumbQueue.length = 0;
    this.thumbQueuedKeys.clear();
    const imgs = panel.querySelectorAll<HTMLImageElement>('img[data-thumb-key]');
    imgs.forEach((img) => {
      const key = img.dataset.thumbKey!;
      const cached = this.thumbCache.get(key);
      if (cached) {
        if (img.src !== cached) img.src = cached;
        img.classList.add('is-loaded');
        img.parentElement?.classList.add('has-thumb');
        return;
      }
      if (this.thumbQueuedKeys.has(key)) return;
      this.thumbQueuedKeys.add(key);
      this.thumbQueue.push({
        key,
        kind: img.dataset.kind as 'character' | 'garment' | 'set',
        id: img.dataset.id!,
        slot: img.dataset.slot || '',
      });
    });
    if (!this.thumbRunning && this.thumbQueue.length > 0) {
      void this.drainThumbnailQueue();
    }
  }

  private async drainThumbnailQueue(): Promise<void> {
    if (this.thumbRunning || !this.engine) return;
    this.thumbRunning = true;
    const dim = 128;
    if (!this.thumbCanvas) {
      this.thumbCanvas = document.createElement('canvas');
      this.thumbCanvas.width = dim;
      this.thumbCanvas.height = dim;
      this.thumbCtx = this.thumbCanvas.getContext('2d');
    }

    try {
      while (this.thumbQueue.length > 0 && this.engine && !this.webglFailed) {
        const job = this.thumbQueue.shift()!;
        this.thumbQueuedKeys.delete(job.key);
        if (this.thumbCache.has(job.key)) continue;
        try {
          const bytes = (await this.engine.render_thumbnail_rgba(job.kind, job.id, job.slot, dim)) as Uint8Array;
          if (this.thumbCtx && this.thumbCanvas && bytes.length === dim * dim * 4) {
            const imgData = new ImageData(new Uint8ClampedArray(bytes), dim, dim);
            this.thumbCtx.putImageData(imgData, 0, 0);
            const url = this.thumbCanvas.toDataURL('image/png');
            this.thumbCache.set(job.key, url);
            document
              .querySelectorAll<HTMLImageElement>(`img[data-thumb-key="${CSS.escape(job.key)}"]`)
              .forEach((el) => {
                el.src = url;
                el.classList.add('is-loaded');
                el.parentElement?.classList.add('has-thumb');
              });
          }
        } catch (e) {
          console.warn('Thumbnail render skipped for', job.key, e);
        }
        // Yield briefly between thumbnails so 60fps animation never hitches
        await nextTask();
      }
    } finally {
      this.thumbRunning = false;
    }
  }

  // ─── FRAME LOOP ───────────────────────────────────────────────────────────

  private resizeCanvas(): void {
    const dpr = Math.min(2.5, Math.max(1, window.devicePixelRatio || 1));
    const w = Math.max(1, Math.round(window.innerWidth * dpr));
    const h = Math.max(1, Math.round(window.innerHeight * dpr));
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }
    this.fx?.resize(window.innerWidth, window.innerHeight, dpr);
  }

  private scheduleNextFrame(): void {
    this.lastFrameMs = performance.now();
    this.rafId = requestAnimationFrame(this.tick);
  }

  private tick = (now: number): void => {
    this.rafId = null;
    if (!this.engine || document.hidden) return;

    const dt = Math.min(0.05, Math.max(0.001, (now - this.lastFrameMs) / 1000));
    this.lastFrameMs = now;

    if (window.scrollY !== this.lastScrollY) {
      this.lastScrollY = window.scrollY;
      this.lastScrollChangeMs = now;
      this.updateShowcaseFromScroll();
    } else if (this.stageWalking && now - this.lastScrollChangeMs >= 260) {
      this.stageWalking = false;
      this.engine.set_stage_walk(false, this.currentStage.heroT * 2.8);
    }

    const frameStart = performance.now();
    const ok = this.engine.frame(dt);
    const frameDur = performance.now() - frameStart;
    this.frameTimes.push(frameDur);
    if (this.frameTimes.length > 240) this.frameTimes.shift();

    // Pull new paw footprints & live playground ball/food positions for 2D overlay
    if (this.fx) {
      const rawPrints = this.engine.take_footprints_json();
      if (rawPrints !== '[]') {
        const events = JSON.parse(rawPrints) as FootprintEvent[];
        this.fx.pushPrints(events);
      }
      let pgFx: PlaygroundFxState | null = null;
      if (this.pgArenaRect.visible) {
        const livePg = JSON.parse(this.engine.playground_state_json()) as PlaygroundState;
        this.pgState.ball = livePg.ball;
        this.pgState.food = livePg.food;
        this.pgState.pet = livePg.pet;
        pgFx = {
          visible: true,
          left: this.pgArenaRect.left,
          top: this.pgArenaRect.top,
          width: this.pgArenaRect.width,
          height: this.pgArenaRect.height,
          ball: livePg.ball,
          food: livePg.food,
        };
      }
      this.fx.stepAndDraw(dt, pgFx);
    }

    if (ok && this.timings.liveCatMs === null) {
      this.liveEngineReady = true;
      this.timings.liveCatMs = Math.round(performance.now());
      requestAnimationFrame(() => {
        document.body.classList.add('live-engine-ready');
      });
      this.renderDebugPanel();
    } else if (this.debugOverlayEnabled && this.frameTimes.length % 30 === 0) {
      this.renderDebugPanel();
    }

    this.rafId = requestAnimationFrame(this.tick);
  };

  private createDebugPanel(): void {
    if (this.debugEl) return;
    const el = document.createElement('div');
    el.className = 'debug-panel';
    el.id = 'debug-timing-panel';
    document.body.appendChild(el);
    this.debugEl = el;
    this.renderDebugPanel();
  }

  private renderDebugPanel(): void {
    if (!this.debugEl) return;
    const fmt = (v: number | null) => (v === null ? '…' : `${v} ms`);
    const sorted = [...this.frameTimes].sort((a, b) => a - b);
    const avg = sorted.length ? (sorted.reduce((a, b) => a + b, 0) / sorted.length).toFixed(2) : '…';
    const p95 = sorted.length ? sorted[Math.floor(sorted.length * 0.95)].toFixed(2) : '…';
    const zh = this.lang === 'zh';
    this.debugEl.innerHTML = [
      `<strong>${zh ? 'DeskPaw 启动分段计时 (?debug)' : 'DeskPaw Boot Timings (?debug)'}</strong>`,
      `${zh ? '文字出现 (FCP)' : 'Text paint (FCP)'}: ${fmt(this.timings.textPaintMs)}`,
      `${zh ? '静态猫出现' : 'Static cat ready'}: ${fmt(this.timings.staticCatMs)}`,
      `${zh ? '引擎下载/解码' : 'WASM load/decode'}: ${fmt(this.timings.wasmLoadMs)}`,
      `${zh ? '着色器编译' : 'Shader compile'}: ${fmt(this.timings.shaderCompileMs)}`,
      `${zh ? '会动的猫出现' : 'Live cat ready'}: ${fmt(this.timings.liveCatMs)}`,
      `${zh ? '扩展管线按需编译' : 'Extras shader'}: ${this.engine ? (this.engine.extras_pipeline_created() ? 'YES' : 'NO') : '…'}`,
      `${zh ? '帧耗时 (均值/P95)' : 'Frame (avg/P95)'}: ${avg} / ${p95} ms`,
      `${zh ? '后端' : 'Backend'}: ${this.webglFailed ? 'Fallback PNG' : this.backendInfo || '…'}`,
    ].join('<br>');
  }

  private exposeDebug(): void {
    window.__DESKPAW_DEBUG__ = () => {
      const sorted = [...this.frameTimes].sort((a, b) => a - b);
      const avg = sorted.length ? sorted.reduce((a, b) => a + b, 0) / sorted.length : 0;
      const p95 = sorted.length ? sorted[Math.floor(sorted.length * 0.95)] : 0;
      const anchorRect = this.showcaseAnchor.getBoundingClientRect();
      return {
        lang: this.lang,
        activeIndex: this.activeIndex,
        activeBeat: STAGE_BEATS[this.activeIndex]?.id,
        activeSection: this.activeSection,
        totalBeats: STAGE_BEATS.length,
        webglFailed: this.webglFailed,
        reducedMotion: this.reducedMotion,
        cursorEnabled: this.cursorEnabled,
        firstCharacterMs: this.timings.liveCatMs,
        extrasPipelineCreated: this.engine ? this.engine.extras_pipeline_created() : false,
        activePrintCount: this.fx?.activePrintCount ?? 0,
        thumbCacheSize: this.thumbCache.size,
        timings: { ...this.timings },
        stageLayout: { ...this.currentStage },
        anchorExpectedFeetY: anchorRect.top + anchorRect.height * (162 / 220),
        frameCount: this.frameTimes.length,
        avgFrameMs: Number(avg.toFixed(2)),
        p95FrameMs: Number(p95.toFixed(2)),
        playgroundState: this.pgState,
        engine: this.engine ? JSON.parse(this.engine.debug_state_json()) : null,
      };
    };
  }
}

const app = new LandingApp();
void app.start();
