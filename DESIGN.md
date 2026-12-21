# Osko Website Design System (`DESIGN.md`)

Visual identity, semantic tokens, and motion budget for the Osko public product website (`site/`, deployed at `https://osko-mac.vercel.app/` and `/zh/`).

## Visual World — Swiss Precision Instrument Sheet

Inspired by Dieter Rams / Braun industrial specification manuals and anchored to Osko's vermilion-dot app mark (`Resources/AppIcon.icns`). The site presents Windows 10/11 and macOS 26 system telemetry as calibrated hardware documentation: warm anodized alabaster-ceramic light mode, low-chroma warm charcoal dark mode, `1px` machined hairline grid dividers, and live Light/Dark real captures for both Windows (Tauri v2) and macOS (SwiftUI).

### What This System Refuses
- Dark neon SaaS gradient heroes, glowing background blobs, and decorative glassmorphism over reading text
- Generic equal-width 3-column icon+heading+text feature card grids
- Eyebrow/kicker labels above every heading and arbitrary section numbers (`01 / 02 / 03`)
- Pure `#000000` dark canvases, `transition: all`, and SSR scroll-reveal `opacity: 0` traps

## Palette & Asymmetric Light / Dark Contrast

Every text and control pair is verified against WCAG 2.2 AA (`>= 4.5:1`).

| Token | Light | Dark (`[data-theme="dark"]`) | Role & Verified Contrast |
|---|---|---|---|
| `--ground` | `#f3f2ee` | `#131312` | Primary canvas (warm alabaster / warm charcoal) |
| `--surface` | `#eceae3` | `#1b1b19` | Plate housing & recessed surface |
| `--surface-elevated` | `#faf9f6` | `#232320` | Active controls, code strips, dialog surface (+ `1px` top inner specular highlight) |
| `--ink` | `#141517` | `#eceae4` | Display headings & active text (`16.3:1` light / `15.5:1` dark) |
| `--ink-secondary` | `#42454a` | `#b5b3ab` | Body prose & specs (`8.6:1` light / `8.9:1` dark) |
| `--ink-muted` | `#5a5e65` | `#94928a` | Monospace readouts & labels (`5.8:1` light / `5.1:1` on elevated dark) |
| `--rule` / `--rule-strong` | `#d3d0c8` / `#b8b4a9` | `#2d2d29` / `#44433d` | `1px` structural grid dividers & control borders |
| `--vermilion` | `#c83517` | `#d03c1e` | Primary download CTA (`5.3:1` light / `4.8:1` dark with `#fff`) |
| `--vermilion-accent` | `#c83517` | `#eb6143` | Signal dot & scroll vernier (`5.6:1` dark on `--ground`) |
| `--teal` | `#0b6e58` | `#38b99e` | Diagnostic accent, focus ring & copied state (`5.5:1` light / `7.6:1` dark) |
| `--code-ground` / `--code-ink` | `#17191c` / `#e8eae6` | `#161716` / `#e8eae6` | Interactive CLI & MCP terminal frame (`14.3:1`) |

Theme switches synchronize `color-scheme`, `<meta name="theme-color">`, `localStorage`, URL `?theme=`, and all Windows/macOS screenshots without inline scripts (`script-src 'self'` CSP compliant; zero-FOUC via `@media (prefers-color-scheme: dark)` fallback).

## Typography & Optical Precision

- **Display & Body (`--font-display`, `--font-body`)**: Self-hosted variable **`Archivo`** (`site/public/fonts/archivo-latin*.woff2`, weights `400–800`, `font-display: swap`), with native CJK fallbacks (`PingFang SC`, `Hiragino Sans GB`, `Microsoft YaHei`) and relaxed Chinese reading line-height (`1.68` / `1.72` lead) on `html[lang="zh-Hans"]`.
  - Hero display: `clamp(2.35rem, 3.85vw, 3.6rem)` (`-0.035em` tracking, `1.04` line-height, `text-wrap: balance`).
  - Body paragraphs use `text-wrap: pretty` and constrained `44ch–68ch` measure.
- **Measurements & Code (`--font-mono`)**: Self-hosted variable **`JetBrains Mono`** (`site/public/fonts/jetbrains-mono-latin*.woff2`) with `font-variant-numeric: tabular-nums`.
- **Optical Framing**: Every screenshot carries a `1px` inner outline (`outline: 1px solid var(--media-outline); outline-offset: -1px`) and concentric radii inside `.plate-visual` so light edges never bleed into light backgrounds.

## Layout Topology & Platform Parity

- **Max container**: `1380px` centered architectural sheet bounded by `1px` hairline rules.
- **Sticky Masthead (`60px`)**: Brand mark left, versioned dual-platform spec (`Windows 10/11 · macOS 26+ · v1.8.1`) centered, navigation + global Light/Dark toggle + `EN / 中文` switcher right, anchored by a `2px` scroll-driven vermilion vernier.
- **Asymmetric First Viewport (`41% / 59%`)**: Left column auto-highlights the visitor's platform CTA (Windows 10/11 or macOS 26+); right column hosts a dual-platform (`Windows 11 / macOS 26`) live screenshot stage with 4 Windows views + 5 macOS views and synced Light/Dark controls.
- **Windows Workbench & macOS Editorial Plates**: Both platforms receive real Light/Dark captures (Windows: `Events & replay`, `Energy`, `Overview`, `Profiles`; macOS: `Timeline`, `Silicon`, `Processes + Menu Bar`).
- **Architecture, CLI & MCP**: 4-row component ledger + 10-tab interactive terminal showcase (`status`, `diagnose`, `doctor`, `mcp`, `mark`, `why`, `app`, `leaks`, `dev`, `energy`) with URL-synced state (`?os=`, `?view=`, `?theme=`, `?cli=`).

## Interaction & Motion Budget

- **Easing**: Exclusively custom `--ease-out-quart` (`cubic-bezier(0.165, 0.84, 0.44, 1)`) and `--ease-out-quint` (`cubic-bezier(0.23, 1, 0.32, 1)`). Zero `transition: all`, zero `ease-in` entrances.
- **Scroll-Driven Vernier**: Pure CSS `animation-timeline: scroll(root)` (`2px` masthead hairline, zero JS scroll listeners).
- **Sliding Pill Controls**: Compositor-driven `translate3d` indicator on platform switch, module tabs, and appearance toggle; zero active `font-weight` shifts.
- **Blur-Bridge Micro-Feedback**: Copy buttons swap `Copy ↔ ✓ Copied` in place (`opacity + scale(0.9->1) + blur(2px->0)`) with locked `min-width`; stage images cross-swap with preloading and subtle `170ms` scale/blur bridge.
- **Tactile Press**: All clickable controls apply `:active { transform: scale(0.97); }` (`140ms`) with `touch-action: manipulation` and `user-select: none`.
- **Native `<dialog>` Lightbox**: Opens full-size screenshot inspection using `@starting-style` + `transition-behavior: allow-discrete` (`210ms` enter from `scale(0.95)`, faster `140ms` exit, `overscroll-behavior: contain`).
- **Reduced Motion**: `@media (prefers-reduced-motion: reduce)` disables spatial transforms, blur filters, scroll vernier, and compresses all durations to `0.01ms`.
