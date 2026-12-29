---
name: oxbow-design
description: Oxbow's visual language — design tokens, layout anatomy (sidebar, tabs, toolbar, editor, results grid, status bar), component specs, grid edit states, platform conventions and CSS rules. Use whenever building, styling or reviewing any UI in Oxbow, choosing a color, size or spacing, adding an icon, or writing CSS. Read before writing any component template or stylesheet.
---

# Oxbow — design language

Oxbow is a dense, quiet, keyboard-first desktop database client. The data is the interface: chrome stays
neutral and recedes, and the accent appears only where the user acts or where focus is. The layout follows the
conventions desktop database clients share (schema sidebar, tabs, SQL editor, results grid); the palette,
accent, syntax colors, icons and logo are Oxbow's own.

Sources of truth:
- Tokens: `src/styles/tokens.css`. Components never contain a literal color, size or spacing; they use a token.
  A missing token is added to `tokens.css` first. Sizes in this skill are named by token, so the numbers live in
  one place.
- CSS techniques and engine support: `references/css-rules.md`.
- Screen anatomy and component specs: `references/anatomy.md`.
- Visual reference: `references/preview.html` (open it in a browser).

## Principles

1. **Density over air.** UI text `--text-md`, list rows `--size-row`, grid rows `--size-grid-row`, controls
   `--size-control`. Spacing comes from the 4px grid (`--space-*`) only. General design advice favors
   whitespace; in Oxbow, density wins.
2. **One accent: river teal.** Primary buttons, focus rings, the selected cell outline, active toggles, links.
   Never decorative, and never two accent-filled buttons in the same toolbar.
3. **Neutrals carry the structure.** Two surfaces do most of the work: `--color-bg-chrome` (sidebar, tab bar,
   status bar) and `--color-bg-content` (editor, grid, toolbar). Regions are separated by a 1px `--color-border`,
   never by shadows. Shadows exist only on floating layers (popovers, menus, the pending-changes bar).
4. **Color means something.** Besides the accent, color is reserved for object kinds (table, view, query and
   schema icons), syntax and typed values, grid edit states (edited, deleted, inserted) and status (success,
   warning, danger).
5. **Opaque surfaces.** Every surface is solid: no translucency, vibrancy, blur or glass effects.
6. **Every theme, always.** Every color token is `light-dark()`, and a component is done only when it reads well
   in every theme: Mist (the default light) and Paper, Graphite (the default dark) and Slate. The window follows
   the system appearance unless the user picks Light or Dark in Settings, where they also pick the theme of each
   mode. A theme only sets a palette: `--light-*` variables for a light theme (`data-light-theme` on `<html>`),
   `--dark-*` for a dark one (`data-dark-theme`). The accent, kind colors, colored syntax, status and the
   edit-state borders are the same in every theme, and a theme keeps text, borders and selection at least as
   legible as its mode's default. A new themable color gets a palette variable with a value in every theme block
   of its mode.
7. **Show the data's real shape.** Column headers show the name plus the type in muted text. Every value is
   left-aligned, numbers included, with `tabular-nums` for numbers. `NULL` is a faint italic `NULL`, distinct from
   an empty string. Timestamps are in mono.
8. **At home on the platform.** Oxbow follows the conventions of the system it runs on (see below); its look is
   the same everywhere.

## Platform conventions

Oxbow should feel like a well-made native app, not a website in a window, on every platform it ships on.

- **Native menus.** The app menu bar and right-click context menus use Tauri's native `Menu` API, with the
  standard items and shortcuts. Shortcuts are written with `Mod`: ⌘ on macOS, Ctrl on Windows and Linux
  (`Mod+,` Settings, `Mod+T` new tab, `Mod+W` close, `Mod+R` refresh, `Mod+Enter` run). Custom HTML menus only
  where a native one can't work (autocomplete, inline pickers).
- **Selection follows focus.** A focused list or grid shows its selection with `--color-selection-focused`; when
  the list loses focus or the window is inactive, selection turns `--color-selection-unfocused`. The window's
  blur/focus sets `data-window-inactive` on `<html>`, and inactive windows also dim toolbar icons slightly.
- **Chrome is not a document.** No text selection on chrome, and the default arrow cursor on controls (the
  pointer only on real links).
- **Native text rendering.** Never set `-webkit-font-smoothing: antialiased`: it thins and greys text compared
  with native apps.
- **One dialog style.** Every window-level dialog (confirming a destructive action, showing an object's
  definition) is `ox-sheet`: a modal centered in the window that appears without animation. Its width comes from
  `--size-sheet`, `--size-sheet-compact` or `--size-sheet-wide`.
- **Settings is its own window** (`Mod+,`), laid out like System Settings: a sidebar under the traffic lights
  (General, then the Agents pages and every connection) and the page picked there beside it.
- **Overlay scrollbars.** The global `::-webkit-scrollbar` rules in `styles.css` draw a thin thumb that shows only
  while the pointer is over its scroll container (pure CSS `:hover`, no JavaScript). No per-component scrollbar
  rules.
- **Concentric corners.** Nested rounded shapes keep inner radius = outer radius - padding.
- **Copy.** Title case for menu items and buttons ("New Connection…", with an ellipsis when the action asks for
  more input), sentence case for descriptions, no exclamation marks.

### On macOS

- System font (SF Pro / SF Mono). The window uses `titleBarStyle: Overlay`, with the traffic lights inside the
  sidebar's top `--size-titlebar`.
- Sidebar selection is a rounded rectangle (`--radius-md`) inset 8px from the edges, never full-bleed.
- Push buttons: `--radius-md`, `--color-bg-button` fill (white in light, gray in dark), `--border-hairline`
  border and `--shadow-control`. Segmented controls for 2–4 exclusive options, switches for on/off settings,
  popup buttons (with chevrons) for selects.
- Separators inside controls and popovers use `--border-hairline` (0.5px is one device pixel on Retina).
  Region borders stay 1px.

On Windows and Linux, the general rules above apply.

## Typography

| Role | Font | Size | Weight | Color token |
|---|---|---|---|---|
| UI text, rows, tabs | `--font-ui` | `--text-md` | 400 | `--color-text` |
| Connection name, active tab | `--font-ui` | `--text-md` | 600 | `--color-text-strong` |
| Section labels (Tables, Queries) | `--font-ui` | `--text-sm` | 500 | `--color-text-muted` |
| Counts, column types, hints | `--font-ui` | `--text-sm` | 400 | `--color-text-muted` / `--color-text-faint` |
| Editor, cell editor | `--font-mono` | `--text-md`, line height `--leading-code` | 400 | syntax tokens |
| Grid cells | `--font-mono` | `--text-sm` (one step below UI text) | 400 | syntax tokens |
| Status bar | `--font-ui` | `--text-sm` | 400 | `--color-text-muted` |

No uppercase labels with letter-spacing, and no headings bigger than `--text-lg` inside the app window.

## Icons

- `@lucide/angular` at `--size-icon`, stroke width 1.75, color `--color-icon`; `--size-icon-sm` inside dense
  controls.
- Object kinds get their kind color: table `--color-kind-table`, view `--color-kind-view`, saved query
  `--color-kind-query`, schema/diagram `--color-kind-schema`.
- Icon-only buttons always have a tooltip with the action name and its shortcut, and an `aria-label`.
- Optical padding: a push button with a leading icon gives the icon's side `--space-half` less than the text's
  side (`oxButton` does it), since a glyph looks farther from the edge than a word at the same distance.

## Shape and motion

- Radii: `--radius-sm` on small icon buttons and cells; `--radius-md` on push buttons, inputs, popovers and
  sidebar selection; `--radius-lg` on sheets.
- Hover is `--color-bg-hover`, selected is `--color-bg-selected`. Transitions last `--duration-fast` (120ms) or
  there are none; data never animates. The one exception is moving rows by drag, which slides them over
  `--duration-move`.
- Not part of Oxbow: gradients, glows, colored section backgrounds, cards around content, emoji, illustrations in
  working screens, pills everywhere.
- Errors say what failed and how to fix it, in one or two lines; raw error text is never shown.

## Checklist before finishing a UI change

- Only tokens: no literal colors or pixel values outside `tokens.css` (layout `fr` and `%` are fine).
- Looks right in every theme (Mist, Paper, Graphite and Slate).
- Keyboard: every action reachable, focus visible, `Esc` closes floating layers.
- Dense: rows and controls use the size tokens.
- Window toolbars fit in 620px (`CONTENT_MIN_WIDTH` in the window shell, which keeps that room by making the
  window's minimum width follow the sidebar). As the `window-toolbar` container narrows they give way in one order:
  names are cut with an ellipsis (never under icon + 6ch, icons never shrink), inputs shrink to their placeholder,
  buttons drop their shortcut and then their word (keeping icon and tooltip; the main action keeps its word). Never
  a scrolling toolbar. A new control is checked at that width.
- Accent used only for action, focus or selection.
