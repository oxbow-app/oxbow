import { prettyJson } from './pretty-json';

describe('prettyJson', () => {
  it('indents objects and arrays by two spaces', () => {
    expect(prettyJson('{"a":1,"b":[true,null]}')).toBe(
      '{\n  "a": 1,\n  "b": [\n    true,\n    null\n  ]\n}',
    );
  });

  it('keeps whitespace and escaped quotes inside strings', () => {
    expect(prettyJson('{ "say": "a \\" b  c" }')).toBe('{\n  "say": "a \\" b  c"\n}');
  });

  it('leaves text alone when parsing would lose something', () => {
    expect(prettyJson('{"id":9007199254740993}')).toBe('{"id":9007199254740993}');
    expect(prettyJson('{"a":1,"a":2}')).toBe('{"a":1,"a":2}');
    expect(prettyJson('[1.0]')).toBe('[1.0]');
  });

  it('leaves text that is not JSON alone', () => {
    expect(prettyJson('{oops')).toBe('{oops');
  });
});
