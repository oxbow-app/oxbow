import { tableLinkAt } from '@editor/links/table-link-at';
import { SqlSchemaNames } from '@editor/models/sql-schema-names';

const NAMES: SqlSchemaNames = {
  defaultSchema: 'public',
  schemas: { public: ['orders', 'Users'], sales: ['invoices'] },
};

describe('tableLinkAt', () => {
  it('links a table name to its real name in the default schema', () => {
    const sql = 'select * from ORDERS o';

    expect(tableLinkAt('postgres', sql, sql.indexOf('ORDERS') + 2, NAMES)).toEqual({
      schema: 'public',
      table: 'orders',
      from: 14,
      to: 20,
    });
  });

  it('links a qualified name as a whole, schema included', () => {
    const sql = 'select * from sales.invoices';

    expect(tableLinkAt('postgres', sql, sql.indexOf('invoices'), NAMES)).toEqual({
      schema: 'sales',
      table: 'invoices',
      from: 14,
      to: 28,
    });
  });

  it('links a quoted name', () => {
    const sql = 'select * from "Users"';

    expect(tableLinkAt('postgres', sql, sql.indexOf('Users'), NAMES)?.table).toBe('Users');
  });

  it('does not link a qualifier, a string, a comment or a name that is no table', () => {
    const sql = "select orders.id, 'orders' from x -- orders\n";

    expect(tableLinkAt('postgres', sql, sql.indexOf('orders'), NAMES)).toBeUndefined();
    expect(tableLinkAt('postgres', sql, sql.indexOf("'orders'") + 1, NAMES)).toBeUndefined();
    expect(tableLinkAt('postgres', sql, sql.lastIndexOf('orders'), NAMES)).toBeUndefined();
    expect(tableLinkAt('postgres', sql, sql.indexOf('x'), NAMES)).toBeUndefined();
  });

  it('reads MySQL backtick names', () => {
    const sql = 'select * from `orders`';

    expect(tableLinkAt('mySql', sql, sql.indexOf('orders'), NAMES)?.table).toBe('orders');
  });
});
