import "./analytics.js";

const state = {
  theme: "light",
  activeTab: "overview",
};

const stageFrame = document.querySelector("[data-stage-frame]");
const stageImg = document.querySelector("[data-stage-img]");
const stageCaption = document.querySelector("[data-stage-caption]");
const moduleTabs = Array.from(document.querySelectorAll("[data-module-tab]"));
const themeButtons = Array.from(document.querySelectorAll("[data-theme-btn]"));
const syncedImages = Array.from(document.querySelectorAll("[data-plate-id]"));
const plateContainers = Array.from(document.querySelectorAll("[data-sync-plate]"));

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
  if (stageImg) {
    stageImg.src = `/assets/${state.activeTab}-${state.theme}.webp`;
  }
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
    if (isActive && stageImg && stageCaption) {
      stageImg.src = `/assets/${id}-${state.theme}.webp`;
      stageImg.alt = tab.dataset.alt || "";
      stageImg.width = id === "menubar" ? 740 : 1760;
      stageImg.height = id === "menubar" ? 961 : 1149;
      stageImg.classList.toggle("stage-plate--menubar", id === "menubar");
      stageCaption.textContent = tab.dataset.caption || "";
    }
  }
}

for (const btn of themeButtons) {
  btn.addEventListener("click", () => applyTheme(btn.dataset.themeBtn));
}

for (const [idx, tab] of moduleTabs.entries()) {
  tab.addEventListener("click", () => selectModule(tab.dataset.moduleTab));
  tab.addEventListener("keydown", (event) => {
    if (event.key === "ArrowRight" || event.key === "ArrowLeft") {
      event.preventDefault();
      const delta = event.key === "ArrowRight" ? 1 : -1;
      const next = moduleTabs[(idx + delta + moduleTabs.length) % moduleTabs.length];
      next.focus();
      selectModule(next.dataset.moduleTab);
    }
  });
}

// Interactive CLI command switcher
const cliTabs = Array.from(document.querySelectorAll("[data-cli-tab]"));
const cliCmdEl = document.querySelector("[data-cli-cmd]");
const cliOutEl = document.querySelector("[data-cli-output]");
const cliCopyBtn = document.querySelector("[data-cli-copy]");

function selectCli(key) {
  for (const tab of cliTabs) {
    const active = tab.dataset.cliTab === key;
    tab.setAttribute("aria-selected", String(active));
    if (active && cliCmdEl && cliOutEl) {
      const cmd = tab.dataset.cmd || "";
      cliCmdEl.textContent = cmd;
      cliOutEl.textContent = tab.dataset.output || "";
      if (cliCopyBtn) {
        cliCopyBtn.dataset.copyText = cmd;
      }
    }
  }
}

for (const tab of cliTabs) {
  tab.addEventListener("click", () => selectCli(tab.dataset.cliTab));
}

// Copy-to-clipboard buttons
for (const btn of document.querySelectorAll("[data-copy-text]")) {
  btn.addEventListener("click", async () => {
    const text = btn.dataset.copyText || "";
    const original = btn.dataset.copyLabel || btn.textContent;
    const done = btn.dataset.copiedLabel || "Copied";
    try {
      await navigator.clipboard.writeText(text);
      btn.textContent = done;
      window.setTimeout(() => {
        btn.textContent = original;
      }, 1600);
    } catch {
      btn.textContent = original;
    }
  });
}
