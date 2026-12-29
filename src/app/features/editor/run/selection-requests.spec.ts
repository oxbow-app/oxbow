import { planInsertion } from './plan-insertion';
import { selectionRequests } from './selection-requests';

describe('selectionRequests', () => {
  it('shifts spans from the selection to the document and slices the document', () => {
    const doc = 'SELECT 0;\nSELECT 1; SELECT 2;';
    const from = 10;

    const requests = selectionRequests(doc, from, [
      { start: 0, end: 8 },
      { start: 10, end: 18 },
    ]);

    expect(requests).toEqual([
      { sql: 'SELECT 1', span: { start: 10, end: 18 } },
      { sql: 'SELECT 2', span: { start: 20, end: 28 } },
    ]);
  });

  it('returns nothing for no spans', () => {
    expect(selectionRequests('SELECT 1', 0, [])).toEqual([]);
  });
});

describe('planInsertion', () => {
  it('inserts as is on an empty document or line', () => {
    expect(planInsertion('', '', 'SELECT 1')).toEqual({
      insert: 'SELECT 1',
      span: { start: 0, end: 8 },
    });
    expect(planInsertion('SELECT 0;\n', '', 'SELECT 1').insert).toBe('SELECT 1');
    expect(planInsertion('SELECT 0;\n  ', '\nSELECT 2', 'SELECT 1').insert).toBe('SELECT 1');
  });

  it('starts a new line when code comes before it on the line', () => {
    expect(planInsertion('SELECT 0;', '', 'SELECT 1')).toEqual({
      insert: '\nSELECT 1',
      span: { start: 1, end: 9 },
    });
  });

  it('ends the line when code follows on the line', () => {
    expect(planInsertion('', 'SELECT 2', 'SELECT 1')).toEqual({
      insert: 'SELECT 1\n',
      span: { start: 0, end: 8 },
    });
  });

  it('does both when it lands in the middle of a line', () => {
    expect(planInsertion('a', 'b', 'X').insert).toBe('\nX\n');
  });
});
