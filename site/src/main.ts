import {
  COPY,
  DEFAULT_COUNTS,
  IDLE_MOVES,
  SECTION_RANGES,
  STAGE_BEATS,
  type CatalogCounts,
  type Lang,
  type StageBeat,
  type StageSection,
} from './data';
import {
  createCursorFollowState,
  stepCursorFollow,
} from './cursor-follow';
import { FootprintPool, PlaygroundFx, type TrackStyle } from './fx';
import { PetSprite, SpriteStore, resolvePetSheetId } from './sprites';

interface ThumbManifest {
  cell: number;
  cols: number;
  rows: number;
  width: number;
  height: number;
  file: string;
  entries: Record<string, [number, number]>;
}

const $ = <T extends HTMLElement = HTMLElement>(id: string): T => {
  const el = document.getElementById(id);
  if (!el) throw new Error(`Missing #${id}`);
  return el as T;
};

const clamp = (v: number, lo: number, hi: number): number => (v < lo ? lo : v > hi ? hi : v);
const lerp = (a: number, b: number, t: number): number => a + (b - a) * t;

// ── DOM References ───────────────────────────────────────────────────────────
const rootHtml = document.documentElement;
const themeColorMeta = $<HTMLMetaElement>('theme-color-meta');
const colorBackdrop = $('color-backdrop');
const colorBackdropWipe = $('color-backdrop-wipe');
const printsLayer = $('prints-layer');
const stagePetBox = $('stage-pet-box');
const stagePetElA = $('stage-pet-a');
const stagePetElB = $('stage-pet-b');
const cursorPetEl = $('cursor-pet');
const pointerDot = $('pointer-dot');

const brandText = $('brand-text');
const navAnimals = $<HTMLButtonElement>('nav-animals');
const navOutfits = $<HTMLButtonElement>('nav-outfits');
const navActions = $<HTMLButtonElement>('nav-actions');
const navPlayground = $<HTMLAnchorElement>('nav-playground');
const navDetails = $<HTMLAnchorElement>('nav-details');
const cursorToggleBtn = $<HTMLButtonElement>('cursor-toggle');
const cursorToggleText = $('cursor-toggle-text');
const langToggleBtn = $<HTMLButtonElement>('lang-toggle');

const heroSection = $('hero');
const heroEyebrow = $('hero-eyebrow');
const heroLine1 = $('hero-line-1');
const heroLine2 = $('hero-line-2');
const heroLine3 = $('hero-line-3');
const heroLead = $('hero-lead');
const heroStageAnchor = $('hero-stage-anchor');
const downloadBtnText = $('download-btn-text');
const downloadNote = $('download-note');
const exploreBtnText = $('explore-btn-text');
const playgroundJumpText = $('playground-jump-text');
const modeNotice = $('mode-notice');

const showcaseTrack = $('animals');
const showcaseSticky = showcaseTrack.querySelector<HTMLElement>('.showcase-sticky')!;
const showcaseEyebrow = $('showcase-eyebrow');
const showcaseCounter = $('showcase-counter');
const showcaseTitle = $('showcase-title');
const showcaseTitleWipe = $('showcase-title-wipe');
const showcaseStageAnchor = $('showcase-stage-anchor');
const animalSpecies = $('animal-species');
const animalMove = $('animal-move');
const hopBtn = $<HTMLButtonElement>('hop-btn');
const hopBtnText = $('hop-btn-text');
const trackSwitcher = $('track-switcher');
const animalBlurb = $('animal-blurb');
const animalPills = $('animal-pills');
const showcaseHint = $('showcase-hint');

const playgroundSection = $('playground');
const pgEyebrow = $('pg-eyebrow');
const pgTitle = $('pg-title');
const pgLead = $('pg-lead');
const pgArena = $('pg-arena');
const pgFxCanvas = $<HTMLCanvasElement>('pg-fx-canvas');
const pgPetEl = $('pg-pet');
const pgSyncText = $('pg-sync-text');
const pgActivePetName = $('pg-active-pet-name');
const pgArenaHint = $('pg-arena-hint');
const pgFeedBtn = $<HTMLButtonElement>('pg-feed-btn');
const pgBallBtn = $<HTMLButtonElement>('pg-ball-btn');
const pgRandomBtn = $<HTMLButtonElement>('pg-random-btn');
const pgClearBtn = $<HTMLButtonElement>('pg-clear-btn');
const pgMovesLabel = $('pg-moves-label');
const pgMovesList = $('pg-moves-list');
const tabAnimals = $<HTMLButtonElement>('tab-animals');
const tabLooks = $<HTMLButtonElement>('tab-looks');
const tabCoat = $<HTMLButtonElement>('tab-coat');
const panelAnimals = $('panel-animals');
const panelLooks = $('panel-looks');
const panelCoat = $('panel-coat');
const pgAnimalGrid = $('pg-animal-grid');
const pgLookGrid = $('pg-look-grid');
const pgCoatGrid = $('pg-coat-grid');
const pgAnimalsNote = $('pg-animals-note');
const pgLooksNote = $('pg-looks-note');
const pgCoatsNote = $('pg-coats-note');

const featuresEyebrow = $('features-eyebrow');
const featuresTitle = $('features-title');
const featureGrid = $('feature-grid');
const privacyEyebrow = $('privacy-eyebrow');
const privacyTitle = $('privacy-title');
const privacyGrid = $('privacy-grid');
const sysEyebrow = $('sys-eyebrow');
const sysTitle = $('sys-title');
const sysList = $('sys-list');
const downloadCardTitle = $('download-card-title');
const downloadCardBody = $('download-card-body');
const endingDownloadBtnText = $('ending-download-btn-text');
const endingRepoLink = $<HTMLAnchorElement>('ending-repo-link');
const faqEyebrow = $('faq-eyebrow');
const faqTitle = $('faq-title');
const faqList = $('faq-list');

const footerTitle = $('footer-title');
const footerStats = $('footer-stats');
const footerPrivacy = $('footer-privacy');
const footerNoticeHeading = $('footer-notice-heading');
const footerNoticeBody = $('footer-notice-body');
const footerLicenseHeading = $('footer-license-heading');
const footerLicenseBody = $('footer-license-body');
const footerAudioHeading = $('footer-audio-heading');
const footerAudioBody = $('footer-audio-body');
const footerFontsHeading = $('footer-fonts-heading');
const footerFontsBody = $('footer-fonts-body');
const footerRepoLink = $<HTMLAnchorElement>('footer-repo-link');

// ── State ────────────────────────────────────────────────────────────────────
const bootStart = performance.now();
const urlParams = new URLSearchParams(window.location.search);
const debugOverlayEnabled = urlParams.has('debug');

let lang: Lang = urlParams.get('lang') === 'en' ? 'en' : 'zh';
let counts: CatalogCounts = { ...DEFAULT_COUNTS };
let reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
const finePointer = window.matchMedia('(hover: hover) and (pointer: fine)').matches;

let store: SpriteStore | null = null;
let stagePetA: PetSprite | null = null;
let stagePetB: PetSprite | null = null;
let cursorPet: PetSprite | null = null;
let pgPet: PetSprite | null = null;
let pgFx: PlaygroundFx | null = null;
const footprints = new FootprintPool(printsLayer);

let firstPetReadyMs: number | null = null;
let firstDressUpMs: number | null = null;

// Scroll / Stage state
let activeBeatIndex = 0;
let activeSection: StageSection = 'animals';
let activeTopNav: 'animals' | 'outfits' | 'actions' | 'playground' | 'details' = 'animals';
let stageProgress = 0;
let stageVisible = true;
let lastRenderedBeatIdx = -1;
let lastRenderedSection: StageSection | null = null;
let lastAppliedBg = '';
let lastWipeBg = '';
let lastWipePct = -1;
let lastStageBoxX = -9999;
let lastStageBoxY = -9999;
let lastStageBoxW = 0;
let lastStageBoxH = 0;

// Cached layout geometry (updated ONLY on resize/scroll-boundary, zero per-frame layout reads during idle!)
let heroTop = 0;
let trackTop = 800;
let trackSpan = 8000;
let pgTop = 9000;
let detailsTop = 10000;
let heroAnchorRect = { x: 0, y: 0, w: 340, h: 325 };
let showcaseAnchorRect = { x: 0, y: 0, w: 360, h: 344 };
let pgArenaW = 540;
let pgArenaH = 380;

// Stage animation state
let idleTick = 0;
let stageHopT = 0; // > 0 when user clicked "Hop!"
let stagePatrolPhase = 0;
let stagePatrolLastPrintX = 0;

// Cursor pet state
let cursorEnabled = true;
let cursorSheetId = 'marmalade__default';
let cursorPrintShape = 'cat';
let pointerX = Math.round(window.innerWidth * 0.62);
let pointerY = Math.round(window.innerHeight * 0.44);
let pointerSeen = false;
const cursorFollow = createCursorFollowState(pointerX - 48, pointerY + 14);
let cursorVisible = false;

// Playground state
let pgVisible = false;
let pgInteracted = false;
let pgPetId = 'marmalade';
let pgLookId = 'default';
let pgCoatId = 'default';
let pgTab: 'animals' | 'looks' | 'coat' = 'animals';

let pgX = 240;
let pgY = 200;
let pgTargetX = 240;
let pgTargetY = 200;
let pgFlip: 1 | -1 = 1;
let pgLastFlipMs = -1000;
let pgGoingUp = false;
let pgGaitAccum = 0;
let pgMoveMode: '' | 'sway' | 'pounce' | 'nod' | 'hop' | 'spin' | 'loaf' = '';
let pgMoveTimer = 0;

const pgFood = {
  present: false,
  x: 0,
  y: 0,
  age: 0,
  eatingT: null as number | null,
};

const pgBall = {
  present: false,
  x: 0,
  y: 0,
  vx: 0,
  vy: 0,
  spin: 0,
  grabbed: false,
  dragLastX: 0,
  dragLastY: 0,
  dragLastT: 0,
};

// Thumbnail atlas state (lazy-loaded near Playground)
let thumbManifest: ThumbManifest | null = null;
let thumbAtlasUrl: string | null = null;
let thumbLoading = false;

// Event-driven Scheduler state (ZERO 60fps rAF when stationary!)
let rafId = 0;
let lastRafTs = 0;
let activeUntilMs = 0;
let idleIntervalId = 0;
let scrollDirty = false;
let pendingScrollRaf = 0;
let lastScrollTs = 0;
let pgPrefetchTimer = 0;

function syncShowcaseAnchor(): void {
  const sa = showcaseStageAnchor.getBoundingClientRect();
  const stickyTop = showcaseSticky.getBoundingClientRect().top;
  showcaseAnchorRect = {
    x: sa.left,
    y: sa.top - stickyTop,
    w: Math.max(200, sa.width),
    h: Math.max(191, sa.height),
  };
}

function positionStageBox(bx: number, by: number, bw: number, bh: number): void {
  const rx = Math.round(bx);
  const ry = Math.round(by);
  const rw = Math.round(bw);
  const rh = Math.round(bh);
  if (rw !== lastStageBoxW || rh !== lastStageBoxH) {
    lastStageBoxW = rw;
    lastStageBoxH = rh;
    stagePetBox.style.width = `${rw}px`;
    stagePetBox.style.height = `${rh}px`;
  }
  if (rx !== lastStageBoxX || ry !== lastStageBoxY) {
    lastStageBoxX = rx;
    lastStageBoxY = ry;
    stagePetBox.style.transform = `translate3d(${rx}px, ${ry}px, 0)`;
  }
}

// ── Layout & Geometry Measurement (never called inside idle!) ────────────────
function measureLayout(): void {
  const scrollY = window.scrollY;
  const hRect = heroSection.getBoundingClientRect();
  heroTop = hRect.top + scrollY;

  const tRect = showcaseTrack.getBoundingClientRect();
  trackTop = tRect.top + scrollY;
  trackSpan = Math.max(1, tRect.height - window.innerHeight);

  pgTop = playgroundSection.getBoundingClientRect().top + scrollY;
  detailsTop = $('details').getBoundingClientRect().top + scrollY;

  const ha = heroStageAnchor.getBoundingClientRect();
  // Store hero anchor relative to document Y so scrolling shifts it cleanly without DOM reads
  heroAnchorRect = {
    x: ha.left,
    y: ha.top + scrollY,
    w: Math.max(180, ha.width),
    h: Math.max(172, ha.height),
  };

  // Showcase anchor is inside position: sticky (top: 0), so its viewport Y is fixed when pinned!
  syncShowcaseAnchor();

  const ar = pgArena.getBoundingClientRect();
  if (ar.width > 0 && ar.height > 0) {
    pgArenaW = ar.width;
    pgArenaH = ar.height;
    pgFx?.resize(pgArenaW, pgArenaH, window.devicePixelRatio || 1);
    pgX = clamp(pgX, 86, Math.max(86, pgArenaW - 86));
    pgY = clamp(pgY, 118, Math.max(118, pgArenaH - 96));
    pgTargetX = clamp(pgTargetX, 86, Math.max(86, pgArenaW - 86));
    pgTargetY = clamp(pgTargetY, 118, Math.max(118, pgArenaH - 96));
  }
}

// ── Theme & Copy Sync ────────────────────────────────────────────────────────
// Scope `--stage-*` CSS variables to `#color-backdrop` and `.showcase-sticky` ONLY
// (never mutate `document.documentElement.style` during scroll — avoids full-page style recalc!).
function applyBeatTheme(beat: StageBeat): void {
  if (lastAppliedBg !== beat.bg) {
    lastAppliedBg = beat.bg;
    colorBackdrop.style.backgroundColor = beat.bg;
    const s = showcaseSticky.style;
    s.setProperty('--stage-bg', beat.bg);
    s.setProperty('--stage-display', beat.display);
    s.setProperty('--stage-ink', beat.ink);
    s.setProperty('--stage-ink-soft', beat.inkSoft);
    s.setProperty('--stage-pill-bg', beat.pillBg);
    s.setProperty('--stage-pill-fg', beat.pillFg);
    s.setProperty('--stage-shadow', beat.shadow);
    s.setProperty('--stage-chip-bg', beat.darkBg ? 'rgba(255, 255, 255, 0.16)' : 'rgba(255, 255, 255, 0.28)');
    s.setProperty('--stage-chip-border', beat.darkBg ? 'rgba(255, 255, 255, 0.34)' : 'rgba(7, 32, 61, 0.28)');
    themeColorMeta.content = beat.bg;
  }
}

function setWipeLayer(nextBeat: StageBeat | null, progress: number): void {
  if (!nextBeat || progress <= 0.002) {
    if (lastWipePct !== 100) {
      lastWipePct = 100;
      colorBackdropWipe.style.visibility = 'hidden';
      colorBackdropWipe.style.transform = 'translate3d(0, 100%, 0)';
      showcaseTitleWipe.style.opacity = '0';
      showcaseTitle.style.opacity = '1';
      showcaseTitle.style.transform = 'translate3d(0, 0, 0)';
    }
    return;
  }
  if (lastWipePct === 100) {
    colorBackdropWipe.style.visibility = 'visible';
  }
  if (lastWipeBg !== nextBeat.bg) {
    lastWipeBg = nextBeat.bg;
    colorBackdropWipe.style.backgroundColor = nextBeat.bg;
    showcaseTitleWipe.style.color = nextBeat.display;
  }
  const pct = Number(((1 - progress) * 100).toFixed(2));
  if (pct !== lastWipePct) {
    lastWipePct = pct;
    colorBackdropWipe.style.transform = `translate3d(0, ${pct}%, 0)`;
    const nextText = nextBeat[lang].poster;
    if (showcaseTitleWipe.textContent !== nextText) {
      showcaseTitleWipe.textContent = nextText;
    }
    showcaseTitleWipe.style.opacity = progress.toFixed(3);
    showcaseTitleWipe.style.transform = `translate3d(0, ${((1 - progress) * 26).toFixed(1)}px, 0)`;
    showcaseTitle.style.opacity = (1 - progress).toFixed(3);
    showcaseTitle.style.transform = `translate3d(0, ${(-progress * 22).toFixed(1)}px, 0)`;
  }
}

function renderSectionPills(section: StageSection): void {
  const { start, end } = SECTION_RANGES[section];
  animalPills.innerHTML = '';
  for (let i = start; i <= end; i++) {
    const b = STAGE_BEATS[i];
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'animal-pill';
    btn.dataset.beatIndex = String(i);
    if (i === activeBeatIndex) {
      btn.classList.add('is-active');
      btn.setAttribute('aria-current', 'true');
    }
    btn.innerHTML = `<span class="pill-num">${b.indexLabel}</span><span>${b[lang].name}</span>`;
    btn.addEventListener('click', () => jumpToBeat(i));
    animalPills.appendChild(btn);
  }
  lastRenderedSection = section;
}

function syncBeatCopy(idx: number, force = false): void {
  if (!force && idx === lastRenderedBeatIdx) return;
  lastRenderedBeatIdx = idx;
  const beat = STAGE_BEATS[idx];
  const copy = COPY[lang];
  activeSection = beat.section;
  applyBeatTheme(beat);

  const range = SECTION_RANGES[beat.section];
  const cur = idx - range.start + 1;
  const total = range.end - range.start + 1;

  showcaseEyebrow.textContent = copy.sectionEyebrows[beat.section];
  if (beat.section === 'animals') {
    showcaseCounter.textContent = copy.sectionCounters.animals(cur, total, counts.characters);
  } else if (beat.section === 'outfits') {
    showcaseCounter.textContent = copy.sectionCounters.outfits(cur, total, counts.outfits);
  } else {
    showcaseCounter.textContent = copy.sectionCounters.actions(cur, total, counts.idleMoves);
  }

  showcaseTitle.textContent = beat[lang].poster;
  animalSpecies.textContent = beat[lang].chip1;
  animalMove.textContent = beat[lang].chip2;
  animalBlurb.textContent = beat[lang].blurb;
  showcaseHint.textContent = reducedMotion ? copy.sectionHintReduced : copy.sectionHints[beat.section];

  const isPrintsBeat = Boolean(beat.patrol);
  trackSwitcher.hidden = !isPrintsBeat;
  if (!isPrintsBeat) {
    footprints.clearStagePrints();
  }

  if (lastRenderedSection !== beat.section || force) {
    renderSectionPills(beat.section);
  } else {
    for (const btn of animalPills.querySelectorAll<HTMLButtonElement>('.animal-pill')) {
      const isActive = Number(btn.dataset.beatIndex) === idx;
      btn.classList.toggle('is-active', isActive);
      if (isActive) btn.setAttribute('aria-current', 'true');
      else btn.removeAttribute('aria-current');
    }
  }

  // Sync cursor pet appearance to the Showcase unless the user has customized Playground directly
  if (!pgInteracted) {
    setCursorAppearance(beat.cursorSheetId, beat.printShape);
  }

  // Prefetch upcoming 2 beats & previous beat lazily in background
  if (store) {
    const prefetch: string[] = [];
    for (const offset of [1, 2, -1]) {
      const n = STAGE_BEATS[idx + offset];
      if (n) {
        prefetch.push(n.stageSheetId);
        if (n.cursorSheetId !== n.stageSheetId) prefetch.push(n.cursorSheetId);
      }
    }
    store.prefetchIdle(prefetch);
  }

  if (beat.section === 'outfits' && firstDressUpMs === null) {
    firstDressUpMs = Math.round(performance.now() - bootStart);
  }

  // Re-measure .showcase-anchor AFTER text & #track-switcher change so narrow screens
  // (e.g. 360x780 jumping between beats with different blurb line counts) have 0px pet offset.
  syncShowcaseAnchor();
  const scrollY = window.scrollY;
  const inHeroNow = scrollY < trackTop - window.innerHeight * 0.12;
  if (stageVisible && !inHeroNow) {
    let by = showcaseAnchorRect.y;
    if (reducedMotion) {
      by = showcaseStageAnchor.getBoundingClientRect().top;
    } else if (scrollY > trackTop + trackSpan) {
      by = showcaseAnchorRect.y - (scrollY - (trackTop + trackSpan));
    }
    positionStageBox(showcaseAnchorRect.x, by, showcaseAnchorRect.w, showcaseAnchorRect.h);
  }
}

function updateTopNavHighlight(next: typeof activeTopNav): void {
  if (next === activeTopNav) return;
  activeTopNav = next;
  navAnimals.classList.toggle('is-active', next === 'animals');
  navOutfits.classList.toggle('is-active', next === 'outfits');
  navActions.classList.toggle('is-active', next === 'actions');
  navPlayground.classList.toggle('is-active', next === 'playground');
  navDetails.classList.toggle('is-active', next === 'details');
}

function renderEndingAndCopy(): void {
  const c = COPY[lang];
  rootHtml.lang = lang === 'zh' ? 'zh-CN' : 'en';
  rootHtml.dataset.lang = lang;
  document.title = c.pageTitle;

  brandText.textContent = c.brand;
  navAnimals.textContent = c.navAnimals;
  navOutfits.textContent = c.navOutfits;
  navActions.textContent = c.navActions;
  navPlayground.textContent = c.navPlayground;
  navDetails.textContent = c.navDetails;
  cursorToggleText.textContent = cursorEnabled ? c.cursorOn : c.cursorOff;
  cursorToggleBtn.setAttribute('aria-label', c.cursorLabel);
  langToggleBtn.textContent = c.langSwitch;

  heroEyebrow.textContent = c.heroEyebrow;
  heroLine1.textContent = c.heroLines[0];
  heroLine2.textContent = c.heroLines[1];
  heroLine3.textContent = c.heroLines[2];
  heroLead.textContent = c.heroLead(counts);
  downloadBtnText.textContent = c.downloadSoon;
  downloadNote.textContent = c.downloadNote;
  exploreBtnText.textContent = c.exploreBtn;
  playgroundJumpText.textContent = c.playgroundJumpBtn;

  if (reducedMotion) {
    modeNotice.textContent = c.reducedNotice;
    modeNotice.hidden = false;
  } else {
    modeNotice.hidden = true;
  }

  hopBtnText.textContent = c.hopBtn;
  $('track-snow').textContent = c.trackLabels.snow;
  $('track-wet').textContent = c.trackLabels.wet;
  $('track-mud').textContent = c.trackLabels.mud;

  // Playground copy
  pgEyebrow.textContent = c.playground.eyebrow;
  pgTitle.textContent = c.playground.title;
  pgLead.textContent = c.playground.lead(counts);
  pgSyncText.textContent = c.playground.syncBadge;
  pgArenaHint.textContent = c.playground.arenaHint;
  pgFeedBtn.textContent = c.playground.feedBtn;
  pgBallBtn.textContent = pgBall.present ? c.playground.stowBallBtn : c.playground.tossBallBtn;
  pgRandomBtn.textContent = c.playground.randomBtn;
  pgClearBtn.textContent = c.playground.resetBtn;
  pgMovesLabel.textContent = c.playground.quickMovesLabel;
  tabAnimals.textContent = c.playground.tabAnimals;
  tabLooks.textContent = c.playground.tabLooks;
  tabCoat.textContent = c.playground.tabCoat;
  pgAnimalsNote.textContent = c.playground.moreInAppAnimals(counts);
  pgLooksNote.textContent = c.playground.moreInAppLooks(counts);
  pgCoatsNote.textContent = c.playground.moreInAppCoats;

  // Moves buttons
  pgMovesList.innerHTML = '';
  for (const mv of IDLE_MOVES) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'move-chip';
    btn.dataset.move = mv.id;
    btn.textContent = lang === 'zh' ? mv.zh : mv.en;
    btn.addEventListener('click', () => triggerPlaygroundMove(mv.id as typeof pgMoveMode));
    pgMovesList.appendChild(btn);
  }

  // Ending bands
  featuresEyebrow.textContent = c.ending.featuresEyebrow;
  featuresTitle.textContent = c.ending.featuresTitle;
  featureGrid.innerHTML = '';
  for (const item of c.ending.features(counts)) {
    const card = document.createElement('article');
    card.className = 'info-card';
    card.innerHTML = `<span class="card-tag"></span><h3 class="card-title"></h3><p class="card-body"></p>`;
    card.querySelector('.card-tag')!.textContent = item.tag;
    card.querySelector('.card-title')!.textContent = item.title;
    card.querySelector('.card-body')!.textContent = item.body;
    featureGrid.appendChild(card);
  }

  privacyEyebrow.textContent = c.ending.privacyEyebrow;
  privacyTitle.textContent = c.ending.privacyTitle;
  privacyGrid.innerHTML = '';
  c.ending.privacyCards.forEach((item, i) => {
    const card = document.createElement('article');
    card.className = 'privacy-card';
    card.innerHTML = `<span class="card-num">0${i + 1}</span><h3 class="card-title"></h3><p class="card-body"></p>`;
    card.querySelector('.card-title')!.textContent = item.title;
    card.querySelector('.card-body')!.textContent = item.body;
    privacyGrid.appendChild(card);
  });

  sysEyebrow.textContent = c.ending.sysEyebrow;
  sysTitle.textContent = c.ending.sysTitle;
  sysList.innerHTML = '';
  for (const line of c.ending.sysList) {
    const li = document.createElement('li');
    li.textContent = line;
    sysList.appendChild(li);
  }
  downloadCardTitle.textContent = c.ending.downloadCardTitle;
  downloadCardBody.textContent = c.ending.downloadCardBody;
  endingDownloadBtnText.textContent = c.downloadSoon;
  endingRepoLink.textContent = c.footerRepoLink;

  faqEyebrow.textContent = c.ending.faqEyebrow;
  faqTitle.textContent = c.ending.faqTitle;
  faqList.innerHTML = '';
  c.ending.faq(counts).forEach((item, i) => {
    const d = document.createElement('details');
    d.className = 'faq-item';
    if (i === 0) d.open = true;
    const sum = document.createElement('summary');
    sum.className = 'faq-q';
    sum.textContent = item.q;
    const p = document.createElement('p');
    p.className = 'faq-a';
    p.textContent = item.a;
    d.appendChild(sum);
    d.appendChild(p);
    faqList.appendChild(d);
  });

  footerTitle.textContent = c.footerTitle;
  footerStats.textContent = c.footerStats(counts);
  footerPrivacy.textContent = c.footerPrivacy;
  footerNoticeHeading.textContent = c.footerNoticeHeading;
  footerNoticeBody.textContent = c.footerNoticeBody;
  footerLicenseHeading.textContent = c.footerLicenseHeading;
  footerLicenseBody.textContent = c.footerLicenseBody;
  footerAudioHeading.textContent = c.footerAudioHeading;
  footerAudioBody.textContent = c.footerAudioBody;
  footerFontsHeading.textContent = c.footerFontsHeading;
  footerFontsBody.textContent = c.footerFontsBody;
  footerRepoLink.textContent = c.footerRepoLink;

  syncBeatCopy(activeBeatIndex, true);
  renderPlaygroundDecks();
  updatePlaygroundNameBadge();
}

// ── Scroll-Driven Stage Position & Beat Rendering ────────────────────────────
function jumpToBeat(idx: number): void {
  const clamped = clamp(idx, 0, STAGE_BEATS.length - 1);
  if (reducedMotion) {
    activeBeatIndex = clamped;
    stageProgress = clamped;
    syncBeatCopy(clamped, true);
    updateStageSprites();
    showcaseTrack.scrollIntoView({ behavior: 'auto' });
    return;
  }
  const targetY = trackTop + (clamped / Math.max(1, STAGE_BEATS.length - 1)) * trackSpan;
  window.scrollTo({ top: Math.round(targetY), behavior: 'smooth' });
}

function updateScrollState(): void {
  const scrollY = window.scrollY;
  const viewH = window.innerHeight;

  // Determine whether Hero or Showcase Stage is visible
  const inHero = scrollY < trackTop - viewH * 0.12;
  const pastShowcase = scrollY > pgTop - viewH * 0.35;
  stageVisible = !pastShowcase;

  // Lazy-load tiny Playground thumbnail atlas well ahead of reaching Playground
  if (scrollY > pgTop - viewH * 4.5) {
    ensureThumbAtlas();
  }

  if (!stageVisible) {
    stagePetBox.style.visibility = 'hidden';
    setWipeLayer(null, 0);
    if (scrollY >= detailsTop - viewH * 0.45) {
      updateTopNavHighlight('details');
    } else {
      updateTopNavHighlight('playground');
    }
    return;
  }
  stagePetBox.style.visibility = 'visible';

  // Compute exact bounded stage box position (Hero anchor -> Showcase sticky anchor)
  let bx = showcaseAnchorRect.x;
  let by = showcaseAnchorRect.y;
  let bw = showcaseAnchorRect.w;
  let bh = showcaseAnchorRect.h;

  if (inHero) {
    const heroAnchorViewportY = heroAnchorRect.y - scrollY;
    const blend = clamp((scrollY - heroTop) / Math.max(1, trackTop - heroTop), 0, 1);
    const ease = blend * blend * (3 - 2 * blend);
    bx = lerp(heroAnchorRect.x, showcaseAnchorRect.x, ease);
    by = lerp(heroAnchorViewportY, showcaseAnchorRect.y, ease);
    bw = lerp(heroAnchorRect.w, showcaseAnchorRect.w, ease);
    bh = lerp(heroAnchorRect.h, showcaseAnchorRect.h, ease);
  } else if (scrollY > trackTop + trackSpan) {
    // Scroll out smoothly at the end of showcase-track
    const extra = scrollY - (trackTop + trackSpan);
    by = showcaseAnchorRect.y - extra;
  }

  positionStageBox(bx, by, bw, bh);

  if (reducedMotion) {
    setWipeLayer(null, 0);
    updateStageSprites();
    return;
  }

  // Compute continuous beat progress [0 .. STAGE_BEATS.length - 1]
  const raw = clamp((scrollY - trackTop) / trackSpan, 0, 1) * (STAGE_BEATS.length - 1);
  stageProgress = inHero ? 0 : raw;
  const baseIdx = clamp(Math.floor(stageProgress), 0, STAGE_BEATS.length - 1);
  const frac = stageProgress - baseIdx;
  const nextIdx = Math.min(STAGE_BEATS.length - 1, baseIdx + 1);
  const committed = frac >= 0.5 ? nextIdx : baseIdx;

  // Snap displayed copy cleanly once past the wipe midpoint
  const copyIdx = frac >= 0.70 ? nextIdx : baseIdx;
  if (committed !== activeBeatIndex) {
    activeBeatIndex = committed;
  }
  syncBeatCopy(copyIdx);
  updateTopNavHighlight(activeSection);

  if (nextIdx !== baseIdx && frac > 0.30 && frac < 0.72) {
    // Crisp compositor-only rising color curtain (only active in middle 42% of beat)
    const wipeP = clamp((frac - 0.30) / 0.40, 0, 1);
    const easedWipe = wipeP * wipeP * (3 - 2 * wipeP);
    setWipeLayer(STAGE_BEATS[nextIdx], easedWipe);
  } else {
    setWipeLayer(null, 0);
  }

  updateStageSprites();
}

function updateStageSprites(): void {
  if (!stageVisible || !stagePetA || !stagePetB || !store) return;

  const baseIdx = clamp(Math.floor(stageProgress), 0, STAGE_BEATS.length - 1);
  const frac = stageProgress - baseIdx;
  const nextIdx = Math.min(STAGE_BEATS.length - 1, baseIdx + 1);
  const beatA = STAGE_BEATS[baseIdx];
  const beatB = STAGE_BEATS[nextIdx];

  const hopLift = stageHopT > 0 ? Math.sin(stageHopT * Math.PI) * 34 : 0;

  // Stationary / Patrol on a single beat (frac near 0)
  if (reducedMotion || nextIdx === baseIdx || frac < 0.015) {
    stagePetA.setSheet(beatA.stageSheetId, true);
    stagePetA.setVisible(true);
    stagePetA.setOpacity(1);
    stagePetB.setVisible(false);

    if (beatA.patrol) {
      const span = Math.min(180, window.innerWidth * 0.16);
      const px = Math.sin(stagePatrolPhase) * span;
      const vx = Math.cos(stagePatrolPhase);
      const flip = vx >= 0 ? 1 : -1;
      const gaitFrame = 4 + (Math.floor(stagePatrolPhase * 7) & 3);
      stagePetA.setFrame(gaitFrame);
      stagePetA.setTransform(
        `translate3d(${px.toFixed(1)}px, ${(-hopLift).toFixed(1)}px, 0) scaleX(${flip})`,
      );
      if (Math.abs(px - stagePatrolLastPrintX) > 36) {
        stagePatrolLastPrintX = px;
        footprints.stamp({
          x: lastStageBoxX + lastStageBoxW * 0.5 + px,
          y: lastStageBoxY + lastStageBoxH * 0.78,
          angle: vx >= 0 ? Math.PI * 0.5 : -Math.PI * 0.5,
          shape: beatA.printShape,
          scale: 1.1,
          source: 'stage',
        });
      }
      return;
    }

    const metaA = store.manifest.sheets[beatA.stageSheetId];
    const loopLen = metaA && metaA.frames === 8 ? 8 : 4;
    const frame = stageHopT > 0 && loopLen === 4 ? 12 : idleTick % loopLen;
    stagePetA.setFrame(frame);
    const flip = beatA.flipX ? -1 : 1;
    stagePetA.setTransform(`translate3d(0, ${(-hopLift).toFixed(1)}px, 0) scaleX(${flip})`);
    return;
  }

  // Continuous reversible transition between beatA and beatB!
  stagePetA.setSheet(beatA.stageSheetId);
  stagePetB.setSheet(beatB.stageSheetId);
  stagePetA.setVisible(true);
  stagePetB.setVisible(true);

  const metaA = store.manifest.sheets[beatA.stageSheetId];
  const metaB = store.manifest.sheets[beatB.stageSheetId];
  const samePetDressLayer =
    beatA.section === 'outfits' && beatB.section === 'outfits' ||
    (beatA.id === 'corgi' && beatB.id === 'dress-hat');

  // Scrub animation frames directly with scroll progress (reversible when scrolling up!)
  const framesA = metaA?.frames === 8 ? 8 : 4;
  const framesB = metaB?.frames === 8 ? 8 : 4;
  stagePetA.setFrame(Math.floor(frac * framesA) % framesA);
  stagePetB.setFrame(Math.floor(frac * framesB) % framesB);

  const arc = Math.sin(frac * Math.PI) * (samePetDressLayer ? 20 : 42);
  const pop = 1 + Math.sin(frac * Math.PI) * (samePetDressLayer ? 0.05 : 0.09);
  const cross = clamp((frac - 0.34) / 0.32, 0, 1);

  const flipA = beatA.flipX ? -1 : 1;
  const flipB = beatB.flipX ? -1 : 1;
  stagePetA.setOpacity(1 - cross);
  stagePetA.setTransform(
    `translate3d(0, ${(-(arc + hopLift)).toFixed(1)}px, 0) scale(${(pop * flipA).toFixed(3)}, ${pop.toFixed(3)})`,
  );
  stagePetB.setOpacity(cross);
  stagePetB.setTransform(
    `translate3d(0, ${(-(arc + hopLift)).toFixed(1)}px, 0) scale(${(pop * flipB).toFixed(3)}, ${pop.toFixed(3)})`,
  );
}

// ── Cursor Follower Pet ──────────────────────────────────────────────────────
function setCursorAppearance(sheetId: string, printShape: string): void {
  cursorSheetId = sheetId;
  cursorPrintShape = printShape;
  cursorPet?.setSheet(sheetId);
}

function stepCursorPet(dt: number, nowMs = performance.now()): boolean {
  if (!cursorPet || !cursorEnabled || !pointerSeen) {
    if (cursorVisible) {
      cursorVisible = false;
      cursorPet?.setOpacity(0);
    }
    return false;
  }
  if (!cursorVisible) {
    cursorVisible = true;
    cursorPet.setOpacity(1);
    cursorPet.setSheet(cursorSheetId, true);
  }

  const res = stepCursorFollow(cursorFollow, {
    pointerX,
    pointerY,
    dt,
    nowMs,
    idleTick,
  });

  cursorPet.setFrame(res.frame);

  // Leave footprints when the user is in the Actions chapter
  if (res.stampPrint && activeSection === 'actions') {
    footprints.stamp({
      x: cursorFollow.x,
      y: cursorFollow.y + 26,
      angle: res.moveAngle,
      shape: cursorPrintShape,
      scale: 0.72,
      source: 'cursor',
    });
  }

  const hopLift = cursorFollow.hopT > 0 ? Math.sin(cursorFollow.hopT * Math.PI) * 24 : 0;
  const x = cursorFollow.x - 60;
  const y = cursorFollow.y - 68 - hopLift;
  cursorPet.setTransform(
    `translate3d(${x.toFixed(1)}px, ${y.toFixed(1)}px, 0) scaleX(${cursorFollow.flip})`,
  );
  return res.stillActive;
}

// ── Interactive Playground Simulation ────────────────────────────────────────
function updatePlaygroundNameBadge(): void {
  if (!store) return;
  const ch = store.manifest.characters.find((c) => c.id === pgPetId);
  const lk = store.manifest.looks.find((l) => l.id === pgLookId);
  const ct = store.manifest.coats.find((c) => c.id === pgCoatId);
  const baseName = ch ? (lang === 'zh' ? ch.zh : ch.en) : pgPetId;
  let suffix = '';
  if (pgCoatId !== 'default' && ct) {
    suffix = ` · ${lang === 'zh' ? ct.zh : ct.en}`;
  } else if (pgLookId !== 'default' && lk) {
    suffix = ` · ${lang === 'zh' ? lk.zh : lk.en}`;
  }
  pgActivePetName.textContent = `${baseName}${suffix}`;
}

function applyPlaygroundAppearance(markInteracted = true): void {
  if (!store) return;
  if (markInteracted) pgInteracted = true;
  const sheetId = resolvePetSheetId(pgPetId, pgLookId, pgCoatId);
  const ch = store.manifest.characters.find((c) => c.id === pgPetId);
  pgPet?.setSheet(sheetId, true);
  setCursorAppearance(sheetId, ch?.printShape ?? 'cat');
  updatePlaygroundNameBadge();
  syncPlaygroundSelections();
  wakeActive(400);
}

function triggerPlaygroundMove(move: typeof pgMoveMode): void {
  pgMoveMode = move;
  pgMoveTimer = move === 'loaf' ? 2.6 : 1.5;
  wakeActive(Math.round(pgMoveTimer * 1000) + 250);
}

function feedPlayground(): void {
  pgInteracted = true;
  pgFood.present = true;
  pgFood.age = 0;
  pgFood.eatingT = null;
  const margin = 76;
  pgFood.x = margin + Math.random() * Math.max(40, pgArenaW - margin * 2);
  pgFood.y = 124 + Math.random() * Math.max(30, pgArenaH - 224);
  pgMoveMode = '';
  wakeActive(3500);
}

function togglePlaygroundBall(): void {
  pgInteracted = true;
  if (pgBall.present) {
    pgBall.present = false;
    pgBall.grabbed = false;
    pgBallBtn.setAttribute('aria-pressed', 'false');
    pgBallBtn.textContent = COPY[lang].playground.tossBallBtn;
    pgFx?.clear();
    return;
  }
  pgBall.present = true;
  pgBall.grabbed = false;
  pgBall.x = clamp(pgArenaW * 0.68, 70, pgArenaW - 70);
  pgBall.y = clamp(pgArenaH * 0.45, 90, pgArenaH - 90);
  pgBall.vx = (Math.random() > 0.5 ? 1 : -1) * 190;
  pgBall.vy = -120;
  pgBall.spin = 0;
  pgMoveMode = '';
  pgBallBtn.setAttribute('aria-pressed', 'true');
  pgBallBtn.textContent = COPY[lang].playground.stowBallBtn;
  wakeActive(5000);
}

function randomPlaygroundLook(): void {
  if (!store) return;
  const chars = store.manifest.characters;
  const looks = store.manifest.looks;
  const coats = store.manifest.coats;
  const nextChar = chars[Math.floor(Math.random() * chars.length)].id;
  if (Math.random() < 0.72) {
    const outfitLooks = looks.filter((l) => l.id !== 'default');
    pgPetId = nextChar;
    pgCoatId = 'default';
    pgLookId = outfitLooks[Math.floor(Math.random() * outfitLooks.length)].id;
  } else {
    const customCoats = coats.filter((c) => c.id !== 'default');
    pgPetId = nextChar;
    pgLookId = 'default';
    pgCoatId = customCoats[Math.floor(Math.random() * customCoats.length)].id;
  }
  applyPlaygroundAppearance(true);
  triggerPlaygroundMove('hop');
}

function resetPlaygroundLook(): void {
  pgLookId = 'default';
  pgCoatId = 'default';
  applyPlaygroundAppearance(true);
}

function stepPlayground(dt: number, nowMs = performance.now()): boolean {
  if (!pgVisible || !pgPet) return false;
  let active = false;

  // 1. Yarn ball physics
  if (pgBall.present) {
    active = true;
    if (!pgBall.grabbed) {
      pgBall.x += pgBall.vx * dt;
      pgBall.y += pgBall.vy * dt;
      const drag = Math.pow(0.24, dt);
      pgBall.vx *= drag;
      pgBall.vy *= drag;
      pgBall.spin += (pgBall.vx * dt) / 17;

      const padX = 36;
      const padTop = 76;
      const padBot = 92;
      if (pgBall.x < padX) {
        pgBall.x = padX;
        pgBall.vx = Math.abs(pgBall.vx) * 0.78;
      } else if (pgBall.x > pgArenaW - padX) {
        pgBall.x = pgArenaW - padX;
        pgBall.vx = -Math.abs(pgBall.vx) * 0.78;
      }
      if (pgBall.y < padTop) {
        pgBall.y = padTop;
        pgBall.vy = Math.abs(pgBall.vy) * 0.78;
      } else if (pgBall.y > pgArenaH - padBot) {
        pgBall.y = pgArenaH - padBot;
        pgBall.vy = -Math.abs(pgBall.vy) * 0.78;
      }
    }
  }

  // 2. Dried fish food lifecycle
  if (pgFood.present) {
    active = true;
    pgFood.age += dt;
    if (pgFood.eatingT !== null) {
      pgFood.eatingT += dt;
      if (pgFood.eatingT > 1.55) {
        pgFood.present = false;
        pgFood.eatingT = null;
      }
    }
  }

  // 3. Pet target selection: Food > Yarn Ball > Home / Clicked point
  if (pgFood.present) {
    pgTargetX = pgFood.x;
    pgTargetY = pgFood.y;
  } else if (pgBall.present) {
    pgTargetX = pgBall.x;
    pgTargetY = pgBall.y;
  }

  const dx = pgTargetX - pgX;
  const dy = pgTargetY - pgY;
  const dist = Math.hypot(dx, dy);

  let frame = idleTick & 3;
  let extraY = 0;
  let extraX = 0;
  let scaleX = pgFlip;
  let scaleY = 1;

  if (pgFood.present && pgFood.eatingT !== null) {
    frame = Math.floor(pgFood.eatingT * 6) % 2 === 0 ? 13 : 14;
  } else if (dist > (pgFood.present || pgBall.present ? 28 : 12)) {
    active = true;
    const chasingToy = pgFood.present || pgBall.present;
    const rem = chasingToy ? dist - 26 : dist - 10;
    const speed = pgBall.present
      ? Math.min(260, Math.max(80, rem * 6.5))
      : pgFood.present
        ? Math.min(210, Math.max(60, rem * 6.0))
        : Math.min(205, rem * 5.8);
    const step = Math.min(Math.max(0, rem), speed * dt);
    if (step > 0.05) {
      pgX += (dx / dist) * step;
      pgY += (dy / dist) * step;
      pgGaitAccum += step;
    } else {
      active = false;
    }
    if (nowMs - pgLastFlipMs >= 140) {
      if (pgFlip === -1 && dx > 14) {
        pgFlip = 1;
        pgLastFlipMs = nowMs;
      } else if (pgFlip === 1 && dx < -14) {
        pgFlip = -1;
        pgLastFlipMs = nowMs;
      }
    }
    scaleX = pgFlip;
    const absDx = Math.abs(dx);
    if (!pgGoingUp && dy < -absDx * 0.55) {
      pgGoingUp = true;
    } else if (pgGoingUp && dy > -absDx * 0.35) {
      pgGoingUp = false;
    }
    frame = (pgGoingUp ? 8 : 4) + (Math.floor(pgGaitAccum / 24) & 3);

    // Check contact with food or yarn ball
    const remTarget = Math.hypot(pgTargetX - pgX, pgTargetY - pgY);
    if (pgFood.present && pgFood.eatingT === null && remTarget <= 32) {
      pgFood.eatingT = 0;
    } else if (pgBall.present && !pgBall.grabbed && remTarget <= 34) {
      const ang = Math.atan2(pgBall.y - pgY, pgBall.x - pgX) + (Math.random() - 0.5) * 0.9;
      pgBall.vx = Math.cos(ang) * 280;
      pgBall.vy = Math.sin(ang) * 240;
      pgMoveMode = 'hop';
      pgMoveTimer = 0.45;
    }
  } else if (pgFood.present && pgFood.eatingT === null) {
    pgFood.eatingT = 0;
    frame = 13;
  } else if (pgMoveTimer > 0) {
    active = true;
    pgMoveTimer = Math.max(0, pgMoveTimer - dt);
    const p = 1 - pgMoveTimer / (pgMoveMode === 'loaf' ? 2.6 : 1.5);
    if (pgMoveMode === 'hop') {
      extraY = -Math.sin(clamp(p * 2, 0, 1) * Math.PI) * 32;
      frame = extraY < -6 ? 12 : 0;
    } else if (pgMoveMode === 'sway') {
      extraX = Math.sin(p * Math.PI * 4) * 10;
      frame = Math.floor(p * 8) & 3;
    } else if (pgMoveMode === 'nod') {
      scaleY = 1 - Math.abs(Math.sin(p * Math.PI * 4)) * 0.08;
      frame = Math.floor(p * 6) & 1;
    } else if (pgMoveMode === 'pounce') {
      if (p < 0.45) {
        extraX = Math.sin(p * 28) * 5;
        scaleY = 0.92;
        frame = 15;
      } else if (p < 0.72) {
        const u = (p - 0.45) / 0.27;
        extraX = pgFlip * Math.sin(u * Math.PI) * 26;
        extraY = -Math.sin(u * Math.PI) * 26;
        frame = 12;
      } else {
        frame = 4 + (Math.floor(p * 16) & 3);
      }
    } else if (pgMoveMode === 'spin') {
      const q = Math.floor(p * 8) & 3;
      scaleX = q === 0 || q === 1 ? 1 : -1;
      frame = q === 1 || q === 2 ? 8 + (q & 1) : 4 + (q & 1);
    } else if (pgMoveMode === 'loaf') {
      frame = 15;
    }
    if (pgMoveTimer === 0) pgMoveMode = '';
  }

  pgPet.setFrame(frame);
  const w = pgPetEl.offsetWidth || 192;
  const h = pgPetEl.offsetHeight || 184;
  const tx = pgX - w * 0.5 + extraX;
  const ty = pgY - h * 0.74 + extraY;
  pgPet.setTransform(
    `translate3d(${tx.toFixed(1)}px, ${ty.toFixed(1)}px, 0) scale(${scaleX.toFixed(3)}, ${scaleY.toFixed(3)})`,
  );

  pgFx?.draw({ ball: pgBall, food: pgFood });
  return active;
}

// ── Thumbnail Atlas & Playground Deck Rendering ──────────────────────────────
function ensureThumbAtlas(): void {
  if (thumbAtlasUrl || thumbLoading) return;
  thumbLoading = true;

  const inlineMan = document.getElementById('deskpaw-thumbs-manifest');
  const inlineUri = document.getElementById('deskpaw-thumbs-uri');
  if (inlineMan?.textContent && inlineUri?.textContent) {
    thumbManifest = JSON.parse(inlineMan.textContent) as ThumbManifest;
    thumbAtlasUrl = inlineUri.textContent.trim();
    thumbLoading = false;
    paintThumbSprites();
    return;
  }

  fetch('./thumbs/manifest.json')
    .then((r) => (r.ok ? r.json() : null))
    .then((m: ThumbManifest | null) => {
      if (!m) return;
      thumbManifest = m;
      const url = `./thumbs/${m.file}`;
      const img = new Image();
      img.decoding = 'async';
      img.src = url;
      const finish = () => {
        thumbAtlasUrl = url;
        thumbLoading = false;
        paintThumbSprites();
      };
      if (typeof img.decode === 'function') {
        img.decode().then(finish).catch(finish);
      } else {
        img.onload = finish;
      }
    })
    .catch(() => {
      thumbLoading = false;
    });
}

function prefetchPlaygroundSheets(): void {
  if (!store) return;
  const ids: string[] = [];
  for (const lk of store.manifest.looks) {
    ids.push(`${pgPetId}__${lk.id}`);
  }
  for (const ct of store.manifest.coats) {
    if (ct.id !== 'default') ids.push(`${pgPetId}__coat_${ct.id}`);
  }
  store.prefetchIdle(ids);
}

function applyThumbStyle(el: HTMLElement, key: string): void {
  if (!thumbManifest || !thumbAtlasUrl) return;
  const pos = thumbManifest.entries[key];
  if (!pos) return;
  const [col, row] = pos;
  el.style.backgroundImage = `url("${thumbAtlasUrl}")`;
  el.style.backgroundSize = `${thumbManifest.cols * 100}% ${thumbManifest.rows * 100}%`;
  const bx = thumbManifest.cols > 1 ? (col / (thumbManifest.cols - 1)) * 100 : 0;
  const by = thumbManifest.rows > 1 ? (row / (thumbManifest.rows - 1)) * 100 : 0;
  el.style.backgroundPosition = `${bx}% ${by}%`;
  el.classList.add('is-loaded');
}

function paintThumbSprites(): void {
  document.querySelectorAll<HTMLElement>('.thumb-sprite[data-thumb-key]').forEach((el) => {
    const key = el.dataset.thumbKey;
    if (key) applyThumbStyle(el, key);
  });
}

function syncPlaygroundSelections(): void {
  pgAnimalGrid.querySelectorAll<HTMLButtonElement>('.thumb-card').forEach((btn) => {
    btn.classList.toggle('is-selected', btn.dataset.charId === pgPetId);
  });
  pgLookGrid.querySelectorAll<HTMLButtonElement>('.thumb-card').forEach((btn) => {
    btn.classList.toggle('is-selected', pgCoatId === 'default' && btn.dataset.lookId === pgLookId);
  });
  pgCoatGrid.querySelectorAll<HTMLButtonElement>('.thumb-card').forEach((btn) => {
    btn.classList.toggle('is-selected', btn.dataset.coatId === pgCoatId);
  });
}

function renderPlaygroundDecks(): void {
  if (!store) return;

  // 1. Curated Animals
  pgAnimalGrid.innerHTML = '';
  for (const ch of store.manifest.characters) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'thumb-card';
    btn.dataset.charId = ch.id;
    if (ch.id === pgPetId) btn.classList.add('is-selected');
    btn.innerHTML = `<span class="thumb-box"><span class="thumb-sprite" data-thumb-key="char:${ch.id}"></span></span><span class="thumb-name"></span>`;
    btn.querySelector('.thumb-name')!.textContent = lang === 'zh' ? ch.zh : ch.en;
    btn.addEventListener('click', () => {
      pgPetId = ch.id;
      applyPlaygroundAppearance(true);
      prefetchPlaygroundSheets();
    });
    pgAnimalGrid.appendChild(btn);
  }

  // 2. Curated Looks
  pgLookGrid.innerHTML = '';
  for (const lk of store.manifest.looks) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'thumb-card';
    btn.dataset.lookId = lk.id;
    if (pgCoatId === 'default' && lk.id === pgLookId) btn.classList.add('is-selected');
    btn.innerHTML = `<span class="thumb-box"><span class="thumb-sprite" data-thumb-key="look:${lk.id}"></span></span><span class="thumb-name"></span><span class="thumb-sub"></span>`;
    btn.querySelector('.thumb-name')!.textContent = lang === 'zh' ? lk.zh : lk.en;
    btn.querySelector('.thumb-sub')!.textContent = lang === 'zh' ? lk.tagZh : lk.tagEn;
    btn.addEventListener('click', () => {
      pgLookId = lk.id;
      pgCoatId = 'default';
      applyPlaygroundAppearance(true);
    });
    pgLookGrid.appendChild(btn);
  }

  // 3. Curated Coat Presets
  pgCoatGrid.innerHTML = '';
  for (const ct of store.manifest.coats) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'thumb-card';
    btn.dataset.coatId = ct.id;
    if (ct.id === pgCoatId) btn.classList.add('is-selected');
    btn.innerHTML = `<span class="thumb-box"><span class="thumb-sprite" data-thumb-key="coat:${ct.id}"></span></span><span class="thumb-name"><span class="color-dot"></span><span class="label-text"></span></span>`;
    (btn.querySelector('.color-dot') as HTMLElement).style.backgroundColor = ct.swatch;
    btn.querySelector('.label-text')!.textContent = lang === 'zh' ? ct.zh : ct.en;
    btn.addEventListener('click', () => {
      pgCoatId = ct.id;
      if (ct.id !== 'default') pgLookId = 'default';
      applyPlaygroundAppearance(true);
    });
    pgCoatGrid.appendChild(btn);
  }

  paintThumbSprites();
}

function switchPlaygroundTab(tab: typeof pgTab): void {
  pgTab = tab;
  tabAnimals.classList.toggle('is-active', tab === 'animals');
  tabAnimals.setAttribute('aria-selected', String(tab === 'animals'));
  panelAnimals.hidden = tab !== 'animals';

  tabLooks.classList.toggle('is-active', tab === 'looks');
  tabLooks.setAttribute('aria-selected', String(tab === 'looks'));
  panelLooks.hidden = tab !== 'looks';

  tabCoat.classList.toggle('is-active', tab === 'coat');
  tabCoat.setAttribute('aria-selected', String(tab === 'coat'));
  panelCoat.hidden = tab !== 'coat';
}

// ── Event-Driven Zero-Idle-Waste Scheduler ───────────────────────────────────
function wakeActive(durationMs = 350): void {
  if (document.hidden) return;
  const target = performance.now() + durationMs;
  if (target > activeUntilMs) activeUntilMs = target;
  if (!rafId) {
    lastRafTs = performance.now();
    rafId = requestAnimationFrame(activeFrame);
  }
}

function activeFrame(now: number): void {
  rafId = 0;
  if (document.hidden) return;

  const dt = Math.min(0.05, Math.max(0.001, (now - lastRafTs) / 1000));
  lastRafTs = now;

  let keepRunning = now < activeUntilMs;

  if (scrollDirty) {
    scrollDirty = false;
    updateScrollState();
  }

  if (stageHopT > 0) {
    stageHopT = Math.max(0, stageHopT - dt * 2.4);
    updateStageSprites();
    keepRunning = true;
  }

  const currentBeat = STAGE_BEATS[clamp(Math.floor(stageProgress), 0, STAGE_BEATS.length - 1)];
  if (stageVisible && currentBeat?.patrol && !reducedMotion) {
    stagePatrolPhase += dt * 1.45;
    updateStageSprites();
    keepRunning = true;
  }

  if (stepCursorPet(dt, now)) keepRunning = true;
  if (stepPlayground(dt, now)) keepRunning = true;
  if (footprints.step(dt)) keepRunning = true;

  if (keepRunning) {
    rafId = requestAnimationFrame(activeFrame);
  }
}

/**
 * Low-frequency sprite idle heartbeat (~6.7 fps = every 150 ms).
 * Advances ONLY the standing animation frame of visible pets when the 60fps rAF
 * loop is asleep, keeping stationary CPU usage near zero!
 */
function onIdleTick(): void {
  if (document.hidden || reducedMotion) return;
  idleTick += 1;

  if (stageVisible && !rafId) {
    updateStageSprites();
  }
  if (cursorVisible && !cursorFollow.moving && !rafId) {
    cursorPet?.setFrame(idleTick & 3);
  }
  if (pgVisible && !rafId && !pgFood.present && !pgBall.present && pgMoveTimer <= 0) {
    pgPet?.setFrame(idleTick & 3);
  }
}

// ── Event Binding ────────────────────────────────────────────────────────────
function setupEvents(): void {
  // Scroll listener: single rAF-throttled pass + wakes active loop briefly
  window.addEventListener(
    'scroll',
    () => {
      lastScrollTs = performance.now();
      scrollDirty = true;
      if (!pendingScrollRaf) {
        pendingScrollRaf = requestAnimationFrame(() => {
          pendingScrollRaf = 0;
          if (scrollDirty) {
            scrollDirty = false;
            updateScrollState();
          }
        });
      }
      wakeActive(220);
    },
    { passive: true },
  );

  window.addEventListener(
    'resize',
    () => {
      measureLayout();
      updateScrollState();
      if (pgVisible) stepPlayground(0.016);
    },
    { passive: true },
  );

  document.addEventListener('visibilitychange', () => {
    if (document.hidden) {
      if (rafId) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
    } else {
      updateScrollState();
      wakeActive(250);
    }
  });

  // Pointer tracking for cursor pet + reticle
  window.addEventListener(
    'pointermove',
    (e) => {
      pointerX = e.clientX;
      pointerY = e.clientY;
      pointerSeen = true;
      if (finePointer && cursorEnabled) {
        document.body.classList.add('pointer-visible');
        pointerDot.style.transform = `translate3d(${pointerX}px, ${pointerY}px, 0)`;
        const interactive = Boolean((e.target as Element | null)?.closest('a, button, summary, input'));
        pointerDot.classList.toggle('is-hovering', interactive);
      }
      if (cursorEnabled) wakeActive(450);
    },
    { passive: true },
  );

  window.addEventListener(
    'pointerdown',
    (e) => {
      pointerX = e.clientX;
      pointerY = e.clientY;
      pointerSeen = true;
      if (finePointer && cursorEnabled) {
        pointerDot.classList.add('is-pressing');
      }
      if (cursorEnabled) {
        cursorFollow.hopT = 1.0;
        wakeActive(500);
      }
    },
    { passive: true },
  );

  window.addEventListener(
    'pointerup',
    () => {
      pointerDot.classList.remove('is-pressing');
    },
    { passive: true },
  );

  // Top bar controls
  cursorToggleBtn.addEventListener('click', () => {
    cursorEnabled = !cursorEnabled;
    cursorToggleBtn.setAttribute('aria-checked', String(cursorEnabled));
    cursorToggleText.textContent = cursorEnabled ? COPY[lang].cursorOn : COPY[lang].cursorOff;
    document.body.classList.toggle('pet-cursor-active', cursorEnabled && finePointer);
    if (!cursorEnabled) {
      cursorVisible = false;
      cursorPet?.setOpacity(0);
    } else {
      wakeActive(300);
    }
  });

  langToggleBtn.addEventListener('click', () => {
    lang = lang === 'zh' ? 'en' : 'zh';
    renderEndingAndCopy();
    measureLayout();
    updateScrollState();
  });

  navAnimals.addEventListener('click', () => jumpToBeat(SECTION_RANGES.animals.start));
  navOutfits.addEventListener('click', () => jumpToBeat(SECTION_RANGES.outfits.start));
  navActions.addEventListener('click', () => jumpToBeat(SECTION_RANGES.actions.start));

  hopBtn.addEventListener('click', () => {
    stageHopT = 1.0;
    wakeActive(550);
  });

  trackSwitcher.querySelectorAll<HTMLButtonElement>('.track-chip').forEach((btn) => {
    btn.addEventListener('click', () => {
      const style = btn.dataset.track as TrackStyle;
      footprints.setTrackStyle(style);
      trackSwitcher.querySelectorAll('.track-chip').forEach((b) => {
        b.classList.toggle('is-active', b === btn);
      });
    });
  });

  // Playground tabs & action buttons
  tabAnimals.addEventListener('click', () => switchPlaygroundTab('animals'));
  tabLooks.addEventListener('click', () => switchPlaygroundTab('looks'));
  tabCoat.addEventListener('click', () => switchPlaygroundTab('coat'));

  pgFeedBtn.addEventListener('click', feedPlayground);
  pgBallBtn.addEventListener('click', togglePlaygroundBall);
  pgRandomBtn.addEventListener('click', randomPlaygroundLook);
  pgClearBtn.addEventListener('click', resetPlaygroundLook);

  // Playground arena click / drag yarn ball
  pgArena.addEventListener('pointerdown', (e) => {
    const r = pgArena.getBoundingClientRect();
    const x = e.clientX - r.left;
    const y = e.clientY - r.top;
    if (pgBall.present && Math.hypot(x - pgBall.x, y - pgBall.y) <= 32) {
      pgBall.grabbed = true;
      pgBall.vx = 0;
      pgBall.vy = 0;
      pgBall.dragLastX = x;
      pgBall.dragLastY = y;
      pgBall.dragLastT = performance.now();
      pgArena.setPointerCapture(e.pointerId);
      wakeActive(600);
      return;
    }
    if (Math.hypot(x - pgX, y - pgY) <= 72) {
      triggerPlaygroundMove('hop');
    } else {
      pgTargetX = clamp(x, 76, Math.max(76, pgArenaW - 76));
      pgTargetY = clamp(y, 118, Math.max(118, pgArenaH - 96));
      wakeActive(1500);
    }
  });

  pgArena.addEventListener('pointermove', (e) => {
    if (!pgBall.grabbed) return;
    const r = pgArena.getBoundingClientRect();
    const x = clamp(e.clientX - r.left, 26, pgArenaW - 26);
    const y = clamp(e.clientY - r.top, 64, pgArenaH - 46);
    const now = performance.now();
    const dt = Math.max(0.008, (now - pgBall.dragLastT) / 1000);
    pgBall.vx = clamp((x - pgBall.dragLastX) / dt, -680, 680);
    pgBall.vy = clamp((y - pgBall.dragLastY) / dt, -680, 680);
    pgBall.x = x;
    pgBall.y = y;
    pgBall.dragLastX = x;
    pgBall.dragLastY = y;
    pgBall.dragLastT = now;
    wakeActive(600);
  });

  const releaseBall = () => {
    if (!pgBall.grabbed) return;
    pgBall.grabbed = false;
    wakeActive(2500);
  };
  pgArena.addEventListener('pointerup', releaseBall);
  pgArena.addEventListener('pointercancel', releaseBall);

  // Pause Playground completely when scrolled out of view; never prefetch sheets mid-scroll!
  const schedulePgPrefetch = () => {
    if (pgPrefetchTimer) window.clearTimeout(pgPrefetchTimer);
    pgPrefetchTimer = window.setTimeout(() => {
      pgPrefetchTimer = 0;
      if (!pgVisible) return;
      if (performance.now() - lastScrollTs < 420) {
        schedulePgPrefetch();
        return;
      }
      prefetchPlaygroundSheets();
    }, 450);
  };

  if ('IntersectionObserver' in window) {
    const io = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          pgVisible = entry.isIntersecting;
          if (pgVisible) {
            ensureThumbAtlas();
            schedulePgPrefetch();
          }
        }
      },
      { rootMargin: '220px 0px' },
    );
    io.observe(playgroundSection);
  } else {
    pgVisible = true;
  }

  // Respect dynamic reduced-motion changes
  const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
  mq.addEventListener('change', (ev) => {
    reducedMotion = ev.matches;
    document.body.classList.toggle('reduced-motion', reducedMotion);
    renderEndingAndCopy();
    measureLayout();
    updateScrollState();
  });
}

// ── Diagnostics Hook ─────────────────────────────────────────────────────────
function mountDebugHook(): void {
  (window as unknown as Record<string, unknown>).__DESKPAW_DEBUG__ = () => ({
    renderMode: 'sprites',
    backend: '2D Compositor Sprites (zero WebGL)',
    firstCharacterMs: firstPetReadyMs,
    firstDressUpMs,
    activeIndex: activeBeatIndex,
    activeBeatId: STAGE_BEATS[activeBeatIndex]?.id ?? 'marmalade',
    activeSection,
    stageVisible,
    pgVisible,
    pgPetId,
    pgLookId,
    pgCoatId,
    cursorEnabled,
    cursorSheetId,
    cursorX: Number(cursorFollow.x.toFixed(1)),
    cursorY: Number(cursorFollow.y.toFixed(1)),
    cursorFlip: cursorFollow.flip,
    cursorMoving: cursorFollow.moving,
    cursorGoingUp: cursorFollow.goingUp,
    rafActive: Boolean(rafId),
    loadedSheets: store?.loadedCount ?? 0,
    totalSheets: store ? Object.keys(store.manifest.sheets).length : 0,
    thumbAtlasReady: Boolean(thumbAtlasUrl),
    thumbAtlasCount: thumbManifest ? Object.keys(thumbManifest.entries).length : 0,
    activePrints: footprints.count,
    counts,
  });

  if (debugOverlayEnabled) {
    const panel = document.createElement('div');
    panel.className = 'debug-panel';
    document.body.appendChild(panel);
    window.setInterval(() => {
      const d = ((window as unknown as Record<string, () => Record<string, unknown>>).__DESKPAW_DEBUG__)();
      panel.innerHTML =
        `<strong>DeskPaw v7 Sprites</strong>` +
        `firstPet: ${d.firstCharacterMs ?? '-'}ms | beat: ${d.activeBeatId}<br>` +
        `sheets: ${d.loadedSheets}/${d.totalSheets} | rAF: ${d.rafActive ? 'ON' : 'IDLE'} | pg: ${d.pgVisible}`;
    }, 300);
  }
}

// ── Boot ─────────────────────────────────────────────────────────────────────
async function boot(): Promise<void> {
  if (reducedMotion) document.body.classList.add('reduced-motion');
  if (finePointer && cursorEnabled) document.body.classList.add('pet-cursor-active');

  pgFx = new PlaygroundFx(pgFxCanvas);
  setupEvents();
  mountDebugHook();

  store = await SpriteStore.load();
  counts = { ...store.manifest.counts };

  // Match exact pre-rendered sprite cell density cleanly:
  // Stage 3.75x (690x660), Playground 2.0x (368x352), Cursor 1.5x (276x264)
  stagePetA = new PetSprite(stagePetElA, store, 690, 660);
  stagePetB = new PetSprite(stagePetElB, store, 690, 660);
  cursorPet = new PetSprite(cursorPetEl, store, 276, 264);
  pgPet = new PetSprite(pgPetEl, store, 368, 352);

  renderEndingAndCopy();
  measureLayout();

  // First paint downloads & decodes ONLY `marmalade__default`!
  await store.preload('marmalade__default', true);
  firstPetReadyMs = Math.round(performance.now() - bootStart);

  stagePetA.setSheet('marmalade__default', true);
  stagePetA.setFrame(0);
  cursorPet.setSheet('marmalade__default', true);
  pgPet.setSheet('marmalade__default', true);
  pgPet.setFrame(0);

  updateScrollState();
  // Position & pre-paint playground pet once at center so scrolling into Playground has zero first-paint spike
  pgX = pgArenaW * 0.5;
  pgY = pgArenaH * 0.56;
  pgTargetX = pgX;
  pgTargetY = pgY;
  {
    const w = pgPetEl.offsetWidth || 192;
    const h = pgPetEl.offsetHeight || 184;
    pgPet.setTransform(`translate3d(${(pgX - w * 0.5).toFixed(1)}px, ${(pgY - h * 0.74).toFixed(1)}px, 0) scale(1, 1)`);
  }

  // Pre-warm lazy @font-face weights (500 Regular) & tiny 17 KB thumbnail atlas after Hero paints
  // so Windows DirectWrite never stalls mid-scroll when #playground first enters the viewport.
  if (document.fonts && typeof document.fonts.load === 'function') {
    void document.fonts.load('500 16px "DeskPaw Sans"', 'A网');
    void document.fonts.load('700 16px "DeskPaw Sans"', 'A网');
    void document.fonts.load('900 48px "DeskPaw Display"', 'A换');
  }
  window.setTimeout(() => {
    if (!document.hidden) ensureThumbAtlas();
  }, 1400);

  // Low-frequency idle animation heartbeat (~5.5 fps = every 180 ms; zero 60fps idle rAF!)
  idleIntervalId = window.setInterval(onIdleTick, 180);
  void idleIntervalId;
}

void boot();
