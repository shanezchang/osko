// Load analytics dynamically so privacy/ad blockers can never abort page interactivity.
import("./analytics.js").catch(() => {});

document.documentElement.classList.add("js");

const THEME_STORAGE_KEY = "osko.site.theme";
const THEME_COLORS = { light: "#f3f2ee", dark: "#131312" };
const REDUCED_MOTION = window.matchMedia?.("(prefers-reduced-motion: reduce)");

function detectVisitorPlatform() {
  const uaPlatform = navigator.userAgentData?.platform || navigator.platform || navigator.userAgent || "";
  if (/mac|iphone|ipad|ipod/i.test(uaPlatform)) return "mac";
  return "win";
}

function resolveInitialTheme(params) {
  const fromUrl = params.get("theme");
  if (fromUrl === "light" || fromUrl === "dark") return fromUrl;
  try {
    const saved = localStorage.getItem(THEME_STORAGE_KEY);
    if (saved === "light" || saved === "dark") return saved;
  } catch {
    // Ignore storage access failures in private browsing.
  }
  return window.matchMedia?.("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

const params = new URLSearchParams(location.search);
const initialOs =
  params.get("os") === "win" || params.get("os") === "mac"
    ? params.get("os")
    : detectVisitorPlatform();

const state = {
  theme: resolveInitialTheme(params),
  platform: initialOs,
  activeTab: {
    win: "win-overview",
    mac: "overview",
  },
  cliTab: "status",
};

const stageFrame = document.querySelector("[data-stage-frame]");
const stageImg = document.querySelector("[data-stage-img]");
const stageLink = document.querySelector("[data-stage-link]");
const stageCaption = document.querySelector("[data-stage-caption]");
const platformButtons = Array.from(document.querySelectorAll("[data-platform-btn]"));
const moduleTablists = Array.from(document.querySelectorAll("[data-module-tablist]"));
const moduleTabs = Array.from(document.querySelectorAll("[data-module-tab]"));
const themeButtons = Array.from(document.querySelectorAll("[data-theme-btn]"));
const themeCycleBtn = document.querySelector("[data-theme-cycle]");
const themeMeta = document.querySelector("[data-theme-meta]");
const syncedImages = Array.from(document.querySelectorAll("[data-plate-id]"));
const plateContainers = Array.from(document.querySelectorAll("[data-sync-plate]"));
const ctaButtons = Array.from(document.querySelectorAll("[data-cta-platform]"));
const cliTabs = Array.from(document.querySelectorAll("[data-cli-tab]"));
const cliPanels = Array.from(document.querySelectorAll("[data-cli-panel]"));
const liveStatus = document.querySelector("[data-live-status]");
const lightbox = document.querySelector("[data-lightbox]");
const lightboxImg = document.querySelector("[data-lightbox-img]");
const lightboxCaption = document.querySelector("[data-lightbox-caption-out]");
const lightboxLink = document.querySelector("[data-lightbox-link]");
const lightboxClose = document.querySelector("[data-lightbox-close]");

function updateUrl(key, value) {
  try {
    const next = new URL(location.href);
    if (value == null) {
      next.searchParams.delete(key);
    } else {
      next.searchParams.set(key, value);
    }
    history.replaceState(null, "", `${next.pathname}${next.search}${next.hash}`);
  } catch {
    // Ignore history restrictions.
  }
}

// ── Sliding Pill Indicator (compositor transform + width, interruptible) ──

function positionPill(container, activeEl, animate) {
  if (!container || !activeEl || container.hidden) return;
  const pill = container.querySelector(":scope > .pill-indicator");
  if (!pill) return;
  const width = activeEl.offsetWidth;
  const height = activeEl.offsetHeight;
  if (!width || !height) return;
  if (!animate) {
    pill.classList.remove("is-animated");
  } else {
    pill.classList.add("is-animated");
  }
  pill.style.width = `${width}px`;
  pill.style.height = `${height}px`;
  pill.style.transform = `translate3d(${activeEl.offsetLeft}px, ${activeEl.offsetTop}px, 0)`;
  pill.classList.add("is-ready");
}

function syncAllPills(animate = false) {
  for (const group of document.querySelectorAll("[data-pill-group]")) {
    const active = group.querySelector('[aria-pressed="true"]');
    positionPill(group, active, animate);
  }
  for (const list of moduleTablists) {
    if (!list.hidden) {
      const active = list.querySelector('[aria-selected="true"]');
      positionPill(list, active, animate);
    }
  }
}

function bindTablistKeyboard(tabs, onSelect) {
  for (const [idx, tab] of tabs.entries()) {
    tab.addEventListener("keydown", (event) => {
      let targetIdx = null;
      if (event.key === "ArrowRight") {
        targetIdx = (idx + 1) % tabs.length;
      } else if (event.key === "ArrowLeft") {
        targetIdx = (idx - 1 + tabs.length) % tabs.length;
      } else if (event.key === "Home") {
        targetIdx = 0;
      } else if (event.key === "End") {
        targetIdx = tabs.length - 1;
      }
      if (targetIdx !== null) {
        event.preventDefault();
        const next = tabs[targetIdx];
        next.focus();
        onSelect(next);
      }
    });
  }
}

// ── Image Preloading & Blur-Bridge Stage Swap ──

const preloaded = new Set();
function preloadSrc(src) {
  if (!src || preloaded.has(src)) return;
  preloaded.add(src);
  const img = new Image();
  img.decoding = "async";
  img.src = src;
}

function schedulePreloadForPlatform(platform, theme) {
  const tabs = moduleTabs.filter((t) => t.dataset.platform === platform);
  const work = () => {
    for (const tab of tabs) {
      const id = tab.dataset.moduleTab;
      if (id) preloadSrc(`/assets/${id}-${theme}.webp`);
    }
  };
  if ("requestIdleCallback" in window) {
    window.requestIdleCallback(work, { timeout: 1500 });
  } else {
    window.setTimeout(work, 400);
  }
}

let swapTicket = 0;
function swapStageImage(id, animate = true) {
  if (!stageImg) return;
  const src = `/assets/${id}-${state.theme}.webp`;
  if (stageLink) stageLink.href = src;
  const currentPath = new URL(stageImg.src, location.origin).pathname;
  if (currentPath === src) return;

  const ticket = ++swapTicket;
  const shouldAnimate = animate && !REDUCED_MOTION?.matches;
  const apply = () => {
    if (ticket !== swapTicket) return;
    stageImg.src = src;
    stageImg.width = id === "menubar" ? 740 : 1760;
    stageImg.height = id === "menubar" ? 961 : 1149;
    stageImg.classList.toggle("stage-plate--menubar", id === "menubar");
    if (shouldAnimate) {
      requestAnimationFrame(() => {
        if (ticket === swapTicket) stageImg.classList.remove("is-swapping");
      });
    } else {
      stageImg.classList.remove("is-swapping");
    }
  };

  if (shouldAnimate) {
    stageImg.classList.add("is-swapping");
    const loader = new Image();
    loader.decoding = "async";
    loader.onload = apply;
    loader.onerror = apply;
    loader.src = src;
    if (loader.complete) apply();
  } else {
    apply();
  }
}

// ── Theme, Platform & Module Synchronizers ──

function applyTheme(theme, { persist = true, syncUrl = true, animate = true } = {}) {
  state.theme = theme === "dark" ? "dark" : "light";
  document.documentElement.dataset.theme = state.theme;
  if (themeMeta) {
    themeMeta.setAttribute("content", THEME_COLORS[state.theme]);
  }
  if (persist) {
    try {
      localStorage.setItem(THEME_STORAGE_KEY, state.theme);
    } catch {
      // Ignore storage errors.
    }
  }
  if (syncUrl) {
    updateUrl("theme", state.theme);
  }
  for (const btn of themeButtons) {
    btn.setAttribute("aria-pressed", String(btn.dataset.themeBtn === state.theme));
  }
  if (themeCycleBtn) {
    themeCycleBtn.setAttribute("aria-pressed", String(state.theme === "dark"));
  }
  if (stageFrame) {
    stageFrame.setAttribute("data-plate-theme", state.theme);
  }
  for (const box of plateContainers) {
    box.setAttribute("data-plate-theme", state.theme);
  }
  swapStageImage(state.activeTab[state.platform], animate);
  for (const img of syncedImages) {
    const id = img.dataset.plateId;
    if (id) {
      img.src = `/assets/${id}-${state.theme}.webp`;
    }
  }
  if (lightbox?.open && lightboxImg?.dataset.plateId) {
    const id = lightboxImg.dataset.plateId;
    const src = `/assets/${id}-${state.theme}.webp`;
    lightboxImg.src = src;
    if (lightboxLink) lightboxLink.href = src;
  }
  syncAllPills(animate);
  schedulePreloadForPlatform(state.platform, state.theme);
}

function highlightHeroCta(platform) {
  for (const btn of ctaButtons) {
    const isPrimary = btn.dataset.ctaPlatform === platform;
    btn.classList.toggle("btn-primary", isPrimary);
    btn.classList.toggle("btn-secondary", !isPrimary);
  }
}

function selectModule(id, { syncUrl = true, animate = true } = {}) {
  const targetTab = moduleTabs.find((t) => t.dataset.moduleTab === id);
  if (!targetTab) return;
  const platform = targetTab.dataset.platform || state.platform;
  state.activeTab[platform] = id;

  const list = moduleTablists.find((l) => l.dataset.moduleTablist === platform);
  const siblings = moduleTabs.filter((t) => t.dataset.platform === platform);
  for (const tab of siblings) {
    const isActive = tab === targetTab;
    tab.setAttribute("aria-selected", String(isActive));
    tab.tabIndex = isActive ? 0 : -1;
  }
  if (platform === state.platform) {
    if (stageFrame && targetTab.id) {
      stageFrame.setAttribute("aria-labelledby", targetTab.id);
    }
    swapStageImage(id, animate);
    if (stageImg) {
      stageImg.alt = targetTab.dataset.alt || "";
      stageImg.dataset.plateId = id;
    }
    if (stageCaption) {
      stageCaption.textContent = targetTab.dataset.caption || "";
    }
    positionPill(list, targetTab, animate);
  }
  if (syncUrl) {
    updateUrl("view", id);
  }
}

function selectPlatform(platform, { syncUrl = true, animate = true } = {}) {
  const next = platform === "mac" ? "mac" : "win";
  state.platform = next;
  for (const btn of platformButtons) {
    btn.setAttribute("aria-pressed", String(btn.dataset.platformBtn === next));
  }
  for (const list of moduleTablists) {
    list.hidden = list.dataset.moduleTablist !== next;
  }
  highlightHeroCta(next);
  selectModule(state.activeTab[next], { syncUrl: false, animate });
  syncAllPills(animate);
  if (syncUrl) {
    updateUrl("os", next);
    updateUrl("view", state.activeTab[next]);
  }
  schedulePreloadForPlatform(next, state.theme);
}

// ── CLI Switcher ──

function selectCli(key, { syncUrl = true, animate = true } = {}) {
  if (!cliTabs.some((t) => t.dataset.cliTab === key)) return;
  state.cliTab = key;
  for (const tab of cliTabs) {
    const active = tab.dataset.cliTab === key;
    tab.setAttribute("aria-selected", String(active));
    tab.tabIndex = active ? 0 : -1;
  }
  for (const panel of cliPanels) {
    const match = panel.dataset.cliPanel === key;
    panel.hidden = !match;
    panel.classList.remove("is-entering");
    if (match && animate && !REDUCED_MOTION?.matches) {
      void panel.offsetWidth;
      panel.classList.add("is-entering");
    }
  }
  if (syncUrl) {
    updateUrl("cli", key);
  }
}

// ── Native Lightbox Dialog ──

function openLightbox(src, alt, caption, plateId) {
  if (!lightbox || !lightboxImg) return;
  lightboxImg.src = src;
  lightboxImg.alt = alt || "";
  if (plateId) {
    lightboxImg.dataset.plateId = plateId;
  } else {
    delete lightboxImg.dataset.plateId;
  }
  if (lightboxCaption) lightboxCaption.textContent = caption || alt || "";
  if (lightboxLink) lightboxLink.href = src;
  if (!lightbox.open) {
    lightbox.showModal();
  }
}

if (lightbox) {
  lightbox.addEventListener("click", (event) => {
    if (event.target === lightbox) lightbox.close();
  });
  lightboxClose?.addEventListener("click", () => lightbox.close());
}

for (const img of document.querySelectorAll("[data-lightbox-trigger]")) {
  img.addEventListener("click", () => {
    const isStage = img === stageImg;
    const caption = isStage
      ? stageCaption?.textContent || img.alt
      : img.dataset.lightboxCaption || img.alt;
    const plateId = isStage ? state.activeTab[state.platform] : img.dataset.plateId;
    openLightbox(img.src, img.alt, caption, plateId);
  });
}

stageLink?.addEventListener("click", (event) => {
  if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || !lightbox) {
    return;
  }
  event.preventDefault();
  const id = state.activeTab[state.platform];
  openLightbox(stageLink.href, stageImg?.alt || "", stageCaption?.textContent || "", id);
});

// ── Event Bindings ──

for (const btn of themeButtons) {
  btn.addEventListener("click", () => applyTheme(btn.dataset.themeBtn));
}

themeCycleBtn?.addEventListener("click", () => {
  applyTheme(state.theme === "dark" ? "light" : "dark");
});

for (const btn of platformButtons) {
  btn.addEventListener("click", () => selectPlatform(btn.dataset.platformBtn));
}

for (const tab of moduleTabs) {
  tab.addEventListener("click", () => selectModule(tab.dataset.moduleTab));
}

for (const list of moduleTablists) {
  const tabs = Array.from(list.querySelectorAll("[data-module-tab]"));
  bindTablistKeyboard(tabs, (tab) => selectModule(tab.dataset.moduleTab));
}

for (const tab of cliTabs) {
  tab.addEventListener("click", () => selectCli(tab.dataset.cliTab));
}
bindTablistKeyboard(cliTabs, (tab) => selectCli(tab.dataset.cliTab));

// ── Copy-to-Clipboard with Blur Bridge & Live Region ──

const copyTimers = new WeakMap();
for (const btn of document.querySelectorAll("[data-copy-text]")) {
  btn.addEventListener("click", async () => {
    const text = btn.dataset.copyText || "";
    const done = btn.dataset.copiedLabel || "Copied";
    const prevTimer = copyTimers.get(btn);
    if (prevTimer) {
      window.clearTimeout(prevTimer);
    }
    try {
      await navigator.clipboard.writeText(text);
      btn.dataset.copied = "true";
      if (liveStatus) {
        liveStatus.textContent = `${done}: ${text.split("\n")[0]}`;
      }
      const timer = window.setTimeout(() => {
        delete btn.dataset.copied;
        copyTimers.delete(btn);
      }, 1700);
      copyTimers.set(btn, timer);
    } catch {
      delete btn.dataset.copied;
    }
  });
}

// ── Initial Hydration (restore URL query params without animated jump) ──

const viewParam = params.get("view");
if (viewParam) {
  const matched = moduleTabs.find((t) => t.dataset.moduleTab === viewParam);
  if (matched) {
    const plat = matched.dataset.platform || "win";
    state.platform = plat;
    state.activeTab[plat] = viewParam;
  }
}

const cliParam = params.get("cli");
if (cliParam && cliTabs.some((t) => t.dataset.cliTab === cliParam)) {
  state.cliTab = cliParam;
}

document.documentElement.classList.add("js-pills");
applyTheme(state.theme, { persist: false, syncUrl: false, animate: false });
selectPlatform(state.platform, { syncUrl: false, animate: false });
selectCli(state.cliTab, { syncUrl: false, animate: false });

// Reposition sliding indicators once webfonts settle or viewport resizes.
if ("ResizeObserver" in window) {
  const ro = new ResizeObserver(() => syncAllPills(false));
  for (const el of [...document.querySelectorAll("[data-pill-group]"), ...moduleTablists]) {
    ro.observe(el);
  }
}
document.fonts?.ready.then(() => syncAllPills(false));
