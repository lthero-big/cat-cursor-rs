import initWasm, { DeskPawEngine, catalog_json } from './pkg/deskpaw_web.js';
import { ANIMALS, COPY, DEFAULT_COUNTS, type AnimalChapter, type CatalogCounts, type Lang } from './data';

declare global {
  interface Window {
    __DESKPAW_INLINE_WASM_B64__?: string;
    __DESKPAW_FALLBACKS__?: Record<string, string>;
    __DESKPAW_DEBUG__?: () => Record<string, unknown>;
  }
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

/** Nearest lively side-profile heading in the front hemisphere (never turns back-facing). */
function sideProfileHeading(baseHeading: number): number {
  return baseHeading > -Math.PI * 0.5 ? -0.38 : -Math.PI + 0.38;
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

  /** Single source of truth for the active animal index (title, blurb, counter, active pill, stage & cursor pet). */
  private activeIndex = 0;
  private lastScrollY = -1;
  private smoothStageX = window.innerWidth * 0.5;
  private smoothStageY = window.innerHeight * 0.55;
  private smoothStageScale = 1.8;
  private stageLayoutReady = false;

  private rafId: number | null = null;
  private lastFrameMs = 0;
  private firstCharacterMs: number | null = null;
  private readonly bootStartMs = performance.now();
  private frameTimes: number[] = [];

  private readonly canvas = document.getElementById('pet-canvas') as HTMLCanvasElement;
  private readonly backdropWipe = document.getElementById('color-backdrop-wipe') as HTMLDivElement;
  private readonly pointerDot = document.getElementById('pointer-dot') as HTMLDivElement;
  private readonly themeMeta = document.getElementById('theme-color-meta') as HTMLMetaElement;
  private readonly topBar = document.querySelector('.top-bar') as HTMLElement;
  private readonly heroAnchor = document.getElementById('hero-stage-anchor') as HTMLDivElement;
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
  }

  async start(): Promise<void> {
    this.buildAnimalPills();
    this.applyLanguage();
    this.applyWipeState(0, 0, 0, 0);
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

      // Seed initial cursor pet beside top-right of hero stage so it's alive immediately.
      if (!this.isCoarsePointer) {
        const ix = Math.min(window.innerWidth - 96, window.innerWidth * 0.74);
        const iy = Math.max(110, window.innerHeight * 0.36);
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
      this.updateShowcaseFromScroll(false);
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
        this.lastScrollY = window.scrollY;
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
        // Shrink gently when hovering text or buttons so button labels stay crystal clear while pet stays visible above.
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

  /**
   * Single source of truth: atomically updates active index, counter, metadata, blurb,
   * fallback image, and highlighted pill button so title & pill can NEVER desync.
   */
  private syncActiveAnimalUi(index: number): void {
    this.activeIndex = index;
    const animal = ANIMALS[index] ?? ANIMALS[0];
    const loc = animal[this.lang];
    const t = COPY[this.lang];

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

  /**
   * Applies crisp dual-layer circular color-block wipe expanding outward from under the pet's feet.
   * Zero RGB color mixing => zero muddy gray/brown mid-tones, 100% WCAG AA contrast at every scroll position.
   */
  private applyWipeState(loIdx: number, hiIdx: number, wipeT: number, activeIdx: number): void {
    const lo: AnimalChapter = ANIMALS[loIdx] ?? ANIMALS[0];
    const hi: AnimalChapter = ANIMALS[hiIdx] ?? lo;
    const active: AnimalChapter = ANIMALS[activeIdx] ?? lo;

    const root = document.documentElement.style;
    root.setProperty('--stage-bg', lo.bg);
    root.setProperty('--stage-wipe-bg', hi.bg);
    root.setProperty('--stage-display', lo.display);
    root.setProperty('--stage-wipe-display', hi.display);

    // Base giant title shows outgoing animal on lo.bg; wipe layer reveals incoming animal on hi.bg inside exact same circle.
    this.showcaseTitle.textContent = lo[this.lang].poster;
    this.showcaseTitleWipe.textContent = hi[this.lang].poster;

    const vw = window.innerWidth || 1;
    const vh = window.innerHeight || 1;
    const stage = this.computeStageAnchor();
    const cx = stage.cx;
    const cy = stage.feetY;
    const maxR = Math.hypot(Math.max(cx, vw - cx), Math.max(cy, vh - cy)) + 16;
    const r = wipeT <= 0.001 ? 0 : wipeT >= 0.999 ? maxR : wipeT * maxR;

    if (r <= 0.5 || loIdx === hiIdx) {
      this.backdropWipe.style.clipPath = `circle(0px at ${cx.toFixed(1)}px ${cy.toFixed(1)}px)`;
      this.showcaseTitleWipe.style.clipPath = 'circle(0px at 50% 50%)';
      this.showcaseTitle.style.maskImage = 'none';
      this.showcaseTitle.style.webkitMaskImage = 'none';
    } else {
      this.backdropWipe.style.clipPath = `circle(${r.toFixed(1)}px at ${cx.toFixed(1)}px ${cy.toFixed(1)}px)`;
      const wrapRect = this.showcaseStageWrap.getBoundingClientRect();
      const localX = cx - wrapRect.left;
      const localY = cy - wrapRect.top;
      this.showcaseTitleWipe.style.clipPath = `circle(${r.toFixed(1)}px at ${localX.toFixed(1)}px ${localY.toFixed(1)}px)`;
      const cutout = `radial-gradient(circle at ${localX.toFixed(1)}px ${localY.toFixed(1)}px, transparent ${r.toFixed(1)}px, #000 ${r.toFixed(1)}px)`;
      this.showcaseTitle.style.maskImage = cutout;
      this.showcaseTitle.style.webkitMaskImage = cutout;
    }

    // Match top eyebrow ink to whichever crisp color block is currently behind the top corners!
    const topRect = this.showcaseTop.getBoundingClientRect();
    const distToTopEdge = Math.hypot(Math.max(cx - topRect.left, topRect.right - cx) * 0.72, Math.max(0, cy - (topRect.top + topRect.height * 0.5)));
    const topTheme = r >= distToTopEdge && loIdx !== hiIdx ? hi : lo;
    this.showcaseTop.style.setProperty('--stage-ink', topTheme.ink);

    // Match main UI / bottom blurb ink to whichever crisp color block is currently behind the bottom text!
    const bottomTheme = r >= vh * 0.28 && loIdx !== hiIdx ? hi : lo;
    root.setProperty('--stage-ink', bottomTheme.ink);
    root.setProperty('--stage-ink-soft', bottomTheme.inkSoft);
    root.setProperty('--stage-pill-bg', active.pillBg);
    root.setProperty('--stage-pill-fg', active.pillFg);
    root.setProperty('--stage-shadow', active.shadow);
    root.setProperty('--stage-chip-bg', bottomTheme.darkBg ? 'rgba(255, 255, 255, 0.16)' : 'rgba(255, 255, 255, 0.34)');
    root.setProperty('--stage-chip-border', bottomTheme.darkBg ? 'rgba(255, 255, 255, 0.42)' : 'rgba(7, 32, 61, 0.28)');

    this.themeMeta.content = topTheme.bg;
    this.syncActiveAnimalUi(activeIdx);
  }

  private computeStageAnchor(): { visible: boolean; cx: number; feetY: number; scale: number; clipTop: number } {
    const vh = window.innerHeight || 1;
    const heroRect = this.heroAnchor.getBoundingClientRect();
    const showRect = this.showcaseAnchor.getBoundingClientRect();
    const trackRect = this.showcaseTrack.getBoundingClientRect();

    const inShowcase = trackRect.top <= vh * 0.45 && trackRect.bottom > vh * 0.12;
    const rect = inShowcase ? showRect : heroRect;
    const visible = rect.bottom > -40 && rect.top < vh + 40;
    const cx = rect.left + rect.width * 0.5;
    const feetY = rect.top + rect.height * 0.76;
    // Scale proportionally with stage anchor box (scales up heroically on 1920x1080, stays compact on 1366x650 & 360px).
    const scale = Math.max(0.85, Math.min(3.6, rect.width / 138));
    // Clip only the stage pet beneath the top bar when it scrolls out the top (e.g. entering footer);
    // cursor pet is NOT clipped so it remains 100% visible above all buttons & top bar.
    const topBarBottom = this.topBar ? this.topBar.getBoundingClientRect().bottom + 4 : 0;
    const clipTop = rect.top < topBarBottom ? topBarBottom : 0;
    return { visible, cx, feetY, scale, clipTop };
  }

  private updateShowcaseFromScroll(immediate: boolean): void {
    if (this.reducedMotion) {
      const animal = ANIMALS[this.activeIndex];
      this.applyWipeState(this.activeIndex, this.activeIndex, 0, this.activeIndex);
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

    // Circular color-block wipe expands smoothly from pet's feet over [0.18, 0.82] (100% reversible!).
    const wipeT = smoothstep((frac - 0.18) / 0.64);
    const activeIdx = frac < 0.5 ? lo : hi;
    this.applyWipeState(lo, hi, wipeT, activeIdx);

    // Lively side-profile leap handoff centered at frac = 0.50:
    // Animal turns gently toward its nearest side profile (NEVER back-facing!) while leaping up,
    // swaps cleanly at the peak of the leap as the color wipe bursts out beneath its paws, and lands smoothly.
    let transitionYaw = 0;
    let hop = 0;
    const active = ANIMALS[activeIdx];
    if (frac > 0.22 && frac < 0.5) {
      const u = (frac - 0.22) / 0.28;
      const side = sideProfileHeading(ANIMALS[lo].heading);
      transitionYaw = (side - ANIMALS[lo].heading) * smoothstep(u);
      hop = Math.sin(u * Math.PI * 0.5);
    } else if (frac >= 0.5 && frac < 0.78) {
      const v = (frac - 0.5) / 0.28;
      const side = sideProfileHeading(ANIMALS[hi].heading);
      transitionYaw = (side - ANIMALS[hi].heading) * (1 - smoothstep(v));
      hop = Math.cos(v * Math.PI * 0.5);
    }

    this.engine?.set_showcase_state(active.id, active.idleMove, transitionYaw, hop, active.heading);

    if (immediate) {
      const layout = this.computeStageAnchor();
      this.smoothStageX = layout.cx;
      this.smoothStageY = layout.feetY;
      this.smoothStageScale = layout.scale;
      this.stageLayoutReady = true;
      this.engine?.set_stage_layout(layout.visible, layout.cx, layout.feetY, layout.scale, layout.clipTop);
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
    this.engine.set_stage_layout(target.visible, this.smoothStageX, this.smoothStageY, this.smoothStageScale, target.clipTop);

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
