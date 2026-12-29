import { ColumnMeta } from '@core/ipc/common/column-meta';
import { acceptSuggestion, conditionSuggestions } from './condition-suggestions';

const columns: ColumnMeta[] = [
  { name: 'total', typeName: 'numeric', nullable: true, isPrimaryKey: false },
  { name: 'id', typeName: 'int4', nullable: false, isPrimaryKey: true },
];

describe('conditionSuggestions', () => {
  it('suggests nothing for an empty word unless asked, and the primary key first when asked', () => {
    expect(conditionSuggestions('postgres', columns, 'id = 1 ', 7)).toBeNull();
    expect(conditionSuggestions('postgres', columns, '', 0, true)?.items.slice(0, 2).map((item) => item.label)).toEqual([
      'id',
      'total',
    ]);
  });

  it('replaces the whole word around the caret', () => {
    const suggestions = conditionSuggestions('postgres', columns, 'tot > 1', 2)!;

    expect(suggestions).toMatchObject({ from: 0, to: 3 });
    expect(acceptSuggestion('tot > 1', suggestions, suggestions.items[0])).toEqual({ text: 'total > 1', caret: 5 });
  });

  it('inserts a snippet without its placeholders, the caret at the first one', () => {
    const suggestions = conditionSuggestions('postgres', columns, 'id betw', 7)!;
    const between = suggestions.items.find((item) => item.label === 'BETWEEN')!;

    expect(acceptSuggestion('id betw', suggestions, between)).toEqual({ text: 'id BETWEEN  AND ', caret: 11 });
  });

  it('suggests nothing inside a string literal, nor a word already complete', () => {
    expect(conditionSuggestions('postgres', columns, "name = 'to", 10)).toBeNull();
    expect(conditionSuggestions('postgres', columns, 'total', 5)).toBeNull();
  });

  it('offers engine-specific keywords', () => {
    const labels = (engine: 'postgres' | 'mySql') =>
      conditionSuggestions(engine, [], 'x il', 4)?.items.map((item) => item.label) ?? [];
    expect(labels('postgres')).toContain('ILIKE');
    expect(labels('mySql')).not.toContain('ILIKE');
  });
});
