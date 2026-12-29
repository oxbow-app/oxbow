import { GridCommand, GridEdge } from '@results/grid/keyboard/models/grid-command';
import { shortcutCommand } from '@results/grid/keyboard/shortcut-command';
import { isPrimaryModifier } from '@shared/platform/is-primary-modifier';
import { Platform } from '@shared/platform/platform';

const ARROWS: Readonly<Record<string, readonly [rows: number, cols: number]>> = {
  ArrowUp: [-1, 0],
  ArrowDown: [1, 0],
  ArrowLeft: [0, -1],
  ArrowRight: [0, 1],
};

const COMMAND_ARROW_EDGES: Readonly<Record<string, GridEdge>> = {
  ArrowUp: 'columnStart',
  ArrowDown: 'columnEnd',
  ArrowLeft: 'rowStart',
  ArrowRight: 'rowEnd',
};

/**
 * Maps a key press on a grid cell to a command, following the ARIA grid pattern plus the macOS and
 * spreadsheet conventions: arrows move (`⇧` extends the range), `⌘`+arrow jumps to an edge, Home/End go to
 * the row's ends (`⌘`/Ctrl to the grid's corners), Page Up/Down move a screen, `⌘A` selects all, `⇧Space`
 * selects the row and `⌃Space` the column, `⌘C` copies, `↵`/F2 edit, typing starts an edit, `⌫` sets NULL,
 * `⌘⌫` marks the rows for delete and `Esc` collapses the selection. `null` for keys the grid leaves alone.
 * On Windows and Linux, Ctrl stands for `⌘`.
 */
export function gridKeyCommand(event: KeyboardEvent, platform: Platform): GridCommand | null {
  const command = isPrimaryModifier(event, platform);
  const control = event.ctrlKey;
  const extend = event.shiftKey;
  const arrow = ARROWS[event.key];
  if (arrow !== undefined) {
    return command
      ? { kind: 'jump', edge: COMMAND_ARROW_EDGES[event.key], extend }
      : { kind: 'move', rows: arrow[0], cols: arrow[1], extend };
  }
  switch (event.key) {
    case 'Home':
      return { kind: 'jump', edge: command || control ? 'gridStart' : 'rowStart', extend };
    case 'End':
      return { kind: 'jump', edge: command || control ? 'gridEnd' : 'rowEnd', extend };
    case 'PageUp':
      return { kind: 'page', direction: -1, extend };
    case 'PageDown':
      return { kind: 'page', direction: 1, extend };
    case 'Enter':
    case 'F2':
      return command || control ? null : { kind: 'edit' };
    case 'Escape':
      return { kind: 'collapse' };
    case 'Backspace':
    case 'Delete':
      return command ? { kind: 'toggleDelete' } : { kind: 'setNull' };
  }
  return shortcutCommand(event, platform);
}
