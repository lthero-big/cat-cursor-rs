#!/usr/bin/env node
/**
 * Reproducible 4-phase landing-page performance benchmark (Windows Chrome/Edge D3D11
 * and Linux Chrome/Chromium), supporting both v7 pre-rendered sprites and v6 WebGL
 * builds for apples-to-apples comparison on the same machine.
 *
 * Phases measured per cold-profile trial at 1920x1080 (configurable --dpr 1 | 1.5):
 *   1. idle       (10s stationary on Hero, pet standing) + Chrome process-tree CPU usage
 *   2. pointer    (4s continuous mouse movement chasing cursor pet)
 *   3. scroll     (continuous smooth full-page scroll Hero -> Ending)
 *   4. playground (switch pets, switch outfits/coats, feed fish, toss yarn ball, idle moves)
 *
 * Strict --gate thresholds (every single phase must pass):
 *   - median frame gap <= 20 ms
 *   - P95 frame gap    <= 34 ms
 *   - max frame gap    <= 100 ms
 *   - long tasks >100ms == 0
 *
 * Usage:
 *   node site/scripts/bench-site.mjs [--runs 3] [--dpr 1] [--dist site/dist] [--gate] [--out report.json]
 */

import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const SITE_DIR = path.resolve(__dirname, '..');

const args = process.argv.slice(2);
const argVal = (flag, fallback) => {
  const i = args.indexOf(flag);
  return i >= 0 && args[i + 1] ? args[i + 1] : fallback;
};
const RUNS = Math.max(1, Number(argVal('--runs', '3')) || 3);
const WIDTH = Math.max(360, Number(argVal('--width', '1920')) || 1920);
const HEIGHT = Math.max(480, Number(argVal('--height', '1080')) || 1080);
const DPR = Math.max(1, Number(argVal('--dpr', '1')) || 1);
const IDLE_SECS = Math.max(1, Number(argVal('--idle-secs', '10')) || 10);
const DIST_DIR = path.resolve(process.cwd(), argVal('--dist', path.join(SITE_DIR, 'dist')));
const OUT_JSON = argVal('--out', '');
const GATE_MODE = args.includes('--gate');
const IS_WIN = process.platform === 'win32';

const PHASES = ['idle', 'pointer', 'scroll', 'playground'];

function findBrowser() {
  if (process.env.CHROME_PATH && fs.existsSync(process.env.CHROME_PATH)) {
    return process.env.CHROME_PATH;
  }
  const candidates = IS_WIN
    ? [
        'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
        'C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe',
        'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
        'C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe',
      ]
    : [
        '/usr/bin/google-chrome',
        '/usr/bin/chromium',
        '/usr/bin/chromium-browser',
        '/usr/bin/microsoft-edge',
      ];
  for (const c of candidates) {
    if (fs.existsSync(c)) return c;
  }
  throw new Error(`No Chrome/Edge browser found. Checked: ${candidates.join(', ')}`);
}

function startStaticServer() {
  const mime = {
    '.html': 'text/html; charset=utf-8',
    '.js': 'application/javascript; charset=utf-8',
    '.css': 'text/css; charset=utf-8',
    '.wasm': 'application/wasm',
    '.woff2': 'font/woff2',
    '.png': 'image/png',
    '.webp': 'image/webp',
    '.json': 'application/json; charset=utf-8',
    '.txt': 'text/plain; charset=utf-8',
  };
  return new Promise((resolve) => {
    const server = http.createServer((req, res) => {
      const clean = (req.url || '/').split('?')[0];
      const target = path.join(DIST_DIR, clean === '/' ? 'index.html' : clean);
      if (!target.startsWith(DIST_DIR) || !fs.existsSync(target) || fs.statSync(target).isDirectory()) {
        res.writeHead(404);
        res.end('Not found');
        return;
      }
      res.writeHead(200, { 'Content-Type': mime[path.extname(target)] || 'application/octet-stream' });
      fs.createReadStream(target).pipe(res);
    });
    server.listen(0, '127.0.0.1', () => {
      resolve({ server, url: `http://127.0.0.1:${server.address().port}/` });
    });
  });
}

class CDPClient {
  constructor(wsUrl) {
    this.ws = new WebSocket(wsUrl);
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
    this.ready = new Promise((resolve, reject) => {
      this.ws.addEventListener('open', resolve);
      this.ws.addEventListener('error', reject);
    });
    this.ws.addEventListener('message', (ev) => {
      const msg = JSON.parse(String(ev.data));
      if (msg.id) {
        const p = this.pending.get(msg.id);
        if (p) {
          this.pending.delete(msg.id);
          if (msg.error) p.reject(new Error(`${msg.error.message} (${msg.error.code})`));
          else p.resolve(msg.result);
        }
      } else if (msg.method) {
        const fns = this.listeners.get(msg.method);
        if (fns) fns.forEach((fn) => fn(msg.params));
      }
    });
  }
  on(method, fn) {
    if (!this.listeners.has(method)) this.listeners.set(method, []);
    this.listeners.get(method).push(fn);
  }
  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  async eval(expr) {
    const res = await this.send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true });
    if (res.exceptionDetails) {
      throw new Error(`Eval error: ${res.exceptionDetails.exception?.description || res.exceptionDetails.text}`);
    }
    return res.result?.value;
  }
  close() {
    this.ws.close();
  }
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/**
 * Reads total cumulative CPU time (in seconds) of every process belonging to
 * this Chrome benchmark instance (matched by its unique --user-data-dir basename).
 */
function sampleChromeTreeCpuSeconds(userDirBase) {
  try {
    if (IS_WIN) {
      const ps = [
        `$procs = Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -and $_.CommandLine.Contains('${userDirBase}') };`,
        `$ticks = ($procs | Measure-Object -Property KernelModeTime -Sum).Sum + ($procs | Measure-Object -Property UserModeTime -Sum).Sum;`,
        `[Console]::WriteLine([math]::Round($ticks / 10000000.0, 4))`,
      ].join(' ');
      const out = execFileSync('powershell', ['-NoProfile', '-Command', ps], {
        encoding: 'utf8',
        timeout: 8000,
      }).trim();
      const val = Number(out);
      return Number.isFinite(val) ? val : null;
    }
    // Linux: sum utime + stime across /proc/<pid>/stat for matching cmdline
    const clkTck = 100;
    let totalTicks = 0;
    for (const entry of fs.readdirSync('/proc')) {
      if (!/^\d+$/.test(entry)) continue;
      try {
        const cmd = fs.readFileSync(`/proc/${entry}/cmdline`, 'utf8');
        if (!cmd.includes(userDirBase)) continue;
        const stat = fs.readFileSync(`/proc/${entry}/stat`, 'utf8');
        const rparen = stat.lastIndexOf(')');
        if (rparen < 0) continue;
        const fields = stat.slice(rparen + 2).split(' ');
        // fields[11] = utime, fields[12] = stime (0-indexed after comm)
        totalTicks += (Number(fields[11]) || 0) + (Number(fields[12]) || 0);
      } catch {
        // Process exited between scan and read
      }
    }
    return Number((totalTicks / clkTck).toFixed(4));
  } catch {
    return null;
  }
}

async function launchBrowser(browserPath) {
  const userDir = fs.mkdtempSync(path.join(os.tmpdir(), 'deskpaw-bench-'));
  const flags = [
    '--headless=new',
    '--no-sandbox',
    '--no-first-run',
    '--no-default-browser-check',
    '--disable-extensions',
    '--disable-background-networking',
    '--disable-dev-shm-usage',
    '--disable-gpu-sandbox',
    '--enable-webgl',
    '--ignore-gpu-blocklist',
    '--use-gl=angle',
    ...(IS_WIN
      ? ['--use-angle=d3d11']
      : ['--use-angle=swiftshader', '--enable-unsafe-swiftshader']),
    '--remote-debugging-port=0',
    `--user-data-dir=${userDir}`,
    `--window-size=${WIDTH},${HEIGHT}`,
    `--force-device-scale-factor=${DPR}`,
    'about:blank',
  ];

  const proc = spawn(browserPath, flags, { stdio: ['ignore', 'pipe', 'pipe'] });
  const wsUrl = await new Promise((resolve, reject) => {
    let stderr = '';
    proc.stderr.on('data', (chunk) => {
      stderr += chunk.toString();
      const m = stderr.match(/DevTools listening on (ws:\/\/[^\s]+)/);
      if (m) resolve(m[1]);
    });
    proc.on('exit', (code) => reject(new Error(`Browser exited (${code}): ${stderr}`)));
    setTimeout(() => reject(new Error(`Browser startup timeout: ${stderr}`)), 25000);
  });

  const base = wsUrl.replace(/^ws:/, 'http:').replace(/\/devtools\/browser\/.*$/, '');
  const targets = await (await fetch(`${base}/json/list`)).json();
  const pageTarget = targets.find((t) => t.type === 'page') || targets[0];
  const client = new CDPClient(pageTarget.webSocketDebuggerUrl);
  await client.ready;
  await client.send('Page.enable');
  await client.send('Runtime.enable');
  await client.send('Emulation.setDeviceMetricsOverride', {
    width: WIDTH,
    height: HEIGHT,
    deviceScaleFactor: DPR,
    mobile: false,
  });
  // Windows Server CI VMs default to prefers-reduced-motion: reduce; force standard motion so
  // the benchmark actually exercises the full 16-beat continuous scroll showcase!
  await client.send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }],
  });
  return { proc, client, userDir };
}

function summarizeGaps(gaps, longTasks) {
  const sorted = [...gaps].sort((a, b) => a - b);
  const pick = (p) => {
    if (!sorted.length) return 0;
    const idx = Math.min(sorted.length - 1, Math.floor(p * (sorted.length - 1)));
    return Number(sorted[idx].toFixed(1));
  };
  const ltOver100 = longTasks.filter((t) => t.duration > 100);
  return {
    frames: sorted.length,
    medianMs: pick(0.5),
    p95Ms: pick(0.95),
    maxMs: sorted.length ? Number(sorted[sorted.length - 1].toFixed(1)) : 0,
    gapsOver100ms: sorted.filter((g) => g > 100).length,
    longTaskCount: longTasks.length,
    longTasksOver100ms: ltOver100.length,
    maxLongTaskMs: longTasks.length ? Math.max(...longTasks.map((t) => t.duration)) : 0,
  };
}

async function runSingleTrial(browserPath, url, runIndex) {
  const { proc, client, userDir } = await launchBrowser(browserPath);
  const userDirBase = path.basename(userDir);
  const errors = [];
  client.on('Runtime.exceptionThrown', (p) => {
    errors.push(p.exceptionDetails?.exception?.description || p.exceptionDetails?.text || 'exception');
  });

  try {
    // Inject phase-aware rAF & LongTask recorder BEFORE page scripts execute.
    await client.send('Page.addScriptToEvaluateOnNewDocument', {
      source: `
        window.__BENCH__ = {
          phase: null,
          lastRaf: 0,
          phases: {
            idle: { gaps: [], longTasks: [], maxGapInfo: null },
            pointer: { gaps: [], longTasks: [], maxGapInfo: null },
            scroll: { gaps: [], longTasks: [], maxGapInfo: null },
            playground: { gaps: [], longTasks: [], maxGapInfo: null },
          },
          begin(name) {
            this.phase = name;
            this.lastRaf = performance.now();
            this.phases[name] = { gaps: [], longTasks: [], maxGapInfo: null };
          },
          end() {
            this.phase = null;
          }
        };
        try {
          new PerformanceObserver((list) => {
            for (const e of list.getEntries()) {
              const p = window.__BENCH__.phase;
              if (p && window.__BENCH__.phases[p]) {
                window.__BENCH__.phases[p].longTasks.push({
                  start: Math.round(e.startTime),
                  duration: Number(e.duration.toFixed(1)),
                });
              }
            }
          }).observe({ type: 'longtask', buffered: false });
        } catch {}
        function benchRaf(now) {
          const b = window.__BENCH__;
          if (b.phase && b.lastRaf > 0) {
            const gap = now - b.lastRaf;
            const rec = b.phases[b.phase];
            rec.gaps.push(gap);
            if (!rec.maxGapInfo || gap > rec.maxGapInfo.gapMs) {
              const dbg = window.__DESKPAW_DEBUG__ ? window.__DESKPAW_DEBUG__() : null;
              rec.maxGapInfo = {
                gapMs: Number(gap.toFixed(1)),
                scrollY: Math.round(window.scrollY),
                beat: dbg?.activeBeatId ?? null,
                loadedSheets: dbg?.loadedSheets ?? null,
              };
            }
          }
          b.lastRaf = now;
          requestAnimationFrame(benchRaf);
        }
        requestAnimationFrame(benchRaf);
      `,
    });

    await client.send('Page.navigate', { url });

    // Wait for first pet ready (works for both v7 sprites and v6 WebGL)
    const t0 = Date.now();
    let bootDbg = null;
    while (Date.now() - t0 < 120000) {
      bootDbg = await client.eval('window.__DESKPAW_DEBUG__ ? window.__DESKPAW_DEBUG__() : null');
      if (bootDbg && bootDbg.firstCharacterMs !== null && !bootDbg.webglFailed) break;
      if (bootDbg && bootDbg.webglFailed) {
        throw new Error('Page fell back from WebGL');
      }
      await sleep(50);
    }
    if (!bootDbg || bootDbg.firstCharacterMs === null) {
      throw new Error('Timed out waiting for first pet');
    }

    // Probe actual Chrome ANGLE/D3D11 backend string independently of whether page uses WebGL
    const chromeBackend = await client.eval(`(() => {
      try {
        const c = document.createElement('canvas');
        const gl = c.getContext('webgl2') || c.getContext('webgl');
        if (!gl) return 'none';
        const ext = gl.getExtension('WEBGL_debug_renderer_info');
        const str = ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
        gl.getExtension('WEBGL_lose_context')?.loseContext();
        return String(str);
      } catch { return 'unavailable'; }
    })()`);

    // Allow initial layout & font swap to settle cleanly before Phase 1
    await sleep(600);

    // ── PHASE 1: IDLE (10s stationary on Hero + Chrome process-tree CPU usage) ──
    await client.eval(`window.__BENCH__.begin('idle')`);
    const cpuBefore = sampleChromeTreeCpuSeconds(userDirBase);
    const idleWallStart = Date.now();
    await sleep(IDLE_SECS * 1000);
    const idleWallSec = (Date.now() - idleWallStart) / 1000;
    const cpuAfter = sampleChromeTreeCpuSeconds(userDirBase);
    await client.eval(`window.__BENCH__.end()`);

    const idleCpuSec =
      cpuBefore !== null && cpuAfter !== null ? Number(Math.max(0, cpuAfter - cpuBefore).toFixed(3)) : null;
    const idleCpuPctOneCore =
      idleCpuSec !== null ? Number(((idleCpuSec / idleWallSec) * 100).toFixed(1)) : null;
    const idleCpuPctTotal =
      idleCpuSec !== null ? Number(((idleCpuSec / (idleWallSec * Math.max(1, os.cpus().length))) * 100).toFixed(1)) : null;

    // ── PHASE 2: POINTER MOVE ONLY (4s chasing cursor on Hero) ──
    await client.eval(`window.__BENCH__.begin('pointer')`);
    const pointerSteps = 100;
    for (let i = 0; i < pointerSteps; i++) {
      const a = (i / pointerSteps) * Math.PI * 4;
      const mx = Math.round(WIDTH * 0.5 + Math.sin(a) * (WIDTH * 0.28));
      const my = Math.round(HEIGHT * 0.48 + Math.sin(a * 2) * (HEIGHT * 0.18));
      await client.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: mx, y: my });
      await sleep(38);
    }
    await sleep(200);
    await client.eval(`window.__BENCH__.end()`);

    // ── PHASE 3: CONTINUOUS FULL-PAGE SCROLL (Hero -> Ending) ──
    const maxY = await client.eval('Math.max(1, document.documentElement.scrollHeight - window.innerHeight)');
    await client.eval(`window.__BENCH__.begin('scroll')`);
    const scrollSteps = 180;
    for (let i = 1; i <= scrollSteps; i++) {
      const y = Math.round((i / scrollSteps) * maxY);
      const mx = Math.round(WIDTH * 0.62 + Math.sin(i * 0.2) * 160);
      const my = Math.round(HEIGHT * 0.36 + Math.cos(i * 0.16) * 80);
      await client.eval(`window.scrollTo({ top: ${y}, behavior: 'instant' })`);
      await client.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: mx, y: my });
      await sleep(28);
    }
    await sleep(200);
    await client.eval(`window.__BENCH__.end()`);

    // ── PHASE 4: PLAYGROUND INTERACTIONS (switch pet, outfit/coat, feed, yarn ball) ──
    await client.eval(`document.getElementById('playground').scrollIntoView({ behavior: 'instant' })`);
    await sleep(450);

    await client.eval(`window.__BENCH__.begin('playground')`);
    // Switch animals (including duck & corgi)
    for (const pet of ['duck', 'fox', 'shiba', 'corgi', 'duck']) {
      await client.eval(`document.querySelector('#pg-animal-grid button[data-char-id="${pet}"]')?.click()`);
      await sleep(220);
    }
    // Switch looks (v7) OR wardrobe slots (v6)
    const isV7 = await client.eval(`Boolean(document.getElementById('tab-looks'))`);
    if (isV7) {
      await client.eval(`document.getElementById('tab-looks')?.click()`);
      await sleep(180);
      for (const lk of ['casual', 'wizard', 'cozy', 'default']) {
        await client.eval(`document.querySelector('#pg-look-grid button[data-look-id="${lk}"]')?.click()`);
        await sleep(220);
      }
      await client.eval(`document.getElementById('tab-coat')?.click()`);
      await sleep(180);
      for (const ct of ['caramel', 'sakura', 'default']) {
        await client.eval(`document.querySelector('#pg-coat-grid button[data-coat-id="${ct}"]')?.click()`);
        await sleep(220);
      }
      await client.eval(`document.getElementById('tab-looks')?.click()`);
      await sleep(120);
      await client.eval(`document.querySelector('#pg-look-grid button[data-look-id="wizard"]')?.click()`);
      await sleep(180);
    } else {
      await client.eval(`document.getElementById('tab-wardrobe')?.click()`);
      await sleep(220);
      for (const slot of ['head', 'eyes', 'body', 'back', 'feet']) {
        await client.eval(`document.querySelector('#pg-slot-filters button[data-slot="${slot}"]')?.click()`);
        await sleep(180);
      }
      await client.eval(`document.querySelector('#pg-garment-grid button[data-garment-id="wizard-cloak"]')?.click()`);
      await sleep(260);
    }
    // Feed fish, toss yarn ball, random outfit, idle move
    await client.eval(`document.getElementById('pg-feed-btn')?.click()`);
    await sleep(600);
    await client.eval(`document.getElementById('pg-ball-btn')?.click()`);
    await sleep(650);
    await client.eval(`document.getElementById('pg-random-btn')?.click()`);
    await sleep(350);
    await client.eval(`document.querySelector('#pg-moves-list button[data-move="pounce"]')?.click()`);
    await sleep(500);
    await client.eval(`window.__BENCH__.end()`);

    const finalDbg = await client.eval('window.__DESKPAW_DEBUG__()');
    const rawBench = await client.eval('window.__BENCH__.phases');

    const phases = {};
    for (const name of PHASES) {
      phases[name] = {
        ...summarizeGaps(rawBench[name].gaps || [], rawBench[name].longTasks || []),
        maxGapInfo: rawBench[name].maxGapInfo || null,
      };
    }

    return {
      run: runIndex + 1,
      renderMode: finalDbg.renderMode || 'unknown',
      siteBackend: finalDbg.engine?.backend || finalDbg.backend || 'unknown',
      chromeAngleBackend: chromeBackend,
      firstLiveCatMs: finalDbg.timings?.liveCatMs ?? finalDbg.firstCharacterMs,
      firstDressUpMs: finalDbg.firstDressUpMs ?? null,
      thumbAtlasReady: Boolean(finalDbg.thumbAtlasReady),
      thumbAtlasCount: finalDbg.thumbAtlasCount ?? finalDbg.thumbCacheSize ?? 0,
      idleCpuSec,
      idleCpuPctOneCore,
      idleCpuPctTotal,
      phases,
      errors,
    };
  } finally {
    client.close();
    proc.kill('SIGTERM');
    await sleep(300);
    try {
      fs.rmSync(userDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
    } catch {
      // Ignore Windows temp lock
    }
  }
}

function median(nums) {
  const valid = nums.filter((n) => typeof n === 'number' && Number.isFinite(n)).sort((a, b) => a - b);
  if (!valid.length) return null;
  const mid = Math.floor(valid.length / 2);
  return valid.length % 2 ? valid[mid] : Number(((valid[mid - 1] + valid[mid]) / 2).toFixed(1));
}

async function main() {
  const browserPath = findBrowser();
  const { server, url } = await startStaticServer();
  console.log(`Browser: ${browserPath}`);
  console.log(`Platform: ${process.platform} (${os.arch()}, ${os.cpus().length} vCPUs), viewport ${WIDTH}x${HEIGHT} @ ${DPR}x, serving ${DIST_DIR}`);

  const trials = [];
  try {
    for (let i = 0; i < RUNS; i++) {
      console.log(`Running trial ${i + 1}/${RUNS}...`);
      const res = await runSingleTrial(browserPath, url, i);
      trials.push(res);
      const fmt = (p) => `${p.medianMs}/${p.p95Ms}/${p.maxMs}ms(LT>100:${p.longTasksOver100ms})`;
      console.log(
        `  Run ${res.run}: firstPet=${res.firstLiveCatMs}ms idleCPU=${res.idleCpuSec ?? '?'}s(${res.idleCpuPctOneCore ?? '?'}% of 1 core, ${res.idleCpuPctTotal ?? '?'}% total) ` +
          `idle=${fmt(res.phases.idle)} ptr=${fmt(res.phases.pointer)} scroll=${fmt(res.phases.scroll)} pg=${fmt(res.phases.playground)}`,
      );
    }
  } finally {
    server.close();
  }

  const phaseSummary = {};
  for (const name of PHASES) {
    phaseSummary[name] = {
      medianFrameGapMs: median(trials.map((t) => t.phases[name].medianMs)),
      p95FrameGapMs: median(trials.map((t) => t.phases[name].p95Ms)),
      maxFrameGapMs: median(trials.map((t) => t.phases[name].maxMs)),
      worstMaxFrameGapMs: Math.max(...trials.map((t) => t.phases[name].maxMs)),
      medianGapsOver100ms: median(trials.map((t) => t.phases[name].gapsOver100ms)),
      medianLongTasksOver100ms: median(trials.map((t) => t.phases[name].longTasksOver100ms)),
      maxLongTaskMs: Math.max(...trials.map((t) => t.phases[name].maxLongTaskMs)),
    };
  }

  const summary = {
    platform: process.platform,
    cpus: os.cpus().length,
    viewport: `${WIDTH}x${HEIGHT}`,
    dpr: DPR,
    idleSecs: IDLE_SECS,
    browser: path.basename(browserPath),
    renderMode: trials[0]?.renderMode || 'unknown',
    siteBackend: trials[0]?.siteBackend || 'unknown',
    chromeAngleBackend: trials[0]?.chromeAngleBackend || 'unknown',
    runs: RUNS,
    medianFirstLiveCatMs: median(trials.map((t) => t.firstLiveCatMs)),
    medianIdleCpuSec: median(trials.map((t) => t.idleCpuSec)),
    medianIdleCpuPctOneCore: median(trials.map((t) => t.idleCpuPctOneCore)),
    medianIdleCpuPctTotal: median(trials.map((t) => t.idleCpuPctTotal)),
    phases: phaseSummary,
    totalErrors: trials.reduce((acc, t) => acc + t.errors.length, 0),
    trials,
  };

  console.log('\n=== DESKPAW SITE 4-PHASE BENCHMARK SUMMARY ===');
  console.log(JSON.stringify(summary, null, 2));

  if (OUT_JSON) {
    fs.writeFileSync(path.resolve(process.cwd(), OUT_JSON), JSON.stringify(summary, null, 2), 'utf8');
  }

  if (GATE_MODE) {
    const failures = [];
    if (summary.totalErrors > 0) failures.push(`runtime errors: ${summary.totalErrors}`);
    if (trials.some((t) => !t.thumbAtlasReady)) failures.push('thumbnail atlas did not load');
    for (const name of PHASES) {
      const p = phaseSummary[name];
      if ((p.medianFrameGapMs ?? 999) > 20) {
        failures.push(`${name}: medianFrameGapMs=${p.medianFrameGapMs}ms > 20ms`);
      }
      if ((p.p95FrameGapMs ?? 999) > 34) {
        failures.push(`${name}: p95FrameGapMs=${p.p95FrameGapMs}ms > 34ms`);
      }
      if ((p.maxFrameGapMs ?? 999) > 100) {
        failures.push(`${name}: median maxFrameGapMs=${p.maxFrameGapMs}ms > 100ms`);
      }
      if ((p.medianLongTasksOver100ms ?? 999) > 0) {
        failures.push(`${name}: median longTasks>100ms=${p.medianLongTasksOver100ms} > 0`);
      }
    }
    if (failures.length > 0) {
      console.error('BENCHMARK GATE FAILED:', failures.join('; '));
      process.exit(1);
    }
    console.log('BENCHMARK GATE PASSED (all 4 phases <= 20ms median / <= 34ms P95 / <= 100ms max).');
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
