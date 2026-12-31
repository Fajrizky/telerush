# TeleRush Brand Identity

Official brand identity guidelines for **TeleRush**, aligned with the interface system in [`DESIGN.md`](./DESIGN.md) so the desktop app, GitHub repository, benchmark reports, and public materials feel like a single cohesive product.

---

## 1. Brand Philosophy & Essence

### Name Origin
- **TeleRush** combines *Tele* (long-distance messaging / Telegram via TDLib) and *Rush* (instant launch, lightweight performance, zero sluggishness).
- Rooted in the project's original codename, **Layang** ([`benchmarks/2026-12-27-ram.md`](./benchmarks/2026-12-27-ram.md)) — a kite or letter gliding swiftly and lightly through the air.

### Core Metaphor: *"Calm Speed — Like Reading a Transcript"*
Most modern chat clients are fast but noisy—packed with visual distractions, heavy animations, and high memory usage. TeleRush takes the opposite stance: **native speed paired with editorial calm**.

- Follows the `DESIGN.md` target: **ENERGY 1 / RHYTHM 1 / MOTION 1**.
- Fast to launch and scroll, calm to read.

### 4 Brand Pillars
1. **Quiet Craft** — An interface that stays out of the way and never competes with the conversation.
2. **Measured Honesty** — Claims backed by reproducible numbers, always stated alongside their scope and caveats.
3. **Native Discipline** — Respects the host OS: low memory footprint, keyboard-first navigation, VoiceOver accessibility, and system appearance.
4. **Local-First Privacy** — Zero telemetry, strict separation between offline demo (`--demo`) and live accounts, and full local control.

### Taglines
- **Primary (Hero / GitHub):** *"A calmer Telegram client for desktop."*
- **macOS Focus:** *"Calm speed for Telegram on macOS."*
- **Technical (HN / Reddit / Dev):** *"A 58 MiB native Telegram client for Apple Silicon."*
- **Short (Social Bio):** *"Read like a transcript. Run like native."*

---

## 2. Color System

TeleRush **intentionally avoids Telegram's standard blue (`#2AABEE`)**. Its palette centers on **one calm teal accent** paired with pine-tinted neutrals. This gives the product the feel of a quiet precision instrument while avoiding trade-dress confusion with official Telegram clients.

All tokens below match [`DESIGN.md`](./DESIGN.md).

### A. Brand & Primary Accent
| Token Name | Hex | Role |
| :--- | :--- | :--- |
| **Rush Teal** | `#00695F` | Primary brand color (Light mode accent, CTA, Send, GitHub badges, focus ring) |
| **Signal Mint** | `#71DECB` | Primary Dark mode accent, Diagnostics sparklines, dark-mode chart highlights |
| **Mist Teal** | `#D8EFEB` | Light mode selection surface, soft callouts, outgoing message bubble (Light) |
| **Abyssal Teal** | `#183D38` | Dark mode selection surface, App Icon & dark banner gradient base |

### B. Neutrals (Light Mode — *Paper & Ink*)
| Token Name | Hex | Role |
| :--- | :--- | :--- |
| **Pine Ink** | `#192322` | Primary text, headings, contact names |
| **Muted Slate** | `#505D5C` | Secondary text, timestamps, previews, metadata labels |
| **Alabaster Mist** | `#F3F6F5` | Sidebar background & secondary surfaces |
| **Paper White** | `#FFFFFF` | Primary conversation canvas |

### C. Neutrals (Dark Mode — *Obsidian & Chalk*)
| Token Name | Hex | Role |
| :--- | :--- | :--- |
| **Chalk** | `#F1F5F4` | Primary text & headings |
| **Silver Mist** | `#B1BFBD` | Secondary text, previews, metadata |
| **Graphite Teal** | `#202827` | Sidebar background & secondary surfaces |
| **Obsidian Slate** | `#151B1B` | Primary conversation canvas & marketing banner background |

### Color Ratio (*90 / 8 / 2 Rule*)
- **90% Neutral** (canvas + ink) so attention stays on the text.
- **8% Soft Teal** (`#D8EFEB` / `#183D38`) for selected states and subtle highlights.
- **2% Solid Accent** (`#00695F` / `#71DECB`) reserved for primary actions (*Send*, active focus, or the leading bar in benchmark charts).
- **Accessibility:** Every text pair must maintain at least **4.5:1** contrast; focus rings must maintain at least **3:1** against adjacent surfaces.

---

## 3. Official Logo & App Icon: *"The Swift Transcript"*

> **Trademark Note:** TeleRush is an unofficial client for Telegram. Icons, favicons, and promotional assets **must never** use Telegram's blue paper-plane silhouette.

<p align="left">
  <img alt="TeleRush App Icon" src="./docs/branding/telerush-icon.svg" width="88" />
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./docs/branding/telerush-wordmark-dark.svg" />
  <source media="(prefers-color-scheme: light)" srcset="./docs/branding/telerush-wordmark-light.svg" />
  <img alt="TeleRush Wordmark" src="./docs/branding/telerush-wordmark-light.svg" width="260" />
</picture>

### A. Symbol Anatomy & Meaning
The official TeleRush mark is ***The Swift Transcript***, built from two interlocking geometric strokes:
1. **The Rush Blade (Signal Mint `#71DECB`):** A crisp diagonal bar angled upward to the right (~21°), representing native speed and instant responsiveness.
2. **The Transcript Stem (Chalk `#F1F5F4`):** A parallel upper wing paired with a steady vertical stem, forming an abstract **`T`** and evoking the calm, steady left edge of a transcript.

### B. macOS App Icon Technical Spec (HIG `1024 × 1024` Grid)
- **Export Canvas:** `1024 × 1024 px` transparent PNG.
- **Visible Squircle Area:** `824 × 824 px` (`100 px` safe margin on each side to align with macOS Dock proportions and system drop shadows).
- **Corner Radius:** `186 px` (macOS continuous-curve proportion at `824 px` scale).
- **Squircle Fill:** Subtle vertical linear gradient from **Obsidian Slate (`#151B1B`)** at the top to **Abyssal Teal (`#183D38`)** at the bottom.
- **Inner Rim Highlight:** Crisp `5 px` inner stroke (visually `~1 px` at Dock sizes) in **Signal Mint (`#71DECB`)** at `18%` opacity.
- **Symbol Safe Area:** Keep the mark within `50%–58%` of the squircle width so it breathes cleanly in the Dock.

### C. macOS `.iconset` Export Sizes
| PNG File | Size (px) | Notes |
| :--- | :--- | :--- |
| `icon_16x16.png` | `16 × 16` | Use crisp vector rendering or the monochrome template mark in the menu bar |
| `icon_16x16@2x.png` / `icon_32x32.png` | `32 × 32` | Ensure the gap between both blades stays clearly open |
| `icon_32x32@2x.png` | `64 × 64` | Small Sidebar / Spotlight scale |
| `icon_128x128.png` | `128 × 128` | Standard Finder view |
| `icon_128x128@2x.png` / `icon_256x256.png` | `256 × 256` | Large Finder / Dock view |
| `icon_256x256@2x.png` / `icon_512x512.png` | `512 × 512` | High-resolution preview |
| `icon_512x512@2x.png` | `1024 × 1024` | Master asset (`AppIcon.icns`) |

### D. Usage Rules (Do / Don't)
- **Clear Space:** Maintain minimum clear space around the icon equal to **`1/4` of the squircle width** (`0.25×`).
- **Use the monochrome variant** ([`telerush-icon-mono.svg`](./docs/branding/telerush-icon-mono.svg)) for macOS menu bar template images (`isTemplate = true`), `16×16` favicons, and monochrome README badges.
- **Do not** rotate, horizontally flip, or alter the angle of the Rush Blade.
- **Do not** replace Signal Mint with Telegram blue (`#2AABEE`).
- **Do not** bake heavy outer drop shadows into the master SVG—let macOS or the host UI container handle elevation.

### E. Wordmark & SVG Asset Inventory
- Official casing: **`TeleRush`** (PascalCase, no space), set in **SF Pro Display Semibold** / **Inter Semibold** with `-0.02em` tracking.
- Dual-tone styling: `Tele` (`#192322` Light / `#F1F5F4` Dark) + `Rush` (`#00695F` Light / `#71DECB` Dark).

| File | Usage |
| :--- | :--- |
| [`docs/branding/telerush-icon.svg`](./docs/branding/telerush-icon.svg) | Master `1024×1024` squircle App Icon (*The Swift Transcript*) |
| [`docs/branding/telerush-icon-mono.svg`](./docs/branding/telerush-icon-mono.svg) | Monochrome `24×24` (`currentColor`) mark for menu bar, favicon, and badges |
| [`docs/branding/telerush-wordmark-dark.svg`](./docs/branding/telerush-wordmark-dark.svg) | Dual-tone wordmark for Dark Mode & Obsidian Slate banners |
| [`docs/branding/telerush-wordmark-light.svg`](./docs/branding/telerush-wordmark-light.svg) | Dual-tone wordmark for Light Mode & documentation |
| [`docs/branding/telerush-github-social-preview.svg`](./docs/branding/telerush-github-social-preview.svg) | `1280×640` GitHub repository social preview graphic |

---

## 4. Typography

### A. In-App (Native macOS — per [`DESIGN.md`](./DESIGN.md))
- **Font:** macOS System Font (**SF Pro**).
- **Scale:**
  - Message body: `15 pt / 21 pt` Regular
  - Chat & sender names: `14 pt / 19 pt` Semibold
  - Previews & metadata: `13 pt / 18 pt` Regular
- **Numerals:** Always enable `tabular-nums` for timestamps, page positions, and Diagnostics metrics so digits never jitter during updates.

### B. Marketing, Web & Social Graphics
- **Headlines / Display:** **SF Pro Display** or **Inter** (Semibold / Bold, `-0.025em` tracking).
- **Body Copy:** **Inter** or **SF Pro Text** (Regular, `1.5–1.6` line height).
- **Data, Benchmarks & CLI:** **SF Mono** or **JetBrains Mono** — used for measured figures (`58 MiB`), keyboard shortcuts (`Cmd+Shift+D`), and CLI flags (`--demo`, `--tdlib-check`).

---

## 5. Marketing Visual Language

1. **GitHub Social Preview (`1280 × 640 px`)** — [`docs/branding/telerush-github-social-preview.svg`](./docs/branding/telerush-github-social-preview.svg):
   - **Obsidian Slate (`#151B1B`)** background with a subtle dot grid.
   - **Left:** Squircle icon + `TeleRush` wordmark + subtitle + monospace pills (`58 MiB`, `Apple Silicon`, `Apache-2.0`).
   - **Right:** Dark-mode Rune UI preview highlighting the **Resources & Diagnostics (`Cmd+Shift+D`)** panel.
2. **Benchmark Charts:**
   - Avoid 3D effects and rainbow palettes.
   - Use clean horizontal bars: highlight **Rust + Rune** in **Signal Mint (`#71DECB`)** on dark backgrounds or **Rush Teal (`#00695F`)** on light backgrounds; keep other prototypes in **Muted Slate (`#505D5C`)**.
   - Always include a compact methodology footer (*"Median physical footprint · 176 launches · Apple Silicon · offline demo + TDLib probe"*).
3. **Motion (Demo Videos & GIFs):**
   - Crisp, minimal transitions (*MOTION 1*) with no bouncy or decorative effects.
   - Show real responsiveness: scrolling 100,000 synthetic messages, instant `Cmd+K` search, and a flat RAM sparkline under 60 MiB.

---

## 6. Brand Voice & Tone

**Personality:** *Engineer-to-engineer, calm, direct, and grounded.*

| Do | Don't |
| :--- | :--- |
| Lead with specific, reproducible measurements (*"58 MiB median physical footprint across 176 launches"*) | Use hype buzzwords (*"Blazingly fast", "Telegram killer", "Revolutionary"*) |
| State alpha status and caveats upfront (*"Experimental, ad-hoc signed, offline `--demo` available"*) | Hide benchmark limits or imply macOS notarization / production readiness |
| Write short, active sentences that respect the reader's time | Pad announcements with filler marketing copy |
| Always state *"Unofficial desktop client for Telegram"* in public descriptions | Imply official affiliation with or endorsement by Telegram |
