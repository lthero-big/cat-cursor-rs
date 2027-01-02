/**
 * Oscillation-free cursor follower & playground movement physics.
 *
 * Key invariants:
 * 1. Target anchor does NOT depend on `flip` (eliminates the ±44px positive-feedback loop).
 * 2. Chase start/stop uses a hysteresis ring (`START_RADIUS = 56`, `STOP_RADIUS = 44`),
 *    with smooth proportional deceleration and no harsh floor speed.
 * 3. Horizontal `flip` uses both a deadzone (`±18 px`) and a cooldown (`140 ms`), so
 *    vertical movement or micro-jitter near the cursor never causes left/right twitching.
 * 4. Upward vs forward gait (`goingUp`) uses slope hysteresis (`-0.55` enter / `-0.35` exit)
 *    so diagonal movement never flickers between sprite rows.
 */

export interface CursorFollowState {
  x: number;
  y: number;
  flip: 1 | -1;
  moving: boolean;
  goingUp: boolean;
  distAccum: number;
  printAccum: number;
  lastFlipMs: number;
  hopT: number;
}

export interface CursorFollowStepInput {
  pointerX: number;
  pointerY: number;
  dt: number;
  nowMs: number;
  idleTick: number;
}

export interface CursorFollowStepResult {
  stillActive: boolean;
  frame: number;
  stampPrint: boolean;
  moveAngle: number;
}

export const CURSOR_STOP_RADIUS = 44;
export const CURSOR_START_RADIUS = 56;
export const CURSOR_FLIP_DEADZONE = 18;
export const CURSOR_FLIP_COOLDOWN_MS = 140;
export const CURSOR_ANCHOR_OFFSET_Y = 14;
export const CURSOR_MAX_SPEED = 860;
export const CURSOR_DAMPING_GAIN = 6.5;
export const CURSOR_SETTLE_EPS = 0.8;

export function createCursorFollowState(x = 240, y = 240): CursorFollowState {
  return {
    x,
    y,
    flip: 1,
    moving: false,
    goingUp: false,
    distAccum: 0,
    printAccum: 0,
    lastFlipMs: -1000,
    hopT: 0,
  };
}

export function stepCursorFollow(
  state: CursorFollowState,
  input: CursorFollowStepInput,
): CursorFollowStepResult {
  const { pointerX, pointerY, dt, nowMs, idleTick } = input;
  const anchorX = pointerX;
  const anchorY = pointerY + CURSOR_ANCHOR_OFFSET_Y;

  const toPtrX = anchorX - state.x;
  const toPtrY = anchorY - state.y;
  const ptrDist = Math.hypot(toPtrX, toPtrY);

  let stillActive = false;
  let stampPrint = false;
  let moveAngle = 0;

  if (state.hopT > 0) {
    state.hopT = Math.max(0, state.hopT - dt * 2.6);
    stillActive = true;
  }

  // Hysteresis start/stop ring around cursor — never depends on `state.flip`
  if (!state.moving) {
    if (ptrDist > CURSOR_START_RADIUS) {
      state.moving = true;
    }
  }

  if (state.moving) {
    const rem = ptrDist - CURSOR_STOP_RADIUS;
    if (rem <= CURSOR_SETTLE_EPS || ptrDist <= 1e-4) {
      state.moving = false;
    } else {
      // Smooth proportional speed (no harsh 220 px/s floor; naturally decelerates to rest)
      const speed = Math.min(CURSOR_MAX_SPEED, rem * CURSOR_DAMPING_GAIN);
      const step = Math.min(rem, speed * dt);
      const ux = toPtrX / ptrDist;
      const uy = toPtrY / ptrDist;

      state.x += ux * step;
      state.y += uy * step;
      state.distAccum += step;
      state.printAccum += step;
      stillActive = true;
      moveAngle = Math.atan2(uy, ux) + Math.PI * 0.5;

      // Horizontal facing with deadzone + minimum flip cooldown
      if (nowMs - state.lastFlipMs >= CURSOR_FLIP_COOLDOWN_MS) {
        if (state.flip === -1 && toPtrX > CURSOR_FLIP_DEADZONE) {
          state.flip = 1;
          state.lastFlipMs = nowMs;
        } else if (state.flip === 1 && toPtrX < -CURSOR_FLIP_DEADZONE) {
          state.flip = -1;
          state.lastFlipMs = nowMs;
        }
      }

      // Slope hysteresis for upward vs forward gait rows
      const absDx = Math.abs(toPtrX);
      if (!state.goingUp && toPtrY < -absDx * 0.55) {
        state.goingUp = true;
      } else if (state.goingUp && toPtrY > -absDx * 0.35) {
        state.goingUp = false;
      }

      if (state.printAccum > 38) {
        state.printAccum = 0;
        stampPrint = true;
      }
    }
  }

  const frame = state.moving
    ? (state.goingUp ? 8 : 4) + (Math.floor(state.distAccum / 24) & 3)
    : state.hopT > 0
      ? 12
      : idleTick & 3;

  return { stillActive, frame, stampPrint, moveAngle };
}
