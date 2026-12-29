# CSS rules

Oxbow's styles are plain CSS on design tokens: component styles in each component's `.css`, global base in
`src/styles.css`, tokens in `src/styles/tokens.css`.

**Engines: Oxbow runs in the system webview** — WebKit on macOS (WKWebView) and Linux (WebKitGTK), Chromium on
Windows (WebView2). Before using a recent CSS feature, check on caniuse/MDN that every engine Oxbow ships on
supports it (today: Safari at the minimum macOS version Oxbow supports). A Chromium-only feature is not usable.

## Always

- **Tokens only**: colors, sizes, spacing, radii and durations come from `tokens.css`.
- **Size icons with `cap`**: inline icons next to text use `block-size: 1cap`, aligned with `align-items: baseline`.
  Fixed-size icon buttons use `--size-icon`.
- **Tabular numbers**: `font-variant-numeric: tabular-nums` on grid cells, row counts, timings, pagination, line numbers.
- **Stable scrollbar gutter**: `scrollbar-gutter: stable` on scrollable panes (sidebar, grid, editor) so content
  never shifts sideways when macOS is set to always show scrollbars.
- **Scrollbars are global**: thin overlay-style thumbs from `styles.css`, visible only while the pointer is over the container; no per-component scrollbar rules and no `scrollbar-width`.
- **Anchor positioning for tooltips and popovers** (`position-anchor`, `anchor()`, `justify-self: anchor-center`)
  instead of `translate: -50%` centering, with `position-try` fallbacks so they flip before overflowing.
- **Layout with gap**: flex/grid and `gap` for siblings, no per-element margins.
- **Nested radius**: inner radius = outer radius - padding, so nested corners stay concentric.
- **`safe center`** for rows that can overflow: `justify-content: safe center`.
- **Trigger keeps its state while its menu is open**: style `[aria-expanded="true"]` like hover.
- **`:user-invalid`** (or Angular's touched + invalid state) for form errors, never `:invalid` on first paint.
- **Fade scroll edges with `mask-image`** on the scroller, not with an overlay element.
- **Modal scroll lock in CSS**: `html:has(dialog:modal) { overflow: hidden; }` together with `scrollbar-gutter: stable`.
- **Enter and exit transitions without JS** for popovers (dialogs appear without animation, see `SKILL.md`): `@starting-style` plus transitioning `display`
  and `overlay` with `allow-discrete`. Keep them at `--duration-fast`; respect `prefers-reduced-motion`.
- **Forgiving submenus**: context submenus stay open while the pointer moves diagonally toward them (safe triangle or a
  short close delay).
- **`text-wrap: balance`** on the few headings that exist (dialogs, empty states).

## Desktop adaptations

- **Hit areas**: web guidance asks for 44px touch targets. Oxbow is used with a pointer: icon buttons are
  `--size-control` with the icon at `--size-icon`. Don't add `::after` hit-area expanders.
- **Hover**: no `@media (hover: hover)` wrappers needed; the app only runs with a pointer.
- **Cursor**: controls keep the default arrow cursor, like native apps. `pointer` only for real links.

## Check engine support before using

`field-sizing: content` (auto-growing cell editor), `interpolate-size: allow-keywords`, `appearance: base-select`,
`commandfor`/`command`, `anchor-size()`, `text-box` trim, `contrast-color()`, `corner-shape: squircle`.

## Not used in Oxbow

Card hover effects, spring easings, two-axis grow animations, product photo outlines, exclusive `<details>`
accordions (the sidebar uses Angular Aria Tree), view transitions between pages, scroll-driven animations.
