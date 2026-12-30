# Static hosting for xbox-emu

`web/dist` needs cross-origin isolation (COOP `same-origin` + COEP `require-corp`)
on every HTML, JS, WASM and asset response, otherwise `SharedArrayBuffer` is
unavailable. Ready-made configurations:

- **Cloudflare Pages / Netlify** — `web/public/_headers` is copied into `web/dist/_headers`.
- **Vercel** — `web/vercel.json` applies the same headers to `/(.*)`.
- **nginx** — use the snippet in `deploy/nginx.conf`.
- **Any static file host** — `npm run serve:static` serves `web/dist` with the
  required headers (set `PORT`, default 4173).

Build and verify locally:

```sh
npm install
npm run build
npm run serve:static
# In another terminal:
curl -sI http://127.0.0.1:4173/ | grep -i cross-origin
```

Do not cache `index.html`; hashed assets under `/assets/` are immutable.
