// Load analytics dynamically so privacy/ad blockers can never abort page interactivity.
import("./analytics.js").catch(() => {});

document.documentElement.classList.add("js");

const state = {
  theme: "light",
  activeTab: "overview",
};

const stageFrame = document.querySelector("[data-stage-frame]");
const stageImg = document.querySelector("[data-stage-img]");
const stageLink = document.querySelector("[data-stage-link]");
const stageCaption = document.querySelector("[data-stage-caption]");
const moduleTabs = Array.from(document.querySelectorAll("[data-module-tab]"));
const themeButtons = Array.from(document.querySelectorAll("[data-theme-btn]"));
const syncedImages = Array.from(document.querySelectorAll("[data-plate-id]"));
const plateContainers = Array.from(document.querySelectorAll("[data-sync-plate]"));
const liveStatus = document.querySelector("[data-live-status]");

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

function syncStageImage() {
  const src = `/assets/${state.activeTab}-${state.theme}.webp`;
  if (stageImg) stageImg.src = src;
  if (stageLink) stageLink.href = src;
}

function applyTheme(theme) {
  state.theme = theme === "dark" ? "dark" : "light";
  for (const btn of themeButtons) {
    btn.setAttribute("aria-pressed", String(btn.dataset.themeBtn === state.theme));
  }
  if (stageFrame) {
    stageFrame.setAttribute("data-plate-theme", state.theme);
  }
  for (const box of plateContainers) {
    box.setAttribute("data-plate-theme", state.theme);
  }
  syncStageImage();
  for (const img of syncedImages) {
    const id = img.dataset.plateId;
    if (id) {
      img.src = `/assets/${id}-${state.theme}.webp`;
    }
  }
}

function selectModule(id) {
  state.activeTab = id;
  for (const tab of moduleTabs) {
    const isActive = tab.dataset.moduleTab === id;
    tab.setAttribute("aria-selected", String(isActive));
    tab.tabIndex = isActive ? 0 : -1;
    if (isActive) {
      if (stageFrame && tab.id) {
        stageFrame.setAttribute("aria-labelledby", tab.id);
      }
      if (stageImg && stageCaption) {
        syncStageImage();
        stageImg.alt = tab.dataset.alt || "";
        stageImg.width = id === "menubar" ? 740 : 1760;
        stageImg.height = id === "menubar" ? 961 : 1149;
        stageImg.classList.toggle("stage-plate--menubar", id === "menubar");
        stageCaption.textContent = tab.dataset.caption || "";
      }
    }
  }
}

for (const btn of themeButtons) {
  btn.addEventListener("click", () => applyTheme(btn.dataset.themeBtn));
}

for (const tab of moduleTabs) {
  tab.addEventListener("click", () => selectModule(tab.dataset.moduleTab));
}
bindTablistKeyboard(moduleTabs, (tab) => selectModule(tab.dataset.moduleTab));

// Interactive CLI command switcher (panels stay pre-rendered in DOM for progressive enhancement)
const cliTabs = Array.from(document.querySelectorAll("[data-cli-tab]"));
const cliPanels = Array.from(document.querySelectorAll("[data-cli-panel]"));

function selectCli(key) {
  for (const tab of cliTabs) {
    const active = tab.dataset.cliTab === key;
    tab.setAttribute("aria-selected", String(active));
    tab.tabIndex = active ? 0 : -1;
  }
  for (const panel of cliPanels) {
    panel.hidden = panel.dataset.cliPanel !== key;
  }
}

for (const tab of cliTabs) {
  tab.addEventListener("click", () => selectCli(tab.dataset.cliTab));
}
bindTablistKeyboard(cliTabs, (tab) => selectCli(tab.dataset.cliTab));

// Copy-to-clipboard buttons with per-button timer deduplication and live-region announcement
const copyTimers = new WeakMap();
for (const btn of document.querySelectorAll("[data-copy-text]")) {
  btn.addEventListener("click", async () => {
    const text = btn.dataset.copyText || "";
    const original = btn.dataset.copyLabel || btn.textContent;
    const done = btn.dataset.copiedLabel || "Copied";
    const prevTimer = copyTimers.get(btn);
    if (prevTimer) {
      window.clearTimeout(prevTimer);
    }
    try {
      await navigator.clipboard.writeText(text);
      btn.textContent = done;
      if (liveStatus) {
        liveStatus.textContent = `${done}: ${text.split("\n")[0]}`;
      }
      const timer = window.setTimeout(() => {
        btn.textContent = original;
        copyTimers.delete(btn);
      }, 1600);
      copyTimers.set(btn, timer);
    } catch {
      btn.textContent = original;
    }
  });
}
