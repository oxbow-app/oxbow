import { parseCellInput } from './parse-cell-input';

describe('parseCellInput', () => {
  it('reads a chosen NULL as NULL for every type', () => {
    expect(parseCellInput('text', null, 'text')).toEqual({ ok: true, cell: { type: 'null' } });
    expect(parseCellInput('bool', null, 'bool')).toEqual({ ok: true, cell: { type: 'null' } });
  });

  it('keeps an empty field as an empty string for text and NULL for other types', () => {
    expect(parseCellInput('text', '', 'text')).toEqual({
      ok: true,
      cell: { type: 'text', value: '' },
    });
    expect(parseCellInput('int', '  ', 'int4')).toEqual({ ok: true, cell: { type: 'null' } });
  });

  it('keeps text as typed, spaces included', () => {
    expect(parseCellInput('text', ' a ', 'text')).toEqual({
      ok: true,
      cell: { type: 'text', value: ' a ' },
    });
  });

  it('reads integers, keeping big ones as strings', () => {
    expect(parseCellInput('int', '42', 'int4')).toEqual({
      ok: true,
      cell: { type: 'int', value: 42 },
    });
    expect(parseCellInput('int', '+007', 'int4')).toEqual({
      ok: true,
      cell: { type: 'int', value: 7 },
    });
    expect(parseCellInput('int', '9223372036854775807', 'int8')).toEqual({
      ok: true,
      cell: { type: 'int', value: '9223372036854775807' },
    });
    expect(parseCellInput('int', '1.5', 'int4')).toEqual({
      ok: false,
      message: 'Enter a whole number.',
    });
  });

  it('reads floats and decimals', () => {
    expect(parseCellInput('float', '1e3', 'float8')).toEqual({
      ok: true,
      cell: { type: 'float', value: 1000 },
    });
    expect(parseCellInput('float', 'infinity', 'float8')).toEqual({
      ok: true,
      cell: { type: 'float', value: 'Infinity' },
    });
    expect(parseCellInput('decimal', '1260.35', 'numeric')).toEqual({
      ok: true,
      cell: { type: 'decimal', value: '1260.35' },
    });
    expect(parseCellInput('decimal', '12,5', 'numeric').ok).toBe(false);
  });

  it('reads booleans, bytes, JSON and UUIDs', () => {
    expect(parseCellInput('bool', 'false', 'bool')).toEqual({
      ok: true,
      cell: { type: 'bool', value: false },
    });
    expect(parseCellInput('bytes', '0xDEADbeef', 'bytea')).toEqual({
      ok: true,
      cell: { type: 'bytes', value: 'deadbeef' },
    });
    expect(parseCellInput('bytes', 'abc', 'bytea').ok).toBe(false);
    expect(parseCellInput('json', '{"a":1}', 'jsonb')).toEqual({
      ok: true,
      cell: { type: 'json', value: '{"a":1}' },
    });
    expect(parseCellInput('json', '{a:1}', 'jsonb').ok).toBe(false);
    expect(parseCellInput('uuid', '0B9E4C2A-71D3-4F00-8000-000000000000', 'uuid')).toEqual({
      ok: true,
      cell: { type: 'uuid', value: '0b9e4c2a-71d3-4f00-8000-000000000000' },
    });
    expect(parseCellInput('uuid', 'nope', 'uuid').ok).toBe(false);
  });

  it('passes dates and other types through as text for the server to parse', () => {
    expect(parseCellInput('timestampTz', '2026-10-21 09:00+02', 'timestamptz')).toEqual({
      ok: true,
      cell: { type: 'timestampTz', value: '2026-10-21 09:00+02' },
    });
    expect(parseCellInput('other', '10.0.0.1', 'inet')).toEqual({
      ok: true,
      cell: { type: 'other', value: { typeName: 'inet', text: '10.0.0.1' } },
    });
  });
});
