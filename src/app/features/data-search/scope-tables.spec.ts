import { SchemaTree } from '@core/ipc/sessions/schema/schema-tree';
import { scopeTables } from './scope-tables';

describe('scopeTables', () => {
  const tree: SchemaTree = {
    schemas: [
      {
        name: 'public',
        tables: [
          { name: 'Customers', kind: 'table' },
          { name: 'orders', kind: 'table' },
          { name: 'customer_totals', kind: 'view' },
        ],
      },
      { name: 'audit', tables: [{ name: 'customer_log', kind: 'table' }] },
    ],
  };

  it('covers every table of every schema, without views', () => {
    expect(scopeTables(tree, '', '')).toEqual([
      { schema: 'public', table: 'Customers' },
      { schema: 'public', table: 'orders' },
      { schema: 'audit', table: 'customer_log' },
    ]);
  });

  it('keeps one schema and the tables whose name contains the filter, ignoring case', () => {
    expect(scopeTables(tree, 'public', ' CUSTOMER ')).toEqual([
      { schema: 'public', table: 'Customers' },
    ]);
  });
});
