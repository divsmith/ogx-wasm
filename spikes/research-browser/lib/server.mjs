// Tiny static server for the browser-API probes.
//   /iso/<file>    -> served with COOP/COEP/CORP (cross-origin isolated)
//   /noiso/<file>  -> served WITHOUT isolation headers
//   /headers       -> JSON echo of request headers
import { createServer } from 'node:http';
import { readFile, stat } from 'node:fs/promises';
import { extname, join, normalize, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = fileURLToPath(new URL('..', import.meta.url));
const pagesRoot = resolve(here, 'pages');

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.wasm': 'application/wasm',
  '.css': 'text/css; charset=utf-8',
};

export const isolationHeaders = {
  'Cross-Origin-Opener-Policy': 'same-origin',
  'Cross-Origin-Embedder-Policy': 'require-corp',
  'Cross-Origin-Resource-Policy': 'same-origin',
  'X-Content-Type-Options': 'nosniff',
};

export function startServer(port = 0) {
  const server = createServer(async (req, res) => {
    try {
      const url = new URL(req.url ?? '/', 'http://127.0.0.1');
      if (url.pathname === '/headers') {
        const body = JSON.stringify({
          headers: req.headers,
          crossOriginIsolatedHints: {
            coop: req.headers['sec-fetch-mode'] ?? null,
          },
        });
        res.writeHead(200, {
          ...isolationHeaders,
          'Content-Type': 'application/json',
          'Cache-Control': 'no-store',
        });
        res.end(body);
        return;
      }
      let isolated = true;
      let rel = url.pathname;
      if (rel.startsWith('/iso/')) rel = rel.slice('/iso/'.length);
      else if (rel.startsWith('/noiso/')) {
        isolated = false;
        rel = rel.slice('/noiso/'.length);
      } else if (rel === '/') rel = 'index.html';
      else rel = rel.replace(/^\/+/, '');

      const candidate = resolve(join(pagesRoot, normalize(rel)));
      if (candidate !== pagesRoot && !candidate.startsWith(pagesRoot + sep)) {
        res.writeHead(400);
        res.end('bad path');
        return;
      }
      let info;
      try {
        info = await stat(candidate);
      } catch {
        res.writeHead(404);
        res.end('not found');
        return;
      }
      const body = await readFile(candidate);
      const headers = {
        'Content-Type': MIME[extname(candidate).toLowerCase()] ?? 'application/octet-stream',
        'Content-Length': info.size,
        'Cache-Control': 'no-store',
      };
      if (isolated) Object.assign(headers, isolationHeaders);
      res.writeHead(200, headers);
      if (req.method === 'HEAD') res.end();
      else res.end(body);
    } catch (err) {
      res.writeHead(500);
      res.end(String(err));
    }
  });
  return new Promise((resolvePromise) => {
    server.listen(port, '127.0.0.1', () => {
      const address = server.address();
      resolvePromise({
        server,
        port: address.port,
        base: `http://127.0.0.1:${address.port}`,
        close: () => new Promise((r) => server.close(() => r())),
      });
    });
  });
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const port = Number.parseInt(process.env.PORT ?? '45200', 10);
  const s = await startServer(port);
  console.log(`probe server listening on ${s.base}`);
}
