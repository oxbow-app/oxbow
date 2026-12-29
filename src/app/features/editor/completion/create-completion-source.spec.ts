import { CompletionContext, CompletionResult } from '@codemirror/autocomplete';
import { MySQL, PostgreSQL, sql } from '@codemirror/lang-sql';
import { EditorState } from '@codemirror/state';
import { ColumnMeta } from '@core/ipc/common/column-meta';
import { EngineKind } from '@core/ipc/common/engine-kind';
import { SqlColumnLoader } from '@editor/models/sql-column-loader';
import { SqlSchemaNames } from '@editor/models/sql-schema-names';
import { createCompletionSource } from './create-completion-source';

const NAMES: SqlSchemaNames = {
  defaultSchema: 'public',
  schemas: {
    public: ['orders', 'customers', 'Order Items', 'user'],
    sales: ['invoices'],
  },
};

const column = (name: string, typeName = 'text', isPrimaryKey = false): ColumnMeta => ({
  name,
  typeName,
  nullable: false,
  isPrimaryKey,
});

const COLUMNS: Record<string, ColumnMeta[]> = {
  'public.orders': [
    column('id', 'int4', true),
    column('customer_id', 'int4'),
    column('Total Due', 'numeric'),
  ],
  'public.customers': [column('id', 'int4', true), column('name'), column('order')],
  'sales.invoices': [column('number')],
};

type Run = {
  result: CompletionResult | null;
  labels: string[];
  applied: string[];
  loads: string[];
};

async function complete(
  doc: string,
  options: { engine?: EngineKind; names?: SqlSchemaNames; explicit?: boolean; fail?: boolean } = {},
): Promise<Run> {
  const engine = options.engine ?? 'postgres';
  const pos = doc.indexOf('|');
  const text = doc.replace('|', '');
  const loads: string[] = [];
  const loadColumns: SqlColumnLoader = async (schema, table) => {
    loads.push(`${schema}.${table}`);
    if (options.fail) {
      throw new Error('offline');
    }
    return COLUMNS[`${schema}.${table}`] ?? [];
  };
  const state = EditorState.create({
    doc: text,
    extensions: [sql({ dialect: engine === 'postgres' ? PostgreSQL : MySQL })],
  });
  const source = createCompletionSource({ engine, names: options.names ?? NAMES, loadColumns });
  const result = (await source(
    new CompletionContext(state, pos, options.explicit ?? false),
  )) as CompletionResult | null;
  const options_ = result?.options ?? [];
  return {
    result,
    labels: options_.map((option) => option.label),
    applied: options_.map((option) =>
      typeof option.apply === 'string' ? option.apply : option.label,
    ),
    loads,
  };
}

describe('createCompletionSource', () => {
  it('completes the columns of an aliased table after the alias and a dot', async () => {
    const { labels, loads } = await complete('select o.| from orders o');

    expect(labels).toEqual(['id', 'customer_id', 'Total Due']);
    expect(loads).toEqual(['public.orders']);
  });

  it('completes a JOIN ... AS alias', async () => {
    const { labels } = await complete(
      'select c.| from orders o join customers as c on c.id = o.customer_id',
    );

    expect(labels).toEqual(['id', 'name', 'order']);
  });

  it('filters by what follows the dot via validFor and from', async () => {
    const { result } = await complete('select o.cu| from orders o');

    expect(result?.from).toBe(9);
  });

  it('completes columns after a table name, without an alias', async () => {
    const { labels } = await complete('select orders.| from orders');

    expect(labels).toEqual(['id', 'customer_id', 'Total Due']);
  });

  it('prefers an alias over a table of the same name', async () => {
    const { labels } = await complete('select orders.| from customers orders');

    expect(labels).toEqual(['id', 'name', 'order']);
  });

  it('matches the alias ignoring case', async () => {
    const { labels } = await complete('SELECT C.| FROM customers c');

    expect(labels).toEqual(['id', 'name', 'order']);
  });

  it('completes the tables of a schema after the schema and a dot', async () => {
    const { labels, loads } = await complete('select * from sales.|');

    expect(labels).toEqual(['invoices']);
    expect(loads).toEqual([]);
  });

  it('completes the columns of a schema-qualified table', async () => {
    const { labels } = await complete('select sales.invoices.| from sales.invoices');

    expect(labels).toEqual(['number']);
  });

  it('resolves an alias of a schema-qualified table', async () => {
    const { labels } = await complete('select i.| from sales.invoices i');

    expect(labels).toEqual(['number']);
  });

  it('offers nothing for an unknown qualifier', async () => {
    const { result, loads } = await complete('select zz.| from orders o');

    expect(result).toBeNull();
    expect(loads).toEqual([]);
  });

  it('offers nothing for an alias of a table the catalog does not have', async () => {
    const { result } = await complete('select m.| from missing m');

    expect(result).toBeNull();
  });

  it('inserts PostgreSQL names that need quotes quoted, with double quotes', async () => {
    const { labels, applied } = await complete('select o.| from orders o');

    expect(labels[2]).toBe('Total Due');
    expect(applied[2]).toBe('"Total Due"');
    expect(applied[0]).toBe('id');
  });

  it('inserts MySQL names that need quotes with backticks, and quotes reserved words', async () => {
    const { applied } = await complete('select c.| from customers c', { engine: 'mySql' });

    expect(applied).toEqual(['id', 'name', '`order`']);
  });

  it('keeps the quote in the match when the user typed one', async () => {
    const { labels, result } = await complete('select o."To|" from orders o');

    expect(result?.from).toBe(9);
    expect(labels).toContain('"Total Due"');
  });

  it('replaces the closing quote that auto-closing added', async () => {
    const { result } = await complete('select o."To|" from orders o');

    expect(result?.to).toBe(result!.from + 4);
  });

  it('offers the tables, quoted when needed, and the schema names on a bare word', async () => {
    const { labels, applied } = await complete('select * from |', { explicit: true });

    expect(labels).toEqual(['orders', 'customers', 'Order Items', 'user', 'sales']);
    expect(applied).toContain('"Order Items"');
    expect(applied).toContain('"user"');
  });

  it('offers the columns of the statement tables when a word is being typed', async () => {
    const { labels } = await complete('select cust| from orders o');

    expect(labels.slice(0, 3)).toEqual(['id', 'customer_id', 'Total Due']);
    expect(labels).toContain('orders');
  });

  it('does not open on a space unless asked', async () => {
    expect((await complete('select |')).result).toBeNull();
    expect((await complete('select |', { explicit: true })).result).not.toBeNull();
  });

  it('stays quiet inside strings and comments', async () => {
    expect((await complete("select 'o.| from orders o'")).result).toBeNull();
    expect((await complete('select 1 -- o.|\nfrom orders o')).result).toBeNull();
    expect((await complete('select /* o.| */ 1 from orders o')).result).toBeNull();
  });

  it('offers nothing when the columns cannot be loaded', async () => {
    const { result } = await complete('select o.| from orders o', { fail: true });

    expect(result).toBeNull();
  });

  it('offers nothing without a loaded catalog', async () => {
    const state = EditorState.create({ doc: 'select o.', extensions: [sql()] });
    const source = createCompletionSource({
      engine: 'postgres',
      names: undefined,
      loadColumns: undefined,
    });

    expect(await source(new CompletionContext(state, 9, false))).toBeNull();
  });

  it('finds a table of a non-default schema when only one schema has it', async () => {
    const { labels } = await complete('select i.| from invoices i');

    expect(labels).toEqual(['number']);
  });

  it('completes in the second statement using its own aliases', async () => {
    const { labels } = await complete('select * from customers o;\nselect o.| from orders o');

    expect(labels).toEqual(['id', 'customer_id', 'Total Due']);
  });
});
