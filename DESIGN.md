# DESIGN.md — Design System & Visual Contract

> **Project Name**: dev-forge (`dev-forge-gui`)  
> **Aesthetic Archetype**: Technical High-Density Developer Orchestrator  
> **Version**: 1.0.0  
> **Status**: Active  

---

## 1. Aesthetic Identity & Design Dials

### Domain & Emotional Intent
- **Core Purpose**: Universal offline multi-language compilation and virtualization forge (`forge-linux`, `forge-windows`, `forge-runner`).
- **Target Audience**: Systems engineers, polyglot developers, and DevSecOps teams.
- **Emotional Resonance**: Surgical, immediate, sober, deterministic, friction-free.

### Design Dials Configuration
```
[Density]     Compact/Dense (0.0) <--------[ 0.2 ]--------> Expansive/Airy (1.0)
[Motion]      Static/Reduced (0.0) <-------[ 0.1 ]--------> Cinematic/Spatial (1.0)
[Personality] Utilitarian/System (0.0) <---[ 0.4 ]---> Expressive/Bespoke (1.0)
[Variance]    Uniform/Symmetric (0.0) <----[ 0.2 ]------> Asymmetric/Dynamic (1.0)
```

---

## 2. Typography System

### Typeface Selection (`egui` Native Proportional & Monospace)
- **Display / Heading**: Proportional Sans Semi-Bold (18px–22px)
- **Body Copy**: Proportional Sans Regular (13.5px–14px)
- **Monospace / Logs / Paths**: Monospace Regular (12.5px)

### Modular Scale
| Token | Size (px) | Purpose |
| :--- | :--- | :--- |
| `heading-lg` | 20.0px | View headers & modal titles |
| `heading-md` | 15.5px | Section & card headers |
| `body` | 13.5px | Primary controls, labels, descriptions |
| `small` | 11.5px | Metadata, badges, secondary hints |
| `mono` | 12.5px | Live build logs, paths, hashes, VM specs |

---

## 3. Color Palette & Semantic Tokens

### Primary Palette Rationale
- **Dominant Base (60%)**: Neutral slate/charcoal canvas (`#0F172A` dark / `#F8FAFC` light).
- **Structural Surface (30%)**: Elevated cards and crisp 1px borders (`#1E293B` dark / `#FFFFFF` light).
- **Dynamic Accent (10%)**: Forge Emerald (`#10B981` dark / `#059669` light) paired with restrained status indicators.

### Token Mapping (Dual-Theme Parity)
| Semantic Token | Light Mode Value | Dark Mode Value | Usage / Notes |
| :--- | :--- | :--- | :--- |
| `--bg-canvas` | `#F8FAFC` | `#0B0F17` | Main viewport background |
| `--bg-surface` | `#FFFFFF` | `#131B26` | Cards, side rail, toolbars, dock |
| `--bg-surface-elevated` | `#F1F5F9` | `#1E293B` | Active pills, hover surfaces, modals |
| `--text-primary` | `#0F172A` | `#F1F5F9` | Primary readable text (WCAG AAA) |
| `--text-muted` | `#475569` | `#94A3B8` | Supporting labels, paths, hints (WCAG AA) |
| `--border-subtle` | `#E2E8F0` | `#243042` | 1px structural dividers and cards |
| `--border-bold` | `#94A3B8` | `#3B4D66` | Focus and active borders |
| `--color-accent` | `#059669` | `#10B981` | Primary CTA ("Compilar ahora"), anvil `</>` emblem |
| `--color-accent-hover` | `#047857` | `#34D399` | Hover state for primary CTA |
| `--color-success` | `#059669` | `#10B981` | Running VM, build succeeded |
| `--color-warning` | `#D97706` | `#F59E0B` | Stopped VM, low disk warning |
| `--color-error` | `#DC2626` | `#EF4444` | Build failed, critical doctor check |

---

## 4. Architecture & Ergonomic Invariants

1. **Tier 1 Universal Top Toolbar**:
   - App emblem (`icon.png`, dark slate rounded-square badge `#1E293B` with white anvil + emerald `</>`, high contrast on both light and dark themes).
   - Project selector (recent projects dropdown + folder picker).
   - Quick global actions: `Compilar (F5)` and Clean Canvas toggle (`F11`).
   - Right-aligned controls: Language selector (`ES | EN | ZH | DE | FR`), Theme toggle (`🌙/☀`), and the **single persistent contextual Help button (`❔`)**.
2. **Tier 2 Adaptive Context Toolbar**:
   - Dynamically adapts to active navigation view:
     - *Compilar*: Target (`All | Linux | Windows | macOS`), Component (`All | CLI | GUI | Test`), Package (`All | Bin | Bundle | Single`), Profile (`Release | Debug`).
     - *Máquinas (VMs)*: `Up`, `Halt`, `Compact`, `IDE (VS Code)`, `Refresh`.
     - *Boxes*: `Package`, `Install .box`, `Rebuild`, `Refresh`.
     - *Ajustes*: `Tune Host`, `Save Defaults`, `Reset`.
3. **Diagnostic Surface Isolation**:
   - `dev-forge doctor` and environment diagnostics live exclusively inside the *Ajustes y diagnóstico* view, never cluttering Tier 1/Tier 2 toolbars.
4. **Dynamic Screen Height Clamping & Persistent Bottom Dock**:
   - Window height clamped dynamically (`min(820, screen_height - 100px)`), minimum `840x520`.
   - Central content wrapped in `egui::ScrollArea::vertical()`.
   - Persistent non-scrolling bottom dock housing live status spinner/badge, primary `Compilar ahora` / `Cancelar` button, and a collapsible FIFO log console bounded strictly to **500 lines** (`VecDeque<String>`).
5. **Internationalization (i18n)**:
   - Automatic OS locale detection (`LC_ALL` / `LC_MESSAGES` / `LANG` / platform locale) with built-in pure UTF-8 dictionaries for the 5 primary computing languages: **Español (`es`)**, **English (`en`)**, **简体中文 (`zh`)**, **Deutsch (`de`)**, and **Français (`fr`)**.

---

## 5. Anti-Slop Audit Checklist
- [x] No uncalibrated generic purple-to-blue gradients used.
- [x] Contrast ratio between text and background meets or exceeds WCAG 2.1 AA in both Dark and Light modes.
- [x] Cohesive corner radii: `4px` for technical controls/buttons, `8px` for cards/surfaces, pill for status badges.
- [x] Single contextual Help anchor (`❔`) on Tier 1 right edge; zero scattered help buttons.
- [x] Diagnostic controls isolated in Settings view.
- [x] Bounded 500-line FIFO log stream in persistent bottom dock.

