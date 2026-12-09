# Osko Website Design System (`DESIGN.md`)

Visual identity and durable token specification for the Osko public product website (`site/`, deployed at `https://osko-mac.vercel.app/` and `/zh/`).

## Visual World — Swiss Precision Instrument Sheet

Inspired by Dieter Rams / Braun industrial specification manuals and anchored directly to Osko's own Swiss vermilion-dot app icon (`Resources/AppIcon.icns`). The page treats macOS system telemetry as calibrated hardware documentation: warm anodized alabaster-ceramic ground, matte carbon ink, 1px machined hairline grid dividers, and real macOS 26 Liquid Glass screenshots sitting directly on the architectural grid with live Light/Dark plate switching.

### What This System Refuses
- Dark neon SaaS gradient heroes and decorative glassmorphism chrome on the landing shell
- Same-size 3-column icon+heading+text feature card grids
- Eyebrow/kicker labels above headings and arbitrary section numbers (`01 / 02 / 03`)

## Palette & Color Roles

| Token | Hex / Value | Role | Contrast |
|---|---|---|---|
| `--ground` | `#f3f2ee` | Primary anodized alabaster-ceramic canvas | — |
| `--surface` | `#eceae3` | Plate frame resting ground (light mode) | — |
| `--surface-elevated` | `#faf9f6` | Active tab, code strip, and theme toggle housing | — |
| `--ink` | `#141517` | Primary display headlines, body lead, active controls | 16.5:1 on `--ground` |
| `--ink-secondary` | `#42454a` | Body prose, specifications, table cells | 8.6:1 on `--ground` |
| `--ink-muted` | `#5a5e65` | Monospace spec readouts, labels, footer notes | 5.7:1 on `--ground` |
| `--rule` | `#d3d0c8` | Primary 1px architectural hairline grid rules | — |
| `--rule-strong` | `#b8b4a9` | Secondary control outlines and active tab borders | — |
| `--vermilion` | `#c83517` | Primary download CTA and live peak telemetry dot (reserved strictly) | 5.2:1 (`#fff` on `--vermilion`) |
| `--vermilion-hover` | `#ad2b10` | Hover state for primary download CTA | 6.5:1 |
| `--teal` | `#0b6e58` | Diagnostic telemetry accents, overhead column, focus ring | 5.5:1 on `--ground` |
| `--code-ground` | `#17191c` | Interactive CLI terminal frame background | — |
| `--code-ink` | `#e8eae6` | CLI terminal output text | 14.3:1 on `--code-ground` |

## Typography

- **Display & Body (`--font-display`, `--font-body`)**: Self-hosted variable **`Archivo`** (`site/public/fonts/archivo-latin.woff2`, `archivo-latin-ext.woff2`, weights `400–800`), with system CJK fallbacks (`PingFang SC`, `Hiragino Sans GB`, `Microsoft YaHei`) for `/zh/`.
  - Hero display: `clamp(2.35rem, 3.85vw, 3.6rem)` (`-0.035em` tracking, `1.04` line-height, `text-wrap: balance`).
  - Section headings: `clamp(1.65rem, 2.5vw, 2.2rem)` (`-0.03em` tracking).
  - Body measure constrained to `44ch–68ch`.
- **Measurements & Code (`--font-mono`)**: Self-hosted variable **`JetBrains Mono`** (`site/public/fonts/jetbrains-mono-latin.woff2`, `jetbrains-mono-latin-ext.woff2`), always set with `font-variant-numeric: tabular-nums`. Used strictly for hardware specs, CLI transcripts, install commands, and metric indices.

## Layout Topology & Rhythm

- **Max container**: `1380px` centered architectural sheet bounded by 1px horizontal and vertical `--rule` hairlines.
- **Sticky Masthead (`60px`)**: 3-column grid — Osko icon + wordmark left, inline hardware spec (`macOS 26+ · Apple Silicon · v1.3.0`) centered, navigation + real multi-URL `EN / 中文` switcher right.
- **Asymmetric First Viewport (`41% / 59%`)**: Left column pairs display thesis, proof strip, solid vermilion DMG download CTA, and hairline source-install link; right column hosts the 5-module tab rail + Light/Dark switch directly above the live-captured macOS 26 Liquid Glass screenshot plate.
- **Ruled Specification Ledger**: 4 hairline-divided columns anchoring the fold (`Daemon Footprint`, `Retention Strata`, `Silicon Sensors`, `Native Client`).
- **Editorial Proof Plates**: Alternating full-aspect screenshots (`Timeline`, `Silicon`, `Processes + Menu Bar`) synchronized to the Light/Dark toggle, paired with crisp factual bullet rules.
- **Browser Surface Polish**: Vermilion-tinted `::selection`, diagnostic teal `:focus-visible` outlines, styled scrollbars, `tabular-nums`, and `prefers-reduced-motion` support.
