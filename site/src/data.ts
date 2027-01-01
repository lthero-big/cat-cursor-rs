import { GENERATED_COUNTS } from './pkg/catalog-counts';

export type Lang = 'zh' | 'en';
export type StageSection = 'animals' | 'outfits' | 'actions';

export interface WornSpec {
  item: string;
  colors?: string[];
}

export type OutfitMap = Record<string, WornSpec>;
export type CoatMap = Record<string, string>;

export interface StageBeat {
  id: string;
  section: StageSection;
  /** Index within its section (01..07 / 01..05 / 01..05). */
  indexLabel: string;
  /** Built-in character ID from `crates/core/characters/`. */
  characterId: string;
  /** Real outfit map (undefined = character's own default outfit). */
  outfit?: OutfitMap;
  /** Real coat color overrides keyed by `ColorSlot.key`. */
  coat?: CoatMap;
  /** Optional smooth coat-color interpolation from previous beat's coat. */
  coatLerpFrom?: CoatMap;
  /** Showcase 3/4 facing angle in radians (-PI/2 is straight front). */
  heading: number;
  /** Signature idle move played while resting on this beat. */
  idleMove: '' | 'sway' | 'hop' | 'nod' | 'pounce' | 'spin' | 'loaf';
  /** Patrol walking loop across the stage with real paw prints (Actions Beat 1). */
  patrol?: boolean;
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
 * Tuxedo's real built-in colors (`crates/core/characters/03-tuxedo.json`) and a
 * real custom caramel coat palette from DeskPaw's studio swatches (`COAT_COLORS`).
 */
const TUXEDO_BASE_COAT: CoatMap = {
  fur: '#17181C',
  fur2: '#FBFAF6',
};

const TUXEDO_CARAMEL_COAT: CoatMap = {
  fur: '#E2742B',
  fur2: '#FBF8F2',
};

/**
 * 17 continuous beats sharing ONE fixed stage across 3 seamless chapters:
 * - Beats 00..06: 7 visually distinct animals from `crates/core/characters/`
 * - Beats 07..11: 5 dress-up steps (Hat -> +Glasses -> +Outfit -> +Shoes -> Coat Color)
 * - Beats 12..16: 5 action beats (Footprints Walk -> Sway -> Pounce -> Spin -> Loaf)
 * Every background/ink pair is verified >= 5.1:1 WCAG AA contrast.
 */
export const STAGE_BEATS: StageBeat[] = [
  // ─── CHAPTER 2: ANIMALS (0..6) ───────────────────────────────────────────
  {
    id: 'marmalade',
    section: 'animals',
    indexLabel: '01',
    characterId: 'marmalade',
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
      chip1: '猫 · 虎斑',
      chip2: '左右扭动',
      blurb: '圆润虎斑纹加一双圆眼，追光标、拍爪子、停下来揣手趴着都顺手。',
    },
    en: {
      poster: 'MARMALADE',
      name: 'Marmalade',
      chip1: 'Cat · Tabby',
      chip2: 'Gentle Sway',
      blurb: 'Classic striped tabby built right on the live rig—chases, swats, and loafs on cue.',
    },
  },
  {
    id: 'bunny',
    section: 'animals',
    indexLabel: '02',
    characterId: 'bunny',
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
    id: 'corgi',
    section: 'animals',
    indexLabel: '04',
    characterId: 'corgi',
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
      chip1: '狗 · 短腿大耳',
      chip2: '跟节奏点头',
      blurb: '短腿长身配一对大立耳，小碎步跑起来跟节奏点头。',
    },
    en: {
      poster: 'CORGI',
      name: 'Corgi',
      chip1: 'Dog · Short Legs',
      chip2: 'Rhythm Nod',
      blurb: 'Long back, quick short legs, and big ears bobbing to the beat.',
    },
  },
  {
    id: 'husky',
    section: 'animals',
    indexLabel: '05',
    characterId: 'husky',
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
      chip1: '狗 · 灰白双色',
      chip2: '原地转圈',
      blurb: '冰蓝眼眸与卷尾，精力充沛，原地转圈也不嫌累。',
    },
    en: {
      poster: 'HUSKY',
      name: 'Husky',
      chip1: 'Dog · Ice Eyes',
      chip2: 'Spot Spin',
      blurb: 'Slate coat, bright ice eyes, and curled tail—ready to spin on the spot.',
    },
  },
  {
    id: 'hamster',
    section: 'animals',
    indexLabel: '06',
    characterId: 'hamster',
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
      chip1: '仓鼠 · 圆滚团子',
      chip2: '揣手趴着',
      blurb: '小小圆耳配团子身材，停下来揣手趴着就像一颗热呼呼的饭团。',
    },
    en: {
      poster: 'HAMSTER',
      name: 'Hamster',
      chip1: 'Hamster · Round Puff',
      chip2: 'Cozy Loaf',
      blurb: 'Tiny round ears and a compact chubby frame that folds neatly into a loaf.',
    },
  },
  {
    id: 'tuxedo',
    section: 'animals',
    indexLabel: '07',
    characterId: 'tuxedo',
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
      chip1: '猫 · 默认配红蝴蝶结',
      chip2: '准备换装',
      blurb: `黑白燕尾服自带红色领结，往下滑继续给它一层层搭上 ${GENERATED_COUNTS.outfits} 件真实服饰里的单品。`,
    },
    en: {
      poster: 'TUXEDO',
      name: 'Tuxedo',
      chip1: 'Cat · Red Bow Included',
      chip2: 'Ready to Dress',
      blurb: `Crisp black-and-white coat with its built-in red bow—keep scrolling to layer real pieces from all ${GENERATED_COUNTS.outfits} garments.`,
    },
  },

  // ─── CHAPTER 3: DRESS-UP (7..11) — SEAMLESS ON TUXEDO ────────────────────
  {
    id: 'dress-hat',
    section: 'outfits',
    indexLabel: '01',
    characterId: 'tuxedo',
    outfit: {
      neck: { item: 'bow' },
      head: { item: 'beret' },
    },
    heading: -1.20,
    idleMove: 'nod',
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
      blurb: '先扣一顶正红贝雷帽。帽饰、动物头套与主题帽盔都能按部位自由叠搭，光标宠物同步戴上。',
    },
    en: {
      poster: 'ADD A HAT',
      name: 'Hat',
      chip1: 'Head · Beret',
      chip2: 'Layered on Scroll',
      blurb: 'Start with a crimson beret from the real wardrobe—caps, animal hoods, and theme hats all swap cleanly and sync to your cursor.',
    },
  },
  {
    id: 'dress-glasses',
    section: 'outfits',
    indexLabel: '02',
    characterId: 'tuxedo',
    outfit: {
      neck: { item: 'bow' },
      head: { item: 'beret' },
      eyes: { item: 'heart-glasses' },
    },
    heading: -1.88,
    idleMove: 'sway',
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
      blurb: '接着架上粉色爱心眼镜。圆框、墨镜、海盗眼罩都挂在独立眼部槽位，不会顶掉帽子。',
    },
    en: {
      poster: 'ADD GLASSES',
      name: 'Glasses',
      chip1: 'Eyes · Heart Glasses',
      chip2: 'Hat Stays On',
      blurb: 'Next, pink heart glasses snap onto the eye slot—round frames, shades, and eye patches never overwrite your hat.',
    },
  },
  {
    id: 'dress-body',
    section: 'outfits',
    indexLabel: '03',
    characterId: 'tuxedo',
    outfit: {
      neck: { item: 'bow' },
      head: { item: 'beret' },
      eyes: { item: 'heart-glasses' },
      body: { item: 'musketeer-tabard' },
    },
    heading: -1.04,
    idleMove: 'hop',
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
      chip1: '衣服 · 火枪手罩衣',
      chip2: '按需启用扩展管线',
      blurb: '披上带金边垂摆的火枪手罩衣。需要扩展着色器的立体披风、裙摆与头套都在这一刻按需编译，绝不拖慢首屏。',
    },
    en: {
      poster: 'ADD OUTFIT',
      name: 'Outfit',
      chip1: 'Body · Musketeer Tabard',
      chip2: 'On-Demand Extras Shader',
      blurb: 'Layer on the trimmed musketeer tabard. Extended-shader garments like coats, drapes, and hoods compile on demand without slowing first paint.',
    },
  },
  {
    id: 'dress-feet',
    section: 'outfits',
    indexLabel: '04',
    characterId: 'tuxedo',
    outfit: {
      neck: { item: 'bow' },
      head: { item: 'beret' },
      eyes: { item: 'heart-glasses' },
      body: { item: 'musketeer-tabard' },
      feet: { item: 'rain-boots' },
    },
    heading: -1.96,
    idleMove: 'nod',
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
      chip2: '四爪同步穿戴',
      blurb: '四只小爪一起换上明黄雨靴。运动鞋、短靴、女仆小皮鞋都能直接点图穿脱，还能各自改色。',
    },
    en: {
      poster: 'ADD SHOES',
      name: 'Shoes',
      chip1: 'Feet · Rain Boots',
      chip2: 'All Four Paws',
      blurb: 'Slip bright yellow rain boots onto all four paws—sneakers, ankle boots, and Mary Janes are all mix-and-match and tintable.',
    },
  },
  {
    id: 'dress-coat',
    section: 'outfits',
    indexLabel: '05',
    characterId: 'tuxedo',
    outfit: {
      neck: { item: 'bow' },
      head: { item: 'beret' },
      eyes: { item: 'heart-glasses' },
      body: { item: 'musketeer-tabard' },
      feet: { item: 'rain-boots' },
    },
    coat: TUXEDO_CARAMEL_COAT,
    coatLerpFrom: TUXEDO_BASE_COAT,
    heading: -1.16,
    idleMove: 'sway',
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
      chip2: '真实毛色槽位',
      blurb: '衣服穿好还能直接改毛色：主毛色、浅色毛、脚爪、耳内与鼻子按角色真实部位拆分，往回滑立刻还原黑白燕尾服。',
    },
    en: {
      poster: 'CUSTOM COAT',
      name: 'Coat Color',
      chip1: 'Coat · Caramel Cream',
      chip2: 'Real Color Slots',
      blurb: 'Recolor any quadruped coat slot—primary fur, markings, paws, inner ears, and nose—and scroll back to reverse cleanly.',
    },
  },

  // ─── CHAPTER 4: ACTIONS & FOOTPRINTS (12..16) ────────────────────────────
  {
    id: 'act-prints',
    section: 'actions',
    indexLabel: '01',
    characterId: 'tuxedo',
    outfit: {
      neck: { item: 'bow' },
      head: { item: 'beret' },
      eyes: { item: 'heart-glasses' },
      body: { item: 'musketeer-tabard' },
    },
    coat: TUXEDO_CARAMEL_COAT,
    heading: -1.12,
    idleMove: '',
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
      chip2: '按骨骼落爪印下',
      blurb: '脱掉雨靴迈开脚步，每只爪子落地都会按物种印下真实脚印——下方可切换雪地、湿印与泥印，光标宠物走动也会一起留痕。',
    },
    en: {
      poster: 'PAW PRINTS',
      name: 'Footprints',
      chip1: 'Snow · Wet · Mud',
      chip2: 'Real Paw Contacts',
      blurb: 'Every step stamps species-matched footprints right where the paws touch down—switch snow, wet, or mud below as your cursor pet leaves tracks too.',
    },
  },
  {
    id: 'act-sway',
    section: 'actions',
    indexLabel: '02',
    characterId: 'tuxedo',
    outfit: {
      neck: { item: 'bow' },
      head: { item: 'beret' },
      eyes: { item: 'heart-glasses' },
      body: { item: 'musketeer-tabard' },
    },
    coat: TUXEDO_CARAMEL_COAT,
    heading: -1.14,
    idleMove: 'sway',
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
      chip2: '骨骼弹簧过渡',
      blurb: '光标停下歇一会儿，它会跟着节拍轻轻左右摇晃身体和尾巴，随时移动鼠标都能平滑衔接跑动，不硬切。',
    },
    en: {
      poster: 'GENTLE SWAY',
      name: 'Sway',
      chip1: 'Idle Move · Calm',
      chip2: 'Spring-Blended Rig',
      blurb: 'When your pointer rests, it sways side to side with its tail—and smoothly blends right back into a run the instant you move.',
    },
  },
  {
    id: 'act-pounce',
    section: 'actions',
    indexLabel: '03',
    characterId: 'tuxedo',
    outfit: {
      neck: { item: 'bow' },
      head: { item: 'beret' },
      eyes: { item: 'heart-glasses' },
      body: { item: 'musketeer-tabard' },
    },
    coat: TUXEDO_CARAMEL_COAT,
    heading: -1.94,
    idleMove: 'pounce',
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
    characterId: 'tuxedo',
    outfit: {
      neck: { item: 'bow' },
      head: { item: 'beret' },
      eyes: { item: 'heart-glasses' },
      body: { item: 'musketeer-tabard' },
    },
    coat: TUXEDO_CARAMEL_COAT,
    heading: -1.16,
    idleMove: 'spin',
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
      blurb: '四条腿交替小步转完一整圈，披风与帽子跟着头身一起自然摆动。',
    },
    en: {
      poster: 'SPOT SPIN',
      name: 'Spin',
      chip1: 'Idle Move · Lively',
      chip2: 'Full 360° Twirl',
      blurb: 'Quick alternating paw steps spin a full 360° on the spot while hats, collars, and capes sway along naturally.',
    },
  },
  {
    id: 'act-loaf',
    section: 'actions',
    indexLabel: '05',
    characterId: 'tuxedo',
    outfit: {
      neck: { item: 'bow' },
      head: { item: 'beret' },
      eyes: { item: 'heart-glasses' },
      body: { item: 'musketeer-tabard' },
    },
    coat: TUXEDO_CARAMEL_COAT,
    heading: -1.88,
    idleMove: 'loaf',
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
      blurb: '把前爪拢进胸前、尾巴贴地卷好、半闭着眼小憩一会儿——继续往下滑，直接进体验区亲手给它换装喂食。',
    },
    en: {
      poster: 'COZY LOAF',
      name: 'Loaf',
      chip1: 'Idle Move · Calm',
      chip2: 'Tucked Paws & Soft Eyes',
      blurb: 'Folds both front paws neatly underneath with half-closed eyes—keep scrolling into the live playground to dress, feed, and play.',
    },
  },
];

export const SECTION_RANGES: Record<StageSection, { start: number; end: number }> = {
  animals: { start: 0, end: 6 },
  outfits: { start: 7, end: 11 },
  actions: { start: 12, end: 16 },
};

export interface CatalogCounts {
  characters: number;
  outfits: number;
  sets: number;
  idleMoves: number;
  acts: number;
}

export const DEFAULT_COUNTS: CatalogCounts = { ...GENERATED_COUNTS };

/** Quick coat swatches matching `crates/app/src/studio/pages.rs`. */
export const COAT_SWATCHES: string[] = [
  '#FBF8F2',
  '#F2E2C6',
  '#EDB861',
  '#E2742B',
  '#A86438',
  '#5C3C2E',
  '#8F99A6',
  '#3F444F',
  '#16171C',
  '#F4B6C2',
];

export const DETAIL_SWATCHES: string[] = [
  '#F6B8BE',
  '#ED808C',
  '#D96B78',
  '#F2CCB8',
  '#D9B48C',
  '#9C5A3C',
  '#5C3D2E',
  '#3A3840',
  '#161418',
  '#FBF8F2',
];

export const GARMENT_SWATCHES: string[] = [
  '#2F8F83',
  '#D8392F',
  '#F2C53D',
  '#2F4B8F',
  '#4FA751',
  '#8A5CC2',
  '#EE5E90',
  '#6D4B2F',
  '#2B2833',
  '#FBFAF5',
];

export const SLOT_LABELS: Record<string, { zh: string; en: string }> = {
  head: { zh: '头饰', en: 'Head' },
  eyes: { zh: '眼镜', en: 'Eyes' },
  ears: { zh: '耳机', en: 'Ears' },
  neck: { zh: '颈饰', en: 'Neck' },
  body: { zh: '衣服', en: 'Body' },
  back: { zh: '背饰', en: 'Back' },
  feet: { zh: '鞋子', en: 'Feet' },
  sets: { zh: '套装', en: 'Sets' },
};

export const CATEGORY_LABELS: Record<string, { zh: string; en: string }> = {
  all: { zh: '全部', en: 'All' },
  cat: { zh: '猫', en: 'Cats' },
  dog: { zh: '狗', en: 'Dogs' },
  other: { zh: '兔和其他', en: 'Others' },
  duck: { zh: '鸭', en: 'Ducks' },
  custom: { zh: '自定义', en: 'Custom' },
};

export const HEAD_GROUP_LABELS: Record<string, { zh: string; en: string }> = {
  all: { zh: '全部', en: 'All' },
  hat: { zh: '帽饰', en: 'Hats' },
  hood: { zh: '头套', en: 'Hoods' },
  theme: { zh: '主题', en: 'Theme' },
};

export const COLOR_SLOT_EN: Record<string, string> = {
  fur: 'Main Fur',
  fur2: 'Markings',
  socks: 'Paws',
  muzzle: 'Muzzle',
  inner: 'Inner Ear',
  nose: 'Nose',
};

/** Optional English names for known built-in garments; future items gracefully show their catalog name. */
export const GARMENT_NAME_EN: Record<string, string> = {
  'santa-hat': 'Santa Hat',
  cap: 'Cap',
  'top-hat': 'Top Hat',
  beanie: 'Beanie',
  beret: 'Beret',
  'pearl-turban': 'Pearl Turban',
  'maid-headband': 'Maid Headband',
  'bear-hood': 'Bear Hood',
  'bunny-hood': 'Bunny Hood',
  'shark-hood': 'Shark Hood',
  'dino-hood': 'Dino Hood',
  'frog-hood': 'Frog Hood',
  'wizard-hat': 'Wizard Hat',
  'pirate-hat': 'Pirate Hat',
  'musketeer-hat': 'Musketeer Hat',
  'knight-helm': 'Knight Helm',
  'merchant-cap': 'Merchant Cap',
  'round-glasses': 'Round Glasses',
  sunglasses: 'Sunglasses',
  'heart-glasses': 'Heart Glasses',
  eyepatch: 'Eyepatch',
  collar: 'Bell Collar',
  bow: 'Bow Tie',
  scarf: 'Scarf',
  'maid-collar': 'Maid Collar',
  sweater: 'Sweater',
  'striped-shirt': 'Striped Shirt',
  overalls: 'Overalls',
  'maid-dress': 'Maid Dress',
  'pirate-coat': 'Pirate Coat',
  'musketeer-tabard': 'Musketeer Tabard',
  'knight-armor': 'Knight Armor',
  'merchant-vest': 'Merchant Vest',
  cape: 'Cape',
  backpack: 'Backpack',
  'grand-cloak': 'Grand Cloak',
  'wizard-cloak': 'Wizard Cloak',
  'maid-apron': 'Maid Apron',
  'merchant-pack': 'Merchant Pack',
  sneakers: 'Sneakers',
  'rain-boots': 'Rain Boots',
  'ankle-boots': 'Ankle Boots',
  'maid-shoes': 'Maid Shoes',
  headphones: 'Headphones',
  earbuds: 'Earbuds',
  earmuffs: 'Earmuffs',
};

export const SET_NAME_EN: Record<string, string> = {
  maid: 'Maid',
  wizard: 'Wizard',
  pirate: 'Pirate',
  musketeer: 'Musketeer',
  knight: 'Knight',
  merchant: 'Merchant',
};

export const IDLE_MOVE_EN: Record<string, string> = {
  sway: 'Sway',
  pounce: 'Pounce',
  nod: 'Nod',
  hop: 'Hop',
  spin: 'Spin',
  loaf: 'Loaf',
};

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
  fallbackNotice: string;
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
    clearOutfitBtn: string;
    tabAnimals: string;
    tabWardrobe: string;
    tabCoat: string;
    garmentColorTitle: string;
    primaryColor: string;
    secondaryColor: string;
    coatResetBtn: string;
    coatUnsupported: string;
    hexLabel: string;
    emptySlotHint: string;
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
    heroEyebrow: 'RUST + WGPU 实时渲染 · 就在此页运行',
    heroLines: ['一只小宠', '跟着光标', '住进桌面'],
    heroLead: (c) =>
      `这只追着你鼠标跑的小家伙不是视频，而是真正的 DeskPaw 引擎。内置 ${c.characters} 只动物、${c.outfits} 件服饰与 ${c.idleMoves} 种闲置小动作，首版面向 Windows 10/11。`,
    downloadSoon: 'Windows 版 · 即将发布',
    downloadNote: '首个正式版发布前暂不开放下载',
    exploreBtn: '往下滑看展示',
    playgroundJumpBtn: '直接去体验区',
    fallbackNotice: '当前浏览器未启用 WebGL，已切换为真实引擎预渲染静态图，内容与按钮均可正常使用。',
    reducedNotice: '已检测到“减少动态效果”，已关闭滚动动画；点击下方按钮可直接切换各阶段与动物。',
    sectionEyebrows: {
      animals: '01 换动物 · 向下滚动连续切换',
      outfits: '02 换装与毛色 · 同舞台逐层穿戴',
      actions: '03 动作与脚印 · 骨骼平滑过渡',
    },
    sectionHints: {
      animals: '往下滑转身换下一只，往回滑原路倒回；光标旁的小宠同步变身',
      outfits: '随滑动依次穿上帽子、眼镜、衣服、鞋子再换毛色，往回滑逐层脱下还原',
      actions: '走动时按爪形留下雪地/湿/泥脚印，并依次展示已有闲置动作',
    },
    sectionHintReduced: '点击下方按钮直接切换角色、换装阶段或动作，光标宠物同步变化',
    sectionCounters: {
      animals: (cur, total, all) => `动物 ${String(cur).padStart(2, '0')} / ${String(total).padStart(2, '0')} · 共内置 ${all} 只`,
      outfits: (cur, total, outfits) => `换装 ${String(cur).padStart(2, '0')} / ${String(total).padStart(2, '0')} · 共 ${outfits} 件单品`,
      actions: (cur, total, moves) => `动作 ${String(cur).padStart(2, '0')} / ${String(total).padStart(2, '0')} · ${moves} 种闲置动作`,
    },
    hopBtn: '蹦一下',
    trackLabels: { snow: '雪地脚印', wet: '湿脚印', mud: '泥脚印' },
    playground: {
      eyebrow: '04 实时互动体验区 · 数据直读项目核心',
      title: '亲手搭配，直接玩起来',
      lead: (c) =>
        `直接运行在浏览器里的简化桌宠工作台：从 ${c.characters} 只内置动物、${c.outfits} 件服饰与 ${c.sets} 套主题搭配中自由组合，修改毛色、喂小鱼干、扔毛线球——选好的样子实时同步到光标宠物。`,
      arenaHint: '点击小宠可互动，扔出毛线球后可拖动甩出或看它自己追着拍打',
      syncBadge: '已同步至光标宠物',
      feedBtn: '喂小鱼干',
      tossBallBtn: '丢毛线球',
      stowBallBtn: '收起毛线球',
      randomBtn: '随机搭配',
      clearOutfitBtn: '脱下全部',
      tabAnimals: '选动物',
      tabWardrobe: '点图换装',
      tabCoat: '改毛色',
      garmentColorTitle: '当前单品配色',
      primaryColor: '主色',
      secondaryColor: '辅色',
      coatResetBtn: '恢复默认毛色',
      coatUnsupported: '图片角色不支持单独修改毛色。',
      hexLabel: '十六进制色值',
      emptySlotHint: '点击任意服装图片即可穿上，再点一次脱下；穿戴带前置要求的部件会自动配齐内搭。',
      quickMovesLabel: '试个动作',
    },
    ending: {
      featuresEyebrow: '核心特色 · 均已在当前程序实现',
      featuresTitle: '轻巧顺手，每一处都为长期挂在桌面设计',
      features: (c) => [
        {
          tag: 'RUST + WGPU',
          title: '真实骨骼渲染，拒绝硬切',
          body: '四足角色由程序骨骼与着色器实时绘制，动作之间由弹簧平滑衔接；按包围盒剪裁着色面积，静止与跑动都保持低开销。',
        },
        {
          tag: `${c.characters} 只动物 · ${c.outfits} 件服饰`,
          title: '看图换装、改毛色、导入图片',
          body: `内置 ${c.characters} 只猫狗与小动物，${c.outfits} 件跨 7 个部位的服饰与 ${c.sets} 套主题搭配；支持逐部位自定义毛色与描边，也能导入本地 PNG 当图片桌宠。`,
        },
        {
          tag: '跟随 / 桌宠双模式',
          title: '喂食、丢球、脚印与闲置小动作',
          body: `默认跟随光标，也能随时放回桌面任意角落；右键宠物打开自绘快捷菜单，支持喂小鱼干、扔毛线球、雪地/湿/泥脚印、4 种闲置玩具与 ${c.idleMoves} 种闲置小动作。`,
        },
        {
          tag: '独立内容包',
          title: '动物与服装单独更新',
          body: '基于已有骨骼与形状的新动物、新服装通过 Ed25519 签名内容包分发，无需重新安装整个软件；启动在后台校验，不阻塞首帧。',
        },
        {
          tag: '可控且克制',
          title: '精确点击、多屏与全局热键',
          body: '支持隐藏系统箭头时保留点击圆点；提供 wgpu 与分层窗口两种显示方式，随时用托盘或 Ctrl+Alt+Shift+C 开关，设置与数值均可直接输入。',
        },
        {
          tag: '透明合规',
          title: '来源清晰，无统计零上传',
          body: '自编代码采用 MITNC-1.1 公开；动物音效均逐条核对自 CC0 / 公有领域真实录音或自合成，隐私边界写明在程序与文档里。',
        },
      ],
      privacyEyebrow: '隐私承诺',
      privacyTitle: '只在更新时联网，从不偷看你的键盘与数据',
      privacyCards: [
        {
          title: '只在检查与下载更新时联网',
          body: '程序不收集任何使用统计，不上传设备信息、设置或本地文件。设置页“更新”一栏可随时关闭自动更新；关闭后完全不发起网络请求。',
        },
        {
          title: '键盘互动默认关闭，不记录按键',
          body: '键盘互动默认关闭，关闭时不注册任何键盘监听设备。手动开启后，只把物理键位换算成约 15 个粗略区域来决定小爪踩哪一块；具体按了什么键立即丢弃，不保存、不写日志、不上传。',
        },
        {
          title: '官网零第三方请求与跟踪',
          body: '本页面不接入任何统计脚本、广告像素或第三方字体 CDN。WebAssembly 引擎与 OFL 字体均随站本地分发，打开即在本地浏览器内运行。',
        },
      ],
      sysEyebrow: '系统要求与下载',
      sysTitle: '先做好 Windows 10/11，再走向更多平台',
      sysList: [
        '操作系统：Windows 10 / Windows 11（64 位）',
        '图形显示：默认 wgpu（DirectX 12 / Vulkan），亦提供 --display layered 兼容模式',
        '配置文件：保存在 %LOCALAPPDATA%\\DeskPaw，单文件免安装运行',
        '架构预留：共用核心与渲染已与系统层分离，macOS 支持安排在首个正式版之后',
      ],
      downloadCardTitle: 'Windows 首个正式版准备中',
      downloadCardBody: '当前正在首个正式版发布前的收尾与实机打磨阶段，正式发布后将在此开放下载；欢迎先在上方体验区试玩，或到 GitHub 查看源码与进度。',
      faqEyebrow: '常见问题',
      faqTitle: '你可能关心的几件事',
      faq: (c) => [
        {
          q: '开着 DeskPaw 会挡住按钮或影响选中文字吗？',
          a: '不会。桌面宠物窗口默认点击穿透，文字上会自动缩小避让；隐藏系统箭头时也可开启点击位置小圆点。需要暂时收起时，按 Ctrl+Alt+Shift+C 或在托盘一键关闭。',
        },
        {
          q: '键盘互动会记录我输入的密码或聊天内容吗？',
          a: '绝对不会。键盘互动默认关闭，关闭时根本不监听键盘；开启后只按物理位置区分约 15 个小键盘区域，具体键值立刻丢弃，既不写入日志也不会离开本机。',
        },
        {
          q: '以后新增动物或衣服，需要重新下载整个软件吗？',
          a: '不需要重装整个程序。DeskPaw 已支持经过 Ed25519 验签的独立内容包，新配色、基于已有骨骼的新动物和已有形状的新服饰可以单独更新；只有涉及新骨骼或新功能时才需要更新软件。',
        },
        {
          q: '可以把自己的图片做成桌面宠物吗？',
          a: '可以。在设置窗口“角色”页可以直接导入本地 PNG 图片作为自定义桌宠。图片角色保留原图画面，不支持骨骼换装与改毛色。',
        },
        {
          q: '现在有多少动物和衣服？之后还会加吗？',
          a: `当前程序已内置 ${c.characters} 只动物、${c.outfits} 件可单独混搭的服饰、${c.sets} 套主题搭配和 ${c.idleMoves} 种闲置小动作；后续新角色与服饰会通过仓库更新或内容包持续补充。`,
        },
        {
          q: '为什么现在下载按钮还不能点？',
          a: '我们希望在首个正式版前完成多屏实机验证、清理与性能优化，因此发布前不放临时下载链接。首个正式版发布后将同步开放下载。',
        },
      ],
    },
    footerTitle: '轻巧留在桌面，不打扰手头的事。',
    footerStats: (c) =>
      `数据直接读取自核心代码：${c.characters} 个内置角色 · ${c.outfits} 件可搭配服饰 · ${c.sets} 套内置主题搭配 · ${c.idleMoves} 种闲置小动作 · ${c.acts} 种状态动作。`,
    footerPrivacy: '只在检查和下载更新时联网，不上传任何数据；键盘互动默认关闭，不记录按了什么键；本页不加载第三方脚本或统计跟踪。',
    footerNoticeHeading: '参考与移植来源（NOTICE.md）',
    footerNoticeBody:
      '本项目参考并移植自 brocketdesign/cat-cursor（v1.4，提交 f4417f81）。上游未声明许可证，相关权利归原作者所有，对应关系见仓库 docs/porting.md 与 NOTICE.md。',
    footerLicenseHeading: '许可',
    footerLicenseBody:
      'DeskPaw 自己编写的部分采用 MITNC-1.1 许可公开，不包括上述上游移植内容。',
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
    heroEyebrow: 'LIVE RUST + WGPU ENGINE · RUNNING IN THIS TAB',
    heroLines: ['A TINY PET', 'THAT CHASES', 'YOUR CURSOR'],
    heroLead: (c) =>
      `The pet chasing your pointer right now is the real DeskPaw engine compiled to WebAssembly—not a video. ${c.characters} built-in animals, ${c.outfits} outfit pieces, and ${c.idleMoves} idle moves, coming first to Windows 10/11.`,
    downloadSoon: 'Windows · Coming Soon',
    downloadNote: 'Downloads open with the first v1.0 release',
    exploreBtn: 'Scroll the Showcase',
    playgroundJumpBtn: 'Jump to Playground',
    fallbackNotice: 'WebGL is unavailable in this browser. Showing pre-rendered stills from the real engine; all controls remain usable.',
    reducedNotice: 'Reduced motion is enabled. Scroll animations are paused; pick any beat or animal below.',
    sectionEyebrows: {
      animals: '01 ANIMALS · SCROLL TO SWAP CONTINUOUSLY',
      outfits: '02 OUTFITS & COAT · LAYERED ON THE SAME STAGE',
      actions: '03 ACTIONS & FOOTPRINTS · SPRING-BLENDED RIG',
    },
    sectionHints: {
      animals: 'Scroll down to hop-spin into the next animal, scroll back to reverse—your cursor pet matches live',
      outfits: 'Scroll to layer a hat, glasses, outfit, shoes, and custom coat colors—scroll back to reverse step by step',
      actions: 'Real paw contacts stamp snow, wet, or mud tracks while showcasing built-in idle animations',
    },
    sectionHintReduced: 'Pick any animal, outfit step, or action below—your cursor pet updates live',
    sectionCounters: {
      animals: (cur, total, all) => `PETS ${String(cur).padStart(2, '0')} / ${String(total).padStart(2, '0')} · ${all} BUILT IN`,
      outfits: (cur, total, outfits) => `OUTFIT ${String(cur).padStart(2, '0')} / ${String(total).padStart(2, '0')} · ${outfits} PIECES`,
      actions: (cur, total, moves) => `MOVES ${String(cur).padStart(2, '0')} / ${String(total).padStart(2, '0')} · ${moves} IDLE MOVES`,
    },
    hopBtn: 'Hop!',
    trackLabels: { snow: 'Snow Prints', wet: 'Wet Prints', mud: 'Mud Prints' },
    playground: {
      eyebrow: '04 LIVE PLAYGROUND · READS REAL PROJECT DATA',
      title: 'Dress, recolor, feed & play right here',
      lead: (c) =>
        `A live mini DeskPaw studio in your browser: pick from all ${c.characters} built-in animals, ${c.outfits} mix-and-match pieces, and ${c.sets} theme sets, customize coat colors, drop dried fish, or toss a yarn ball—every change syncs straight to your cursor pet.`,
      arenaHint: 'Click the pet to interact, or toss a yarn ball to drag, fling, and watch it pounce',
      syncBadge: 'Synced to Cursor Pet',
      feedBtn: 'Feed Fish',
      tossBallBtn: 'Toss Yarn Ball',
      stowBallBtn: 'Stow Yarn Ball',
      randomBtn: 'Random Outfit',
      clearOutfitBtn: 'Take Off All',
      tabAnimals: 'Animals',
      tabWardrobe: 'Wardrobe',
      tabCoat: 'Coat Color',
      garmentColorTitle: 'Selected Piece Colors',
      primaryColor: 'Primary',
      secondaryColor: 'Accent',
      coatResetBtn: 'Reset Coat',
      coatUnsupported: 'Imported picture characters keep their original PNG artwork and do not have coat color slots.',
      hexLabel: 'Hex Color',
      emptySlotHint: 'Click any garment preview to wear it, click again to remove. Dependent pieces auto-equip their base layer.',
      quickMovesLabel: 'Try a move',
    },
    ending: {
      featuresEyebrow: 'BUILT-IN FEATURES · ALL IN THE CURRENT APP',
      featuresTitle: 'Lightweight by design, ready to live on your desktop',
      features: (c) => [
        {
          tag: 'RUST + WGPU',
          title: 'Live Procedural Rig, No Hard Cuts',
          body: 'Quadruped pets render live on a spring-blended rig with tight bounding-box scissor culling so animations stay fluid while GPU usage stays tiny.',
        },
        {
          tag: `${c.characters} PETS · ${c.outfits} PIECES`,
          title: 'Visual Wardrobe, Coat Colors & Custom PNGs',
          body: `Includes ${c.characters} built-in animals, ${c.outfits} mix-and-match garments across 7 slots, ${c.sets} theme sets, per-slot coat & outline coloring, plus local PNG pet import.`,
        },
        {
          tag: 'CURSOR / DESKTOP MODES',
          title: 'Feed, Toss Yarn, Footprints & Idle Moves',
          body: `Follows your cursor or lounges anywhere on screen with a custom-drawn pet right-click menu—feed dried fish, toss a yarn ball, leave snow/wet/mud tracks, and play ${c.idleMoves} idle moves or 4 idle toys.`,
        },
        {
          tag: 'CONTENT PACKS',
          title: 'Update Pets & Outfits Independently',
          body: 'New animals and garments built on existing rigs ship as Ed25519-signed content packs verified on a background thread—no full app reinstall required.',
        },
        {
          tag: 'NEVER IN YOUR WAY',
          title: 'Click-Through, Multi-Monitor & Hotkey',
          body: 'Click-through overlay with an optional precision click dot, wgpu or layered display modes, instant Ctrl+Alt+Shift+C toggle, and direct numeric input for every slider and hex color.',
        },
        {
          tag: 'HONEST & OPEN',
          title: 'Clear Attribution, Zero Telemetry',
          body: 'Original DeskPaw code is published under MITNC-1.1. Animal audio uses verified CC0 / public domain recordings or synthesized sounds, with full provenance documented.',
        },
      ],
      privacyEyebrow: 'PRIVACY COMMITMENT',
      privacyTitle: 'Online only for updates. Zero tracking, zero keylogging.',
      privacyCards: [
        {
          title: 'Network Access Strictly for Updates',
          body: 'DeskPaw connects only to check for and download signed app or content-pack updates, and never uploads user data. Turn off auto-update in settings for 100% offline use.',
        },
        {
          title: 'Keyboard Interaction Off by Default, No Keys Logged',
          body: 'When off, no keyboard input device is registered at all. When enabled, keystrokes map only to ~15 rough physical zones to animate the mini keyboard—the actual key is discarded immediately and never saved, logged, or sent.',
        },
        {
          title: 'Zero Analytics on This Website',
          body: 'This landing page makes zero third-party requests—no trackers, cookies, or external font CDNs. The WebAssembly engine and OFL fonts are bundled right alongside the page.',
        },
      ],
      sysEyebrow: 'SYSTEM REQUIREMENTS & DOWNLOAD',
      sysTitle: 'Built for Windows 10/11 first',
      sysList: [
        'OS: Windows 10 / Windows 11 (64-bit)',
        'Graphics: wgpu (DirectX 12 / Vulkan) by default, plus --display layered compatibility mode',
        'Storage: Single portable executable; settings stored locally in %LOCALAPPDATA%\\DeskPaw',
        'Roadmap: Core and rendering are decoupled from Windows APIs; macOS is planned after v1.0',
      ],
      downloadCardTitle: 'Windows v1.0 Release Coming Soon',
      downloadCardBody: 'We are wrapping up final real-hardware verification and polish before v1.0. Try the live WebAssembly playground above or follow progress on GitHub.',
      faqEyebrow: 'FAQ',
      faqTitle: 'Common Questions',
      faq: (c) => [
        {
          q: 'Will DeskPaw block my clicks, text selection, or slow down my PC?',
          a: 'No. The overlay is click-through, shrinks politely near text, and scissors GPU shading tightly to the pet bounds. You can keep a crisp click-point dot or toggle DeskPaw anytime with Ctrl+Alt+Shift+C.',
        },
        {
          q: 'Does keyboard interaction record passwords or what I type?',
          a: 'Never. It is off by default and registers no keyboard listener while off. When turned on, a key press is converted immediately into one of ~15 rough physical zones and the actual key value is discarded—never stored, logged, or uploaded.',
        },
        {
          q: 'Will I need to reinstall the whole app for new animals and outfits?',
          a: 'Not for content built on existing rigs and garment shapes. DeskPaw supports Ed25519-signed content packs so new outfits and animals can update separately; only new rigs or engine features require an app update.',
        },
        {
          q: 'Can I import my own picture as a desktop pet?',
          a: 'Yes—open Settings → Characters to import any local PNG image as a picture pet. Picture pets keep their original artwork and do not support rig outfits or coat recoloring.',
        },
        {
          q: 'How many animals and outfits are included right now?',
          a: `Right now the core ships with ${c.characters} built-in animals, ${c.outfits} individual garment pieces, ${c.sets} theme sets, and ${c.idleMoves} idle moves—all read directly from the project data.`,
        },
        {
          q: 'Why is the download button disabled?',
          a: 'We are finishing final pre-release checks, cleanup, and Windows hardware testing before publishing v1.0. Downloads will open here as soon as v1.0 ships.',
        },
      ],
    },
    footerTitle: 'Lightweight company for your desktop, never in the way.',
    footerStats: (c) =>
      `Read live from cat-core: ${c.characters} built-in characters · ${c.outfits} outfit pieces · ${c.sets} theme sets · ${c.idleMoves} idle moves · ${c.acts} animation states.`,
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
