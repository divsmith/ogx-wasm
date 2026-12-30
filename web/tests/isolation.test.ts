import { spawn, type ChildProcess } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { isolationHeaders } from '../headers.js';

const webRoot = fileURLToPath(new URL('..', import.meta.url));
const port = 43_210 + Math.floor(Math.random() * 500);
let server: ChildProcess | undefined;

async function waitForServer(url: string, timeoutMs = 10_000): Promise<Response> {
  const deadline = Date.now() + timeoutMs;
  let lastError: unknown;
  while (Date.now() < deadline) {
    try {
      return await fetch(url);
    } catch (error) {
      lastError = error;
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
  }
  throw lastError ?? new Error('static server did not start');
}

beforeAll(async () => {
  server = spawn(process.execPath, ['scripts/serve-static.mjs'], {
    cwd: webRoot,
    env: { ...process.env, PORT: String(port), HOST: '127.0.0.1' },
    stdio: 'ignore',
  });
  await waitForServer(`http://127.0.0.1:${port}/`);
});

afterAll(() => {
  server?.kill('SIGTERM');
});

describe('cross-origin isolation', () => {
  it('defines the required header values', () => {
    expect(isolationHeaders['Cross-Origin-Opener-Policy']).toBe('same-origin');
    expect(isolationHeaders['Cross-Origin-Embedder-Policy']).toBe('require-corp');
    expect(isolationHeaders['Cross-Origin-Resource-Policy']).toBe('same-origin');
  });

  it('serves the built app with isolation headers', async () => {
    const response = await fetch(`http://127.0.0.1:${port}/`);
    expect(response.status).toBe(200);
    expect(response.headers.get('cross-origin-opener-policy')).toBe('same-origin');
    expect(response.headers.get('cross-origin-embedder-policy')).toBe('require-corp');
    expect(response.headers.get('cross-origin-resource-policy')).toBe('same-origin');
    expect(response.headers.get('x-content-type-options')).toBe('nosniff');
    expect(await response.text()).toContain('xbox-emu');
  });

  it('ships COOP/COEP in static-host configurations', async () => {
    const headersFile = await readFile(new URL('../public/_headers', import.meta.url), 'utf8');
    const vercel = await readFile(new URL('../vercel.json', import.meta.url), 'utf8');
    const nginx = await readFile(new URL('../../deploy/nginx.conf', import.meta.url), 'utf8');
    for (const text of [headersFile, vercel, nginx]) {
      expect(text).toContain('Cross-Origin-Opener-Policy');
      expect(text).toContain('same-origin');
      expect(text.toLowerCase()).toContain('cross-origin-embedder-policy');
      expect(text).toContain('require-corp');
    }
  });

  it('copied the static-host _headers into dist', async () => {
    const distHeaders = await readFile(new URL('../dist/_headers', import.meta.url), 'utf8');
    expect(distHeaders).toBe(
      await readFile(new URL('../public/_headers', import.meta.url), 'utf8'),
    );
  });
});
