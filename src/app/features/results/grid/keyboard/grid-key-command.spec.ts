import { gridKeyCommand } from '@results/grid/keyboard/grid-key-command';

const key = (k: string, init: KeyboardEventInit = {}) =>
  gridKeyCommand(new KeyboardEvent('keydown', { key: k, ...init }), 'macos');

describe('gridKeyCommand', () => {
  it('reads Ctrl as the command key on Windows and Linux', () => {
    const onWindows = (k: string, init: KeyboardEventInit) =>
      gridKeyCommand(new KeyboardEvent('keydown', { key: k, ...init }), 'windows');
    expect(onWindows('a', { ctrlKey: true })).toEqual({ kind: 'selectAll' });
    expect(onWindows('c', { ctrlKey: true })).toEqual({ kind: 'copy' });
    expect(onWindows('ArrowDown', { ctrlKey: true })).toEqual({
      kind: 'jump',
      edge: 'columnEnd',
      extend: false,
    });
    expect(onWindows('a', { metaKey: true })).toBeNull();
  });

  it('moves with arrows and extends with shift', () => {
    expect(key('ArrowDown')).toEqual({ kind: 'move', rows: 1, cols: 0, extend: false });
    expect(key('ArrowLeft', { shiftKey: true })).toEqual({
      kind: 'move',
      rows: 0,
      cols: -1,
      extend: true,
    });
  });

  it('jumps to edges with ⌘+arrows, Home and End', () => {
    expect(key('ArrowUp', { metaKey: true })).toEqual({
      kind: 'jump',
      edge: 'columnStart',
      extend: false,
    });
    expect(key('ArrowRight', { metaKey: true, shiftKey: true })).toEqual({
      kind: 'jump',
      edge: 'rowEnd',
      extend: true,
    });
    expect(key('Home')).toEqual({ kind: 'jump', edge: 'rowStart', extend: false });
    expect(key('End', { ctrlKey: true })).toEqual({ kind: 'jump', edge: 'gridEnd', extend: false });
  });

  it('pages, selects, copies and edits', () => {
    expect(key('PageDown')).toEqual({ kind: 'page', direction: 1, extend: false });
    expect(key('a', { metaKey: true })).toEqual({ kind: 'selectAll' });
    expect(key('c', { metaKey: true })).toEqual({ kind: 'copy' });
    expect(key('j', { metaKey: true })).toEqual({ kind: 'findColumn' });
    expect(key('i', { metaKey: true })).toEqual({ kind: 'peek' });
    expect(key(' ', { shiftKey: true })).toEqual({ kind: 'selectRow' });
    expect(key(' ', { ctrlKey: true })).toEqual({ kind: 'selectColumn' });
    expect(key('Enter')).toEqual({ kind: 'edit' });
    expect(key('F2')).toEqual({ kind: 'edit' });
    expect(key('Escape')).toEqual({ kind: 'collapse' });
    expect(key('x')).toEqual({ kind: 'type', text: 'x' });
    expect(key('Backspace')).toEqual({ kind: 'setNull' });
    expect(key('Backspace', { metaKey: true })).toEqual({ kind: 'toggleDelete' });
  });

  it('leaves other shortcuts and keys alone', () => {
    expect(key('t', { metaKey: true })).toBeNull();
    expect(key('Tab')).toBeNull();
    expect(key('Enter', { metaKey: true })).toBeNull();
    expect(key('Shift', { shiftKey: true })).toBeNull();
  });
});
