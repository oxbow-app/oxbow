import { isOnlyPrimaryModifier } from '@shared/platform/is-only-primary-modifier';

describe('isOnlyPrimaryModifier', () => {
  it('is ⌘ alone on macOS', () => {
    expect(
      isOnlyPrimaryModifier(new KeyboardEvent('keydown', { key: 't', metaKey: true }), 'macos'),
    ).toBe(true);
    expect(
      isOnlyPrimaryModifier(new KeyboardEvent('keydown', { key: 't', ctrlKey: true }), 'macos'),
    ).toBe(false);
    expect(
      isOnlyPrimaryModifier(
        new KeyboardEvent('keydown', { key: 't', metaKey: true, ctrlKey: true }),
        'macos',
      ),
    ).toBe(false);
  });

  it('is Ctrl alone on Windows and Linux', () => {
    expect(
      isOnlyPrimaryModifier(new KeyboardEvent('keydown', { key: 't', ctrlKey: true }), 'windows'),
    ).toBe(true);
    expect(
      isOnlyPrimaryModifier(new KeyboardEvent('keydown', { key: 't', metaKey: true }), 'linux'),
    ).toBe(false);
    expect(
      isOnlyPrimaryModifier(
        new KeyboardEvent('keydown', { key: 't', ctrlKey: true, shiftKey: true }),
        'windows',
      ),
    ).toBe(false);
  });
});
