# Screen anatomy and component specs

All sizes are tokens from `src/styles/tokens.css`, and the sketch shows proportions only. Shortcuts use
`Mod` (⌘ on macOS, Ctrl elsewhere).

```
┌──────────────┬─────────────────────────────────────────────────────────────┐
│ ● ● ●        │ Tab bar (--size-tabbar, chrome)                             │
│ Connection ▾ ├─────────────────────────────────────────────────────────────┤
│ [Search…]    │ Toolbar (--size-toolbar, content): filter · actions · [Run] │
│ Schema ▾  n  ├─────────────────────────────────────────────────────────────┤
│ ▸ Tables     │ SQL editor (mono, gutter with line numbers)                 │
│   ▦ orders   │                                                             │
│   ▦ users    ├──────────────── draggable splitter ─────────────────────────┤
│ ▸ Views      │ Results grid (rows --size-grid-row)                         │
│ ▸ Queries    │                                                             │
│ ⚙ Settings   ├─────────────────────────────────────────────────────────────┤
│              │ Status bar (--size-statusbar): rows · cols · pages · export │
└──────────────┴─────────────────────────────────────────────────────────────┘
  Sidebar --size-sidebar (min --size-sidebar-min, resizable), chrome background; on macOS the traffic
  lights sit in its top --size-titlebar.
```

## Sidebar
- The top `--size-titlebar` is the drag region (`data-tauri-drag-region`), with the traffic lights on macOS; the
  connection switcher sits under it.
- Search field: `--size-control` high, `--radius-md`, `--color-bg-input`, 1px border, magnifier icon, `Mod+F`.
- Schema selector row: schema name in 600 weight plus count in a muted badge, refresh and "more" icon buttons.
- Tree (Angular Aria Tree): rows `--size-row`, indent 16px per level, kind icon `--size-icon`, label truncated with ellipsis,
  hover `--color-bg-hover`, selected `--color-bg-selected` with `--radius-sm` and 8px side inset.
- Section headers (Tables, Views, Queries): `--text-sm`/500 muted, with a "+" icon button on hover.
- Folders (saved connections, and each connection's saved queries) are called "Folder" in the UI, never "Group": a
  row with chevron, `lucideFolder` icon, name and count, one level deep. New Folder uses `lucideFolderPlus`; Move to
  Folder ▸ / Remove from Folder in the item's menu; deleting a folder keeps its items, loose.
- Folders and loose items share one order, the user's: rows are dragged anywhere, with Move Up / Move Down and ⌃⇧↑/↓ as
  the keyboard's way. Use `FolderListDrag` and `folder-list-drag.css` (`src/app/shared/folder-list/`), which open a gap
  where the row lands and light a folder's header when it goes inside. A list that can also be sorted shows its
  folders first then, and a drag there only changes the folder.

## Tabs
- Tab: icon (kind color) + title + close button (visible on hover and on the active tab). Max width
  `--size-tab-max`.
- Active tab: `--color-bg-content` background (it joins the toolbar below), title 600 `--color-text-strong`.
- Inactive: chrome background, `--color-text-muted`. Separators are 1px `--color-border`.
- Middle click closes, `Mod+W` closes, `Mod+1…9` switch, drag to reorder.

## Toolbar
- Filter field on the left for table tabs (`id > 100` style, mono), actions on the right.
- Secondary buttons: `--size-control`, `--color-bg-control`, `--radius-sm`, icon `--size-icon`.
- Toggle buttons when on: `--color-accent-soft` background, `--color-accent-text` icon.
- One primary button maximum (Run): accent fill, `--color-on-accent`, label + shortcut hint.

## SQL editor (CodeMirror wrapper)
- Mono `--text-md`, line height `--leading-code`, gutter with `--gutter-text`, current line number `--gutter-text-active`.
- Syntax: keywords `--syntax-keyword`, functions `--syntax-function`, strings `--syntax-string`, numbers
  `--syntax-number`, types `--syntax-type`, comments `--syntax-comment` italic, operators `--syntax-operator`.
- Run (`Mod+Enter`) executes the statement under the cursor; `Mod+Shift+Enter` runs all.

## Results grid
- Header row: column name (600) + type in `--text-sm` `--color-text-faint` (`uuid`, `varchar`, `int4`).
  Primary-key columns show a key icon. Sort indicator on the right.
- Row-number column: muted, left-aligned, tabular-nums.
- Cells: mono `--text-sm` (one step below UI text), padding 0 8px, 1px `--color-border` grid lines, ellipsis on overflow.
  Typed colors: numbers `--syntax-number` (left-aligned like every value), booleans `--syntax-keyword`, UUIDs/ids `--syntax-type`,
  `NULL` italic `--syntax-null`.
- Selected cell: 1px `--color-accent` inset outline. Selected row: `--color-bg-selected`.
- Edit states (pending, not yet committed):
  - edited cell: `--color-edited-bg` + 1px `--color-edited-border`
  - row marked for delete: `--color-deleted-bg` + 1px `--color-deleted-border` around the row
  - inserted row: `--color-inserted-bg` + 1px `--color-inserted-border`
- Cell editor popover (double click or `↵`): header with column type, copy and "more" buttons; mono textarea;
  primary "Save" button; `Esc` cancels, `Mod+Enter` saves.
- Pending-changes bar: floating at the bottom center of the grid, popover surface + shadow, shows the count
  ("3 changes") and buttons: Preview SQL, Discard, Commit (primary). Commit runs in a transaction.

## Status bar
- Chrome background, `--text-sm` muted text, tabular-nums.
- Left: row count, column count. Center: pagination (first, previous, range, next, last). Right: duration of the last
  run, "ran 5 min ago", export button.

## Schema diagram (diagram tab)
- One tab per schema (`lucideWorkflow`, `--color-kind-schema`), opened from a schema row's menu or a section
  header's menu when the database has one schema. Toolbar: schema name, filter field (highlights matching
  cards, dims the rest), Keys Only, then Auto Layout, zoom − / % / + and Fit on the right.
- Canvas: `--color-bg-chrome`, no grid, dots or gradients. Cards: `--color-bg-content`, 1px
  `--color-border-strong`, `--radius-md`, a 30px header on `--color-bg-chrome` with the kind icon and the
  name in 600 weight, 24px column rows: key icon (`--color-warning` for primary key, `--color-kind-schema`
  for a foreign key column), name, type in mono `--color-text-faint`. Card width 240px; the geometry lives in
  `diagram-metrics.ts` because the edges are routed from it.
- Selected card: accent border; its lines turn accent and 2px. Foreign keys: 1.25px `--color-icon`
  orthogonal lines with a dot at the referencing column and a bar at the referenced one.
- Interaction: drag the background or scroll to pan, pinch or `Mod` + scroll to zoom (10–200 %), drag a card's
  header to move it, double-click or Enter to open the table, arrows to move the selection, 0 to fit.
- Editing: the selected table opens an inspector on the right (`--size-diagram-inspector`, content surface, 1px
  border): name field and Drop Table, a column listbox whose selected row opens a label/field editor, then
  Indexes and Foreign Keys sections (title, + button, rows with a trash button, a small add form). Toolbar adds
  New Table and an Undo icon button. Pending changes use the grid's edit colors on cards, rows and lines
  (inserted green, edited amber, deleted red with strikethrough, a dropped key's line dashed) and the grid's
  pending-changes bar at the bottom center of the canvas, with Apply. A dot on a column row's right edge
  (shown on card hover) drags a foreign key: dashed accent line, target row in `--color-accent-soft`.

## Dialogs (`ox-sheet`: destructive confirmations, object definitions)
- A modal `<dialog>` centered in the window, shown without animation, `--radius-lg` on every corner, popover
  surface, shadow, `--space-4` padding. Width from `--size-sheet`, `--size-sheet-compact` or
  `--size-sheet-wide`; wide content scrolls inside it, the buttons always stay in view.

## Connection form (connections home)
- A pane on the connections home, not a dialog. Two columns: labels in `--size-form-label`, fields beside
  them; engine picker as a segmented control. Buttons at the bottom: Test Connection (leading), Save, and
  Connect (primary). Errors inline under the field that failed.
