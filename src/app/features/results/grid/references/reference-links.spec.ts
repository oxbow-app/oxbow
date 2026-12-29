import { ColumnSource } from '@core/ipc/sessions/run/column-source';
import { referenceLinks } from '@results/grid/references/reference-links';
import { TableReferences } from '@results/grid/references/models/table-references';
import { ForeignKey } from '@structure/ipc/table-structure';

function fk(
  table: string,
  columns: string[],
  referencedTable: string,
  referencedColumns: string[],
): ForeignKey {
  return {
    name: `${table}_${columns.join('_')}_fkey`,
    schema: 'public',
    table,
    columns,
    referencedSchema: 'public',
    referencedTable,
    referencedColumns,
    onUpdate: 'noAction',
    onDelete: 'noAction',
  };
}

const from = (table: string, column: string): ColumnSource => ({ schema: 'public', table, column });

const ORDER_CUSTOMER = fk('orders', ['customer_id'], 'customers', ['id']);
const ORDER_TENANT = fk('orders', ['tenant_id', 'customer_id'], 'tenants', ['tenant', 'id']);
const LINE_ORDER = fk('order_lines', ['order_id'], 'orders', ['id']);

const ORDERS: TableReferences = {
  schema: 'public',
  table: 'orders',
  outgoing: [ORDER_CUSTOMER, ORDER_TENANT],
  incoming: [LINE_ORDER],
};
const CUSTOMERS: TableReferences = {
  schema: 'public',
  table: 'customers',
  outgoing: [],
  incoming: [ORDER_CUSTOMER],
};

describe('referenceLinks', () => {
  it('places a foreign key on the column that reads it, in a join of two tables', () => {
    const sources = [
      from('orders', 'id'),
      null,
      from('customers', 'name'),
      from('orders', 'customer_id'),
    ];

    const links = referenceLinks(sources, [ORDERS, CUSTOMERS]);

    expect(links.outgoing).toEqual([
      {
        table: { schema: 'public', table: 'customers' },
        columns: ['customer_id'],
        key: [{ col: 3, column: 'id' }],
      },
    ]);
  });

  it('leaves out a composite key with a column missing from the result', () => {
    const links = referenceLinks([from('orders', 'customer_id')], [ORDERS]);

    expect(links.outgoing.map((link) => link.table.table)).toEqual(['customers']);
  });

  it('follows the rows pointing back when the referenced columns are in the result', () => {
    const links = referenceLinks([from('orders', 'id')], [ORDERS]);

    expect(links.incoming).toEqual([
      {
        table: { schema: 'public', table: 'order_lines' },
        columns: ['order_id'],
        key: [{ col: 0, column: 'order_id' }],
      },
    ]);
  });

  it('ignores a column of the same name read from another table', () => {
    const links = referenceLinks([from('invoices', 'customer_id')], [ORDERS]);

    expect(links.outgoing).toEqual([]);
  });
});
