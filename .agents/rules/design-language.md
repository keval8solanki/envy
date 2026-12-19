---
trigger: always_on
description: Always adhere to the Envy Bento Monochrome Design Language in docs/envy.pen before designing or implementing any UI.
---

# Design Language Rule

Before designing any new screen/component in Pencil or implementing/modifying any UI in Rust (`src/ui/`), you **must** inspect and follow the canonical design language in `docs/envy.pen` (`Envy — Design Language` and `Envy — Fluid Bento Workspace`).

## Core Requirements

1. **Design First, Implement After:** For new UI or layout changes, verify alignment with `docs/envy.pen` first (and iterate in Pencil if the design isn't established yet) before editing Rust UI code.
2. **Bento Workspace Grid:**
   - Outer canvas `#09090B` with `8px` outer padding and `8px` inter-pane gap (`Workspace Body`).
   - Panes (`Sidebar` `260px`, `Editor Pane` `flex`, `History Drawer` `320px`) use `10px` corner radius and `1px` `#222227` border.
   - `Topbar` (`48px`) and `Status Bar` (`28px`) sit cleanly above and below the Bento body.
3. **Tonal Surfaces & Borders:**
   - `Canvas`: `#09090B` | `Panel`: `#111113` (`Sidebar`, `History Drawer`, `Topbar`, `Status Bar`) | `Editor`: `#0D0D10` | `Surface`: `#16161A` | `Elevated`: `#1D1D22` | `Overlay`: `#24242A`.
   - Semantic accents: `Primary CTA` `#FFFFFF` (ink `#09090B`), `Synced / Add` `#22C55E` (`#0E1A12`), `Prod / Warn` `#F59E0B` (`#1A150B`), `Danger` `#EF4444` (`#1C1012` / `#451A1E`).
4. **Proportional Controls (1:2 Icon-to-Container Ratio):**
   - **Compact (`sm`):** `28px` height, `14px` icon, `6px` radius (row actions, inline pills, drawer controls).
   - **Standard (`md`):** `32px` height, `16px` icon, `8px` radius (topbar actions, search bar, inputs, `+ Variable`, `Save ⌘S`).
   - **Prominent (`lg`):** `36px` height, `18px` icon, `8px` radius (modals & primary confirmation CTAs).
5. **Sidebar Pattern:** Follow **Grouped Project Cards** (`#09090B` cards on `#111113` panel, `8px` radius, `1px` `#27272A` border, `#18181B` count pills, `26px` file rows with var counts).
6. **Fluid Motion:** Use smooth GPUI transitions (`120ms` micro hover/focus, `160ms` row/accordion, `180ms` modal/palette, `220ms` panel/drawer) with ease-out / spring-out curves.
