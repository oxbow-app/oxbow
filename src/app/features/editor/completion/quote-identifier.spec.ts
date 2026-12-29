import { formatIdentifier, needsQuotes, quoteIdentifier } from './quote-identifier';

describe('quoting identifiers', () => {
  it('quotes with double quotes in PostgreSQL and backticks in MySQL', () => {
    expect(quoteIdentifier('postgres', 'My Table')).toBe('"My Table"');
    expect(quoteIdentifier('mySql', 'My Table')).toBe('`My Table`');
  });

  it('doubles the quote character inside the name', () => {
    expect(quoteIdentifier('postgres', 'a"b')).toBe('"a""b"');
    expect(quoteIdentifier('mySql', 'a`b')).toBe('`a``b`');
  });

  it('leaves plain lowercase names alone', () => {
    expect(formatIdentifier('postgres', 'order_items')).toBe('order_items');
    expect(formatIdentifier('mySql', 'order_items')).toBe('order_items');
  });

  it('quotes PostgreSQL names with capitals, because unquoted ones fold to lowercase', () => {
    expect(needsQuotes('postgres', 'OrderItems')).toBe(true);
    expect(needsQuotes('mySql', 'OrderItems')).toBe(false);
  });

  it('quotes names with spaces, dashes or a leading digit', () => {
    for (const engine of ['postgres', 'mySql'] as const) {
      expect(needsQuotes(engine, 'order items')).toBe(true);
      expect(needsQuotes(engine, 'order-items')).toBe(true);
      expect(needsQuotes(engine, '1st')).toBe(true);
      expect(needsQuotes(engine, '')).toBe(true);
    }
  });

  it('quotes reserved words in either case', () => {
    expect(formatIdentifier('postgres', 'user')).toBe('"user"');
    expect(formatIdentifier('mySql', 'order')).toBe('`order`');
    expect(formatIdentifier('mySql', 'Group')).toBe('`Group`');
  });

  it('quotes MySQL-only reserved words, which are common column names, only in MySQL', () => {
    for (const name of ['rank', 'range', 'rows', 'condition', 'interval', 'change', 'Delete']) {
      expect(needsQuotes('mySql', name), name).toBe(true);
    }
    expect(formatIdentifier('postgres', 'rank')).toBe('rank');
    expect(formatIdentifier('mySql', 'status')).toBe('status');
  });
});
