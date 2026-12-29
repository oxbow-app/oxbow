import { isMenuAction } from '@core/ipc/app/is-menu-action';

describe('isMenuAction', () => {
  it('accepts every action the Rust menu emits', () => {
    // Rust's menu::ACTIONS, item by item: one left out here once made ⌘P, ⌘O, ⌘S and ⇧⌘S do nothing on macOS.
    for (const action of [
      'checkForUpdates',
      'openKeyboardShortcuts',
      'newTab',
      'openAnything',
      'openFile',
      'save',
      'saveAs',
      'closeTab',
      'run',
      'runAll',
      'explain',
      'stop',
      'transpose',
      'openAgentActivity',
      'actualSize',
      'zoomIn',
      'zoomOut',
      'quit',
    ]) {
      expect(isMenuAction(action)).toBe(true);
    }
  });

  it('rejects anything else', () => {
    expect(isMenuAction('hide')).toBe(false);
    expect(isMenuAction(1)).toBe(false);
    expect(isMenuAction(null)).toBe(false);
  });
});
