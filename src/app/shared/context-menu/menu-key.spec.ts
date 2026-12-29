import { isMenuKey, menuAnchor } from '@shared/context-menu/menu-key';

describe('menu key', () => {
  it('accepts shift+F10 and the ContextMenu key only', () => {
    expect(isMenuKey(new KeyboardEvent('keydown', { key: 'F10', shiftKey: true }))).toBe(true);
    expect(isMenuKey(new KeyboardEvent('keydown', { key: 'ContextMenu' }))).toBe(true);
    expect(isMenuKey(new KeyboardEvent('keydown', { key: 'F10' }))).toBe(false);
    expect(isMenuKey(new KeyboardEvent('keydown', { key: 'a', shiftKey: true }))).toBe(false);
  });

  it('anchors at the bottom-left of the element', () => {
    const element = document.createElement('div');
    element.getBoundingClientRect = () => ({ left: 10, bottom: 40 }) as DOMRect;
    expect(menuAnchor(element)).toEqual({ x: 10, y: 40 });
  });
});
