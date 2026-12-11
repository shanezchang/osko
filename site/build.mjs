import { cp, mkdir, readFile, rm, writeFile } from "node:fs/promises";
import {
  CHECKSUM_URL,
  CLI_SAMPLES,
  DMG_URL,
  GATEKEEPER_COMMAND,
  LICENSE_URL,
  LOCALES,
  REPO_URL,
  SITE_ORIGIN,
  SOURCE_COMMAND,
  VERSION,
  WIN_SETUP_URL,
  WIN_SOURCE_COMMAND,
  WIN_ZIP_URL,
  ZIP_URL,
} from "./content.mjs";

const escapeHtml = (value) =>
  String(value)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");

const serializeJsonLd = (obj) =>
  JSON.stringify(obj)
    .replaceAll("<", "\\u003c")
    .replaceAll(">", "\\u003e")
    .replaceAll("&", "\\u0026");

await rm("dist", { recursive: true, force: true });
await mkdir("dist/assets", { recursive: true });
await mkdir("dist/zh", { recursive: true });
await cp("public", "dist", {
  recursive: true,
  filter: (src) => !src.endsWith(".webp.json"),
});
await cp("styles.css", "dist/assets/styles.css");
await cp("app.js", "dist/assets/app.js");
await cp("analytics.js", "dist/assets/analytics.js");

const vercelAnalyticsSrc = (
  await readFile("node_modules/@vercel/analytics/dist/index.mjs", "utf8")
).replace(/\n\/\/# sourceMappingURL=.*$/m, "\n");
await writeFile("dist/assets/vercel-analytics.mjs", vercelAnalyticsSrc);
await cp(
  "node_modules/@vercel/analytics/LICENSE",
  "dist/assets/vercel-analytics-LICENSE.txt",
);

function renderPage(t) {
  const cliEntries = Object.entries(CLI_SAMPLES[t.key]);
  const firstTab = t.hero.tabs[0];
  const canonicalUrl = escapeHtml(SITE_ORIGIN + t.path);
  const enUrl = escapeHtml(`${SITE_ORIGIN}/`);
  const zhUrl = escapeHtml(`${SITE_ORIGIN}/zh/`);
  const ogImageUrl = escapeHtml(`${SITE_ORIGIN}/assets/og-card.png`);

  const jsonLd = {
    "@context": "https://schema.org",
    "@type": "SoftwareApplication",
    name: "Osko",
    url: SITE_ORIGIN + t.path,
    applicationCategory: "UtilitiesApplication",
    operatingSystem: "macOS 26+ (Apple Silicon), Windows 10/11 (x64)",
    softwareVersion: VERSION,
    description: t.description,
    isAccessibleForFree: true,
    license: LICENSE_URL,
    downloadUrl: DMG_URL,
    image: `${SITE_ORIGIN}/assets/og-card.png`,
    author: {
      "@type": "Person",
      name: "Shane Chang",
      url: "https://github.com/shanezchang",
    },
    offers: {
      "@type": "Offer",
      price: "0",
      priceCurrency: "USD",
    },
  };

  return `<!doctype html>
<html lang="${t.lang}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${escapeHtml(t.title)}</title>
  <meta name="description" content="${escapeHtml(t.description)}">
  <meta name="theme-color" content="#f3f2ee">
  <link rel="canonical" href="${canonicalUrl}">
  <link rel="alternate" hreflang="en" href="${enUrl}">
  <link rel="alternate" hreflang="zh-Hans" href="${zhUrl}">
  <link rel="alternate" hreflang="x-default" href="${enUrl}">
  <meta property="og:type" content="website">
  <meta property="og:site_name" content="Osko">
  <meta property="og:title" content="${escapeHtml(t.title)}">
  <meta property="og:description" content="${escapeHtml(t.description)}">
  <meta property="og:url" content="${canonicalUrl}">
  <meta property="og:image" content="${ogImageUrl}">
  <meta property="og:image:width" content="1200">
  <meta property="og:image:height" content="630">
  <meta property="og:locale" content="${escapeHtml(t.ogLocale)}">
  <meta name="twitter:card" content="summary_large_image">
  <meta name="twitter:title" content="${escapeHtml(t.title)}">
  <meta name="twitter:description" content="${escapeHtml(t.description)}">
  <meta name="twitter:image" content="${ogImageUrl}">
  <link rel="icon" type="image/png" href="/assets/favicon.png">
  <link rel="apple-touch-icon" href="/assets/apple-touch-icon.png">
  <link rel="preload" href="/fonts/archivo-latin.woff2" as="font" type="font/woff2" crossorigin>
  <link rel="preload" href="/fonts/jetbrains-mono-latin.woff2" as="font" type="font/woff2" crossorigin>
  <link rel="stylesheet" href="/assets/styles.css">
  <script type="application/ld+json">${serializeJsonLd(jsonLd)}</script>
  <script type="module" src="/assets/app.js"></script>
</head>
<body>
  <a class="skip" href="#main">${escapeHtml(t.skip)}</a>

  <header class="masthead">
    <div class="masthead-inner">
      <a class="brand" href="${escapeHtml(t.path)}">
        <img class="brand-icon" src="/assets/logo.png" alt="" width="30" height="30">
        <span class="brand-name">Osko</span>
      </a>
      <span class="masthead-spec tabular">${escapeHtml(t.specLine)}</span>
      <nav class="masthead-nav" aria-label="${t.key === "zh" ? "主导航" : "Primary"}">
        ${t.nav
          .map(
            (item, idx) =>
              `<a href="${escapeHtml(item.href)}"${idx < 2 ? ' class="nav-hide-sm"' : ""}>${escapeHtml(item.label)}</a>`,
          )
          .join("\n        ")}
        <a href="${escapeHtml(REPO_URL)}" target="_blank" rel="noopener">${escapeHtml(t.githubLabel)}</a>
        <span class="lang-switch">
          ${
            t.key === "en"
              ? `<span class="lang-active" aria-current="page">EN</span><span class="lang-sep">/</span><a href="${escapeHtml(t.altPath)}" hreflang="zh-Hans">${escapeHtml(t.altLabel)}</a>`
              : `<a href="${escapeHtml(t.altPath)}" hreflang="en">${escapeHtml(t.altLabel)}</a><span class="lang-sep">/</span><span class="lang-active" aria-current="page">中文</span>`
          }
        </span>
      </nav>
    </div>
  </header>

  <main id="main" class="sheet">
    <section class="hero-split" aria-labelledby="hero-heading">
      <div class="hero-copy">
        <h1 id="hero-heading" class="hero-title">${escapeHtml(t.hero.title)}</h1>
        <p class="hero-lead">${escapeHtml(t.hero.lead)}</p>
        <p class="hero-proof tabular">
          <span class="signal-dot" aria-hidden="true"></span>
          <span>${escapeHtml(t.hero.proof)}</span>
        </p>
        <div class="hero-actions">
          <a class="btn btn-primary" href="${DMG_URL}" data-primary-cta>${escapeHtml(t.hero.primaryCta)}</a>
          <a class="btn btn-secondary" href="${WIN_SETUP_URL}">${escapeHtml(t.hero.winCta)}</a>
          <a class="btn btn-secondary" href="#install">${escapeHtml(t.hero.secondaryCta)}</a>
        </div>
        <p class="hero-meta tabular">${escapeHtml(t.hero.requirements)}</p>
      </div>

      <div class="hero-stage">
        <div class="stage-rail">
          <div class="module-tabs" role="tablist" aria-label="${t.key === "zh" ? "Osko 视图" : "Osko views"}">
            ${t.hero.tabs
              .map(
                (tab, idx) => `<button
              type="button"
              id="module-tab-${escapeHtml(tab.id)}"
              class="module-tab"
              role="tab"
              aria-selected="${idx === 0 ? "true" : "false"}"
              aria-controls="module-stage-panel"
              tabindex="${idx === 0 ? "0" : "-1"}"
              data-module-tab="${escapeHtml(tab.id)}"
              data-caption="${escapeHtml(tab.caption)}"
              data-alt="${escapeHtml(tab.alt)}"
            >${escapeHtml(tab.label)}</button>`,
              )
              .join("\n            ")}
          </div>

          <div class="theme-toggle" role="group" aria-label="${t.key === "zh" ? "外观切换" : "Appearance"}">
            <button type="button" class="theme-btn" data-theme-btn="light" aria-pressed="true">${escapeHtml(t.hero.lightLabel)}</button>
            <button type="button" class="theme-btn" data-theme-btn="dark" aria-pressed="false">${escapeHtml(t.hero.darkLabel)}</button>
          </div>
        </div>

        <div
          id="module-stage-panel"
          class="stage-frame"
          role="tabpanel"
          aria-labelledby="module-tab-${escapeHtml(firstTab.id)}"
          data-stage-frame
          data-plate-theme="light"
        >
          <div class="stage-plate-wrap">
            <img
              class="stage-plate"
              src="/assets/overview-light.webp"
              alt="${escapeHtml(firstTab.alt)}"
              width="1760"
              height="1149"
              fetchpriority="high"
              data-stage-img
            >
          </div>
          <div class="stage-caption-row">
            <p class="stage-caption" data-stage-caption>${escapeHtml(firstTab.caption)}</p>
            <span class="stage-sample-note">${escapeHtml(t.hero.sampleBadge)}</span>
          </div>
        </div>
      </div>
    </section>

    <section class="ledger-section" aria-labelledby="ledger-heading">
      <h2 id="ledger-heading" class="ledger-heading">${escapeHtml(t.ledger.heading)}</h2>
      <div class="ledger-grid">
        ${t.ledger.items
          .map(
            (item) => `<div class="ledger-cell">
          <p class="ledger-label">${escapeHtml(item.label)}</p>
          <p class="ledger-value">${escapeHtml(item.value)}</p>
          <p class="ledger-detail">${escapeHtml(item.detail)}</p>
        </div>`,
          )
          .join("\n        ")}
      </div>
    </section>

    <section id="plates" class="plates-section" aria-labelledby="plates-heading">
      <div class="section-header">
        <h2 id="plates-heading" class="section-title">${escapeHtml(t.plates.heading)}</h2>
        <p class="section-intro">${escapeHtml(t.plates.intro)}</p>
      </div>

      <article class="plate-row">
        <div class="plate-visual" data-sync-plate data-plate-theme="light">
          <img
            src="/assets/timeline-light.webp"
            alt="${escapeHtml(t.hero.tabs[1].alt)}"
            width="1760"
            height="1149"
            loading="lazy"
            data-plate-id="timeline"
          >
        </div>
        <div class="plate-copy">
          <h3>${escapeHtml(t.plates.timeline.heading)}</h3>
          <p>${escapeHtml(t.plates.timeline.body)}</p>
          <ul class="fact-list">
            ${t.plates.timeline.facts.map((f) => `<li>${escapeHtml(f)}</li>`).join("\n            ")}
          </ul>
        </div>
      </article>

      <article class="plate-row plate-row--reverse">
        <div class="plate-visual" data-sync-plate data-plate-theme="light">
          <img
            src="/assets/silicon-light.webp"
            alt="${escapeHtml(t.hero.tabs[2].alt)}"
            width="1760"
            height="1149"
            loading="lazy"
            data-plate-id="silicon"
          >
        </div>
        <div class="plate-copy">
          <h3>${escapeHtml(t.plates.silicon.heading)}</h3>
          <p>${escapeHtml(t.plates.silicon.body)}</p>
          <ul class="fact-list">
            ${t.plates.silicon.facts.map((f) => `<li>${escapeHtml(f)}</li>`).join("\n            ")}
          </ul>
        </div>
      </article>

      <article class="plate-row">
        <div class="plate-visual plate-visual--dual" data-sync-plate data-plate-theme="light">
          <img
            src="/assets/processes-light.webp"
            alt="${escapeHtml(t.hero.tabs[3].alt)}"
            width="1760"
            height="1149"
            loading="lazy"
            data-plate-id="processes"
          >
          <img
            src="/assets/menubar-light.webp"
            alt="${escapeHtml(t.hero.tabs[4].alt)}"
            width="740"
            height="961"
            loading="lazy"
            data-plate-id="menubar"
          >
        </div>
        <div class="plate-copy">
          <h3>${escapeHtml(t.plates.processes.heading)}</h3>
          <p>${escapeHtml(t.plates.processes.body)}</p>
          <ul class="fact-list">
            ${t.plates.processes.facts.map((f) => `<li>${escapeHtml(f)}</li>`).join("\n            ")}
          </ul>
        </div>
      </article>
    </section>

    <section id="architecture" class="arch-cli-section" aria-labelledby="arch-heading">
      <div class="section-header">
        <h2 id="arch-heading" class="section-title">${escapeHtml(t.architecture.heading)}</h2>
        <p class="section-intro">${escapeHtml(t.architecture.lead)}</p>
      </div>

      <div class="arch-table-wrap">
        <table class="spec-table">
          <thead>
            <tr>
              ${t.architecture.columns.map((c) => `<th scope="col">${escapeHtml(c)}</th>`).join("")}
            </tr>
          </thead>
          <tbody>
            ${t.architecture.rows
              .map(
                (row) => `<tr>
              ${row
                .map(
                  (cell, idx) =>
                    `<td data-label="${escapeHtml(t.architecture.columns[idx])}">${escapeHtml(cell)}</td>`,
                )
                .join("")}
            </tr>`,
              )
              .join("\n            ")}
          </tbody>
        </table>
      </div>

      <div id="cli" class="cli-block">
        <div class="cli-intro">
          <h3>${escapeHtml(t.architecture.cliHeading)}</h3>
          <p>${escapeHtml(t.architecture.cliLead)}</p>
          <div class="cli-tabs" role="tablist" aria-label="${t.key === "zh" ? "命令行示例" : "CLI commands"}">
            ${cliEntries
              .map(
                ([key, sample], idx) => `<button
              type="button"
              id="cli-tab-${escapeHtml(key)}"
              class="cli-tab"
              role="tab"
              aria-selected="${idx === 0 ? "true" : "false"}"
              aria-controls="cli-panel-${escapeHtml(key)}"
              tabindex="${idx === 0 ? "0" : "-1"}"
              data-cli-tab="${escapeHtml(key)}"
            >osko ${escapeHtml(sample.label)}</button>`,
              )
              .join("\n            ")}
          </div>
        </div>

        <div class="cli-panels">
          ${cliEntries
            .map(
              ([key, sample], idx) => `<div
            id="cli-panel-${escapeHtml(key)}"
            class="terminal-frame cli-panel"
            role="tabpanel"
            aria-labelledby="cli-tab-${escapeHtml(key)}"
            data-cli-panel="${escapeHtml(key)}"${idx === 0 ? "" : " hidden"}
          >
            <div class="terminal-bar">
              <span class="terminal-cmd">${escapeHtml(sample.cmd)}</span>
              <button
                type="button"
                class="copy-btn"
                data-copy-text="${escapeHtml(sample.cmd)}"
                data-copy-label="${escapeHtml(t.architecture.copyLabel)}"
                data-copied-label="${escapeHtml(t.architecture.copiedLabel)}"
              >${escapeHtml(t.architecture.copyLabel)}</button>
            </div>
            <pre class="terminal-pre">${escapeHtml(sample.output)}</pre>
          </div>`,
            )
            .join("\n          ")}
        </div>
      </div>
    </section>

    <section id="install" class="install-section" aria-labelledby="install-heading">
      <div class="section-header section-header--compact">
        <h2 id="install-heading" class="section-title">${escapeHtml(t.install.heading)}</h2>
      </div>

      <div class="install-grid">
        <div class="install-col">
          <h3>${escapeHtml(t.install.dmgTitle)}</h3>
          <p>${escapeHtml(t.install.dmgBody)}</p>
          <div>
            <a class="btn btn-primary" href="${DMG_URL}">${escapeHtml(t.install.dmgButton)}</a>
          </div>
          <div class="install-links">
            <a href="${ZIP_URL}">${escapeHtml(t.install.zipLink)}</a>
            <span>·</span>
            <a href="${CHECKSUM_URL}">${escapeHtml(t.install.shaLink)}</a>
          </div>
          <div class="gatekeeper-note">
            <strong>${escapeHtml(t.install.gatekeeperTitle)}</strong>
            <p>${escapeHtml(t.install.gatekeeperBody)}</p>
            <div class="code-strip">
              <pre><code>${escapeHtml(GATEKEEPER_COMMAND)}</code></pre>
              <button
                type="button"
                class="copy-btn copy-btn--light"
                data-copy-text="${escapeHtml(GATEKEEPER_COMMAND)}"
                data-copy-label="${escapeHtml(t.architecture.copyLabel)}"
                data-copied-label="${escapeHtml(t.architecture.copiedLabel)}"
              >${escapeHtml(t.architecture.copyLabel)}</button>
            </div>
          </div>
        </div>

        <div class="install-col">
          <h3>${escapeHtml(t.install.winTitle)}</h3>
          <p>${escapeHtml(t.install.winBody)}</p>
          <div>
            <a class="btn btn-primary" href="${WIN_SETUP_URL}">${escapeHtml(t.install.winButton)}</a>
          </div>
          <div class="install-links">
            <a href="${WIN_ZIP_URL}">${escapeHtml(t.install.winZipLink)}</a>
            <span>·</span>
            <a href="${CHECKSUM_URL}">${escapeHtml(t.install.shaLink)}</a>
          </div>
          <div class="gatekeeper-note">
            <strong>${escapeHtml(t.install.sourceTitle)}</strong>
            <p>${escapeHtml(t.install.sourceBody)}</p>
            <div class="code-strip">
              <pre><code>${escapeHtml(SOURCE_COMMAND)}</code></pre>
              <button
                type="button"
                class="copy-btn copy-btn--light"
                data-copy-text="${escapeHtml(SOURCE_COMMAND)}"
                data-copy-label="${escapeHtml(t.architecture.copyLabel)}"
                data-copied-label="${escapeHtml(t.architecture.copiedLabel)}"
              >${escapeHtml(t.architecture.copyLabel)}</button>
            </div>
            <div class="code-strip">
              <pre><code>${escapeHtml(WIN_SOURCE_COMMAND)}</code></pre>
              <button
                type="button"
                class="copy-btn copy-btn--light"
                data-copy-text="${escapeHtml(WIN_SOURCE_COMMAND)}"
                data-copy-label="${escapeHtml(t.architecture.copyLabel)}"
                data-copied-label="${escapeHtml(t.architecture.copiedLabel)}"
              >${escapeHtml(t.architecture.copyLabel)}</button>
            </div>
          </div>
          <p class="uninstall-note">${escapeHtml(t.install.uninstallNote)}</p>
        </div>
      </div>
    </section>
  </main>

  <footer class="site-footer">
    <div class="footer-left">
      <div class="footer-brand">
        <img src="/assets/logo.png" alt="" width="22" height="22">
        <span>Osko ${escapeHtml(VERSION)}</span>
      </div>
      <p class="footer-tagline">${escapeHtml(t.footer.tagline)}</p>
      <p class="footer-privacy">${escapeHtml(t.footer.privacy)}</p>
    </div>
    <div class="footer-links">
      ${t.footer.links
        .map(
          (l) =>
            `<a href="${escapeHtml(l.href)}" target="_blank" rel="noopener">${escapeHtml(l.label)}</a>`,
        )
        .join("\n      ")}
      <a href="${escapeHtml(t.altPath)}">${escapeHtml(t.key === "en" ? "简体中文" : "English")}</a>
    </div>
  </footer>
  <p class="sr-only" aria-live="polite" data-live-status></p>
</body>
</html>
`;
}

await writeFile("dist/index.html", renderPage(LOCALES.en));
await writeFile("dist/zh/index.html", renderPage(LOCALES.zh));

const notFoundHtml = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="robots" content="noindex">
  <title>404 — Osko</title>
  <link rel="icon" type="image/png" href="/assets/favicon.png">
  <link rel="stylesheet" href="/assets/styles.css">
</head>
<body>
  <main class="sheet sheet--not-found">
    <a class="brand brand--spaced" href="/">
      <img class="brand-icon" src="/assets/logo.png" alt="" width="30" height="30">
      <span class="brand-name">Osko</span>
    </a>
    <h1 class="hero-title not-found-title">Page not found.</h1>
    <p class="hero-lead not-found-lead">Only the English home page and Simplified Chinese overview live on this host.</p>
    <div class="hero-actions">
      <a class="btn btn-primary" href="/">Go to English Home</a>
      <a class="btn btn-secondary" href="/zh/">前往简体中文页</a>
    </div>
  </main>
</body>
</html>
`;
await writeFile("dist/404.html", notFoundHtml);

await writeFile(
  "dist/robots.txt",
  `User-agent: *\nAllow: /\n\nSitemap: ${SITE_ORIGIN}/sitemap.xml\n`,
);

const today = new Date().toISOString().slice(0, 10);
const safeOrigin = escapeHtml(SITE_ORIGIN);
await writeFile(
  "dist/sitemap.xml",
  `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"
        xmlns:xhtml="http://www.w3.org/1999/xhtml">
  <url>
    <loc>${safeOrigin}/</loc>
    <xhtml:link rel="alternate" hreflang="en" href="${safeOrigin}/"/>
    <xhtml:link rel="alternate" hreflang="zh-Hans" href="${safeOrigin}/zh/"/>
    <xhtml:link rel="alternate" hreflang="x-default" href="${safeOrigin}/"/>
    <lastmod>${today}</lastmod>
  </url>
  <url>
    <loc>${safeOrigin}/zh/</loc>
    <xhtml:link rel="alternate" hreflang="en" href="${safeOrigin}/"/>
    <xhtml:link rel="alternate" hreflang="zh-Hans" href="${safeOrigin}/zh/"/>
    <xhtml:link rel="alternate" hreflang="x-default" href="${safeOrigin}/"/>
    <lastmod>${today}</lastmod>
  </url>
</urlset>
`,
);

console.log(`Built Osko static site (${VERSION}) into site/dist/ for ${SITE_ORIGIN}`);
