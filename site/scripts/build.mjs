#!/usr/bin/env node
/**
 * Builds the DeskPaw zero-WebGL pre-rendered sprite landing page into `site/dist/`
 * and optionally writes a zero-dependency double-click single-file HTML preview
 * (`--single-file <output.html>`) with fonts, sprite sheets, and thumbs embedded lazily.
 */

import { execFile, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import zlib from 'node:zlib';
import * as esbuild from 'esbuild';

const execFileAsync = promisify(execFile);

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const SITE_DIR = path.resolve(__dirname, '..');
const REPO_ROOT = path.resolve(SITE_DIR, '..');
const PKG_DIR = path.join(SITE_DIR, 'src', 'pkg');
const SPRITES_PKG_DIR = path.join(PKG_DIR, 'sprites');
const THUMBS_PKG_DIR = path.join(PKG_DIR, 'thumbs');
const OG_CARD_PKG = path.join(PKG_DIR, 'og-card.png');
const DIST_DIR = path.join(SITE_DIR, 'dist');
const PUBLIC_DIR = path.join(SITE_DIR, 'public');
const DEMO_MANIFEST = path.join(SITE_DIR, 'demo-manifest.json');

const args = process.argv.slice(2);
const skipSprites = args.includes('--skip-sprites');
const serveMode = args.includes('--serve');
const singleFileIdx = args.indexOf('--single-file');
const singleFileOut = singleFileIdx >= 0 ? path.resolve(process.cwd(), args[singleFileIdx + 1]) : null;

function findTool(name, versionFlag = '--version') {
  const candidates = [
    path.join(process.env.HOME || '', '.local', 'bin', name),
    path.join(process.env.HOME || '', '.cargo', 'bin', name),
    name,
  ];
  for (const c of candidates) {
    try {
      execFileSync(c, [versionFlag], { stdio: 'ignore' });
      return c;
    } catch {
      // try next
    }
  }
  return null;
}

function copyDir(src, dst) {
  if (!fs.existsSync(src)) return;
  fs.mkdirSync(dst, { recursive: true });
  for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
    const s = path.join(src, entry.name);
    const d = path.join(dst, entry.name);
    if (entry.isDirectory()) {
      copyDir(s, d);
    } else {
      fs.copyFileSync(s, d);
    }
  }
}

async function encodeWebpParallel(ffmpeg, jobs, quality = '76') {
  const concurrency = Math.max(2, Math.min(8, os.cpus().length || 4));
  let idx = 0;
  async function worker() {
    while (idx < jobs.length) {
      const job = jobs[idx++];
      await execFileAsync(ffmpeg, [
        '-y',
        '-loglevel',
        'error',
        '-i',
        job.png,
        '-c:v',
        'libwebp',
        '-quality',
        quality,
        '-compression_level',
        '5',
        job.webp,
      ]);
      if (fs.existsSync(job.webp) && fs.statSync(job.webp).size < fs.statSync(job.png).size) {
        fs.unlinkSync(job.png);
        job.onWebp();
      } else if (fs.existsSync(job.webp)) {
        fs.unlinkSync(job.webp);
      }
    }
  }
  await Promise.all(Array.from({ length: concurrency }, () => worker()));
}

async function buildSprites() {
  const manifestPath = path.join(SPRITES_PKG_DIR, 'manifest.json');
  if (skipSprites && fs.existsSync(manifestPath)) {
    console.log('[1/3] Skipping sprite-sheet generation (--skip-sprites).');
    return JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
  }

  console.log('[1/3] Generating pre-rendered sprite sheets & thumbs via desktop cat-render (web_sprites)...');
  fs.rmSync(SPRITES_PKG_DIR, { recursive: true, force: true });
  fs.rmSync(THUMBS_PKG_DIR, { recursive: true, force: true });
  fs.mkdirSync(SPRITES_PKG_DIR, { recursive: true });
  fs.mkdirSync(THUMBS_PKG_DIR, { recursive: true });

  execFileSync(
    'cargo',
    [
      'run',
      '--release',
      '--locked',
      '-p',
      'cat-render',
      '--bin',
      'web_sprites',
      '--',
      SPRITES_PKG_DIR,
      '--manifest',
      DEMO_MANIFEST,
      '--thumbs',
      THUMBS_PKG_DIR,
      '--og-card',
      OG_CARD_PKG,
    ],
    { stdio: 'inherit', cwd: REPO_ROOT },
  );

  const spriteManifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
  const thumbManifestPath = path.join(THUMBS_PKG_DIR, 'manifest.json');
  const thumbManifest = JSON.parse(fs.readFileSync(thumbManifestPath, 'utf8'));

  const ffmpeg = findTool('ffmpeg', '-version');
  if (ffmpeg) {
    const jobs = [];
    for (const [id, meta] of Object.entries(spriteManifest.sheets)) {
      const png = path.join(SPRITES_PKG_DIR, meta.file);
      const webpName = meta.file.replace(/\.png$/, '.webp');
      const webp = path.join(SPRITES_PKG_DIR, webpName);
      jobs.push({
        png,
        webp,
        onWebp: () => {
          spriteManifest.sheets[id].file = webpName;
        },
      });
    }
    const thumbPng = path.join(THUMBS_PKG_DIR, thumbManifest.file);
    const thumbWebpName = thumbManifest.file.replace(/\.png$/, '.webp');
    const thumbWebp = path.join(THUMBS_PKG_DIR, thumbWebpName);
    jobs.push({
      png: thumbPng,
      webp: thumbWebp,
      onWebp: () => {
        thumbManifest.file = thumbWebpName;
      },
    });
    await encodeWebpParallel(ffmpeg, jobs, '76');
    fs.writeFileSync(manifestPath, JSON.stringify(spriteManifest), 'utf8');
    fs.writeFileSync(thumbManifestPath, JSON.stringify(thumbManifest), 'utf8');
  }

  return spriteManifest;
}

function writeCatalogCounts(manifest) {
  const counts = manifest.counts;
  const outTs = [
    '// Auto-generated by site/scripts/build.mjs from cat-core & site/demo-manifest.json. Do not edit.',
    `export const GENERATED_COUNTS = ${JSON.stringify(counts)} as const;`,
    '',
  ].join('\n');
  fs.writeFileSync(path.join(PKG_DIR, 'catalog-counts.ts'), outTs, 'utf8');
  console.log(
    `      Catalog counts: demo ${counts.demoCharacters} pets / ${counts.demoLooks} looks / ${counts.demoCoats} coats ` +
      `(full app: ${counts.characters} characters, ${counts.outfits} outfits, ${counts.sets} sets, ${counts.idleMoves} idle moves, ${counts.acts} acts)`,
  );
  return counts;
}

function renderIndexHtml(counts) {
  const html = fs.readFileSync(path.join(SITE_DIR, 'index.html'), 'utf8');
  return html
    .replaceAll('__DESKPAW_CHARACTER_COUNT__', String(counts.characters))
    .replaceAll('__DESKPAW_OUTFIT_COUNT__', String(counts.outfits))
    .replaceAll('__DESKPAW_SET_COUNT__', String(counts.sets))
    .replaceAll('__DESKPAW_IDLE_MOVE_COUNT__', String(counts.idleMoves))
    .replaceAll('__DESKPAW_ACT_COUNT__', String(counts.acts))
    .replaceAll('__DESKPAW_DEMO_CHARACTER_COUNT__', String(counts.demoCharacters));
}

async function buildDist(counts, spriteManifest) {
  console.log('[2/3] Bundling zero-WebGL sprite site into site/dist/...');
  fs.rmSync(DIST_DIR, { recursive: true, force: true });
  fs.mkdirSync(DIST_DIR, { recursive: true });

  await esbuild.build({
    entryPoints: [path.join(SITE_DIR, 'src', 'main.ts')],
    bundle: true,
    format: 'esm',
    target: 'es2022',
    minify: true,
    outfile: path.join(DIST_DIR, 'main.js'),
  });

  await esbuild.build({
    entryPoints: [path.join(SITE_DIR, 'src', 'style.css')],
    bundle: false,
    minify: true,
    outfile: path.join(DIST_DIR, 'style.css'),
  });

  fs.writeFileSync(path.join(DIST_DIR, 'index.html'), renderIndexHtml(counts), 'utf8');
  // Copy ONLY fonts (no unused fallback PNGs!)
  copyDir(path.join(PUBLIC_DIR, 'fonts'), path.join(DIST_DIR, 'fonts'));
  copyDir(SPRITES_PKG_DIR, path.join(DIST_DIR, 'sprites'));
  copyDir(THUMBS_PKG_DIR, path.join(DIST_DIR, 'thumbs'));
  if (fs.existsSync(OG_CARD_PKG)) {
    fs.copyFileSync(OG_CARD_PKG, path.join(DIST_DIR, 'og-card.png'));
  }

  reportSizes(spriteManifest);
}

async function buildSingleFile(outPath, counts) {
  console.log(`[3/3] Packing double-click single-file preview -> ${outPath}`);

  const jsRes = await esbuild.build({
    entryPoints: [path.join(SITE_DIR, 'src', 'main.ts')],
    bundle: true,
    format: 'iife',
    target: 'es2020',
    minify: true,
    write: false,
  });
  const jsCode = jsRes.outputFiles[0].text;

  const cssRes = await esbuild.build({
    entryPoints: [path.join(SITE_DIR, 'src', 'style.css')],
    bundle: false,
    minify: true,
    write: false,
  });
  let cssCode = cssRes.outputFiles[0].text;
  const fontsDir = path.join(PUBLIC_DIR, 'fonts');
  for (const file of fs.readdirSync(fontsDir)) {
    if (!file.endsWith('.woff2')) continue;
    const b64 = fs.readFileSync(path.join(fontsDir, file)).toString('base64');
    cssCode = cssCode.replaceAll(`./fonts/${file}`, `data:font/woff2;base64,${b64}`);
  }

  const spriteManText = fs.readFileSync(path.join(SPRITES_PKG_DIR, 'manifest.json'), 'utf8').trim();
  const spriteMan = JSON.parse(spriteManText);
  const spriteScripts = [
    `<script type="application/json" id="deskpaw-sprites-manifest">${spriteManText}</script>`,
  ];
  for (const [id, meta] of Object.entries(spriteMan.sheets)) {
    const b64 = fs.readFileSync(path.join(SPRITES_PKG_DIR, meta.file)).toString('base64');
    spriteScripts.push(`<script type="text/plain" data-sprite="${id}">${b64}</script>`);
  }

  const thumbManText = fs.readFileSync(path.join(THUMBS_PKG_DIR, 'manifest.json'), 'utf8').trim();
  const thumbMan = JSON.parse(thumbManText);
  const thumbMime = thumbMan.file.endsWith('.webp') ? 'image/webp' : 'image/png';
  const thumbUri = `data:${thumbMime};base64,${fs.readFileSync(path.join(THUMBS_PKG_DIR, thumbMan.file)).toString('base64')}`;

  let html = renderIndexHtml(counts);
  html = html.replace('<link rel="stylesheet" href="./style.css" />', () => `<style>${cssCode}</style>`);
  const safeJsCode = jsCode.replaceAll('</script>', '<\\/script>');
  const inlineScripts = [
    ...spriteScripts,
    `<script type="application/json" id="deskpaw-thumbs-manifest">${thumbManText}</script>`,
    `<script type="text/plain" id="deskpaw-thumbs-uri">${thumbUri}</script>`,
    `<script>${safeJsCode}</script>`,
  ].join('\n');
  html = html.replace('<script type="module" src="./main.js"></script>', () => inlineScripts);

  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  fs.writeFileSync(outPath, html, 'utf8');
  const bytes = fs.statSync(outPath).size;
  console.log(`      Single-file HTML ready: ${(bytes / (1024 * 1024)).toFixed(2)} MB (${outPath})`);
}

function reportSizes(spriteManifest) {
  const walk = (dir) => {
    const out = [];
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) out.push(...walk(full));
      else out.push(full);
    }
    return out;
  };

  let totalRaw = 0;
  let totalGzip = 0;
  let spritesRaw = 0;
  let fontsRaw = 0;
  let coreRaw = 0;
  let firstPaintRaw = 0;
  let firstPaintGzip = 0;

  const heroSheetFile = `sprites/${spriteManifest.sheets.marmalade__default.file}`;
  const firstPaintSet = new Set([
    'index.html',
    'style.css',
    'main.js',
    'sprites/manifest.json',
    heroSheetFile,
  ]);

  for (const file of walk(DIST_DIR).sort()) {
    const rel = path.relative(DIST_DIR, file).split(path.sep).join('/');
    if (rel.endsWith('.txt') || rel.endsWith('.md')) continue;
    const buf = fs.readFileSync(file);
    const gz = zlib.gzipSync(buf, { level: 9 }).length;
    totalRaw += buf.length;
    totalGzip += gz;
    if (rel.startsWith('sprites/')) spritesRaw += buf.length;
    else if (rel.startsWith('fonts/')) fontsRaw += buf.length;
    else coreRaw += buf.length;

    if (firstPaintSet.has(rel) || rel.startsWith('fonts/')) {
      firstPaintRaw += buf.length;
      firstPaintGzip += gz;
    }
  }

  const heroSheetBytes = fs.statSync(path.join(DIST_DIR, heroSheetFile)).size;
  console.log('      Asset summary in site/dist/:');
  console.log(`        Hero first-paint (HTML+CSS+JS+fonts+marmalade): raw ${(firstPaintRaw / 1024).toFixed(1)} KB | gzip ${(firstPaintGzip / 1024).toFixed(1)} KB (hero sprite ${(heroSheetBytes / 1024).toFixed(1)} KB)`);
  console.log(`        Core (HTML+CSS+JS+thumbs):                      raw ${(coreRaw / 1024).toFixed(1)} KB`);
  console.log(`        Fonts (WOFF2):                                  raw ${(fontsRaw / 1024).toFixed(1)} KB`);
  console.log(`        All ${Object.keys(spriteManifest.sheets).length} sprite sheets:                         raw ${(spritesRaw / 1024).toFixed(1)} KB`);
  console.log(`      TOTAL site/dist (excl. licenses): raw ${(totalRaw / 1024).toFixed(1)} KB | gzip ${(totalGzip / 1024).toFixed(1)} KB`);
}

function serveDist() {
  const mime = {
    '.html': 'text/html; charset=utf-8',
    '.js': 'application/javascript; charset=utf-8',
    '.css': 'text/css; charset=utf-8',
    '.woff2': 'font/woff2',
    '.png': 'image/png',
    '.webp': 'image/webp',
    '.json': 'application/json; charset=utf-8',
    '.txt': 'text/plain; charset=utf-8',
  };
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
  server.listen(4173, '127.0.0.1', () => {
    console.log('Preview running at http://127.0.0.1:4173/');
  });
}

async function main() {
  const spriteManifest = await buildSprites();
  const counts = writeCatalogCounts(spriteManifest);
  await buildDist(counts, spriteManifest);
  if (singleFileOut) {
    await buildSingleFile(singleFileOut, counts);
  }
  if (serveMode) {
    serveDist();
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
