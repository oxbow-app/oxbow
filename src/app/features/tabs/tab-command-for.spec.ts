import { tabCommandFor } from './tab-command-for';

const key = (key: string, init: KeyboardEventInit = {}) =>
  new KeyboardEvent('keydown', { key, metaKey: true, ...init });

describe('tabCommandFor', () => {
  it('maps ⌘T, ⌘W and ⌘1–9', () => {
    expect(tabCommandFor(key('t'), 'macos')).toEqual({ kind: 'new' });
    expect(tabCommandFor(key('W'), 'macos')).toEqual({ kind: 'closeActive' });
    expect(tabCommandFor(key('1'), 'macos')).toEqual({ kind: 'select', position: 1 });
    expect(tabCommandFor(key('9'), 'macos')).toEqual({ kind: 'select', position: 9 });
  });

  it('ignores keys without ⌘ or with other modifiers', () => {
    expect(tabCommandFor(key('t', { metaKey: false }), 'macos')).toBeNull();
    expect(tabCommandFor(key('t', { shiftKey: true }), 'macos')).toBeNull();
    expect(tabCommandFor(key('w', { altKey: true }), 'macos')).toBeNull();
    expect(tabCommandFor(key('1', { ctrlKey: true }), 'macos')).toBeNull();
  });

  it('ignores other keys', () => {
    expect(tabCommandFor(key('0'), 'macos')).toBeNull();
    expect(tabCommandFor(key('r'), 'macos')).toBeNull();
  });

  it('reads Ctrl as the command key on Windows and Linux', () => {
    const ctrl = (k: string, init: KeyboardEventInit = {}) =>
      new KeyboardEvent('keydown', { key: k, ctrlKey: true, ...init });
    expect(tabCommandFor(ctrl('t'), 'windows')).toEqual({ kind: 'new' });
    expect(tabCommandFor(ctrl('2'), 'linux')).toEqual({ kind: 'select', position: 2 });
    expect(tabCommandFor(key('t'), 'windows')).toBeNull();
    expect(tabCommandFor(ctrl('w', { shiftKey: true }), 'windows')).toBeNull();
  });
});
