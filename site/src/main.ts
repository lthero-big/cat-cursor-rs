import initWasm, { DeskPawEngine, catalog_json } from './pkg/deskpaw_web.js';
import { ANIMALS, COPY, DEFAULT_COUNTS, type AnimalChapter, type CatalogCounts, type Lang } from './data';

declare global {
  interface Window {
    __DESKPAW_INLINE_WASM_B64__?: string;
    __DESKPAW_FALLBACKS__?: Record<string, string>;
    __DESKPAW_DEBUG__?: () => Record<string, unknown>;
  }
}

interface HexRgb {
  r: number;
  g: number;
  b: number;
}

function parseHex(hex: string): HexRgb {
  const n = parseInt(hex.slice(1), 16);
  return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 };
}

function mixHex(a: string, b: string, t: number): string {
  const u = Math.max(0, Math.min(1, t));
  const ca = parseHex(a);
  const cb = parseHex(b);
  const r = Math.round(ca.r + (cb.r - ca.r) * u);
  const g = Math.round(ca.g + (cb.g - ca.g) * u);
  const bl = Math.round(ca.b + (cb.b - ca.b) * u);
  return `rgb(${r}, ${g}, ${bl})`;
}

function smoothstep(x: number): number {
  const t = Math.max(0, Math.min(1, x));
  return t * t * (3 - 2 * t);
}

function decodeBase64(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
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

class LandingApp {
  private lang: Lang = 'zh';
  private counts: CatalogCounts = { ...DEFAULT_COUNTS };
  private engine: DeskPawEngine | null = null;
  private webglFailed = false;
  private cursorEnabled = true;
  private isCoarsePointer = window.matchMedia('(pointer: coarse)').matches;
  private reducedMotionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');
  private reducedMotion = this.reducedMotionQuery.matches;

  private activeIndex = 0;
  private lastAppliedThemeIndex = -1;
  private lastScrollY = -1;
  private smoothStageX = window.innerWidth * 0.5;
  private smoothStageY = window.innerHeight * 0.55;
  private smoothStageScale = 1.6;
  private stageLayoutReady = false;

  private rafId: number | null = null;
  private lastFrameMs = 0;
  private firstCharacterMs: number | null = null;
  private readonly bootStartMs = performance.now();
  private frameTimes: number[] = [];

  private readonly canvas = document.getElementById('pet-canvas') as HTMLCanvasElement;
  private readonly pointerDot = document.getElementById('pointer-dot') as HTMLDivElement;
  private readonly themeMeta = document.getElementById('theme-color-meta') as HTMLMetaElement;
  private readonly heroAnchor = document.getElementById('hero-stage-anchor') as HTMLDivElement;
  private readonly showcaseAnchor = document.getElementById('showcase-stage-anchor') as HTMLDivElement;
  private readonly showcaseTrack = document.getElementById('animals') as HTMLElement;
  private readonly showcaseTitle = document.getElementById('showcase-title') as HTMLHeadingElement;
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
  }

  async start(): Promise<void> {
    this.buildAnimalPills();
    this.applyLanguage();
    this.applyAnimalTheme(ANIMALS[0], ANIMALS[0], 0, 0);
    this.applyCursorClass();
    this.applyReducedMotionState();
    this.bindEvents();
    this.exposeDebug();

    try {
      if (window.__DESKPAW_INLINE_WASM_B64__) {
        await initWasm({ module_or_path: decodeBase64(window.__DESKPAW_INLINE_WASM_B64__) });
      } else {
        await initWasm({ module_or_path: './pkg/deskpaw_web_bg.wasm' });
      }

      const rawCatalog = JSON.parse(catalog_json()) as {
        character_count: number;
        outfit_count: number;
        idle_move_count: number;
        act_count: number;
      };
      this.counts = {
        characters: rawCatalog.character_count,
        outfits: rawCatalog.outfit_count,
        idleMoves: rawCatalog.idle_move_count,
        acts: rawCatalog.act_count,
      };
      this.applyLanguage();

      this.resizeCanvas();
      this.engine = await DeskPawEngine.create(this.canvas);
      this.engine.resize(window.innerWidth, window.innerHeight, window.devicePixelRatio || 1);
      this.engine.set_reduced_motion(this.reducedMotion);
      this.engine.set_cursor_enabled(this.cursorEnabled);
      this.updateShowcaseFromScroll(true);

      // Seed initial cursor pet gently beside top-right of hero stage so it's alive immediately.
      if (!this.isCoarsePointer) {
        const ix = Math.min(window.innerWidth - 96, window.innerWidth * 0.72);
        const iy = Math.max(120, window.innerHeight * 0.36);
        this.engine.pointer_move(ix, iy, false);
      }

      this.scheduleNextFrame();
    } catch (err) {
      console.warn('DeskPaw WebGL/WebGPU fallback activated:', err);
      this.activateFallback();
    }
  }

  private activateFallback(): void {
    this.webglFailed = true;
    this.cursorEnabled = false;
    this.heroFallbackImg.src = fallbackUrl(ANIMALS[0].id);
    this.showcaseFallbackImg.src = fallbackUrl(ANIMALS[this.activeIndex]?.id ?? ANIMALS[0].id);
    document.body.classList.add('webgl-fallback');
    this.applyCursorClass();
    this.cursorToggle.disabled = true;
    this.cursorToggle.setAttribute('aria-checked', 'false');
    this.applyLanguage();
    this.updateShowcaseFromScroll(true);
  }

  private buildAnimalPills(): void {
    this.animalPills.innerHTML = '';
    ANIMALS.forEach((animal, idx) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'animal-pill';
      btn.dataset.index = String(idx);
      btn.setAttribute('aria-current', idx === this.activeIndex ? 'true' : 'false');
      btn.classList.toggle('is-active', idx === this.activeIndex);
      btn.innerHTML = `<span class="pill-num">${animal.indexLabel}</span><span class="pill-name">${animal[this.lang].name}</span>`;
      btn.addEventListener('click', () => this.selectAnimal(idx));
      this.animalPills.appendChild(btn);
    });
  }

  private selectAnimal(index: number): void {
    const clamped = Math.max(0, Math.min(ANIMALS.length - 1, index));
    if (this.reducedMotion) {
      this.activeIndex = clamped;
      const animal = ANIMALS[clamped];
      this.applyAnimalTheme(animal, animal, 0, clamped);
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
    });

    this.hopBtn.addEventListener('click', () => {
      this.engine?.trigger_stage_hop();
    });

    window.addEventListener('resize', () => {
      this.resizeCanvas();
      this.engine?.resize(window.innerWidth, window.innerHeight, window.devicePixelRatio || 1);
      this.updateShowcaseFromScroll(true);
    });

    window.addEventListener(
      'scroll',
      () => {
        this.updateShowcaseFromScroll(false);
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
      this.updateShowcaseFromScroll(true);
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
        this.engine?.pointer_move(e.clientX, e.clientY, overText);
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
      this.engine?.pointer_move(e.clientX, e.clientY, this.isOverSelectableText(e.target));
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
      const el = document.getElementById(id);
      if (el) el.textContent = text;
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

    // Refresh pill names & active animal labels.
    this.animalPills.querySelectorAll<HTMLButtonElement>('.animal-pill').forEach((btn) => {
      const idx = Number(btn.dataset.index);
      const nameSpan = btn.querySelector('.pill-name');
      if (nameSpan && ANIMALS[idx]) {
        nameSpan.textContent = ANIMALS[idx][this.lang].name;
      }
    });

    this.updateAnimalCopy(this.activeIndex);
    this.updateNotices();
  }

  private updateAnimalCopy(index: number): void {
    const animal = ANIMALS[index] ?? ANIMALS[0];
    const loc = animal[this.lang];
    const t = COPY[this.lang];
    this.showcaseTitle.textContent = loc.poster;
    const setText = (id: string, text: string) => {
      const el = document.getElementById(id);
      if (el) el.textContent = text;
    };
    setText('showcase-counter', t.showcaseCounter(index + 1, ANIMALS.length, this.counts.characters));
    setText('animal-species', loc.species);
    setText('animal-move', loc.moveLabel);
    setText('animal-blurb', loc.blurb);
    if (this.webglFailed) {
      this.showcaseFallbackImg.src = fallbackUrl(animal.id);
    }
    this.showcaseFallbackImg.alt = loc.name;

    this.animalPills.querySelectorAll<HTMLButtonElement>('.animal-pill').forEach((btn) => {
      const isCurrent = Number(btn.dataset.index) === index;
      btn.setAttribute('aria-current', isCurrent ? 'true' : 'false');
      btn.classList.toggle('is-active', isCurrent);
    });
  }

  private applyAnimalTheme(from: AnimalChapter, to: AnimalChapter, mixT: number, activeIdx: number): void {
    const bg = mixHex(from.bg, to.bg, mixT);
    document.documentElement.style.setProperty('--stage-bg', bg);
    this.themeMeta.content = mixT < 0.5 ? from.bg : to.bg;

    if (this.lastAppliedThemeIndex !== activeIdx) {
      this.lastAppliedThemeIndex = activeIdx;
      const cur = ANIMALS[activeIdx] ?? ANIMALS[0];
      const root = document.documentElement.style;
      root.setProperty('--stage-display', cur.display);
      root.setProperty('--stage-ink', cur.ink);
      root.setProperty('--stage-ink-soft', cur.inkSoft);
      root.setProperty('--stage-pill-bg', cur.pillBg);
      root.setProperty('--stage-pill-fg', cur.pillFg);
      root.setProperty('--stage-shadow', cur.shadow);
      root.setProperty('--stage-chip-bg', cur.darkBg ? 'rgba(255, 255, 255, 0.16)' : 'rgba(255, 255, 255, 0.34)');
      root.setProperty('--stage-chip-border', cur.darkBg ? 'rgba(255, 255, 255, 0.42)' : 'rgba(7, 32, 61, 0.28)');
      this.updateAnimalCopy(activeIdx);
    }
  }

  private computeStageAnchor(): { visible: boolean; cx: number; feetY: number; scale: number } {
    const vh = window.innerHeight || 1;
    const heroRect = this.heroAnchor.getBoundingClientRect();
    const showRect = this.showcaseAnchor.getBoundingClientRect();
    const trackRect = this.showcaseTrack.getBoundingClientRect();

    // Pick whichever stage anchor is currently occupying the viewport cleanly.
    const inShowcase = trackRect.top <= vh * 0.45 && trackRect.bottom > vh * 0.12;
    const rect = inShowcase ? showRect : heroRect;
    const visible = rect.bottom > -40 && rect.top < vh + 40;
    const cx = rect.left + rect.width * 0.5;
    // Feet sit around 76% down inside the 12:11 stage anchor box.
    const feetY = rect.top + rect.height * 0.76;
    const scale = Math.max(0.85, Math.min(2.65, rect.width / 160));
    return { visible, cx, feetY, scale };
  }

  private updateShowcaseFromScroll(immediate: boolean): void {
    if (this.reducedMotion) {
      const animal = ANIMALS[this.activeIndex];
      this.applyAnimalTheme(animal, animal, 0, this.activeIndex);
      this.showcaseTitle.style.opacity = '1';
      this.showcaseTitle.style.transform = 'none';
      this.engine?.set_showcase_state(animal.id, '', 0, 0, animal.heading);
      return;
    }

    const vh = window.innerHeight || 1;
    const trackRect = this.showcaseTrack.getBoundingClientRect();
    const scrollable = Math.max(1, this.showcaseTrack.offsetHeight - vh);
    const scrolledInTrack = Math.max(0, Math.min(scrollable, -trackRect.top));
    const progress = (scrolledInTrack / scrollable) * (ANIMALS.length - 1);

    const lo = Math.min(ANIMALS.length - 2, Math.max(0, Math.floor(progress)));
    const hi = Math.min(ANIMALS.length - 1, lo + 1);
    const frac = Math.max(0, Math.min(1, progress - lo));

    // Smooth color interpolation across transition window [0.28, 0.72]
    const colorT = smoothstep((frac - 0.28) / 0.44);
    const activeIdx = frac < 0.5 ? lo : hi;
    this.activeIndex = activeIdx;
    this.applyAnimalTheme(ANIMALS[lo], ANIMALS[hi], colorT, activeIdx);

    // Reversible spin + hop arc centered at frac = 0.50 (scroll down or up smoothly reverses!)
    let spin = 0;
    let hop = 0;
    let titleOpacity = 1;
    let titleShift = 0;
    if (frac > 0.26 && frac < 0.5) {
      const u = (frac - 0.26) / 0.24;
      spin = smoothstep(u) * Math.PI;
      hop = Math.sin(u * Math.PI * 0.5);
      titleOpacity = 1 - smoothstep(u) * 0.85;
      titleShift = -smoothstep(u) * 28;
    } else if (frac >= 0.5 && frac < 0.74) {
      const v = (frac - 0.5) / 0.24;
      spin = -(1 - smoothstep(v)) * Math.PI;
      hop = Math.cos(v * Math.PI * 0.5);
      titleOpacity = 0.15 + smoothstep(v) * 0.85;
      titleShift = (1 - smoothstep(v)) * 28;
    }

    this.showcaseTitle.style.opacity = String(titleOpacity);
    this.showcaseTitle.style.transform = `translate3d(0, ${titleShift.toFixed(1)}px, 0)`;

    const active = ANIMALS[activeIdx];
    this.engine?.set_showcase_state(active.id, active.idleMove, spin, hop, active.heading);

    if (immediate) {
      const layout = this.computeStageAnchor();
      this.smoothStageX = layout.cx;
      this.smoothStageY = layout.feetY;
      this.smoothStageScale = layout.scale;
      this.stageLayoutReady = true;
      this.engine?.set_stage_layout(layout.visible, layout.cx, layout.feetY, layout.scale);
    }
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

    if (window.scrollY !== this.lastScrollY) {
      this.lastScrollY = window.scrollY;
      this.updateShowcaseFromScroll(false);
    }

    // Track stage anchor smoothly so scrolling between Hero and Animal Showcase never jumps.
    const target = this.computeStageAnchor();
    if (!this.stageLayoutReady || this.reducedMotion) {
      this.smoothStageX = target.cx;
      this.smoothStageY = target.feetY;
      this.smoothStageScale = target.scale;
      this.stageLayoutReady = true;
    } else {
      const k = 1 - Math.exp(-22 * dt);
      this.smoothStageX += (target.cx - this.smoothStageX) * k;
      this.smoothStageY += (target.feetY - this.smoothStageY) * k;
      this.smoothStageScale += (target.scale - this.smoothStageScale) * k;
    }
    this.engine.set_stage_layout(target.visible, this.smoothStageX, this.smoothStageY, this.smoothStageScale);

    const frameStart = performance.now();
    const ok = this.engine.frame(dt);
    const frameDur = performance.now() - frameStart;
    this.frameTimes.push(frameDur);
    if (this.frameTimes.length > 240) this.frameTimes.shift();
    if (ok && this.firstCharacterMs === null) {
      this.firstCharacterMs = Math.round(performance.now() - this.bootStartMs);
    }

    this.rafId = requestAnimationFrame(this.tick);
  };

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
        firstCharacterMs: this.firstCharacterMs,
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
