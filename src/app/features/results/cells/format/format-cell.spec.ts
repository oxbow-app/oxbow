import { Cell } from '@core/ipc/common/cell';
import { formatCell } from '@results/cells/format/format-cell';

describe('formatCell', () => {
  const cases: [string, Cell, string, string][] = [
    ['NULL', { type: 'null' }, 'NULL', 'null'],
    ['true', { type: 'bool', value: true }, 'true', 'bool'],
    ['false', { type: 'bool', value: false }, 'false', 'bool'],
    ['a safe int', { type: 'int', value: 42 }, '42', 'number'],
    [
      'an int that arrived as a string',
      { type: 'int', value: '9223372036854775807' },
      '9223372036854775807',
      'number',
    ],
    ['a float', { type: 'float', value: 1.5 }, '1.5', 'number'],
    ['NaN', { type: 'float', value: 'NaN' }, 'NaN', 'number'],
    ['a decimal', { type: 'decimal', value: '1260.35' }, '1260.35', 'number'],
    [
      'a uuid',
      { type: 'uuid', value: '0b9e4c2a-71d3-4f00-8000-000000000000' },
      '0b9e4c2a-71d3-4f00-8000-000000000000',
      'uuid',
    ],
    ['a date', { type: 'date', value: '2026-10-21' }, '2026-10-21', 'date'],
    ['a time', { type: 'time', value: '09:14:07.25' }, '09:14:07.25', 'date'],
    [
      'a timestamp',
      { type: 'timestamp', value: '2026-10-21 09:14:07' },
      '2026-10-21 09:14:07',
      'date',
    ],
    [
      'a timestamptz',
      { type: 'timestampTz', value: '2026-10-21 09:14:07+00' },
      '2026-10-21 09:14:07+00',
      'date',
    ],
    ['short bytes', { type: 'bytes', value: '89504e47' }, '0x89504e47', 'bytes'],
    ['empty bytes', { type: 'bytes', value: '' }, '0x', 'bytes'],
    ['text', { type: 'text', value: 'Lucía' }, 'Lucía', 'text'],
    ['an empty string', { type: 'text', value: '' }, '', 'text'],
    [
      'an array',
      {
        type: 'array',
        value: [{ type: 'int', value: 1 }, { type: 'null' }, { type: 'text', value: 'a b' }],
      },
      '{1,NULL,"a b"}',
      'other',
    ],
    [
      'another type',
      { type: 'other', value: { typeName: 'inet', text: '10.0.0.1' } },
      '10.0.0.1',
      'other',
    ],
  ];

  it.each(cases)('shows %s', (_, cell, text, tone) => {
    expect(formatCell(cell)).toEqual({ text, tone });
  });

  it('shows an unset value of an inserted row as DEFAULT', () => {
    expect(formatCell(undefined)).toEqual({ text: 'DEFAULT', tone: 'default' });
  });

  it('keeps NULL apart from the text "NULL"', () => {
    expect(formatCell({ type: 'text', value: 'NULL' }).tone).toBe('text');
  });

  it('cuts long bytes to a hex preview with the size', () => {
    const hex = 'ab'.repeat(1000);
    expect(formatCell({ type: 'bytes', value: hex }).text).toBe(
      `0x${'ab'.repeat(16)}… (1,000 bytes)`,
    );
  });

  it('folds JSON onto one line and cuts it', () => {
    const pretty = `{\n  "a": 1,\n  "b": "${'x'.repeat(400)}"\n}`;
    const { text, tone } = formatCell({ type: 'json', value: pretty });
    expect(tone).toBe('json');
    expect(text.startsWith('{ "a": 1, "b": "xxx')).toBe(true);
    expect(text.endsWith('…')).toBe(true);
    expect(text.length).toBe(201);
  });

  it('cuts a long JSON document and a long array, folding only their start', () => {
    const json = formatCell({
      type: 'json',
      value: `{\n  "items": [${'1,\n    '.repeat(5000)}1]\n}`,
    });
    expect(json.text.startsWith('{ "items": [1, 1,')).toBe(true);
    expect(json.text.endsWith('…')).toBe(true);
    expect(json.text.length).toBe(201);

    const items: Cell[] = Array.from({ length: 10_000 }, (_, value) => ({ type: 'int', value }));
    const array = formatCell({ type: 'array', value: items });
    expect(array.text.startsWith('{0,1,2,')).toBe(true);
    expect(array.text.length).toBe(201);
  });

  it('shows newlines in text as ↵', () => {
    expect(formatCell({ type: 'text', value: 'one\ntwo\r\nthree' }).text).toBe('one↵two↵three');
  });
});
