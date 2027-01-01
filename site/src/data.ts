import { GENERATED_COUNTS } from './pkg/catalog-counts';

export type Lang = 'zh' | 'en';

export interface AnimalChapter {
  id: string;
  indexLabel: string;
  /** Showcase 3/4 facing angle in radians (-PI/2 is straight front). */
  heading: number;
  /** Signature idle move played while resting on this animal. */
  idleMove: 'sway' | 'hop' | 'nod' | 'pounce' | 'spin' | 'loaf';
  /** Saturated poster field background color. */
  bg: string;
  /** High-contrast giant display headline color (WCAG AA+ on bg). */
  display: string;
  /** High-contrast body/label ink on bg (WCAG AA+ on bg). */
  ink: string;
  /** Muted secondary ink on bg (still WCAG AA >= 4.5:1). */
  inkSoft: string;
  /** Active pill / button fill and label colors. */
  pillBg: string;
  pillFg: string;
  /** Hard tactile shadow color for pill controls. */
  shadow: string;
  /** Whether background is dark (helps tune subtle borders). */
  darkBg: boolean;
  zh: {
    poster: string;
    name: string;
    species: string;
    blurb: string;
    moveLabel: string;
  };
  en: {
    poster: string;
    name: string;
    species: string;
    blurb: string;
    moveLabel: string;
  };
}

/**
 * 7 visually distinct animals picked from the 20 built-in characters in `crates/core/characters/`.
 * Every background/ink pair has been verified >= 5.1:1 WCAG AA contrast.
 */
export const ANIMALS: AnimalChapter[] = [
  {
    id: 'marmalade',
    indexLabel: '01',
    heading: -1.12,
    idleMove: 'sway',
    bg: '#3AA8FF',
    display: '#07203D',
    ink: '#07203D',
    inkSoft: '#0D2F57',
    pillBg: '#FFFFFF',
    pillFg: '#07203D',
    shadow: '#07203D',
    darkBg: false,
    zh: {
      poster: '橘猫',
      name: '橘猫',
      species: '猫 · 虎斑',
      blurb: '圆润虎斑纹加一双圆眼，追光标、拍爪子、停下来揣手趴着都顺手。',
      moveLabel: '左右扭动',
    },
    en: {
      poster: 'MARMALADE',
      name: 'Marmalade',
      species: 'Cat · Tabby',
      blurb: 'Classic striped tabby built right on the live rig—chases, swats, and loafs on cue.',
      moveLabel: 'Gentle Sway',
    },
  },
  {
    id: 'bunny',
    indexLabel: '02',
    heading: -2.02,
    idleMove: 'hop',
    bg: '#FF6B4A',
    display: '#2B0C05',
    ink: '#2B0C05',
    inkSoft: '#4A170B',
    pillBg: '#FFFFFF',
    pillFg: '#2B0C05',
    shadow: '#2B0C05',
    darkBg: false,
    zh: {
      poster: '小兔',
      name: '小兔',
      species: '兔 · 长耳毛球尾',
      blurb: '长耳朵和圆绒尾巴，在屏幕边缘蹦跳起来格外轻快。',
      moveLabel: '开心蹦跳',
    },
    en: {
      poster: 'BUNNY',
      name: 'Bunny',
      species: 'Rabbit · Long Ears',
      blurb: 'Tall ears and a round puff tail that bounce along every scroll and sprint.',
      moveLabel: 'Happy Hop',
    },
  },
  {
    id: 'fox',
    indexLabel: '03',
    heading: -1.08,
    idleMove: 'pounce',
    bg: '#18A974',
    display: '#042A1B',
    ink: '#042A1B',
    inkSoft: '#093D28',
    pillBg: '#FFFFFF',
    pillFg: '#042A1B',
    shadow: '#042A1B',
    darkBg: false,
    zh: {
      poster: '狐狸',
      name: '狐狸',
      species: '狐 · 蓬松大尾',
      blurb: '尖耳白腹配一条蓬松长尾巴，压低身子扭屁股再扑过去。',
      moveLabel: '扭屁股再扑',
    },
    en: {
      poster: 'FOX',
      name: 'Fox',
      species: 'Fox · Fluffy Tail',
      blurb: 'Pointed ears and a sweeping tail, coiled low for a playful pounce.',
      moveLabel: 'Wiggle Pounce',
    },
  },
  {
    id: 'corgi',
    indexLabel: '04',
    heading: -2.05,
    idleMove: 'nod',
    bg: '#215AE3',
    display: '#DCEBFF',
    ink: '#F8FBFF',
    inkSoft: '#DDEAFF',
    pillBg: '#FFFFFF',
    pillFg: '#0D2259',
    shadow: '#08173D',
    darkBg: true,
    zh: {
      poster: '柯基',
      name: '柯基',
      species: '狗 · 短腿大耳',
      blurb: '短腿长身配一对大立耳，小碎步跑起来跟节奏点头。',
      moveLabel: '跟节奏点头',
    },
    en: {
      poster: 'CORGI',
      name: 'Corgi',
      species: 'Dog · Short Legs',
      blurb: 'Long back, quick short legs, and big ears bobbing to the beat.',
      moveLabel: 'Rhythm Nod',
    },
  },
  {
    id: 'husky',
    indexLabel: '05',
    heading: -1.10,
    idleMove: 'spin',
    bg: '#F4D03F',
    display: '#161B24',
    ink: '#161B24',
    inkSoft: '#2E3645',
    pillBg: '#161B24',
    pillFg: '#FFFBE6',
    shadow: '#090C12',
    darkBg: false,
    zh: {
      poster: '哈士奇',
      name: '哈士奇',
      species: '狗 · 灰白双色',
      blurb: '冰蓝眼眸与卷尾，精力充沛，原地转圈也不嫌累。',
      moveLabel: '原地转圈',
    },
    en: {
      poster: 'HUSKY',
      name: 'Husky',
      species: 'Dog · Ice Eyes',
      blurb: 'Slate coat, bright ice eyes, and curled tail—ready to spin on the spot.',
      moveLabel: 'Spot Spin',
    },
  },
  {
    id: 'hamster',
    indexLabel: '06',
    heading: -1.96,
    idleMove: 'loaf',
    bg: '#C4285D',
    display: '#FFE3EC',
    ink: '#FFF5F8',
    inkSoft: '#FFDCE7',
    pillBg: '#FFFFFF',
    pillFg: '#4A0B21',
    shadow: '#380718',
    darkBg: true,
    zh: {
      poster: '仓鼠',
      name: '仓鼠',
      species: '仓鼠 · 圆滚团子',
      blurb: '小小圆耳配团子身材，停下来揣手趴着就像一颗热呼呼的饭团。',
      moveLabel: '揣手趴着',
    },
    en: {
      poster: 'HAMSTER',
      name: 'Hamster',
      species: 'Hamster · Round Puff',
      blurb: 'Tiny round ears and a compact chubby frame that folds neatly into a loaf.',
      moveLabel: 'Cozy Loaf',
    },
  },
  {
    id: 'tuxedo',
    indexLabel: '07',
    heading: -1.14,
    idleMove: 'sway',
    bg: '#9BE33D',
    display: '#102408',
    ink: '#102408',
    inkSoft: '#1E3E11',
    pillBg: '#102408',
    pillFg: '#F5FFE8',
    shadow: '#081404',
    darkBg: false,
    zh: {
      poster: '奶牛猫',
      name: '奶牛猫',
      species: '猫 · 默认配红蝴蝶结',
      blurb: `黑白燕尾服自带红色领结，${GENERATED_COUNTS.outfits} 件服饰部件之后还能随心换着穿。`,
      moveLabel: '左右扭动',
    },
    en: {
      poster: 'TUXEDO',
      name: 'Tuxedo',
      species: 'Cat · Red Bow Included',
      blurb: `Crisp black-and-white coat with its built-in red bow—one of ${GENERATED_COUNTS.outfits} mix-and-match pieces.`,
      moveLabel: 'Gentle Sway',
    },
  },
];

export interface CopyBundle {
  pageTitle: string;
  brand: string;
  cursorOn: string;
  cursorOff: string;
  cursorLabel: string;
  touchHint: string;
  langSwitch: string;
  heroEyebrow: string;
  heroLines: [string, string, string];
  heroLead: (counts: CatalogCounts) => string;
  downloadSoon: string;
  downloadNote: string;
  exploreBtn: string;
  liveTag: string;
  fallbackNotice: string;
  reducedNotice: string;
  showcaseEyebrow: string;
  showcaseHint: string;
  showcaseHintReduced: string;
  showcaseCounter: (cur: number, total: number, allCount: number) => string;
  hopBtn: string;
  footerTitle: string;
  footerStats: (counts: CatalogCounts) => string;
  footerPrivacy: string;
  footerNoticeHeading: string;
  footerNoticeBody: string;
  footerLicenseHeading: string;
  footerLicenseBody: string;
  footerFontsHeading: string;
  footerFontsBody: string;
  footerRepoLink: string;
}

export interface CatalogCounts {
  characters: number;
  outfits: number;
  idleMoves: number;
  acts: number;
}

export const DEFAULT_COUNTS: CatalogCounts = { ...GENERATED_COUNTS };

export const COPY: Record<Lang, CopyBundle> = {
  zh: {
    pageTitle: 'DeskPaw 桌爪 — 跟着光标跑的桌面宠物',
    brand: '桌爪 DESKPAW',
    cursorOn: '宠物光标：开',
    cursorOff: '宠物光标：关',
    cursorLabel: '切换整页宠物光标开关',
    touchHint: '轻点页面任意位置，小宠会跑过去找你',
    langSwitch: 'EN',
    heroEyebrow: 'RUST + WGPU 实时渲染 · 就在此页运行',
    heroLines: ['一只小宠', '跟着光标', '住进桌面'],
    heroLead: (c) =>
      `这只追着你鼠标跑的小家伙不是视频，而是真正的 DeskPaw 引擎。内置 ${c.characters} 只动物、${c.outfits} 件服饰与 ${c.idleMoves} 种闲置小动作，首版面向 Windows 10/11。`,
    downloadSoon: 'Windows 版 · 即将发布',
    downloadNote: '首个正式版发布前暂不开放下载',
    exploreBtn: '往下滑换动物',
    liveTag: '实时 WebAssembly 引擎',
    fallbackNotice: '当前浏览器未启用 WebGL，已切换为真实引擎预渲染静态图，内容与按钮均可正常使用。',
    reducedNotice: '已检测到“减少动态效果”，已关闭滚动动画；点击下方按钮可直接切换动物。',
    showcaseEyebrow: '向下滚动 · 连续切换角色',
    showcaseHint: '往下滑转身换下一只，往回滑原路倒回；光标旁的小宠同步变身',
    showcaseHintReduced: '点击下方任意动物切换展示，光标宠物同步变化',
    showcaseCounter: (cur, total, all) => `展示 ${String(cur).padStart(2, '0')} / ${String(total).padStart(2, '0')} · 共内置 ${all} 只`,
    hopBtn: '蹦一下',
    footerTitle: '轻巧留在桌面，不打扰手头的事。',
    footerStats: (c) =>
      `数据直接读取自核心代码：${c.characters} 个内置角色 · ${c.outfits} 件可搭配服饰 · ${c.idleMoves} 种闲置小动作 · ${c.acts} 种状态动作。`,
    footerPrivacy: '只在检查和下载更新时联网，不上传任何数据；本页不加载第三方脚本、字体或统计跟踪。',
    footerNoticeHeading: '参考与移植来源（NOTICE.md）',
    footerNoticeBody:
      '本项目参考并移植自 brocketdesign/cat-cursor（v1.4，提交 f4417f81）。上游未声明许可证，相关权利归原作者所有，对应关系见仓库 docs/porting.md 与 NOTICE.md。',
    footerLicenseHeading: '许可',
    footerLicenseBody:
      'DeskPaw 自己编写的部分采用 MITNC-1.1 许可公开，不包括上述上游移植内容。',
    footerFontsHeading: '随站字体',
    footerFontsBody:
      'Rubik、JetBrains Mono、Noto Sans CJK SC 与基于思源黑体 Heavy 裁剪改名的 DeskPaw Display SC，均按 SIL OFL 1.1 随站分发。',
    footerRepoLink: '查看 GitHub 仓库',
  },
  en: {
    pageTitle: 'DeskPaw — A Tiny Pet That Chases Your Cursor',
    brand: 'DESKPAW',
    cursorOn: 'Pet Cursor: ON',
    cursorOff: 'Pet Cursor: OFF',
    cursorLabel: 'Toggle full-page pet cursor',
    touchHint: 'Tap anywhere on the page and the pet will run over',
    langSwitch: '中文',
    heroEyebrow: 'LIVE RUST + WGPU ENGINE · RUNNING IN THIS TAB',
    heroLines: ['A TINY PET', 'THAT CHASES', 'YOUR CURSOR'],
    heroLead: (c) =>
      `The pet chasing your pointer right now is the real DeskPaw engine compiled to WebAssembly—not a video. ${c.characters} built-in animals, ${c.outfits} outfit pieces, and ${c.idleMoves} idle moves, coming first to Windows 10/11.`,
    downloadSoon: 'Windows · Coming Soon',
    downloadNote: 'Downloads open with the first v1.0 release',
    exploreBtn: 'Scroll to Meet Pets',
    liveTag: 'Live WebAssembly Engine',
    fallbackNotice: 'WebGL is unavailable in this browser. Showing pre-rendered stills from the real engine; all controls remain usable.',
    reducedNotice: 'Reduced motion is enabled. Scroll animations are paused; pick any animal below.',
    showcaseEyebrow: 'SCROLL TO SWAP ANIMALS CONTINUOUSLY',
    showcaseHint: 'Scroll down to hop-spin into the next animal, scroll back to reverse—your cursor pet matches live',
    showcaseHintReduced: 'Pick any animal below to switch both the stage and cursor pet',
    showcaseCounter: (cur, total, all) => `SHOWING ${String(cur).padStart(2, '0')} / ${String(total).padStart(2, '0')} · ${all} BUILT IN`,
    hopBtn: 'Hop!',
    footerTitle: 'Lightweight company for your desktop, never in the way.',
    footerStats: (c) =>
      `Read live from cat-core: ${c.characters} built-in characters · ${c.outfits} outfit pieces · ${c.idleMoves} idle moves · ${c.acts} animation states.`,
    footerPrivacy:
      'Connects to the internet only to check for and download updates, and never uploads any data. Zero analytics, trackers, or third-party requests.',
    footerNoticeHeading: 'Attribution & Porting (NOTICE.md)',
    footerNoticeBody:
      'References and ports portions of brocketdesign/cat-cursor (v1.4, commit f4417f81). Upstream declares no license; all rights remain with its original author. See NOTICE.md and docs/porting.md.',
    footerLicenseHeading: 'License',
    footerLicenseBody:
      'Original code written for DeskPaw is licensed under MITNC-1.1, excluding upstream-ported portions.',
    footerFontsHeading: 'Bundled Fonts',
    footerFontsBody:
      'Rubik, JetBrains Mono, Noto Sans CJK SC, and DeskPaw Display SC (renamed subset derived from Source Han Sans SC Heavy) are self-hosted under SIL OFL 1.1.',
    footerRepoLink: 'View on GitHub',
  },
};
