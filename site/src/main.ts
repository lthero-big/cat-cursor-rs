import initWasm, { DeskPawEngine, catalog_json } from './pkg/deskpaw_web.js';
import { ANIMALS, COPY, DEFAULT_COUNTS, type AnimalChapter, type CatalogCounts, type Lang } from './data';

declare global {
  interface Window {
    __DESKPAW_INLINE_WASM_B64__?: string;
    __DESKPAW_FALLBACKS__?: Record<string, string>;
    __DESKPAW_DEBUG__?: () => Record<string, unknown>;
  }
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

function nextTask(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

function waitForFirstPaint(): Promise<void> {
  return new Promise((resolve) => {
    let settled = false;
    const finish = () => {
      if (settled) return;
      settled = true;
      // Wait one animation frame + one macrotask AFTER FCP so the compositor has
      // committed the hero text, buttons, and static cat before WebGL starts.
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
  // Prefer browser's native C++ data-URI decoder so we don't block the JS thread with a 3MB loop.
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

function setTextIfChanged(el: Element | null, text: string): void {
  if (el && el.textContent !== text) {
    el.textContent = text;
  }
}

/** Nearest lively side-profile heading in the front hemisphere (never turns back-facing). */
function sideProfileHeading(baseHeading: number): number {
  return baseHeading > -Math.PI * 0.5 ? -0.38 : -Math.PI + 0.38;
}

class LandingApp {
  private lang: Lang = 'zh';
  private counts: CatalogCounts = { ...DEFAULT_COUNTS };
  private engine: DeskPawEngine | null = null;
  private webglFailed = false;
  private liveEngineReady = false;
  private cursorEnabled = true;
  private isCoarsePointer = window.matchMedia('(pointer: coarse)').matches;
  private reducedMotionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
  private reducedMotion = this.reducedMotionQuery.matches;
  private debugOverlayEnabled = new URLSearchParams(window.location.search).has('debug');

  /** Single source of truth for the active animal index (title, blurb, counter, active pill, stage & cursor pet). */
  private activeIndex = 0;
  private lastScrollY = -1;
  private lastScrollChangeMs = 0;
  private stageWalking = false;
  private stillTracked = false;
  private stillAnimalId = ANIMALS[0].id;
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

  private readonly canvas = document.getElementById('pet-canvas') as HTMLCanvasElement;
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
  private readonly animalPills = document.getElementById('animal-pills') as HTMLElement;
  private readonly cursorToggle = document.getElementById('cursor-toggle') as HTMLButtonElement;
  private readonly langToggle = document.getElementById('lang-toggle') as HTMLButtonElement;
  private readonly hopBtn = document.getElementById('hop-btn') as HTMLButtonElement;
  private readonly modeNotice = document.getElementById('mode-notice') as HTMLParagraphElement;
  private readonly heroFallbackImg = document.getElementById('hero-fallback-img') as HTMLImageElement;
  private readonly showcaseFallbackImg = document.getElementById('showcase-fallback-img') as HTMLImageElement;

  constructor() {
    const savedLang = safeStorageGet('deskpaw-lang');
    if (savedLang === 'en' || savedLang === 'zh') {
      this.lang = savedLang;
    } else if (navigator.language && !navigator.language.toLowerCase().startsWith('zh')) {
      this.lang = 'en';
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
    this.buildAnimalPills();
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

    // 1. Let the browser commit first contentful paint (hero title, buttons, background,
    //    and static cat) BEFORE starting WASM / WebGL so shader compilation never delays FCP!
    await waitForFirstPaint();

    try {
      // 2. Download/stream-compile WASM (HTTP) or decode inline WASM (single-file) off the first-paint critical path.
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

      const rawCatalog = JSON.parse(catalog_json()) as {
        character_count: number;
        outfit_count: number;
        idle_move_count: number;
        act_count: number;
      };
      const nextCounts: CatalogCounts = {
        characters: rawCatalog.character_count,
        outfits: rawCatalog.outfit_count,
        idleMoves: rawCatalog.idle_move_count,
        acts: rawCatalog.act_count,
      };
      const countsChanged =
        nextCounts.characters !== this.counts.characters ||
        nextCounts.outfits !== this.counts.outfits ||
        nextCounts.idleMoves !== this.counts.idleMoves ||
        nextCounts.acts !== this.counts.acts;
      this.counts = nextCounts;
      if (countsChanged) {
        this.applyLanguage();
      }

      // Yield a macrotask before WebGL device + shader compilation so pending scrolls/clicks run first.
      await nextTask();

      this.resizeCanvas();
      this.engine = await DeskPawEngine.create(this.canvas);
      this.backendInfo = this.engine.backend_info();
      this.timings.shaderCompileMs = Math.round(this.engine.shader_compile_ms());
      this.renderDebugPanel();

      this.engine.resize(window.innerWidth, window.innerHeight, window.devicePixelRatio || 1);
      this.engine.set_reduced_motion(this.reducedMotion);
      this.engine.set_cursor_enabled(this.cursorEnabled);
      this.updateShowcaseFromScroll();

      // Seed initial cursor pet beside top-right of hero stage so it's alive immediately.
      if (!this.isCoarsePointer) {
        const ix = Math.min(window.innerWidth - 96, window.innerWidth * 0.74);
        const iy = Math.max(110, window.innerHeight * 0.36);
        this.engine.pointer_move(ix, iy, false);
      }

      // Yield once before presenting Frame 1.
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
    this.stillAnimalId = ANIMALS[0].id;
    this.heroFallbackImg.src = fallbackUrl(ANIMALS[0].id);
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
      const found = ANIMALS.find((a) => a.id === animalId);
      if (found) {
        this.heroFallbackImg.alt = found[this.lang].name;
      }
    }
  }

  private activateFallback(): void {
    this.webglFailed = true;
    this.cursorEnabled = false;
    this.restoreStaticStillToHeroAnchor();
    this.heroFallbackImg.src = fallbackUrl(ANIMALS[0].id);
    this.showcaseFallbackImg.src = fallbackUrl(ANIMALS[this.activeIndex]?.id ?? ANIMALS[0].id);
    document.body.classList.add('webgl-fallback');
    this.applyCursorClass();
    this.cursorToggle.disabled = true;
    this.cursorToggle.setAttribute('aria-checked', 'false');
    this.applyLanguage();
    this.updateShowcaseFromScroll();
    this.renderDebugPanel();
  }

  private buildAnimalPills(): void {
    this.animalPills.innerHTML = '';
    ANIMALS.forEach((animal, idx) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'animal-pill';
      btn.dataset.index = String(idx);
      btn.dataset.animal = animal.id;
      const isCurrent = idx === this.activeIndex;
      btn.setAttribute('aria-current', isCurrent ? 'true' : 'false');
      btn.classList.toggle('is-active', isCurrent);
      btn.innerHTML = `<span class="pill-num">${animal.indexLabel}</span><span class="pill-name">${animal[this.lang].name}</span>`;
      btn.addEventListener('click', () => this.selectAnimal(idx));
      this.animalPills.appendChild(btn);
    });
  }

  private selectAnimal(index: number): void {
    const clamped = Math.max(0, Math.min(ANIMALS.length - 1, index));
    if (this.reducedMotion) {
      this.applyWipeState(clamped, clamped, 0, clamped);
      const animal = ANIMALS[clamped];
      this.engine?.set_showcase_state(animal.id, '', 0, 0, animal.heading);
      return;
    }
    const trackTop = this.showcaseTrack.offsetTop;
    const scrollable = Math.max(1, this.showcaseTrack.offsetHeight - window.innerHeight);
    const targetY = trackTop + (clamped / (ANIMALS.length - 1)) * scrollable;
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
      this.updateShowcaseFromScroll();
      this.renderDebugPanel();
    });

    this.hopBtn.addEventListener('click', () => {
      this.engine?.trigger_stage_hop();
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

    // Pause GPU rendering completely in background tabs.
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

    // Full-page pointer tracking (mouse + touch)
    window.addEventListener(
      'pointermove',
      (e: PointerEvent) => {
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
      if (e.pointerType === 'touch') return;
      this.pointerDot.classList.remove('is-pressing');
      this.engine?.pointer_button(e.button, false);
    });

    document.addEventListener('pointerleave', () => {
      document.body.classList.remove('pointer-visible');
    });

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
    return Boolean(target.closest('a, button, [role="switch"]'));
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

    const setText = (id: string, text: string) => {
      setTextIfChanged(document.getElementById(id), text);
    };

    setText('skip-link', this.lang === 'zh' ? '跳到主要内容' : 'Skip to main content');
    setText('brand-text', t.brand);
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

    setText('showcase-eyebrow', t.showcaseEyebrow);
    setText('showcase-hint', this.reducedMotion ? t.showcaseHintReduced : t.showcaseHint);
    setText('hop-btn-text', t.hopBtn);

    setText('footer-title', t.footerTitle);
    setText('footer-stats', t.footerStats(this.counts));
    setText('footer-privacy', t.footerPrivacy);
    setText('footer-notice-heading', t.footerNoticeHeading);
    setText('footer-notice-body', t.footerNoticeBody);
    setText('footer-license-heading', t.footerLicenseHeading);
    setText('footer-license-body', t.footerLicenseBody);
    setText('footer-fonts-heading', t.footerFontsHeading);
    setText('footer-fonts-body', t.footerFontsBody);
    setText('footer-repo-link', t.footerRepoLink);

    this.animalPills.querySelectorAll<HTMLButtonElement>('.animal-pill').forEach((btn) => {
      const idx = Number(btn.dataset.index);
      const nameSpan = btn.querySelector('.pill-name');
      if (nameSpan && ANIMALS[idx]) {
        nameSpan.textContent = ANIMALS[idx][this.lang].name;
      }
    });

    this.syncActiveAnimalUi(this.activeIndex);
    this.updateNotices();
  }

  private syncActiveAnimalUi(index: number): void {
    this.activeIndex = index;
    const uiKey = `${this.lang}|${index}|${this.counts.characters}|${this.webglFailed ? 1 : 0}`;
    if (uiKey === this.lastUiStateKey) {
      return;
    }
    this.lastUiStateKey = uiKey;

    const animal = ANIMALS[index] ?? ANIMALS[0];
    const loc = animal[this.lang];
    const t = COPY[this.lang];

    const setText = (id: string, text: string) => {
      setTextIfChanged(document.getElementById(id), text);
    };
    setText('showcase-counter', t.showcaseCounter(index + 1, ANIMALS.length, this.counts.characters));
    setText('animal-species', loc.species);
    setText('animal-move', loc.moveLabel);
    setText('animal-blurb', loc.blurb);

    if (this.webglFailed) {
      const nextSrc = fallbackUrl(animal.id);
      if (this.showcaseFallbackImg.src !== nextSrc) {
        this.showcaseFallbackImg.src = nextSrc;
      }
    }
    if (this.showcaseFallbackImg.alt !== loc.name) {
      this.showcaseFallbackImg.alt = loc.name;
    }

    this.animalPills.querySelectorAll<HTMLButtonElement>('.animal-pill').forEach((btn) => {
      const isCurrent = Number(btn.dataset.index) === index;
      const ariaVal = isCurrent ? 'true' : 'false';
      if (btn.getAttribute('aria-current') !== ariaVal) {
        btn.setAttribute('aria-current', ariaVal);
      }
      btn.classList.toggle('is-active', isCurrent);
    });
  }

  /**
   * Computes continuous, jump-free stage character coordinates across ALL scroll regions:
   * - Region A [0, trackTop]: continuously walks along a gentle curve from Hero home -> Showcase "01 橘猫" home
   * - Region B [trackTop, trackBottom]: locked cleanly at Showcase home
   * - Region C (scrollY > trackBottom): smoothly rides upward 1:1 with `.showcase-sticky` into Footer and back
   * Uses canonical CANVAS proportions (240x220, feet at 50% x, 162/220 y) so static PNG == live Frame 1.
   */
  private computeStageLayout(): StageLayout {
    const vw = window.innerWidth || 1;
    const vh = window.innerHeight || 1;
    const scrollY = window.scrollY;
    const heroRect = this.heroAnchor.getBoundingClientRect();
    const showRect = this.showcaseAnchor.getBoundingClientRect();
    const stickyRect = this.showcaseSticky.getBoundingClientRect();
    const topBarBottom = this.topBar ? this.topBar.getBoundingClientRect().bottom + 4 : 0;

    // Canonical CANVAS: 240x220, ORIGIN=(120, 58) y-up => feet at 162/220 = 0.736364 from top!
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

    // Resting Hero coordinates in viewport space when scrollY = 0.
    const heroHomeCx = heroRect.left + heroRect.width * 0.5;
    const heroHomeFeetY = heroRect.top + scrollY + heroRect.height * FEET_RATIO;
    const heroHomeScale = heroRect.width / 240;

    // Resting Showcase coordinates in viewport space when `.showcase-sticky` is pinned at top = 0.
    const showHomeCx = showRect.left + showRect.width * 0.5;
    const showHomeFeetY = showRect.top - stickyRect.top + showRect.height * FEET_RATIO;
    const showHomeScale = showRect.width / 240;

    const trackTop = Math.max(1, this.showcaseTrack.offsetTop);
    const scrollable = Math.max(1, this.showcaseTrack.offsetHeight - vh);
    const trackBottom = trackTop + scrollable;

    if (scrollY < trackTop) {
      // Region A: Continuous Hero -> "01 橘猫" stroll (zero teleport, visible 100% of the way, reversible!).
      const heroT = Math.max(0, Math.min(1, scrollY / trackTop));
      const s = smoothstep(heroT);
      const arc = Math.sin(heroT * Math.PI);
      const cx = lerp(heroHomeCx, showHomeCx, s) + arc * Math.min(68, vw * 0.048);
      const feetY = lerp(heroHomeFeetY, showHomeFeetY, s) - arc * Math.min(22, vh * 0.028);
      const scale = lerp(heroHomeScale, showHomeScale, s);
      return { visible: true, cx, feetY, scale, clipTop: 0, heroT };
    }

    if (scrollY <= trackBottom) {
      // Region B: Locked inside the sticky animal showcase stage (0.0px seam with Region A & C).
      return {
        visible: true,
        cx: showHomeCx,
        feetY: showHomeFeetY,
        scale: showHomeScale,
        clipTop: 0,
        heroT: 1,
      };
    }

    // Region C: Smoothly exits upward 1:1 with `.showcase-sticky` into Footer and smoothly returns when scrolling back.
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

  /**
   * Computes exact circular wipe radius (px) and returns whether the incoming circle
   * has swept over the central giant poster title, so pet/blurb/pill swap in lockstep with the title.
   */
  private applyWipeState(loIdx: number, hiIdx: number, wipeT: number, activeIdxOverride?: number): { r: number; swapReached: boolean } {
    const lo: AnimalChapter = ANIMALS[loIdx] ?? ANIMALS[0];
    const hi: AnimalChapter = ANIMALS[hiIdx] ?? lo;

    const vw = window.innerWidth || 1;
    const vh = window.innerHeight || 1;
    const stage = this.currentStage;
    const cx = stage.cx;
    const cy = stage.feetY;
    const maxR = Math.hypot(Math.max(cx, vw - cx), Math.max(cy, vh - cy)) + 16;
    // Ease-in-out curve so circle crosses the central giant title right around wipeT = 0.50!
    const radiusFrac = wipeT <= 0.001 ? 0 : wipeT >= 0.999 ? 1 : Math.pow(wipeT, 1.48);
    const r = radiusFrac * maxR;
    const titleCoverRadius = Math.min(vw, vh) * 0.28;
    const swapReached = loIdx !== hiIdx && r >= titleCoverRadius;
    const activeIdx = activeIdxOverride ?? (swapReached ? hiIdx : loIdx);
    const active: AnimalChapter = ANIMALS[activeIdx] ?? lo;

    const topRect = this.showcaseTop.getBoundingClientRect();
    const distToTopEdge = Math.hypot(
      Math.max(cx - topRect.left, topRect.right - cx) * 0.72,
      Math.max(0, cy - (topRect.top + topRect.height * 0.5)),
    );
    const topTheme = r >= distToTopEdge && loIdx !== hiIdx ? hi : lo;
    const bottomTheme = swapReached ? hi : lo;

    const wrapRect = r > 0.5 && loIdx !== hiIdx ? this.showcaseStageWrap.getBoundingClientRect() : null;
    const localX = wrapRect ? cx - wrapRect.left : 0;
    const localY = wrapRect ? cy - wrapRect.top : 0;
    const wipeKey = `${this.lang}|${loIdx}|${hiIdx}|${activeIdx}|${r.toFixed(1)}|${cx.toFixed(1)}|${cy.toFixed(1)}|${localX.toFixed(1)}|${localY.toFixed(1)}|${topTheme.bg}|${bottomTheme.ink}|${this.counts.characters}`;
    if (wipeKey === this.lastWipeStateKey) {
      return { r, swapReached };
    }
    this.lastWipeStateKey = wipeKey;

    const root = document.documentElement.style;
    root.setProperty('--stage-bg', lo.bg);
    root.setProperty('--stage-wipe-bg', hi.bg);
    root.setProperty('--stage-display', lo.display);
    root.setProperty('--stage-wipe-display', hi.display);

    setTextIfChanged(this.showcaseTitle, lo[this.lang].poster);
    setTextIfChanged(this.showcaseTitleWipe, hi[this.lang].poster);

    if (r <= 0.5 || loIdx === hiIdx) {
      this.backdropWipe.style.clipPath = `circle(0px at ${cx.toFixed(1)}px ${cy.toFixed(1)}px)`;
      this.showcaseTitleWipe.style.clipPath = 'circle(0px at 50% 50%)';
      this.showcaseTitle.style.maskImage = 'none';
      this.showcaseTitle.style.webkitMaskImage = 'none';
    } else {
      this.backdropWipe.style.clipPath = `circle(${r.toFixed(1)}px at ${cx.toFixed(1)}px ${cy.toFixed(1)}px)`;
      this.showcaseTitleWipe.style.clipPath = `circle(${r.toFixed(1)}px at ${localX.toFixed(1)}px ${localY.toFixed(1)}px)`;
      const cutout = `radial-gradient(circle at ${localX.toFixed(1)}px ${localY.toFixed(1)}px, transparent ${r.toFixed(1)}px, #000 ${(r + 0.5).toFixed(1)}px)`;
      this.showcaseTitle.style.maskImage = cutout;
      this.showcaseTitle.style.webkitMaskImage = cutout;
    }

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
    this.syncActiveAnimalUi(activeIdx);
    return { r, swapReached };
  }

  private updateShowcaseFromScroll(): void {
    this.currentStage = this.computeStageLayout();
    this.engine?.set_stage_layout(
      this.currentStage.visible,
      this.currentStage.cx,
      this.currentStage.feetY,
      this.currentStage.scale,
      this.currentStage.clipTop,
    );

    if (this.reducedMotion) {
      const animal = ANIMALS[this.activeIndex];
      this.applyWipeState(this.activeIndex, this.activeIndex, 0, this.activeIndex);
      this.stageWalking = false;
      this.updateStaticStillPosition(this.currentStage, animal.id, 0);
      this.engine?.set_stage_walk(false, 0);
      this.engine?.set_showcase_state(animal.id, '', 0, 0, animal.heading);
      return;
    }

    // Region A: Hero -> "01 橘猫" continuous walk (same Marmalade cat, scroll-driven gait, reversible!)
    if (this.currentStage.heroT < 0.999) {
      const hT = this.currentStage.heroT;
      this.applyWipeState(0, 0, 0, 0);
      const recentlyScrolled = performance.now() - this.lastScrollChangeMs < 260;
      const midWalk = hT > 0.015 && hT < 0.985 && recentlyScrolled;
      this.stageWalking = midWalk;
      // Gentle heading turn along the stroll curve (always stays in front 3/4 arc!).
      const walkYaw = Math.sin(hT * Math.PI) * 0.42;
      const walkHop = Math.sin(hT * Math.PI) * 0.06;
      this.updateStaticStillPosition(this.currentStage, ANIMALS[0].id, walkHop);
      this.engine?.set_stage_walk(midWalk, hT * 2.8);
      this.engine?.set_showcase_state(ANIMALS[0].id, ANIMALS[0].idleMove, walkYaw, walkHop, ANIMALS[0].heading);
      return;
    }

    this.stageWalking = false;
    this.engine?.set_stage_walk(false, 0);

    const vh = window.innerHeight || 1;
    const trackRect = this.showcaseTrack.getBoundingClientRect();
    const scrollable = Math.max(1, this.showcaseTrack.offsetHeight - vh);
    const scrolledInTrack = Math.max(0, Math.min(scrollable, -trackRect.top));
    const progress = (scrolledInTrack / scrollable) * (ANIMALS.length - 1);

    const lo = Math.min(ANIMALS.length - 2, Math.max(0, Math.floor(progress)));
    const hi = Math.min(ANIMALS.length - 1, lo + 1);
    const frac = Math.max(0, Math.min(1, progress - lo));

    const wipeT = smoothstep((frac - 0.20) / 0.60);
    // Swap animal/blurb/pill at the EXACT moment the expanding circle covers the central giant title!
    const { swapReached } = this.applyWipeState(lo, hi, wipeT);
    const activeIdx = swapReached ? hi : lo;

    // Lively side-profile leap handoff aligned cleanly with the title/circle wipe (NEVER turns back-facing!).
    let transitionYaw = 0;
    let hop = 0;
    const active = ANIMALS[activeIdx];
    if (frac > 0.22 && !swapReached) {
      const u = Math.min(1, (frac - 0.22) / 0.28);
      const side = sideProfileHeading(ANIMALS[lo].heading);
      transitionYaw = (side - ANIMALS[lo].heading) * smoothstep(u);
      hop = Math.sin(u * Math.PI * 0.5);
    } else if (swapReached && frac < 0.78) {
      const v = Math.max(0, Math.min(1, (frac - 0.48) / 0.30));
      const side = sideProfileHeading(ANIMALS[hi].heading);
      transitionYaw = (side - ANIMALS[hi].heading) * (1 - smoothstep(v));
      hop = Math.cos(v * Math.PI * 0.5);
    }

    this.updateStaticStillPosition(this.currentStage, active.id, hop);
    this.engine?.set_showcase_state(active.id, active.idleMove, transitionYaw, hop, active.heading);
  }

  private resizeCanvas(): void {
    const dpr = Math.min(2.5, Math.max(1, window.devicePixelRatio || 1));
    const w = Math.max(1, Math.round(window.innerWidth * dpr));
    const h = Math.max(1, Math.round(window.innerHeight * dpr));
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
    }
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

    // Only recompute scroll/DOM when scrollY actually changed; when stopped mid-stroll,
    // settle walk -> idle directly in WASM with zero DOM reads/writes (preserves text selection!).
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

    if (ok && this.timings.liveCatMs === null) {
      this.liveEngineReady = true;
      this.timings.liveCatMs = Math.round(performance.now());
      // Hide static hero still on the next rAF so WebGL Frame 1 is already composited => zero flash!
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
      `${zh ? '帧耗时 (均值/P95)' : 'Frame (avg/P95)'}: ${avg} / ${p95} ms`,
      `${zh ? '后端' : 'Backend'}: ${this.webglFailed ? 'Fallback PNG' : this.backendInfo || '…'}`,
    ].join('<br>');
  }

  private exposeDebug(): void {
    window.__DESKPAW_DEBUG__ = () => {
      const sorted = [...this.frameTimes].sort((a, b) => a - b);
      const avg = sorted.length ? sorted.reduce((a, b) => a + b, 0) / sorted.length : 0;
      const p95 = sorted.length ? sorted[Math.floor(sorted.length * 0.95)] : 0;
      return {
        lang: this.lang,
        activeIndex: this.activeIndex,
        activeAnimal: ANIMALS[this.activeIndex]?.id,
        webglFailed: this.webglFailed,
        reducedMotion: this.reducedMotion,
        cursorEnabled: this.cursorEnabled,
        firstCharacterMs: this.timings.liveCatMs,
        timings: { ...this.timings },
        stageLayout: { ...this.currentStage },
        frameCount: this.frameTimes.length,
        avgFrameMs: Number(avg.toFixed(2)),
        p95FrameMs: Number(p95.toFixed(2)),
        engine: this.engine ? JSON.parse(this.engine.debug_state_json()) : null,
      };
    };
  }
}

const app = new LandingApp();
void app.start();
