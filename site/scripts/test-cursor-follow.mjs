#!/usr/bin/env node
/**
 * Automated regression tests for oscillation-free cursor following (`site/src/cursor-follow.ts`).
 *
 * Bundles `cursor-follow.ts` in memory via esbuild and verifies:
 * 1. Micro-movement within ±44 px of the pet causes ZERO flips and ZERO movement/oscillation.
 * 2. Slow back-and-forth across the pet causes ZERO high-frequency flip-flop and settles smoothly.
 * 3. Pure vertical up/down cursor motion causes ZERO horizontal flip jitter.
 * 4. Diagonal motion oscillating near the -0.45 slope boundary causes ZERO `goingUp` gait flicker.
 * 5. Large pointer jump chases smoothly, monotonically approaches STOP_RADIUS (44 px) without
 *    overshoot/oscillation, and settles cleanly with `moving === false` and `stillActive === false`.
 */

import assert from 'node:assert/strict';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import * as esbuild from 'esbuild';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ENTRY = path.resolve(__dirname, '../src/cursor-follow.ts');

const bundled = await esbuild.build({
  entryPoints: [ENTRY],
  bundle: true,
  format: 'esm',
  write: false,
});

const code = bundled.outputFiles[0].text;
const mod = await import(`data:text/javascript;base64,${Buffer.from(code).toString('base64')}`);

const {
  createCursorFollowState,
  stepCursorFollow,
  CURSOR_ANCHOR_OFFSET_Y,
  CURSOR_START_RADIUS,
  CURSOR_STOP_RADIUS,
} = mod;

function runSteps(state, frames, pointerAt, dt = 1 / 60) {
  let nowMs = 1000;
  let flips = 0;
  let goingUpChanges = 0;
  let xReversals = 0;
  let prevFlip = state.flip;
  let prevGoingUp = state.goingUp;
  let prevDxSign = 0;
  let totalTravel = 0;
  let lastRes = null;

  for (let i = 0; i < frames; i++) {
    nowMs += dt * 1000;
    const prevX = state.x;
    const prevY = state.y;
    const { x: pointerX, y: pointerY } = pointerAt(i, nowMs);
    lastRes = stepCursorFollow(state, {
      pointerX,
      pointerY,
      dt,
      nowMs,
      idleTick: Math.floor(i / 10),
    });
    const dx = state.x - prevX;
    const dy = state.y - prevY;
    totalTravel += Math.hypot(dx, dy);

    if (state.flip !== prevFlip) {
      flips += 1;
      prevFlip = state.flip;
    }
    if (state.goingUp !== prevGoingUp) {
      goingUpChanges += 1;
      prevGoingUp = state.goingUp;
    }
    if (Math.abs(dx) > 0.05) {
      const sign = dx > 0 ? 1 : -1;
      if (prevDxSign !== 0 && sign !== prevDxSign) {
        xReversals += 1;
      }
      prevDxSign = sign;
    }
  }
  return { flips, goingUpChanges, xReversals, totalTravel, lastRes };
}

const summary = [];

// 1. Micro-movement inside ±44 px around the parked pet (the exact bug that previously oscillated!)
{
  const state = createCursorFollowState(500, 400);
  const res = runSteps(state, 180, (i) => ({
    x: 500 + Math.sin(i * 0.25) * 38,
    y: 400 - CURSOR_ANCHOR_OFFSET_Y + Math.cos(i * 0.2) * 20,
  }));
  assert.equal(res.flips, 0, `Expected 0 flips inside ±44px ring, got ${res.flips}`);
  assert.equal(res.totalTravel, 0, `Expected 0 travel inside ±44px ring, got ${res.totalTravel}`);
  assert.equal(state.moving, false, 'Pet should remain calmly parked');
  summary.push(`1. Micro-move inside ±44px: flips=${res.flips}, travel=${res.totalTravel.toFixed(1)}px [PASS]`);
}

// 2. Slow back-and-forth across the pet (±140 px sweep, 3 seconds, then rest)
{
  const state = createCursorFollowState(500, 400);
  const res = runSteps(state, 300, (i) => {
    if (i < 180) {
      // Smooth slow sweep right -> left -> right across pet
      const t = i / 180;
      return { x: 500 + Math.sin(t * Math.PI * 2) * 140, y: 400 - CURSOR_ANCHOR_OFFSET_Y };
    }
    return { x: 500, y: 400 - CURSOR_ANCHOR_OFFSET_Y };
  });
  assert.ok(res.flips <= 3, `Slow sweep should flip at most 3 times, got ${res.flips}`);
  assert.ok(res.xReversals <= 3, `Slow sweep should reverse X at most 3 times, got ${res.xReversals}`);
  assert.equal(state.moving, false, 'Pet should settle after sweep ends');
  assert.equal(res.lastRes.stillActive, false, 'Loop should sleep once settled');
  const distToAnchor = Math.hypot(500 - state.x, 400 - state.y);
  assert.ok(
    distToAnchor <= CURSOR_START_RADIUS,
    `Expected pet settled beside cursor (<= ${CURSOR_START_RADIUS}px), got ${distToAnchor.toFixed(1)}px`,
  );
  summary.push(
    `2. Slow back-and-forth sweep: flips=${res.flips}, xReversals=${res.xReversals}, settleDist=${distToAnchor.toFixed(1)}px [PASS]`,
  );
}

// 3. Vertical up/down movement directly above & below pet (tiny ±6px hand jitter in X)
{
  const state = createCursorFollowState(500, 400);
  const res = runSteps(state, 240, (i) => ({
    x: 500 + Math.sin(i * 0.4) * 6,
    y: 400 - CURSOR_ANCHOR_OFFSET_Y + Math.sin(i * 0.06) * 220,
  }));
  assert.equal(res.flips, 0, `Vertical motion with ±6px X jitter must cause 0 flips, got ${res.flips}`);
  summary.push(`3. Vertical up/down (±6px X jitter): flips=${res.flips} [PASS]`);
}

// 4. Diagonal motion hovering right across the old -0.45 slope boundary (ratio oscillates -0.40 .. -0.50)
{
  const state = createCursorFollowState(200, 700);
  const res = runSteps(state, 180, (i) => {
    const px = 200 + 260 + i * 2.5;
    // Oscillate slope around -0.45 (well inside the -0.55..-0.35 hysteresis band!)
    const ratio = -0.45 + Math.sin(i * 0.5) * 0.05;
    const py = state.y - CURSOR_ANCHOR_OFFSET_Y + Math.abs(px - state.x) * ratio;
    return { x: px, y: py };
  });
  assert.equal(
    res.goingUpChanges,
    0,
    `Diagonal motion inside hysteresis band (-0.50..-0.40) must cause 0 goingUp flickers, got ${res.goingUpChanges}`,
  );
  summary.push(`4. Diagonal slope-boundary jitter: goingUpChanges=${res.goingUpChanges} [PASS]`);
}

// 5. Large jump -> smooth monotonic settle right at STOP_RADIUS (~44 px) with 0 overshoot/reversals
{
  const state = createCursorFollowState(100, 300);
  const target = { x: 640, y: 300 - CURSOR_ANCHOR_OFFSET_Y };
  const res = runSteps(state, 240, () => target);
  assert.equal(res.flips, 0, `Straight chase right should have 0 flips, got ${res.flips}`);
  assert.equal(res.xReversals, 0, `Straight chase must have 0 overshoot reversals, got ${res.xReversals}`);
  assert.equal(state.moving, false, 'Pet must stop cleanly');
  assert.equal(res.lastRes.stillActive, false, 'rAF must be able to sleep after settling');
  const finalDist = Math.hypot(target.x - state.x, target.y + CURSOR_ANCHOR_OFFSET_Y - state.y);
  assert.ok(
    Math.abs(finalDist - CURSOR_STOP_RADIUS) <= 1.2,
    `Expected settle radius ~${CURSOR_STOP_RADIUS}px, got ${finalDist.toFixed(2)}px`,
  );
  summary.push(
    `5. Long jump smooth settle: flips=${res.flips}, reversals=${res.xReversals}, finalDist=${finalDist.toFixed(2)}px [PASS]`,
  );
}

// 6. Mid-chase quick reverse back into ±44 px around pet (old aimX±44 bug oscillated forever here!)
{
  const state = createCursorFollowState(500, 400);
  const res = runSteps(state, 180, (i) => {
    if (i < 12) return { x: 600, y: 400 - CURSOR_ANCHOR_OFFSET_Y }; // pull past START_RADIUS
    // Pull cursor slightly behind pet (inside ±44px) and hold
    return { x: state.x - 20, y: 400 - CURSOR_ANCHOR_OFFSET_Y };
  });
  assert.ok(res.flips <= 1, `Mid-chase reverse into ±44px must not oscillate (flips <= 1), got ${res.flips}`);
  assert.equal(state.moving, false, 'Pet must smoothly stop when cursor enters ±44px');
  summary.push(`6. Mid-chase reverse into ±44px: flips=${res.flips}, settled=${!state.moving} [PASS]`);
}

console.log('Cursor-follow regression tests passed:');
for (const line of summary) {
  console.log('  ' + line);
}
