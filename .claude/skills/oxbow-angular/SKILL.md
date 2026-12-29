---
name: oxbow-angular
description: Oxbow's Angular conventions (frontend in src/). Use whenever writing, refactoring or reviewing Angular code in Oxbow — components, services, signals, forms, routing, IPC calls to the Rust backend, or wrapping third-party libraries (CodeMirror, the results grid). Use together with angular-developer, the Angular team's official skill for Angular APIs and best practices.
---

# Oxbow — Angular conventions

Angular 22, standalone, zoneless, Vitest. `angular-developer` (official) covers the Angular APIs; this skill says how Oxbow uses them,
and wins where the two disagree.
Styling and visual rules live in `oxbow-design`. After any change: `npx ng build` and `npx ng test --watch=false`.


## Structure

- **Code that is edited together lives together**: group by feature (`connections/`, `schema/`, `editor/`,
  `results/`), not by file type. Inside a feature, small named things (models, types) go in their own subfolder.
  When a feature takes on a second responsibility, split it into sub-features.
- **Dependencies go one way**: `core` imports nothing of the app's, `shared` imports only `core`, and features import
  `core`, `shared` and other features, never in a cycle: if feature A imports B, B imports nothing of A, specs
  included. When a lower feature needs something only a higher one has, it declares a port (a type and an
  `InjectionToken` in a `*.token.ts`, as `CONNECTION_OPENER` or `QUERY_SCRIPTS`), the higher feature exports a
  `provide…()` for it, and `provideFeatureLinks()` wires them for the app and the tests (`src/test-providers.ts`).
  A type or helper two features share goes down to `core/ipc/common/` (wire types) or `shared/`.
- **One main declaration per file**: a file holds one class, component, service, directive or function. Closely related types of the same feature (a union and its members, a small model family) may share one file instead of one tiny file each.
- **Classic Angular suffixes**: files and classes keep their type suffix — `connection-list.component.ts` /
  `ConnectionListComponent`, `connections-ipc.service.ts` / `ConnectionsIpcService`, `*.directive.ts` / `…Directive`,
  `*.pipe.ts` / `…Pipe`. The 2025 style guide no longer asks for them; Oxbow keeps them so a file's role shows in its name.
- **Template and styles in their own files, preferably**: most components have `.ts`, `.html` and `.css` (no `.css`
  when there are no styles). Inline `template`/`styles` is fine for small components.
- **Path aliases** instead of long relative imports.
- **Honest file length**: don't shorten a file by packing statements together or using cryptic names; split a
  long file along its responsibilities.

## Talking to Rust (IPC)

- Components never call `invoke()` or open a `Channel` directly. Every command goes through a typed service,
  one per backend area (`ConnectionsIpcService`, `McpIpcService`, ...), in the `ipc/` folder of the feature that owns
  it (`features/mcp/ipc/`). Only what several features need stays in `core/ipc/`: `sessions/`, `app/`, `invoke-command`.
- These services are the only boundary with Rust and are split by IPC service: each folder holds the service, its
  type guards and the wire types only that area uses (`features/mcp/ipc/`, `core/ipc/sessions/run/`, ...). Types shared
  by several services go in `core/ipc/common/`; backend errors in `core/ipc/errors/`; wire fixtures stay in
  `core/ipc/testing/fixtures/` because Rust writes them there.
- Command payloads and results have hand-written TypeScript types that mirror the Rust structs; keep them in sync in
  the same change that edits the Rust side.
- Result rows arrive in batches through a Tauri `Channel`. Append batches to a signal; never ask for a full result set
  in one call.
- Backend errors arrive as a typed error enum. Map each variant to a message the user understands (what failed, how
  to fix it); never show a raw Rust error string.

## Reactivity

- **Resources over subscribes**: load async data with `resource()`, `rxResource()` or `httpResource()` instead of
  calling `subscribe()` in components.
- **Resources depend on state**: model a resource as depending on signals (selected connection, schema, page) and
  change the signal instead of calling `reload()`. `reload()` fits when the data changed outside those signals, such
  as after saving or deleting: it loads again while keeping the current value, so the view does not drop to loading.
- **Derive state with `computed()`**, and keep `effect()` for real side effects (persisting a setting, talking to a
  non-Angular library).
- **Mutable inputs with `linkedSignal`**: when an input must be locally editable (a cell being edited, a draft
  connection), wrap it in `linkedSignal` instead of copying it in a hook or an effect.
- **State comes from signals**, so a component rarely needs `ngOnInit` or `ngOnChanges`.
- **No function calls in templates** for derived values: use `computed()` or a pure pipe.
- **Never mutate state in place**: produce new arrays/objects (`[...rows, ...batch]`), never `push`/`splice` into a
  signal's value.
- **Cache reference data that rarely changes**: schema metadata (tables, columns, types) is cached per connection and
  invalidated explicitly (refresh button, DDL executed), not refetched on every view.

## Components

- **Wrap third-party components**: CodeMirror and the results grid are used only through Oxbow wrapper components
  that expose the inputs Oxbow needs, with Oxbow names. No feature imports the library directly.
- **Lazy-load heavy libraries**: CodeMirror and the grid load through dynamic `import()` or `@defer`, so the first
  window paints fast. Give `@defer` a `@loading (minimum ...)` so the loader does not flicker.
- **Content projection over many inputs**: a component with a long list of inputs is a smell; project content instead.
- **Too many injections is a red flag**: a component that injects many services is doing too much — split it.
- **Directives for reusable DOM behavior** (click outside, autofocus, resize handles, tooltips). Use a component when
  the behavior needs its own template.
- **Bindings, not interpolation, for directive inputs**: `[input]="value"`, never `input="{{ value }}"`.
- **Member visibility in templates**: since Angular 22.2 templates can read `private` members, so members used only by
  the class and its template are `private`. Templates read members directly on the component, never a private member
  of another object, and never `#private` fields.
- **Accessible by default**: semantic HTML (`button`, `nav`, `label`, `ul`/`li`) instead of `div`s with click handlers.
  For trees, tabs, menus, listboxes, comboboxes and toolbars use **Angular Aria** directives instead of hand-rolling
  keyboard and focus handling. Add `aria-*` only where semantic HTML and Aria are not enough.
- **No inline SVGs**: icons come from `@lucide/angular` (`<svg lucideTable />`; the old `lucide-angular` package does not support Angular 22) or from an Oxbow icon component, never pasted SVG markup.

## Forms (Signal Forms)

Signal Forms are stable in Angular 22; use them for the connection dialog and every other form.
- **One form per component**: never two `<form>` elements in one template.
- **Custom controls with `input()` / `model()`**, not `ControlValueAccessor`.
- **Inline `validate`** in the schema; **conditional validation with `when`** (e.g. SSH fields required only when
  SSH tunnel is on); **cross-field validation on the parent path** (host/port pairs, password confirmation).
- **Never disable submit silently**: on submit with errors, mark fields as touched and show which field failed.

## Types

- No `any`. Use `unknown` for values that come from outside the typed code (IPC, stored settings, caught errors), and
  narrow it right away with a type guard.
- `undefined` only when a value can genuinely be missing, and declared in the type.
- `type` for data models (`type Connection = {...}`), `interface` for contracts that classes implement.

## Control flow

- **Guard clauses**: handle invalid and edge cases first with early returns; no `else` after a `return`; no arrow code.

## Not used in Oxbow

- Route guards (`CanMatch`) and permission directives: Oxbow has no authentication and almost no routing.
- Raster image formats such as WebP: the app ships SVG icons and no raster images.
