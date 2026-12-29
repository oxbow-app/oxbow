import { EditorView } from '@codemirror/view';

/**
 * The editor chrome, written only with CSS tokens: `light-dark()` in the tokens makes it follow the
 * window appearance live, with no theme switching in JavaScript.
 */
export const sqlEditorTheme = EditorView.theme({
  '&': {
    color: 'var(--color-text)',
    backgroundColor: 'var(--color-bg-content)',
    fontSize: 'var(--text-editor)',
    blockSize: '100%',
  },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': {
    fontFamily: 'var(--font-mono)',
    lineHeight: 'var(--leading-editor)',
    scrollbarGutter: 'stable',
  },
  '.cm-content': { caretColor: 'var(--color-text-strong)', paddingBlock: 'var(--space-1)' },
  '.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--color-text-strong)' },
  '.cm-line': { paddingInline: 'var(--space-2)' },

  // Opaque, so text scrolled horizontally passes under the line numbers instead of showing through them.
  // Not selectable: a drag that starts just off the editor (missing the splitter below it) would otherwise
  // select the line numbers as text. WebKit still needs the prefixed property, which style-mod does not add.
  '.cm-gutters': {
    userSelect: 'none',
    WebkitUserSelect: 'none',
    backgroundColor: 'var(--color-bg-content)',
    color: 'var(--gutter-text)',
    border: 'none',
    fontVariantNumeric: 'tabular-nums',
  },
  '.cm-lineNumbers .cm-gutterElement': { paddingInline: 'var(--space-2) var(--space-3)', minInlineSize: '44px' },
  // Translucent: CodeMirror draws the selection in a layer behind the lines, so an opaque tint would hide it.
  '.cm-activeLine': { backgroundColor: 'var(--color-active-line)' },
  '.cm-activeLineGutter': { backgroundColor: 'transparent', color: 'var(--gutter-text-active)' },

  '.cm-selectionBackground': { backgroundColor: 'var(--color-selection-unfocused)' },
  '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground': {
    backgroundColor: 'var(--color-accent-soft)',
  },
  '.cm-selectionMatch': { backgroundColor: 'var(--color-bg-selected)' },
  '.cm-matchingBracket': { backgroundColor: 'var(--color-accent-soft)', outline: 'none' },
  '.cm-nonmatchingBracket': { color: 'var(--color-danger)' },

  '.cm-flash': { backgroundColor: 'var(--color-accent-soft)', borderRadius: 'var(--radius-sm)' },
  // A table name under the pointer while ⌘ is held: a click opens it.
  '.cm-table-link': {
    textDecoration: 'underline',
    textUnderlineOffset: '2px',
    color: 'var(--color-accent)',
    cursor: 'pointer',
  },
  '.cm-error-range': {
    textDecoration: 'underline wavy var(--color-danger)',
    textUnderlineOffset: '3px',
    backgroundColor: 'var(--color-deleted-bg)',
  },
  '.cm-error-line': { backgroundColor: 'var(--color-deleted-bg)' },
  // An error found before running: the same wavy underline, without the tint a failed run adds.
  '.cm-lintRange-error': {
    backgroundImage: 'none',
    textDecoration: 'underline wavy var(--color-danger)',
    textDecorationSkipInk: 'none',
    textUnderlineOffset: '3px',
  },
  '.cm-tooltip.cm-tooltip-lint': { padding: '0' },
  // CodeMirror puts a hover below its text's glyphs, which leaves the wavy underline under it (on the first
  // line it always opens below). Moving it past the rest of the line keeps the marked word in sight.
  '.cm-tooltip.cm-tooltip-hover.cm-tooltip-below': { marginBlockStart: 'var(--space-1)' },
  '.cm-tooltip-lint .cm-diagnostic': {
    fontFamily: 'var(--font-ui)',
    fontSize: 'var(--text-md)',
    lineHeight: 'var(--leading-ui)',
    padding: 'var(--space-1) var(--space-2)',
    maxInlineSize: 'var(--size-sheet)',
  },
  '.cm-tooltip-lint .cm-diagnostic-error': {
    borderLeft: 'var(--border-width) solid var(--color-danger)',
  },

  '.cm-tooltip': {
    backgroundColor: 'var(--color-bg-popover)',
    color: 'var(--color-text)',
    border: 'none',
    borderRadius: 'var(--radius-md)',
    boxShadow: 'var(--shadow-popover)',
    overflow: 'hidden',
  },
  '.cm-tooltip.cm-tooltip-autocomplete > ul': {
    fontFamily: 'var(--font-mono)',
    fontSize: 'var(--text-md)',
    padding: 'var(--space-1)',
  },
  '.cm-tooltip-autocomplete ul li': {
    borderRadius: 'var(--radius-sm)',
    paddingInline: 'var(--space-2)',
    lineHeight: 'var(--size-row)',
  },
  '.cm-tooltip-autocomplete ul li[aria-selected]': {
    backgroundColor: 'var(--color-selection-focused)',
    color: 'var(--color-on-accent)',
  },
  '.cm-completionDetail': { color: 'var(--color-text-faint)', fontStyle: 'normal' },
  // The faint detail is unreadable on the accent; the highlighted row's own text colour is not.
  '.cm-tooltip-autocomplete ul li[aria-selected] .cm-completionDetail': { color: 'inherit' },
  '.cm-completionMatchedText': { textDecoration: 'none', fontWeight: 'var(--weight-semibold)' },

  '.cm-panels': {
    backgroundColor: 'var(--color-bg-chrome)',
    color: 'var(--color-text)',
    fontFamily: 'var(--font-ui)',
    fontSize: 'var(--text-md)',
  },
  '.cm-panels-top': { borderBottom: 'var(--border-width) solid var(--color-border)' },
  '.cm-search': {
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    gap: 'var(--space-1) var(--space-2)',
    padding: 'var(--space-2) var(--space-3)',
  },
  '.cm-search br': { display: 'none' },
  '.cm-search label': { display: 'inline-flex', alignItems: 'center', gap: 'var(--space-1)', color: 'var(--color-text-muted)' },
  '.cm-search input.cm-textfield': {
    blockSize: 'var(--size-control)',
    boxSizing: 'border-box',
    padding: '0 var(--space-2)',
    margin: '0',
    borderRadius: 'var(--radius-md)',
    border: 'var(--border-hairline) solid var(--color-border-strong)',
    backgroundColor: 'var(--color-bg-input)',
    color: 'var(--color-text)',
    font: 'inherit',
  },
  '.cm-search input.cm-textfield:focus': {
    outline: 'var(--border-width) solid var(--color-focus-ring)',
  },
  '.cm-search button.cm-button': {
    blockSize: 'var(--size-control)',
    padding: '0 var(--space-3)',
    margin: '0',
    borderRadius: 'var(--radius-md)',
    border: 'var(--border-hairline) solid var(--color-border-strong)',
    backgroundColor: 'var(--color-bg-button)',
    backgroundImage: 'none',
    color: 'var(--color-text)',
    boxShadow: 'var(--shadow-control)',
    font: 'inherit',
  },
  '.cm-search button[name=close]': {
    position: 'static',
    marginInlineStart: 'auto',
    backgroundColor: 'transparent',
    color: 'var(--color-icon)',
    fontSize: 'var(--text-lg)',
  },
  '.cm-searchMatch': { backgroundColor: 'var(--color-edited-bg)', outline: 'var(--border-width) solid var(--color-edited-border)' },
  '.cm-searchMatch.cm-searchMatch-selected': { backgroundColor: 'var(--color-accent-soft)', outline: 'var(--border-width) solid var(--color-accent)' },
});
