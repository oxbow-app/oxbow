import { mapCursorThroughFormat } from './map-cursor-through-format';

/** Formats `before` as `after` and returns the text with the cursor shown as `|` before and after. */
function map(before: string, after: string): string {
  const offset = before.indexOf('|');
  const plainBefore = before.replace('|', '');
  const mapped = mapCursorThroughFormat(plainBefore, after, offset);
  return after.slice(0, mapped) + '|' + after.slice(mapped);
}

describe('mapCursorThroughFormat', () => {
  it('stays inside a token', () => {
    expect(map('select na|me from t', 'select\n  name\nfrom\n  t')).toBe(
      'select\n  na|me\nfrom\n  t',
    );
  });

  it('stays before a token it was right before, even when it moved to a new line', () => {
    expect(map('select a, |b from t', 'select\n  a,\n  b\nfrom\n  t')).toBe(
      'select\n  a,\n  |b\nfrom\n  t',
    );
  });

  it('stays after a token it was right after', () => {
    expect(map('select a| , b', 'select\n  a,\n  b')).toBe('select\n  a|,\n  b');
  });

  it('goes to the start when it was at the start', () => {
    expect(map('|select 1', 'select\n  1')).toBe('|select\n  1');
  });

  it('goes to the end when it was at the end', () => {
    expect(map('select 1|', 'select\n  1')).toBe('select\n  1|');
  });

  it('keeps leading whitespace out of the count', () => {
    expect(map('\n\n  select| 1', '\n\nselect\n  1')).toBe('\n\nselect|\n  1');
  });

  it('counts astral characters once', () => {
    expect(map("select '🦀'|, 1", "select\n  '🦀',\n  1")).toBe("select\n  '🦀'|,\n  1");
  });

  it('clamps when the text changed more than whitespace', () => {
    expect(mapCursorThroughFormat('abcdef', 'ab', 6)).toBe(2);
    expect(mapCursorThroughFormat('abcdef', 'ab', 3)).toBe(2);
  });
});
