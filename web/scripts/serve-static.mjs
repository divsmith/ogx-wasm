#!/usr/bin/env node
// Minimal static server for web/dist with the COOP/COEP headers required by
// SharedArrayBuffer. Useful for local checks and as an example host config.
import { createReadStream } from 'node:fs';
import { stat } from 'node:fs/promises';
import { createServer } from 'node:http';
import { extname, join, normalize, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isolationHeaders } from '../headers.js';

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.wasm': 'application/wasm',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.svg': 'image/svg+xml',
  '.ico': 'image/x-icon',
  '.map': 'application/json; charset=utf-8',
};

const root = resolve(fileURLToPath(new URL('../dist', import.meta.url)));
const port = Number.parseInt(process.env.PORT ?? '4173', 10);
const host = process.env.HOST ?? '127.0.0.1';

function safePath(urlPath) {
  let decoded;
  try {
    decoded = decodeURIComponent(urlPath);
  } catch {
    return null;
  }
  const candidate = resolve(join(root, normalize(decoded).replace(/^([/\\])+/, '')));
  if (candidate !== root && !candidate.startsWith(root + sep)) return null;
  return candidate;
}

const server = createServer(async (req, res) => {
  if (req.method !== 'GET' && req.method !== 'HEAD') {
    res.writeHead(405, { ...isolationHeaders, Allow: 'GET, HEAD' });
    res.end();
    return;
  }

  const requestURL = new URL(req.url ?? '/', `http://${req.headers.host ?? 'localhost'}`);
  let filePath = safePath(requestURL.pathname);
  if (!filePath) {
    res.writeHead(400, isolationHeaders);
    res.end('Bad request');
    return;
  }

  let info;
  try {
    info = await stat(filePath);
    if (info.isDirectory()) {
      filePath = join(filePath, 'index.html');
      info = await stat(filePath);
    }
  } catch {
    // SPA fallback for extension-less routes.
    if (extname(requestURL.pathname)) {
      res.writeHead(404, isolationHeaders);
      res.end('Not found');
      return;
    }
    filePath = join(root, 'index.html');
    try {
      info = await stat(filePath);
    } catch {
      res.writeHead(404, isolationHeaders);
      res.end('Not found');
      return;
    }
  }

  res.writeHead(200, {
    ...isolationHeaders,
    'Content-Type': MIME[extname(filePath).toLowerCase()] ?? 'application/octet-stream',
    'Content-Length': info.size,
    'Cache-Control': filePath.includes(`${sep}assets${sep}`)
      ? 'public, max-age=31536000, immutable'
      : 'no-cache',
  });
  if (req.method === 'HEAD') {
    res.end();
    return;
  }
  createReadStream(filePath).pipe(res);
});

server.listen(port, host, () => {
  console.log(`xbox-emu static server listening on http://${host}:${port}`);
});
