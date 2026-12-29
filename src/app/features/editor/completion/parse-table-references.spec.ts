import { EngineKind } from '@core/ipc/common/engine-kind';
import { TableReference } from '@editor/models/table-reference';
import { parseTableReferences } from './parse-table-references';

/** Parses `sql` with the cursor at the `|` marker (or at the end when there is none). */
function refs(sql: string, engine: EngineKind = 'postgres'): TableReference[] {
  const cursor = sql.indexOf('|');
  const text = sql.replace('|', '');
  return parseTableReferences(engine, text, cursor === -1 ? text.length : cursor);
}

const ref = (table: string, alias?: string, schema?: string): TableReference => ({
  schema,
  table,
  alias,
});

describe('parseTableReferences', () => {
  it('reads a bare alias after FROM', () => {
    expect(refs('SELECT o.| FROM orders o')).toEqual([ref('orders', 'o')]);
  });

  it('reads AS aliases on FROM and JOIN', () => {
    expect(refs('select * from orders as o join customers AS c on c.id = o.customer_id')).toEqual([
      ref('orders', 'o'),
      ref('customers', 'c'),
    ]);
  });

  it('is case-insensitive about keywords', () => {
    expect(refs('SeLeCt 1 FrOm orders O JoIn customers C')).toEqual([
      ref('orders', 'O'),
      ref('customers', 'C'),
    ]);
  });

  it('does not take a clause keyword for an alias', () => {
    expect(refs('select * from orders where id = 1')).toEqual([ref('orders')]);
    expect(refs('select * from orders order by id')).toEqual([ref('orders')]);
    expect(refs('select * from orders left join customers on true')).toEqual([
      ref('orders'),
      ref('customers'),
    ]);
    expect(refs('select * from a inner join b using (id)')).toEqual([ref('a'), ref('b')]);
    expect(refs('select * from a natural join b limit 1')).toEqual([ref('a'), ref('b')]);
  });

  it('reads comma-separated tables', () => {
    expect(refs('select * from orders o, customers c, items where 1=1')).toEqual([
      ref('orders', 'o'),
      ref('customers', 'c'),
      ref('items'),
    ]);
  });

  it('reads schema-qualified names', () => {
    expect(refs('select * from sales.orders o join public.customers as c on true')).toEqual([
      ref('orders', 'o', 'sales'),
      ref('customers', 'c', 'public'),
    ]);
  });

  it('keeps the last two parts of a three-part name', () => {
    expect(refs('select * from db.sales.orders o')).toEqual([ref('orders', 'o', 'sales')]);
  });

  it('unquotes quoted names in PostgreSQL', () => {
    expect(refs('select * from "Sales"."My Orders" "o 1" join "x""y" z')).toEqual([
      ref('My Orders', 'o 1', 'Sales'),
      ref('x"y', 'z'),
    ]);
  });

  it('unquotes backtick names in MySQL', () => {
    expect(refs('select * from `shop`.`order items` `oi`', 'mySql')).toEqual([
      ref('order items', 'oi', 'shop'),
    ]);
  });

  it('ignores FROM and JOIN inside comments and strings', () => {
    const sql = "select 'from fake f' -- from line_comment lc\n, 1 /* join block b */ from real r";
    expect(refs(sql)).toEqual([ref('real', 'r')]);
  });

  it('ignores a PostgreSQL dollar-quoted string', () => {
    expect(refs('select $$ from fake f; $$ from real r')).toEqual([ref('real', 'r')]);
    expect(refs('select $tag$ join a b $tag$ from real r')).toEqual([ref('real', 'r')]);
  });

  it('treats # as a comment in MySQL only', () => {
    expect(refs('select 1 # from fake f\nfrom real r', 'mySql')).toEqual([ref('real', 'r')]);
  });

  it('skips subqueries and functions but keeps the tables inside the subquery', () => {
    const found = refs(
      'select * from (select * from inner_t i) sub join generate_series(1, 3) n on true',
    );
    expect(found).toEqual([ref('inner_t', 'i')]);
  });

  it('does not let a subquery alias swallow the next keyword', () => {
    expect(refs('select * from (select 1) where true')).toEqual([]);
  });

  it('only sees the statement the cursor is in', () => {
    const sql = 'select * from first_t a;\nselect | from second_t b;\nselect * from third_t c';
    expect(refs(sql)).toEqual([ref('second_t', 'b')]);
  });

  it('counts the cursor at the semicolon as inside the statement', () => {
    expect(refs('select * from t x|; select * from u y')).toEqual([ref('t', 'x')]);
  });

  it('reads UPDATE and INSERT INTO targets', () => {
    expect(refs('update orders o set total = 1 where o.id = 2')).toEqual([ref('orders', 'o')]);
    expect(refs('insert into audit.log (a, b) values (1, 2)')).toEqual([
      ref('log', undefined, 'audit'),
    ]);
  });

  it('does not read FOR UPDATE, ON CONFLICT DO UPDATE or IS DISTINCT FROM as table lists', () => {
    expect(refs('select * from t x for update of x')).toEqual([ref('t', 'x')]);
    expect(refs('insert into t (a) values (1) on conflict (a) do update set a = 2')).toEqual([
      ref('t'),
    ]);
    expect(refs('select * from t where a is distinct from b')).toEqual([ref('t')]);
  });

  it('skips a column list after the alias', () => {
    expect(refs('select * from t as x (a, b) join u v on true')).toEqual([
      ref('t', 'x'),
      ref('u', 'v'),
    ]);
  });

  it('handles an unfinished statement', () => {
    expect(refs('select * from ')).toEqual([]);
    expect(refs('select * from orders o join ')).toEqual([ref('orders', 'o')]);
    expect(refs("select * from orders where name = 'unterminated from x y")).toEqual([
      ref('orders'),
    ]);
  });

  it('treats double quotes as strings in MySQL', () => {
    expect(refs('select "from x y" from t', 'mySql')).toEqual([ref('t')]);
  });

  it('handles ONLY and LATERAL', () => {
    expect(refs('select * from only parent p')).toEqual([ref('parent', 'p')]);
    expect(refs('select * from a x, lateral (select 1) l')).toEqual([ref('a', 'x')]);
  });
});
