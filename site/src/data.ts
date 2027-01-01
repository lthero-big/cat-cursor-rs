import { GENERATED_COUNTS } from './pkg/catalog-counts';

export type Lang = 'zh' | 'en';
export type StageSection = 'animals' | 'outfits' | 'actions';

export interface StageBeat {
  id: string;
  section: StageSection;
  /** Index within its section (01..06 / 01..05 / 01..05). */
  indexLabel: string;
  /** Built-in character ID from `site/demo-manifest.json`. */
  characterId: string;
  /** Sprite sheet ID in `sprites/manifest.json` played on the Stage. */
  stageSheetId: string;
  /** Sprite sheet ID synced to the Cursor Pet (must be a 16-frame full sheet). */
  cursorSheetId: string;
  /** Footprint shape stamped by this beat when walking. */
  printShape: string;
  /** Whether the Stage pet walks back and forth dropping paw prints. */
  patrol?: boolean;
  /** Whether the Stage sprite should horizontally mirror (alternating 3/4 angles). */
  flipX?: boolean;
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
  darkBg: boolean;
  zh: {
    poster: string;
    name: string;
    chip1: string;
    chip2: string;
    blurb: string;
  };
  en: {
    poster: string;
    name: string;
    chip1: string;
    chip2: string;
    blurb: string;
  };
}

/**
 * 16 continuous beats sharing ONE fixed stage across 3 seamless chapters:
 * - Beats 00..05: 6 curated distinct animals (Marmalade -> Bunny -> Fox -> Shiba -> Call Duck -> Corgi)
 * - Beats 06..10: 5 progressive dress-up + coat steps continuing seamlessly on Corgi
 * - Beats 11..15: 5 action beats (Footprints Walk -> Sway -> Pounce -> Spin -> Loaf)
 * All frames are pre-rendered at build time by desktop `cat-render` (zero WebGL shaders at runtime).
 */
export const STAGE_BEATS: StageBeat[] = [
  // ─── CHAPTER 1: CURATED ANIMALS (0..5) ───────────────────────────────────
  {
    id: 'marmalade',
    section: 'animals',
    indexLabel: '01',
    characterId: 'marmalade',
    stageSheetId: 'marmalade__default',
    cursorSheetId: 'marmalade__default',
    printShape: 'cat',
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
      chip1: '猫 · 虎斑',
      chip2: '左右扭动',
      blurb: '圆润虎斑纹加一双圆眼，追光标、拍爪子、停下来揣手趴着都顺手。',
    },
    en: {
      poster: 'MARMALADE',
      name: 'Marmalade',
      chip1: 'Cat · Tabby',
      chip2: 'Gentle Sway',
      blurb: 'Classic striped tabby—chases your pointer, swats playfully, and loafs on cue.',
    },
  },
  {
    id: 'bunny',
    section: 'animals',
    indexLabel: '02',
    characterId: 'bunny',
    stageSheetId: 'bunny__default',
    cursorSheetId: 'bunny__default',
    printShape: 'bunny_front',
    flipX: true,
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
      chip1: '兔 · 长耳毛球尾',
      chip2: '开心蹦跳',
      blurb: '长耳朵和圆绒尾巴，在屏幕边缘蹦跳起来格外轻快。',
    },
    en: {
      poster: 'BUNNY',
      name: 'Bunny',
      chip1: 'Rabbit · Long Ears',
      chip2: 'Happy Hop',
      blurb: 'Tall ears and a round puff tail that bounce along every scroll and sprint.',
    },
  },
  {
    id: 'fox',
    section: 'animals',
    indexLabel: '03',
    characterId: 'fox',
    stageSheetId: 'fox__default',
    cursorSheetId: 'fox__default',
    printShape: 'fox',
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
      chip1: '狐 · 蓬松大尾',
      chip2: '扭屁股再扑',
      blurb: '尖耳白腹配一条蓬松长尾巴，压低身子扭屁股再扑过去。',
    },
    en: {
      poster: 'FOX',
      name: 'Fox',
      chip1: 'Fox · Fluffy Tail',
      chip2: 'Wiggle Pounce',
      blurb: 'Pointed ears and a sweeping tail, coiled low for a playful pounce.',
    },
  },
  {
    id: 'shiba',
    section: 'animals',
    indexLabel: '04',
    characterId: 'shiba',
    stageSheetId: 'shiba__default',
    cursorSheetId: 'shiba__default',
    printShape: 'dog',
    flipX: true,
    bg: '#F4D03F',
    display: '#161B24',
    ink: '#161B24',
    inkSoft: '#2E3645',
    pillBg: '#161B24',
    pillFg: '#FFFBE6',
    shadow: '#090C12',
    darkBg: false,
    zh: {
      poster: '柴犬',
      name: '柴犬',
      chip1: '狗 · 豆眉卷尾',
      chip2: '轻快小跑',
      blurb: '暖黄赤毛配翘起的小卷尾，追着鼠标跑起来步子干脆利落。',
    },
    en: {
      poster: 'SHIBA',
      name: 'Shiba Inu',
      chip1: 'Dog · Curled Tail',
      chip2: 'Brisk Trot',
      blurb: 'Warm red coat and a crisp curled tail—trots eagerly behind every pointer move.',
    },
  },
  {
    id: 'duck',
    section: 'animals',
    indexLabel: '05',
    characterId: 'duck',
    stageSheetId: 'duck__default',
    cursorSheetId: 'duck__default',
    printShape: 'web',
    bg: '#215AE3',
    display: '#DCEBFF',
    ink: '#F8FBFF',
    inkSoft: '#DDEAFF',
    pillBg: '#FFFFFF',
    pillFg: '#0D2259',
    shadow: '#08173D',
    darkBg: true,
    zh: {
      poster: '柯尔鸭',
      name: '柯尔鸭',
      chip1: '鸭 · 双足小摇摆',
      chip2: '鸭蹼脚印',
      blurb: '圆嘟嘟的雪白羽毛与橙黄扁嘴，一摇一摆走过还会印出专属小鸭蹼；同样支持换装和改毛色。',
    },
    en: {
      poster: 'CALL DUCK',
      name: 'Call Duck',
      chip1: 'Duck · Waddle',
      chip2: 'Webbed Prints',
      blurb: 'Plump white feathers and a bright orange bill, leaving webbed tracks while supporting full outfits and custom tints.',
    },
  },
  {
    id: 'corgi',
    section: 'animals',
    indexLabel: '06',
    characterId: 'corgi',
    stageSheetId: 'corgi__default',
    cursorSheetId: 'corgi__default',
    printShape: 'dog',
    bg: '#9BE33D',
    display: '#102408',
    ink: '#102408',
    inkSoft: '#1E3E11',
    pillBg: '#102408',
    pillFg: '#F5FFE8',
    shadow: '#081404',
    darkBg: false,
    zh: {
      poster: '柯基',
      name: '柯基',
      chip1: '狗 · 短腿大耳',
      chip2: '准备换装',
      blurb: `短腿大立耳，往下滑直接给它逐层戴上帽子、眼镜、衣服、雨靴再换毛色——完整版软件共内置 ${GENERATED_COUNTS.characters} 只动物。`,
    },
    en: {
      poster: 'CORGI',
      name: 'Corgi',
      chip1: 'Dog · Short Legs',
      chip2: 'Ready to Dress',
      blurb: `Short legs and big ears—keep scrolling to layer a hat, glasses, outfit, boots, and custom coat. All ${GENERATED_COUNTS.characters} pets live in the desktop app.`,
    },
  },

  // ─── CHAPTER 2: DRESS-UP (6..10) — SEAMLESS ON CORGI ─────────────────────
  {
    id: 'dress-hat',
    section: 'outfits',
    indexLabel: '01',
    characterId: 'corgi',
    stageSheetId: 'stage__dress_hat',
    cursorSheetId: 'cursor__dress_hat',
    printShape: 'dog',
    bg: '#FF9F1C',
    display: '#2B1400',
    ink: '#2B1400',
    inkSoft: '#4A2400',
    pillBg: '#FFFFFF',
    pillFg: '#2B1400',
    shadow: '#2B1400',
    darkBg: false,
    zh: {
      poster: '戴上帽子',
      name: '帽子',
      chip1: '头饰 · 贝雷帽',
      chip2: '随滑动叠穿',
      blurb: '先扣一顶正红贝雷帽。完整版软件支持帽饰、动物头套与主题帽盔自由切换，点图片即可穿脱。',
    },
    en: {
      poster: 'ADD A HAT',
      name: 'Hat',
      chip1: 'Head · Beret',
      chip2: 'Layered on Scroll',
      blurb: 'Start with a crimson beret—caps, animal hoods, and theme hats all swap cleanly by clicking thumbnails in the app.',
    },
  },
  {
    id: 'dress-glasses',
    section: 'outfits',
    indexLabel: '02',
    characterId: 'corgi',
    stageSheetId: 'stage__dress_glasses',
    cursorSheetId: 'cursor__dress_glasses',
    printShape: 'dog',
    flipX: true,
    bg: '#6C3CE9',
    display: '#F2ECFF',
    ink: '#FFFFFF',
    inkSoft: '#E3D7FF',
    pillBg: '#FFFFFF',
    pillFg: '#220E5A',
    shadow: '#1A0A47',
    darkBg: true,
    zh: {
      poster: '加上眼镜',
      name: '眼镜',
      chip1: '眼镜 · 爱心眼镜',
      chip2: '保留帽子',
      blurb: '接着架上粉色爱心眼镜。圆框、墨镜、海盗眼罩都能和帽子一起戴，互不顶掉。',
    },
    en: {
      poster: 'ADD GLASSES',
      name: 'Glasses',
      chip1: 'Eyes · Heart Glasses',
      chip2: 'Hat Stays On',
      blurb: 'Next, pink heart glasses go right on—round frames, shades, and eye patches stack cleanly without replacing your hat.',
    },
  },
  {
    id: 'dress-body',
    section: 'outfits',
    indexLabel: '03',
    characterId: 'corgi',
    stageSheetId: 'stage__dress_body',
    cursorSheetId: 'cursor__dress_body',
    printShape: 'dog',
    bg: '#13A89A',
    display: '#032622',
    ink: '#032622',
    inkSoft: '#073B35',
    pillBg: '#FFFFFF',
    pillFg: '#032622',
    shadow: '#032622',
    darkBg: false,
    zh: {
      poster: '穿上衣服',
      name: '衣服',
      chip1: '衣服 · 条纹衫',
      chip2: '贴身跟动作走',
      blurb: '套上蓝白条纹衫，跑动和蹦跳时衣服跟着身子自然起伏，软件内还内置毛衣、背带裤、斗篷与主题套装。',
    },
    en: {
      poster: 'ADD OUTFIT',
      name: 'Outfit',
      chip1: 'Body · Striped Shirt',
      chip2: 'Moves Naturally',
      blurb: 'Slip on a striped shirt that follows every hop and run—with sweaters, overalls, cloaks, and full theme sets in the app.',
    },
  },
  {
    id: 'dress-feet',
    section: 'outfits',
    indexLabel: '04',
    characterId: 'corgi',
    stageSheetId: 'stage__dress_feet',
    cursorSheetId: 'corgi__casual',
    printShape: 'dog',
    flipX: true,
    bg: '#284BE0',
    display: '#E3ECFF',
    ink: '#FFFFFF',
    inkSoft: '#D5E2FF',
    pillBg: '#FFFFFF',
    pillFg: '#10226B',
    shadow: '#0B184F',
    darkBg: true,
    zh: {
      poster: '踩上鞋子',
      name: '鞋子',
      chip1: '鞋子 · 亮黄雨靴',
      chip2: '同步换装',
      blurb: '四只小爪一起换上明黄雨靴。运动鞋、短靴、女仆小皮鞋都能自由混搭，软件里还能给每件单品改色。',
    },
    en: {
      poster: 'ADD SHOES',
      name: 'Shoes',
      chip1: 'Feet · Rain Boots',
      chip2: 'Cursor Synced',
      blurb: 'Slip bright yellow rain boots onto all four paws—sneakers, ankle boots, and Mary Janes are mix-and-match and tintable in the app.',
    },
  },
  {
    id: 'dress-coat',
    section: 'outfits',
    indexLabel: '05',
    characterId: 'corgi',
    stageSheetId: 'stage__dress_coat',
    cursorSheetId: 'cursor__dress_coat',
    printShape: 'dog',
    bg: '#C82660',
    display: '#FFE4EE',
    ink: '#FFFFFF',
    inkSoft: '#FFD8E6',
    pillBg: '#FFFFFF',
    pillFg: '#4A0820',
    shadow: '#360617',
    darkBg: true,
    zh: {
      poster: '自定义毛色',
      name: '换毛色',
      chip1: '毛色 · 焦糖奶油',
      chip2: '往回滑可还原',
      blurb: '衣服穿好还能直接改毛色：在软件里，主毛色、浅色毛、脚爪、耳内与鼻子都能分别调成喜欢的颜色。',
    },
    en: {
      poster: 'CUSTOM COAT',
      name: 'Coat Color',
      chip1: 'Coat · Caramel Cream',
      chip2: 'Scroll Back to Undo',
      blurb: 'Recolor main fur, markings, paws, inner ears, and nose individually in the app—scroll back anytime to return to original colors.',
    },
  },

  // ─── CHAPTER 3: ACTIONS & FOOTPRINTS (11..15) ────────────────────────────
  {
    id: 'act-prints',
    section: 'actions',
    indexLabel: '01',
    characterId: 'corgi',
    stageSheetId: 'stage__act_walk',
    cursorSheetId: 'stage__act_walk',
    printShape: 'dog',
    patrol: true,
    bg: '#53C4FF',
    display: '#062138',
    ink: '#062138',
    inkSoft: '#0D3354',
    pillBg: '#FFFFFF',
    pillFg: '#062138',
    shadow: '#062138',
    darkBg: false,
    zh: {
      poster: '走过留脚印',
      name: '脚印漫步',
      chip1: '雪地 / 湿印 / 泥印',
      chip2: '按动物脚型留痕',
      blurb: '脱掉雨靴迈开脚步，每踩一步都会按动物脚型印下脚印——下方可切换雪地、湿印与泥印，光标宠物走动也会一起留痕。',
    },
    en: {
      poster: 'PAW PRINTS',
      name: 'Footprints',
      chip1: 'Snow · Wet · Mud',
      chip2: 'Species-Matched Tracks',
      blurb: 'Every step stamps species-matched footprints right where the paws land—switch snow, wet, or mud below as your cursor pet leaves tracks too.',
    },
  },
  {
    id: 'act-sway',
    section: 'actions',
    indexLabel: '02',
    characterId: 'corgi',
    stageSheetId: 'stage__act_sway',
    cursorSheetId: 'stage__act_walk',
    printShape: 'dog',
    bg: '#6AE068',
    display: '#082908',
    ink: '#082908',
    inkSoft: '#134213',
    pillBg: '#082908',
    pillFg: '#F0FFF0',
    shadow: '#041A04',
    darkBg: false,
    zh: {
      poster: '左右扭动',
      name: '左右扭动',
      chip1: '闲置小动作 · 安静',
      chip2: '动作衔接自然',
      blurb: '光标停下歇一会儿，它会跟着节拍轻轻左右摇晃身体和尾巴，随时移动鼠标都能平滑衔接跑动，不硬切。',
    },
    en: {
      poster: 'GENTLE SWAY',
      name: 'Sway',
      chip1: 'Idle Move · Calm',
      chip2: 'Smooth Blending',
      blurb: 'When your pointer rests, it sways side to side with its tail—and smoothly blends right back into a run the instant you move.',
    },
  },
  {
    id: 'act-pounce',
    section: 'actions',
    indexLabel: '03',
    characterId: 'corgi',
    stageSheetId: 'stage__act_pounce',
    cursorSheetId: 'stage__act_walk',
    printShape: 'dog',
    flipX: true,
    bg: '#FF8A34',
    display: '#2B1000',
    ink: '#2B1000',
    inkSoft: '#4A1F03',
    pillBg: '#FFFFFF',
    pillFg: '#2B1000',
    shadow: '#2B1000',
    darkBg: false,
    zh: {
      poster: '扭屁股再扑',
      name: '扭屁股再扑',
      chip1: '闲置小动作 · 活泼',
      chip2: '蓄力起跳回步',
      blurb: '压低前身、左右扭屁股蓄力，再向前扑出一小步并用小碎步退回原位；每项闲置动作都能在设置里单独开关。',
    },
    en: {
      poster: 'WIGGLE POUNCE',
      name: 'Pounce',
      chip1: 'Idle Move · Lively',
      chip2: 'Crouch, Leap & Step Back',
      blurb: 'Crouches low, wiggles its hips, pounces forward, and tip-toes back—every idle move can be toggled individually in settings.',
    },
  },
  {
    id: 'act-spin',
    section: 'actions',
    indexLabel: '04',
    characterId: 'corgi',
    stageSheetId: 'stage__act_spin',
    cursorSheetId: 'stage__act_walk',
    printShape: 'dog',
    bg: '#2A5BF0',
    display: '#E4EDFF',
    ink: '#FFFFFF',
    inkSoft: '#D6E4FF',
    pillBg: '#FFFFFF',
    pillFg: '#0F256B',
    shadow: '#09184A',
    darkBg: true,
    zh: {
      poster: '原地转圈',
      name: '原地转圈',
      chip1: '闲置小动作 · 活泼',
      chip2: '360° 轻快踏步',
      blurb: '四条腿交替小步转完一整圈，帽子与衣服跟着头身一起自然摆动。',
    },
    en: {
      poster: 'SPOT SPIN',
      name: 'Spin',
      chip1: 'Idle Move · Lively',
      chip2: 'Full 360° Twirl',
      blurb: 'Quick alternating paw steps spin a full 360° on the spot while hats and outfits sway along naturally.',
    },
  },
  {
    id: 'act-loaf',
    section: 'actions',
    indexLabel: '05',
    characterId: 'corgi',
    stageSheetId: 'stage__act_loaf',
    cursorSheetId: 'stage__act_walk',
    printShape: 'dog',
    flipX: true,
    bg: '#F7D147',
    display: '#1C1604',
    ink: '#1C1604',
    inkSoft: '#3B2F0B',
    pillBg: '#1C1604',
    pillFg: '#FFFBEB',
    shadow: '#0D0A02',
    darkBg: false,
    zh: {
      poster: '揣手趴着',
      name: '揣手趴着',
      chip1: '闲置小动作 · 安静',
      chip2: '收爪半闭眼',
      blurb: '把前爪拢进胸前、尾巴贴地卷好、半闭着眼小憩一会儿——继续往下滑，进体验区亲手换搭配、喂小鱼干、丢毛线球。',
    },
    en: {
      poster: 'COZY LOAF',
      name: 'Loaf',
      chip1: 'Idle Move · Calm',
      chip2: 'Tucked Paws & Soft Eyes',
      blurb: 'Folds both front paws neatly underneath with half-closed eyes—keep scrolling into the playground to dress, feed, and toss yarn.',
    },
  },
];

export const SECTION_RANGES: Record<StageSection, { start: number; end: number }> = {
  animals: { start: 0, end: 5 },
  outfits: { start: 6, end: 10 },
  actions: { start: 11, end: 15 },
};

export interface CatalogCounts {
  characters: number;
  outfits: number;
  sets: number;
  idleMoves: number;
  acts: number;
  demoCharacters: number;
  demoLooks: number;
  demoCoats: number;
}

export const DEFAULT_COUNTS: CatalogCounts = { ...GENERATED_COUNTS };

export const IDLE_MOVES: Array<{ id: string; zh: string; en: string }> = [
  { id: 'sway', zh: '左右扭动', en: 'Sway' },
  { id: 'pounce', zh: '扭屁股再扑', en: 'Pounce' },
  { id: 'nod', zh: '跟节奏点头', en: 'Nod' },
  { id: 'hop', zh: '开心蹦跳', en: 'Hop' },
  { id: 'spin', zh: '原地转圈', en: 'Spin' },
  { id: 'loaf', zh: '揣手趴着', en: 'Loaf' },
];

export interface FeatureItem {
  tag: string;
  title: string;
  body: string;
}

export interface FaqItem {
  q: string;
  a: string;
}

export interface CopyBundle {
  pageTitle: string;
  brand: string;
  navAnimals: string;
  navOutfits: string;
  navActions: string;
  navPlayground: string;
  navDetails: string;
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
  playgroundJumpBtn: string;
  reducedNotice: string;
  sectionEyebrows: Record<StageSection, string>;
  sectionHints: Record<StageSection, string>;
  sectionHintReduced: string;
  sectionCounters: {
    animals: (cur: number, total: number, allCount: number) => string;
    outfits: (cur: number, total: number, outfitCount: number) => string;
    actions: (cur: number, total: number, moveCount: number) => string;
  };
  hopBtn: string;
  trackLabels: { snow: string; wet: string; mud: string };
  playground: {
    eyebrow: string;
    title: string;
    lead: (counts: CatalogCounts) => string;
    arenaHint: string;
    syncBadge: string;
    feedBtn: string;
    tossBallBtn: string;
    stowBallBtn: string;
    randomBtn: string;
    resetBtn: string;
    tabAnimals: string;
    tabLooks: string;
    tabCoat: string;
    moreInAppAnimals: (counts: CatalogCounts) => string;
    moreInAppLooks: (counts: CatalogCounts) => string;
    moreInAppCoats: string;
    quickMovesLabel: string;
  };
  ending: {
    featuresEyebrow: string;
    featuresTitle: string;
    features: (counts: CatalogCounts) => FeatureItem[];
    privacyEyebrow: string;
    privacyTitle: string;
    privacyCards: Array<{ title: string; body: string }>;
    sysEyebrow: string;
    sysTitle: string;
    sysList: string[];
    downloadCardTitle: string;
    downloadCardBody: string;
    faqEyebrow: string;
    faqTitle: string;
    faq: (counts: CatalogCounts) => FaqItem[];
  };
  footerTitle: string;
  footerStats: (counts: CatalogCounts) => string;
  footerPrivacy: string;
  footerNoticeHeading: string;
  footerNoticeBody: string;
  footerLicenseHeading: string;
  footerLicenseBody: string;
  footerAudioHeading: string;
  footerAudioBody: string;
  footerFontsHeading: string;
  footerFontsBody: string;
  footerRepoLink: string;
}

export const COPY: Record<Lang, CopyBundle> = {
  zh: {
    pageTitle: 'DeskPaw 桌爪 — 跟着光标跑的桌面宠物',
    brand: '桌爪 DESKPAW',
    navAnimals: '动物',
    navOutfits: '换装',
    navActions: '动作',
    navPlayground: '体验区',
    navDetails: '详情',
    cursorOn: '宠物光标：开',
    cursorOff: '宠物光标：关',
    cursorLabel: '切换整页宠物光标开关',
    touchHint: '轻点页面任意位置，小宠会跑过去找你',
    langSwitch: 'EN',
    heroEyebrow: '桌面版同款画面 · 轻巧顺滑演示',
    heroLines: ['一只小宠', '跟着光标', '住进桌面'],
    heroLead: (c) =>
      `DeskPaw（桌爪）是一只轻巧可爱的 Windows 10/11 桌面宠物，打开即跟着光标奔跑、换装、喂食与玩毛线球。本页精选 ${c.demoCharacters} 只动物演示，完整版软件内置 ${c.characters} 只动物、${c.outfits} 件服饰与 ${c.idleMoves} 种闲置小动作。`,
    downloadSoon: 'Windows 版 · 即将发布',
    downloadNote: '首个正式版发布前暂不开放下载 · 更多宠物和衣服都在软件里',
    exploreBtn: '往下滑看展示',
    playgroundJumpBtn: '直接去体验区',
    reducedNotice: '已检测到“减少动态效果”，已关闭滚动动画；点击下方按钮可直接切换各阶段与动物。',
    sectionEyebrows: {
      animals: '01 精选动物 · 向下滚动连续切换',
      outfits: '02 换装与毛色 · 同舞台逐层穿戴',
      actions: '03 动作与脚印 · 动作衔接自然流畅',
    },
    sectionHints: {
      animals: '往下滑蹦起换下一只，往回滑原路倒回；光标旁的小宠同步变身',
      outfits: '随滑动依次穿上帽子、眼镜、衣服、鞋子再换毛色，往回滑逐层脱下还原',
      actions: '走动时按爪形留下雪地/湿/泥脚印，并依次展示内置闲置小动作',
    },
    sectionHintReduced: '点击下方按钮直接切换角色、换装阶段或动作，光标宠物同步变化',
    sectionCounters: {
      animals: (cur, total, all) => `精选 ${String(cur).padStart(2, '0')} / ${String(total).padStart(2, '0')} · 软件内置 ${all} 只`,
      outfits: (cur, total, outfits) => `换装 ${String(cur).padStart(2, '0')} / ${String(total).padStart(2, '0')} · 软件共 ${outfits} 件单品`,
      actions: (cur, total, moves) => `动作 ${String(cur).padStart(2, '0')} / ${String(total).padStart(2, '0')} · ${moves} 种闲置动作`,
    },
    hopBtn: '蹦一下',
    trackLabels: { snow: '雪地脚印', wet: '湿脚印', mud: '泥脚印' },
    playground: {
      eyebrow: '04 互动体验区 · 现点现玩',
      title: '换只小宠，喂食丢球试一试',
      lead: (c) =>
        `网页精选了 ${c.demoCharacters} 只不同动物、几套现成穿搭与毛色供你直接试玩：喂小鱼干、扔毛线球、试闲置动作，选好的样子会同步到光标宠物。更多宠物、${c.outfits} 件单品自由混搭与分部位自定义毛色都在 Windows 完整版软件里。`,
      arenaHint: '点击小宠可互动，扔出毛线球后可拖动甩出或看它自己追着拍打',
      syncBadge: '已同步至光标宠物',
      feedBtn: '喂小鱼干',
      tossBallBtn: '丢毛线球',
      stowBallBtn: '收起毛线球',
      randomBtn: '随机搭配',
      resetBtn: '恢复原版',
      tabAnimals: '选动物',
      tabLooks: '换搭配',
      tabCoat: '改毛色',
      moreInAppAnimals: (c) =>
        `本页仅精选 ${c.demoCharacters} 只代表角色；Windows 完整版软件内置全部 ${c.characters} 只猫、狗、鸭、狐狸、兔子、小熊与仓鼠，并支持后续内容包扩展。`,
      moreInAppLooks: (c) =>
        `本页提供几套精选穿搭演示；Windows 完整版软件内置 ${c.outfits} 件跨 7 个部位的服饰与 ${c.sets} 套主题搭配，可点图任意单品混搭、单独改色并保存命名穿搭。`,
      moreInAppCoats:
        '本页演示 2 种预设毛色；Windows 完整版软件支持按主毛色、浅色毛、脚爪、耳内与鼻子逐部位自由选色或直接输入色值。',
      quickMovesLabel: '试个动作',
    },
    ending: {
      featuresEyebrow: '主要特色',
      featuresTitle: '轻巧顺手，每一处都为长期挂在桌面设计',
      features: (c) => [
        {
          tag: '流畅轻量',
          title: '动作衔接自然，不硬切',
          body: '跑动、转身、打滚、伸懒腰与闲置小动作之间自然过渡，光标停下也能流畅活动；画面只重绘宠物所在的一小块区域，长期开着也轻巧省电。',
        },
        {
          tag: `${c.characters} 只动物 · ${c.outfits} 件服饰`,
          title: '看图换装、改毛色与主题搭配',
          body: `软件内置 ${c.characters} 只猫、狗、鸭、狐狸、兔子、小熊与仓鼠，${c.outfits} 件跨 7 个部位的服饰与 ${c.sets} 套主题搭配；点图片就能穿脱，还能保存命名搭配、自定义毛色与描边。`,
        },
        {
          tag: '跟随 / 桌宠双模式',
          title: '喂食、丢球、脚印与闲置小动作',
          body: `默认跟随光标，也能随时放到桌面任意角落陪着你；右键宠物打开自绘快捷菜单，支持喂小鱼干、扔毛线球、雪地/湿/泥脚印、4 种闲置玩具（毛线球、发条老鼠、羽毛、毛绒小鱼）与 ${c.idleMoves} 种闲置小动作。`,
        },
        {
          tag: '独立内容更新',
          title: '7 类内容可单独更新',
          body: '以后新增的动物、服饰、主题套装、闲置小动作、声音、闲置玩具与脚印样式都会以经过数字签名校验的内容包单独推送，不用重新安装整个软件；在后台检查和加载，不耽误打开使用。',
        },
        {
          tag: '可控且克制',
          title: '不挡点击、开机自启与 6 项自定义快捷键',
          body: '宠物画面点击穿透，隐藏系统箭头时可选保留点击位置小圆点；设置页支持可选的开机自动启动（默认关闭，开机后台出现不弹窗口、无需管理员权限），以及 6 项可自由录制的全局快捷键（默认 Ctrl+Alt+Shift+C 开关），颜色与滑块数值都能直接输入。',
        },
        {
          tag: '透明合规',
          title: '来源清晰，无统计零上传',
          body: '自编代码采用 MITNC-1.1 公开；动物叫声与呼噜均逐条核对自 CC0 / 公有领域真实录音或自合成，隐私边界写明在程序与文档里。',
        },
      ],
      privacyEyebrow: '隐私承诺',
      privacyTitle: '只在更新时联网，从不偷看你的键盘与数据',
      privacyCards: [
        {
          title: '只在检查与下载更新时联网',
          body: '程序不收集任何使用统计，不上传设备信息、设置或本地文件。设置页“更新”一栏可随时关闭自动更新；关闭后只有你手动点击“检查更新”时才联网。',
        },
        {
          title: '键盘互动默认关闭，不记录按键',
          body: '键盘互动默认关闭，关闭时不注册任何键盘监听设备。手动开启后，只把物理键位换算成约 15 个粗略区域来决定小爪踩哪一块；具体按了什么键立即丢弃，不保存、不写日志、不上传。',
        },
        {
          title: '官网零第三方请求与跟踪',
          body: '本页面不接入任何统计脚本、广告像素或第三方字体网址。动画图片与字体都随网站一起提供，打开后轻量运行、不占显卡。',
        },
      ],
      sysEyebrow: '系统要求与下载',
      sysTitle: '先做好 Windows 10/11，再走向更多平台',
      sysList: [
        '操作系统：Windows 10 / Windows 11（64 位）',
        '图形显示：默认 DirectX 12 硬件加速（无显卡时自动降级，亦提供 --display layered 兼容模式）',
        '配置文件：保存在 %LOCALAPPDATA%\\DeskPaw，单文件免安装运行',
        '后续计划：共用部分已与系统层分离，macOS 支持安排在首个正式版之后',
      ],
      downloadCardTitle: 'Windows 首个正式版准备中',
      downloadCardBody:
        '当前正在首个正式版发布前的收尾与实机打磨阶段，正式发布后将在此开放下载；欢迎先在上方体验区试玩，或到 GitHub 查看源码与进度。',
      faqEyebrow: '常见问题',
      faqTitle: '你可能关心的几件事',
      faq: (c) => [
        {
          q: '开着 DeskPaw 会挡住按钮或影响选中文字吗？',
          a: '不会。桌面宠物窗口默认点击穿透，不影响点击按钮或选中文字；隐藏系统箭头时也可开启点击位置小圆点。需要暂时收起时，按 Ctrl+Alt+Shift+C 或在托盘一键关闭。',
        },
        {
          q: '键盘互动会记录我输入的密码或聊天内容吗？',
          a: '绝对不会。键盘互动默认关闭，关闭时根本不监听键盘；开启后只按物理位置区分约 15 个小键盘区域，具体按键立刻丢弃，既不写入日志也不会离开本机。',
        },
        {
          q: '以后新增动物、衣服或动作，需要重新下载整个软件吗？',
          a: '不需要重装整个程序。DeskPaw 已支持经过数字签名校验的 7 类独立内容包，动物、服饰、主题套装、闲置小动作、声音、闲置玩具与脚印样式都可单独更新；只有涉及新功能或全新基础动作形态时才需要更新软件。',
        },
        {
          q: '现在有多少动物和衣服？为什么网页里只有几只？',
          a: `为了保证网页打开快、滚动轻巧，本页只精选了 ${c.demoCharacters} 只动物与几套搭配供预览。实际 Windows 软件已内置 ${c.characters} 只动物、${c.outfits} 件可单独混搭的服饰、${c.sets} 套主题搭配和 ${c.idleMoves} 种闲置小动作。`,
        },
        {
          q: '为什么现在下载按钮还不能点？',
          a: '我们希望在首个正式版前完成多屏实机验证、清理与性能优化，因此发布前不放临时下载链接。首个正式版发布后将同步开放下载。',
        },
      ],
    },
    footerTitle: '轻巧留在桌面，不打扰手头的事。',
    footerStats: (c) =>
      `Windows 完整版内置：${c.characters} 只动物 · ${c.outfits} 件可搭配服饰 · ${c.sets} 套主题搭配 · ${c.idleMoves} 种闲置小动作 · ${c.acts} 种动作状态。`,
    footerPrivacy:
      '只在检查和下载更新时联网，不上传任何数据；键盘互动默认关闭，不记录按了什么键；本页不加载第三方脚本或统计跟踪。',
    footerNoticeHeading: '参考与移植来源（NOTICE.md）',
    footerNoticeBody:
      '本项目参考并移植自 brocketdesign/cat-cursor（v1.4，提交 f4417f81）。上游未声明许可证，相关权利归原作者所有，对应关系见仓库 docs/porting.md 与 NOTICE.md。',
    footerLicenseHeading: '许可',
    footerLicenseBody: 'DeskPaw 自己编写的部分采用 MITNC-1.1 许可公开，不包括上述上游移植内容。',
    footerAudioHeading: '声音来源',
    footerAudioBody:
      '程序不含上游音频；动物叫声与呼噜剪辑自逐条核对过的 CC0 / 公有领域真实录音，点击与滚动音效为自合成，详见 crates/audio/sounds/README.md。',
    footerFontsHeading: '随站字体',
    footerFontsBody:
      'Rubik、JetBrains Mono、Noto Sans CJK SC 与基于思源黑体 Heavy 裁剪改名的 DeskPaw Display SC，均按 SIL OFL 1.1 随站分发。',
    footerRepoLink: '查看 GitHub 仓库',
  },
  en: {
    pageTitle: 'DeskPaw — A Tiny Pet That Chases Your Cursor',
    brand: 'DESKPAW',
    navAnimals: 'Pets',
    navOutfits: 'Outfits',
    navActions: 'Moves',
    navPlayground: 'Try Live',
    navDetails: 'Details',
    cursorOn: 'Pet Cursor: ON',
    cursorOff: 'Pet Cursor: OFF',
    cursorLabel: 'Toggle full-page pet cursor',
    touchHint: 'Tap anywhere on the page and the pet will run over',
    langSwitch: '中文',
    heroEyebrow: 'AUTHENTIC DESKTOP ART · LIGHTWEIGHT WEB PREVIEW',
    heroLines: ['A TINY PET', 'THAT CHASES', 'YOUR CURSOR'],
    heroLead: (c) =>
      `DeskPaw is a lightweight Windows 10/11 desktop pet that chases your cursor, dresses up, eats treats, and plays with yarn. Preview ${c.demoCharacters} curated pets here—the full Windows app ships with ${c.characters} pets, ${c.outfits} outfit pieces, and ${c.idleMoves} idle moves.`,
    downloadSoon: 'Windows · Coming Soon',
    downloadNote: 'Downloads open with v1.0 · More pets & outfits inside the app',
    exploreBtn: 'Scroll the Showcase',
    playgroundJumpBtn: 'Jump to Playground',
    reducedNotice: 'Reduced motion is enabled. Scroll animations are paused; pick any beat or animal below.',
    sectionEyebrows: {
      animals: '01 CURATED PETS · SCROLL TO SWAP CONTINUOUSLY',
      outfits: '02 OUTFITS & COAT · LAYERED ON THE SAME STAGE',
      actions: '03 ACTIONS & FOOTPRINTS · SMOOTH NATURAL MOTION',
    },
    sectionHints: {
      animals: 'Scroll down to hop into the next pet, scroll back to reverse—your cursor pet matches live',
      outfits: 'Scroll to layer a hat, glasses, outfit, boots, and custom coat colors—scroll back to reverse step by step',
      actions: 'Every paw step leaves snow, wet, or mud tracks while showcasing built-in idle animations',
    },
    sectionHintReduced: 'Pick any pet, outfit step, or action below—your cursor pet updates live',
    sectionCounters: {
      animals: (cur, total, all) => `DEMO ${String(cur).padStart(2, '0')} / ${String(total).padStart(2, '0')} · ${all} IN APP`,
      outfits: (cur, total, outfits) => `OUTFIT ${String(cur).padStart(2, '0')} / ${String(total).padStart(2, '0')} · ${outfits} PIECES IN APP`,
      actions: (cur, total, moves) => `MOVES ${String(cur).padStart(2, '0')} / ${String(total).padStart(2, '0')} · ${moves} IDLE MOVES`,
    },
    hopBtn: 'Hop!',
    trackLabels: { snow: 'Snow Prints', wet: 'Wet Prints', mud: 'Mud Prints' },
    playground: {
      eyebrow: '04 INTERACTIVE PLAYGROUND · TRY IT HERE',
      title: 'Pick a pet, feed treats & toss yarn',
      lead: (c) =>
        `Try ${c.demoCharacters} curated pets, ready-made outfits, and custom coats right here—feed dried fish, fling the yarn ball, and sync straight to your cursor pet. More pets, ${c.outfits} mix-and-match pieces, and per-part fur coloring are all in the Windows app.`,
      arenaHint: 'Click the pet to interact, or toss a yarn ball to drag, fling, and watch it pounce',
      syncBadge: 'Synced to Cursor Pet',
      feedBtn: 'Feed Fish',
      tossBallBtn: 'Toss Yarn Ball',
      stowBallBtn: 'Stow Yarn Ball',
      randomBtn: 'Random Look',
      resetBtn: 'Reset Look',
      tabAnimals: 'Pets',
      tabLooks: 'Outfits',
      tabCoat: 'Coat Color',
      moreInAppAnimals: (c) =>
        `Showing ${c.demoCharacters} curated pets on the web. The Windows app includes all ${c.characters} built-in cats, dogs, ducks, fox, bunny, bear, and hamster—plus future content packs.`,
      moreInAppLooks: (c) =>
        `Showing curated outfits on the web. The Windows app includes ${c.outfits} mix-and-match pieces across 7 areas and ${c.sets} theme sets, with per-item recoloring and saved looks.`,
      moreInAppCoats:
        'Showing 2 preset coats on the web. The Windows app lets you tint fur, markings, paws, inner ears, and nose individually with exact color inputs.',
      quickMovesLabel: 'Try a move',
    },
    ending: {
      featuresEyebrow: 'KEY FEATURES',
      featuresTitle: 'Lightweight by design, ready to live on your desktop',
      features: (c) => [
        {
          tag: 'SMOOTH & LIGHT',
          title: 'Fluid Motion With No Hard Cuts',
          body: 'Running, turning, rolling, stretching, and idle moves blend seamlessly into one another, and only the small area around your pet is redrawn to keep everyday resource usage low.',
        },
        {
          tag: `${c.characters} PETS · ${c.outfits} PIECES`,
          title: 'Visual Wardrobe, Coat Colors & Theme Sets',
          body: `Includes ${c.characters} built-in cats, dogs, ducks, fox, bunny, bear, and hamster, ${c.outfits} mix-and-match pieces across 7 areas, and ${c.sets} theme sets—click thumbnails to dress up, save named looks, and recolor fur or outlines.`,
        },
        {
          tag: 'CURSOR / DESKTOP',
          title: 'Feed, Toss Yarn, Footprints & Idle Play',
          body: `Follows your cursor or lounges anywhere on screen with a custom-drawn right-click menu—feed dried fish, toss a yarn ball, leave snow, wet, or mud tracks, and enjoy 4 idle toys (yarn ball, wind-up mouse, feather, plush fish) plus ${c.idleMoves} idle moves.`,
        },
        {
          tag: 'SEPARATE UPDATES',
          title: 'Update 7 Content Types Independently',
          body: 'New animals, outfits, theme sets, idle moves, sounds, idle toys, and footprint styles arrive as digitally verified content packs without reinstalling the whole app, checking and loading quietly in the background.',
        },
        {
          tag: 'OUT OF YOUR WAY',
          title: 'Click-Through, Auto-Start & 6 Custom Hotkeys',
          body: 'Click-through overlay with an optional click-point dot when hiding the system arrow, optional launch at startup in Settings (off by default, starts quietly in the background without admin rights), 6 customizable global hotkeys (default Ctrl+Alt+Shift+C toggle), and direct typing for every slider and color.',
        },
        {
          tag: 'HONEST & CLEAR',
          title: 'Clear Attribution, Zero Telemetry',
          body: 'Original DeskPaw code is published under MITNC-1.1. Animal audio uses verified CC0 / public domain recordings or synthesized sounds, with full credits listed.',
        },
      ],
      privacyEyebrow: 'PRIVACY COMMITMENT',
      privacyTitle: 'Online only for updates. Zero tracking, zero keylogging.',
      privacyCards: [
        {
          title: 'Network Access Strictly for Updates',
          body: 'DeskPaw connects only to check for and download signed app or content updates, and never uploads user data. Turn off auto-update anytime in Settings; once off, it connects only when you manually click "Check for updates".',
        },
        {
          title: 'Keyboard Interaction Off by Default, No Keys Logged',
          body: 'When off, no keyboard input device is registered at all. When enabled, keystrokes map only to ~15 rough physical zones to animate the mini keyboard—the actual key is discarded immediately and never saved, logged, or sent.',
        },
        {
          title: 'Zero Analytics on This Website',
          body: 'This landing page makes zero third-party requests—no trackers, cookies, or external font links. Pre-rendered pet animations and fonts are hosted right alongside the page with no heavy GPU shaders.',
        },
      ],
      sysEyebrow: 'SYSTEM REQUIREMENTS & DOWNLOAD',
      sysTitle: 'Built for Windows 10/11 first',
      sysList: [
        'OS: Windows 10 / Windows 11 (64-bit)',
        'Graphics: Hardware-accelerated DirectX 12 by default (falls back automatically when no GPU is available, plus a --display layered compatibility mode)',
        'Storage: Single portable executable; settings stored locally in %LOCALAPPDATA%\\DeskPaw',
        'Roadmap: Shared core is separated from Windows code; macOS is planned after v1.0',
      ],
      downloadCardTitle: 'Windows v1.0 Release Coming Soon',
      downloadCardBody:
        'We are wrapping up final real-hardware verification and polish before v1.0. Try the playground above or follow progress on GitHub.',
      faqEyebrow: 'FAQ',
      faqTitle: 'Common Questions',
      faq: (c) => [
        {
          q: 'Will DeskPaw block my clicks, text selection, or slow down my PC?',
          a: 'No. The pet overlay is click-through, so buttons and text selection work normally underneath, and only the small area around the pet is redrawn. You can keep a crisp click-point dot or toggle DeskPaw anytime with Ctrl+Alt+Shift+C.',
        },
        {
          q: 'Does keyboard interaction record passwords or what I type?',
          a: 'Never. It is off by default and registers no keyboard listener while off. When turned on, a key press is converted immediately into one of ~15 rough physical zones and the actual key value is discarded—never stored, logged, or uploaded.',
        },
        {
          q: 'Will I need to reinstall the whole app for new animals, outfits, or moves?',
          a: 'Not for content built on existing styles. DeskPaw supports digitally verified content packs across 7 types—animals, garments, theme sets, idle moves, sounds, idle toys, and footprint styles; only brand-new features or core motion types require an app update.',
        },
        {
          q: 'How many pets and outfits are included? Why does the website only show a few?',
          a: `To keep this web page fast and light on every computer, it showcases ${c.demoCharacters} curated pets and ready-made outfits. The Windows app includes all ${c.characters} built-in animals, ${c.outfits} individual garment pieces, ${c.sets} theme sets, and ${c.idleMoves} idle moves.`,
        },
        {
          q: 'Why is the download button disabled?',
          a: 'We are finishing final pre-release checks, cleanup, and Windows hardware testing before publishing v1.0. Downloads will open here as soon as v1.0 ships.',
        },
      ],
    },
    footerTitle: 'Lightweight company for your desktop, never in the way.',
    footerStats: (c) =>
      `In the Windows app: ${c.characters} animals · ${c.outfits} outfit pieces · ${c.sets} theme sets · ${c.idleMoves} idle moves · ${c.acts} expressions and actions.`,
    footerPrivacy:
      'Connects only to check for and download updates, never uploads data; keyboard interaction is off by default and discards keys immediately. Zero trackers on this site.',
    footerNoticeHeading: 'Attribution & Porting (NOTICE.md)',
    footerNoticeBody:
      'References and ports portions of brocketdesign/cat-cursor (v1.4, commit f4417f81). Upstream declares no license; all rights remain with its original author. See NOTICE.md and docs/porting.md.',
    footerLicenseHeading: 'License',
    footerLicenseBody:
      'Original code written for DeskPaw is licensed under MITNC-1.1, excluding upstream-ported portions.',
    footerAudioHeading: 'Audio Sources',
    footerAudioBody:
      'Contains no upstream audio. Animal sounds are edited from verified CC0 / public domain recordings and interaction sounds are synthesized; see crates/audio/sounds/README.md.',
    footerFontsHeading: 'Bundled Fonts',
    footerFontsBody:
      'Rubik, JetBrains Mono, Noto Sans CJK SC, and DeskPaw Display SC (renamed subset derived from Source Han Sans SC Heavy) are self-hosted under SIL OFL 1.1.',
    footerRepoLink: 'View on GitHub',
  },
};
