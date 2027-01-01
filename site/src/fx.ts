/**
 * Bounded FX helpers:
 * 1. `PlaygroundFx`: small `<canvas id="pg-fx-canvas">` scoped ONLY to `#pg-arena`
 *    (never full-viewport 2880×1620!). Clears once and stops completely when no
 *    dried fish or yarn ball is present.
 * 2. `FootprintPool`: pooled lightweight DOM/SVG paw prints (max 18 small nodes,
 *    zero full-screen canvas redraws, zero work when empty).
 */

export type TrackStyle = 'snow' | 'wet' | 'mud';

export interface FootprintEvent {
  x: number;
  y: number;
  angle: number;
  shape: string;
  scale: number;
  source: 'stage' | 'cursor';
}

export interface PlaygroundFxState {
  ball: {
    present: boolean;
    x: number;
    y: number;
    spin: number;
    grabbed: boolean;
  };
  food: {
    present: boolean;
    x: number;
    y: number;
    age: number;
    eatingT: number | null;
  };
}

function drawHeart(ctx: CanvasRenderingContext2D, x: number, y: number, r: number, alpha: number): void {
  ctx.save();
  ctx.translate(x, y);
  ctx.globalAlpha = Math.max(0, Math.min(1, alpha));
  ctx.beginPath();
  ctx.moveTo(0, r * 0.78);
  ctx.bezierCurveTo(-r * 1.25, r * 0.12, -r * 1.15, -r * 0.95, 0, -r * 0.32);
  ctx.bezierCurveTo(r * 1.15, -r * 0.95, r * 1.25, r * 0.12, 0, r * 0.78);
  ctx.closePath();
  ctx.lineWidth = 3.0;
  ctx.strokeStyle = '#FFFFFF';
  ctx.stroke();
  ctx.fillStyle = '#EB4268';
  ctx.fill();
  ctx.restore();
}

function drawDriedFish(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  age: number,
  eatingT: number | null,
): void {
  const t = eatingT ?? 0;
  const show =
    eatingT !== null
      ? Math.max(0, Math.min(1, 1 - t / 0.95))
      : Math.max(0, Math.min(1, Math.min(age / 0.24, (60 - age) * 4)));

  if (show > 0.01) {
    const bounce = Math.sin(show * Math.PI);
    const scale = (show + 0.14 * bounce) * 1.12;
    const liftY = 8 + 9 * bounce;
    ctx.save();
    ctx.translate(x, y - liftY);
    ctx.scale(scale, scale);

    ctx.fillStyle = 'rgba(0, 0, 0, 0.14)';
    ctx.beginPath();
    ctx.ellipse(0, liftY * 0.7, 15, 4.5, 0, 0, Math.PI * 2);
    ctx.fill();

    const traceFish = () => {
      ctx.beginPath();
      ctx.moveTo(14, 0);
      ctx.quadraticCurveTo(6, -9, -7, -5);
      ctx.lineTo(-16, -9.5);
      ctx.lineTo(-12.5, 0);
      ctx.lineTo(-16, 9.5);
      ctx.lineTo(-7, 5);
      ctx.quadraticCurveTo(6, 9, 14, 0);
      ctx.closePath();
    };
    traceFish();
    ctx.lineJoin = 'round';
    ctx.lineWidth = 5.2;
    ctx.strokeStyle = '#FFFFFF';
    ctx.stroke();
    ctx.fillStyle = '#DA9134';
    ctx.fill();

    ctx.strokeStyle = '#9C5E18';
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.moveTo(2, -4.5);
    ctx.quadraticCurveTo(0, 0, 2, 4.5);
    ctx.moveTo(-3, -4);
    ctx.quadraticCurveTo(-5, 0, -3, 4);
    ctx.stroke();

    ctx.fillStyle = '#2B190B';
    ctx.beginPath();
    ctx.arc(8.5, -1.2, 1.5, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }

  if (eatingT !== null) {
    for (const [hx, start] of [
      [-14, 0.45],
      [12, 0.68],
    ] as const) {
      const u = (t - start) / (1.5 - start);
      if (u > 0 && u < 1) {
        const a = Math.min(u * 5, 1 - u * u);
        drawHeart(ctx, x + hx, y - 50 - 36 * u, 9, a);
      }
    }
  }
}

function drawYarnBall(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  spin: number,
  grabbed: boolean,
): void {
  const r = 17;
  ctx.save();
  ctx.translate(x, y);

  ctx.fillStyle = 'rgba(0, 0, 0, 0.16)';
  ctx.beginPath();
  ctx.ellipse(3, grabbed ? 22 : 16, 17, 5.5, 0, 0, Math.PI * 2);
  ctx.fill();

  const lift = grabbed ? -4 : 0;
  ctx.translate(0, lift);

  const traceTail = () => {
    ctx.beginPath();
    ctx.moveTo(6, 14);
    ctx.bezierCurveTo(16, 24, 20, 10, 28, 17);
  };
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  traceTail();
  ctx.strokeStyle = '#FFFFFF';
  ctx.lineWidth = 5;
  ctx.stroke();

  ctx.fillStyle = '#FFFFFF';
  ctx.beginPath();
  ctx.arc(0, 0, r + 2.2, 0, Math.PI * 2);
  ctx.fill();

  traceTail();
  ctx.strokeStyle = '#E5B437';
  ctx.lineWidth = 2.2;
  ctx.stroke();

  ctx.fillStyle = '#E5B437';
  ctx.beginPath();
  ctx.arc(0, 0, r, 0, Math.PI * 2);
  ctx.fill();

  ctx.save();
  ctx.beginPath();
  ctx.arc(0, 0, r - 0.5, 0, Math.PI * 2);
  ctx.clip();
  ctx.strokeStyle = '#B98A1E';
  ctx.lineWidth = 1.3;
  const groups: ReadonlyArray<[number, number]> = [
    [0.5, 5],
    [-1.0, 4],
    [2.2, 4],
  ];
  for (const [turn, lines] of groups) {
    ctx.save();
    ctx.rotate(turn + spin);
    for (let i = 0; i < lines; i++) {
      const q = 3 + i * 3.2;
      ctx.beginPath();
      ctx.moveTo(-r, 5 - q);
      ctx.bezierCurveTo(-r / 3, -3 - q, r * 0.23, -3.7 - q, r * 0.7, 3 - q);
      ctx.stroke();
    }
    ctx.restore();
  }
  ctx.restore();
  ctx.restore();
}

export class PlaygroundFx {
  private readonly canvas: HTMLCanvasElement;
  private readonly ctx: CanvasRenderingContext2D;
  private dirty = false;
  private dpr = 1;
  private width = 1;
  private height = 1;

  constructor(canvas: HTMLCanvasElement) {
    this.canvas = canvas;
    const ctx = canvas.getContext('2d', { alpha: true, willReadFrequently: true });
    if (!ctx) throw new Error('2D canvas unavailable');
    this.ctx = ctx;
  }

  resize(cssW: number, cssH: number, _dpr: number): void {
    this.dpr = 1;
    this.width = Math.max(1, Math.round(cssW));
    this.height = Math.max(1, Math.round(cssH));
    if (this.canvas.width !== this.width || this.canvas.height !== this.height) {
      this.canvas.width = this.width;
      this.canvas.height = this.height;
    }
  }

  clear(): void {
    if (!this.dirty) return;
    this.ctx.setTransform(1, 0, 0, 1, 0, 0);
    this.ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
    this.canvas.style.display = 'none';
    this.dirty = false;
  }

  draw(state: PlaygroundFxState): void {
    const active = state.food.present || state.ball.present;
    if (!active) {
      this.clear();
      return;
    }
    if (!this.dirty) {
      this.canvas.style.display = 'block';
    }
    this.dirty = true;
    const ctx = this.ctx;
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);
    ctx.clearRect(0, 0, this.width, this.height);

    if (state.food.present) {
      drawDriedFish(ctx, state.food.x, state.food.y, state.food.age, state.food.eatingT);
    }
    if (state.ball.present) {
      drawYarnBall(ctx, state.ball.x, state.ball.y, state.ball.spin, state.ball.grabbed);
    }
  }
}

// ── Lightweight pooled DOM footprints (zero full-viewport canvas!) ─────────────

const MAX_PRINTS = 18;

const PAW_SVGS: Record<string, string> = {
  cat: '<svg viewBox="-10 -10 20 20"><ellipse cx="0" cy="2.5" rx="4.0" ry="3.2"/><ellipse cx="-4.6" cy="-1.6" rx="1.7" ry="2.1"/><ellipse cx="-1.8" cy="-4.6" rx="1.7" ry="2.2"/><ellipse cx="1.8" cy="-4.6" rx="1.7" ry="2.2"/><ellipse cx="4.6" cy="-1.6" rx="1.7" ry="2.1"/></svg>',
  dog: '<svg viewBox="-10 -10 20 20"><ellipse cx="0" cy="2.8" rx="4.3" ry="3.4"/><ellipse cx="-5.0" cy="-1.4" rx="1.8" ry="2.5"/><ellipse cx="-2.0" cy="-4.9" rx="1.8" ry="2.6"/><ellipse cx="2.0" cy="-4.9" rx="1.8" ry="2.6"/><ellipse cx="5.0" cy="-1.4" rx="1.8" ry="2.5"/></svg>',
  fox: '<svg viewBox="-10 -10 20 20"><ellipse cx="0" cy="2.8" rx="3.3" ry="3.1"/><ellipse cx="-3.9" cy="-1.5" rx="1.4" ry="2.5"/><ellipse cx="-1.6" cy="-5.2" rx="1.4" ry="2.7"/><ellipse cx="1.6" cy="-5.2" rx="1.4" ry="2.7"/><ellipse cx="3.9" cy="-1.5" rx="1.4" ry="2.5"/></svg>',
  bunny_front: '<svg viewBox="-10 -10 20 20"><ellipse cx="0" cy="2.5" rx="3.2" ry="4.4"/><ellipse cx="-2.6" cy="-3.6" rx="1.3" ry="2.1"/><ellipse cx="0" cy="-4.8" rx="1.3" ry="2.2"/><ellipse cx="2.6" cy="-3.6" rx="1.3" ry="2.1"/></svg>',
  web: '<svg viewBox="-10 -10 20 20"><path d="M-6.5,-5.2 L-2.2,-3.0 L0,-8.2 L2.2,-3.0 L6.5,-5.2 L2.4,5.4 L-2.4,5.4 Z"/></svg>',
};

interface PrintSlot {
  el: HTMLDivElement;
  active: boolean;
  source: 'stage' | 'cursor';
  x: number;
  y: number;
  age: number;
  life: number;
  shape: string;
}

const PRINT_LIFE: Record<TrackStyle, number> = {
  snow: 5.5,
  wet: 3.8,
  mud: 6.5,
};

export class FootprintPool {
  private readonly host: HTMLElement;
  private readonly slots: PrintSlot[] = [];
  private cursorIdx = 0;
  private style: TrackStyle = 'snow';
  private activeCount = 0;

  constructor(host: HTMLElement) {
    this.host = host;
    this.host.dataset.trackStyle = this.style;
    for (let i = 0; i < MAX_PRINTS; i++) {
      const el = document.createElement('div');
      el.className = 'paw-print';
      el.style.display = 'none';
      this.host.appendChild(el);
      this.slots.push({
        el,
        active: false,
        source: 'stage',
        x: 0,
        y: 0,
        age: 0,
        life: 5,
        shape: '',
      });
    }
  }

  setTrackStyle(style: TrackStyle): void {
    this.style = style;
    this.host.dataset.trackStyle = style;
  }

  getTrackStyle(): TrackStyle {
    return this.style;
  }

  get count(): number {
    return this.activeCount;
  }

  clearStagePrints(): void {
    for (const s of this.slots) {
      if (s.active && s.source === 'stage') {
        s.active = false;
        s.el.style.display = 'none';
        this.activeCount = Math.max(0, this.activeCount - 1);
      }
    }
  }

  stamp(ev: FootprintEvent): void {
    const minDist = 20 * ev.scale;
    const minDist2 = minDist * minDist;
    for (const s of this.slots) {
      if (s.active && s.source === ev.source && s.age < s.life * 0.5) {
        const dx = s.x - ev.x;
        const dy = s.y - ev.y;
        if (dx * dx + dy * dy < minDist2) return;
      }
    }

    const slot = this.slots[this.cursorIdx];
    this.cursorIdx = (this.cursorIdx + 1) % MAX_PRINTS;
    if (!slot.active) this.activeCount += 1;

    slot.active = true;
    slot.source = ev.source;
    slot.x = ev.x;
    slot.y = ev.y;
    slot.age = 0;
    slot.life = PRINT_LIFE[this.style];

    const shapeKey = PAW_SVGS[ev.shape] ? ev.shape : 'cat';
    if (slot.shape !== shapeKey) {
      slot.shape = shapeKey;
      slot.el.innerHTML = PAW_SVGS[shapeKey];
    }

    const deg = (ev.angle * 180) / Math.PI;
    slot.el.style.display = 'block';
    slot.el.style.opacity = '0.92';
    slot.el.style.transform = `translate3d(${ev.x.toFixed(1)}px, ${ev.y.toFixed(1)}px, 0) rotate(${deg.toFixed(1)}deg) scale(${ev.scale.toFixed(2)})`;
  }

  step(dt: number): boolean {
    if (this.activeCount === 0) return false;
    let remaining = 0;
    for (const s of this.slots) {
      if (!s.active) continue;
      s.age += dt;
      if (s.age >= s.life) {
        s.active = false;
        s.el.style.display = 'none';
      } else {
        remaining += 1;
        const t = s.age / s.life;
        if (t > 0.55) {
          const a = Math.max(0, 1 - (t - 0.55) / 0.45) * 0.92;
          s.el.style.opacity = a.toFixed(2);
        }
      }
    }
    this.activeCount = remaining;
    return remaining > 0;
  }
}
