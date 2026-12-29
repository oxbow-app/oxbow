import { NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { Cell } from '@core/ipc/common/cell';
import { referenceMenuItems } from '@results/grid/references/reference-menu-items';
import { RowsRequest } from '@results/grid/references/models/row-references';
import { referenceLinks } from '@results/grid/references/reference-links';
import { ForeignKey } from '@structure/ipc/table-structure';

const int = (value: number): Cell => ({ type: 'int', value });
const NULL: Cell = { type: 'null' };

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

const SOURCES = ['id', 'tenant_id', 'customer_id', 'note'].map((column) => ({
  schema: 'public',
  table: 'orders',
  column,
}));

type Keys = { outgoing: ForeignKey[]; incoming: ForeignKey[] };
const TO_CUSTOMER = fk('orders', ['tenant_id', 'customer_id'], 'customers', ['tenant', 'id']);
const FROM_LINES = fk('order_lines', ['order_id'], 'orders', ['id']);

const texts = (items: readonly NativeMenuItem[]): unknown[] =>
  items.map((item) => {
    if (item.kind === 'submenu') {
      return { [item.text]: texts(item.items) };
    }
    return item.kind === 'item' ? item.text : item.kind;
  });

describe('referenceMenuItems', () => {
  let opened: RowsRequest[];
  const items = (keys: Keys, values: Cell[], col: number) =>
    referenceMenuItems(
      referenceLinks(SOURCES, [{ schema: 'public', table: 'orders', ...keys }]),
      { values, col },
      (request) => opened.push(request),
    );
  const choose = (item: NativeMenuItem | undefined) => {
    if (item?.kind === 'item') {
      item.choose();
    }
  };

  beforeEach(() => (opened = []));

  it('opens the row a composite foreign key points at', () => {
    const menu = items(
      { outgoing: [TO_CUSTOMER], incoming: [] },
      [int(1), int(3), int(9), NULL],
      2,
    );

    expect(texts(menu)).toEqual(['separator', 'Open Referenced Row']);
    choose(menu[1]);
    expect(opened).toEqual([
      {
        table: { schema: 'public', table: 'customers' },
        key: [
          ['tenant', int(3)],
          ['id', int(9)],
        ],
      },
    ]);
  });

  it('offers nothing on a column outside every foreign key', () => {
    expect(
      items({ outgoing: [TO_CUSTOMER], incoming: [] }, [int(1), int(3), int(9), NULL], 3),
    ).toEqual([]);
  });

  it('disables the item while a key value is NULL', () => {
    const menu = items({ outgoing: [TO_CUSTOMER], incoming: [] }, [int(1), NULL, int(9), NULL], 2);

    expect(menu[1]).toMatchObject({ enabled: false });
  });

  it('shows the rows referencing this one from any cell', () => {
    const menu = items({ outgoing: [], incoming: [FROM_LINES] }, [int(7), int(3), int(9), NULL], 3);

    expect(texts(menu)).toEqual(['separator', { 'Show Referencing Rows': ['order_lines'] }]);
    const submenu = menu[1];
    choose(submenu.kind === 'submenu' ? submenu.items[0] : undefined);
    expect(opened).toEqual([
      { table: { schema: 'public', table: 'order_lines' }, key: [['order_id', int(7)]] },
    ]);
  });

  it('names the columns when two foreign keys come from the same table', () => {
    const shipping = fk('shipments', ['from_order'], 'orders', ['id']);
    const returns = fk('shipments', ['to_order'], 'orders', ['id']);
    const menu = items({ outgoing: [], incoming: [shipping, returns] }, [int(7)], 0);

    expect(texts(menu)).toEqual([
      'separator',
      { 'Show Referencing Rows': ['shipments (from_order)', 'shipments (to_order)'] },
    ]);
  });
});
