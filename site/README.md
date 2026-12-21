# Osko Website (`site/`)

English: https://osko-app.vercel.app/ · 简体中文: https://osko-app.vercel.app/zh/

Two pre-rendered static HTML pages (`/` and `/zh/`) plus a minimal progressive-enhancement script. Zero runtime frameworks, serverless functions, databases, accounts, or cookies.

## Local Build & Preview

```bash
cd site
npm ci
npm test        # runs privacy analytics unit tests + builds dist/
npm run dev     # serves dist/ at http://127.0.0.1:4321/
```

## Updating Content & Releases

- Edit `content.mjs` (`VERSION`, copy for `en` and `zh`, CLI samples). Release download URLs derive automatically from `VERSION`.
- `styles.css` owns all design tokens and responsive layout rules (`DESIGN.md` at the repo root documents the visual system).
- Fonts (`Archivo` and `JetBrains Mono`) are self-hosted WOFF2 subsets under `public/fonts/`.
- Screenshots under `public/assets/` mirror `../docs/assets/` so `site/` builds cleanly as a standalone Vercel root directory.

## Privacy & Analytics

- `analytics.js` loads `@vercel/analytics` only on `https://osko-app.vercel.app` when neither Do Not Track (`DNT=1`) nor Global Privacy Control (`navigator.globalPrivacyControl === true`) is set.
- `sanitizeEvent` (`beforeSend`) strips query strings and hash fragments and drops any non-pageview or non-public path outside `/` and `/zh/`.
- Osko's desktop applications and `oskod` daemon never send any telemetry off-device.

## Vercel Deployment

- Project: `osko-app` under team `shanes-projects-025e82ba` (`shanezchang-5185`)
- Git source: `https://github.com/shanezchang/osko` (`main`), Root Directory `site`
- Framework: Other (`framework: null`), Build Command `npm run build`, Output Directory `dist`
- Rollback: `vercel rollback <previous-deployment-id> --scope shanes-projects-025e82ba`
