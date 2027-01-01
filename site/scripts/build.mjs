#!/usr/bin/env node
/**
 * Builds the DeskPaw landing page into `site/dist/` (for GitHub Pages later)
 * and optionally writes a zero-dependency double-click single-file HTML preview
 * (`--single-file <output.html>`) with WASM, fonts, and fallback PNGs embedded.
 */

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import zlib from 'node:zlib';
import * as esbuild from 'esbuild';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const SITE_DIR = path.resolve(__dirname, '..');
const WASM_DIR = path.join(SITE_DIR, 'wasm');
const PKG_DIR = path.join(SITE_DIR, 'src', 'pkg');
const DIST_DIR = path.join(SITE_DIR, 'dist');
const PUBLIC_DIR = path.join(SITE_DIR, 'public');

const args = process.argv.slice(2);
const skipWasm = args.includes('--skip-wasm');
const serveMode = args.includes('--serve');
const singleFileIdx = args.indexOf('--single-file');
const singleFileOut = singleFileIdx >= 0 ? path.resolve(process.cwd(), args[singleFileIdx + 1]) : null;

function findTool(name) {
  const candidates = [
    path.join(process.env.HOME || '', '.local', 'bin', name),
    path.join(process.env.HOME || '', '.cargo', 'bin', name),
    name,
  ];
  for (const c of candidates) {
    try {
      execFileSync(c, ['--version'], { stdio: 'ignore' });
      return c;
    } catch {
      // try next
    }
  }
  return null;
}

function buildWasm() {
  console.log('[1/3] Building deskpaw-web (wasm32-unknown-unknown --release)...');
  const repoRoot = path.resolve(SITE_DIR, '..');
  const remapFlags = [];
  if (process.env.HOME) {
    remapFlags.push(`--remap-path-prefix=${process.env.HOME}=~`);
  }
  // Put more-specific repoRoot LAST because rustc applies the last matching remap prefix.
  remapFlags.push(`--remap-path-prefix=${repoRoot}=deskpaw`);
  const rustflags = [process.env.RUSTFLAGS || '', ...remapFlags].filter(Boolean).join(' ');
  execFileSync(
    'cargo',
    ['build', '--manifest-path', path.join(WASM_DIR, 'Cargo.toml'), '--target', 'wasm32-unknown-unknown', '--release', '--locked'],
    { stdio: 'inherit', env: { ...process.env, RUSTFLAGS: rustflags } },
  );

  const wasmBindgen = findTool('wasm-bindgen');
  if (!wasmBindgen) {
    throw new Error('wasm-bindgen CLI not found in PATH or ~/.local/bin');
  }
  fs.mkdirSync(PKG_DIR, { recursive: true });
  const rawWasm = path.join(WASM_DIR, 'target', 'wasm32-unknown-unknown', 'release', 'deskpaw_web.wasm');
  execFileSync(wasmBindgen, ['--target', 'web', '--out-dir', PKG_DIR, rawWasm], {
    stdio: 'inherit',
  });

  const wasmOut = path.join(PKG_DIR, 'deskpaw_web_bg.wasm');
  const wasmOpt = findTool('wasm-opt');
  if (wasmOpt) {
    console.log('      Optimizing WASM with wasm-opt -Oz...');
    execFileSync(
      wasmOpt,
      [
        '-Oz',
        '--strip-debug',
        '--enable-bulk-memory',
        '--enable-nontrapping-float-to-int',
        '--enable-sign-ext',
        '--enable-mutable-globals',
        '-o',
        wasmOut,
        wasmOut,
      ],
      { stdio: 'inherit' },
    );
  }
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

async function buildDist() {
  console.log('[2/3] Bundling site into site/dist/...');
  fs.rmSync(DIST_DIR, { recursive: true, force: true });
  fs.mkdirSync(path.join(DIST_DIR, 'pkg'), { recursive: true });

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

  fs.copyFileSync(path.join(SITE_DIR, 'index.html'), path.join(DIST_DIR, 'index.html'));
  fs.copyFileSync(path.join(PKG_DIR, 'deskpaw_web_bg.wasm'), path.join(DIST_DIR, 'pkg', 'deskpaw_web_bg.wasm'));
  copyDir(PUBLIC_DIR, DIST_DIR);

  reportSizes();
}

async function buildSingleFile(outPath) {
  console.log(`[3/3] Packing double-click single-file preview -> ${outPath}`);

  // Build classic IIFE bundle (works directly on file:// without module CORS restrictions!).
  const jsRes = await esbuild.build({
    entryPoints: [path.join(SITE_DIR, 'src', 'main.ts')],
    bundle: true,
    format: 'iife',
    target: 'es2020',
    minify: true,
    write: false,
  });
  const jsCode = jsRes.outputFiles[0].text;

  // Inline all self-hosted WOFF2 fonts as data URIs into minified CSS.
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
    const dataUri = `data:font/woff2;base64,${b64}`;
    cssCode = cssCode.replaceAll(`./fonts/${file}`, dataUri);
  }

  // Inline fallback PNGs as data URIs so offline/no-WebGL works on file:// too.
  const fallbacksDir = path.join(PUBLIC_DIR, 'fallbacks');
  const fallbackMap = {};
  if (fs.existsSync(fallbacksDir)) {
    for (const file of fs.readdirSync(fallbacksDir)) {
      if (!file.endsWith('.png')) continue;
      const id = file.replace(/\.png$/, '');
      fallbackMap[id] = `data:image/png;base64,${fs.readFileSync(path.join(fallbacksDir, file)).toString('base64')}`;
    }
  }

  const wasmB64 = fs.readFileSync(path.join(PKG_DIR, 'deskpaw_web_bg.wasm')).toString('base64');

  let html = fs.readFileSync(path.join(SITE_DIR, 'index.html'), 'utf8');
  html = html.replace('<link rel="stylesheet" href="./style.css" />', `<style>${cssCode}</style>`);
  for (const [id, uri] of Object.entries(fallbackMap)) {
    html = html.replaceAll(`./fallbacks/${id}.png`, uri);
  }

  const inlineScripts = [
    `<script>window.__DESKPAW_FALLBACKS__=${JSON.stringify(fallbackMap)};</script>`,
    `<script type="text/plain" id="deskpaw-wasm-b64">${wasmB64}</script>`,
    `<script>${jsCode}</script>`,
  ].join('\n');
  html = html.replace('<script type="module" src="./main.js"></script>', inlineScripts);

  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  fs.writeFileSync(outPath, html, 'utf8');
  const bytes = fs.statSync(outPath).size;
  console.log(`      Single-file HTML ready: ${(bytes / (1024 * 1024)).toFixed(2)} MB (${outPath})`);
}

function reportSizes() {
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
  console.log('      Asset sizes in site/dist/:');
  for (const file of walk(DIST_DIR).sort()) {
    const rel = path.relative(DIST_DIR, file);
    if (rel.endsWith('.txt') || rel.endsWith('.md')) continue;
    const buf = fs.readFileSync(file);
    const gz = zlib.gzipSync(buf, { level: 9 }).length;
    totalRaw += buf.length;
    totalGzip += gz;
    console.log(`        ${rel.padEnd(36)} raw ${(buf.length / 1024).toFixed(1).padStart(7)} KB | gzip ${(gz / 1024).toFixed(1).padStart(7)} KB`);
  }
  console.log(`      TOTAL (excl. licenses): raw ${(totalRaw / 1024).toFixed(1)} KB | gzip ${(totalGzip / 1024).toFixed(1)} KB`);
}

function serveDist() {
  const mime = {
    '.html': 'text/html; charset=utf-8',
    '.js': 'application/javascript; charset=utf-8',
    '.css': 'text/css; charset=utf-8',
    '.wasm': 'application/wasm',
    '.woff2': 'font/woff2',
    '.png': 'image/png',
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
  if (!skipWasm) {
    buildWasm();
  }
  await buildDist();
  if (singleFileOut) {
    await buildSingleFile(singleFileOut);
  }
  if (serveMode) {
    serveDist();
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
