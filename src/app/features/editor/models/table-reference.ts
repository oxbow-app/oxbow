/** A table a statement reads from, as the SQL names it: `FROM sales.orders AS o` is `{ schema: 'sales', table: 'orders', alias: 'o' }`. */
export type TableReference = {
  schema: string | undefined;
  table: string;
  alias: string | undefined;
};
