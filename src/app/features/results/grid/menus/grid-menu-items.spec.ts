import { NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { cellMenuItems } from '@results/grid/menus/cell-menu-items';
import { headerMenuItems } from '@results/grid/menus/header-menu-items';

const labels = (items: readonly NativeMenuItem[]) =>
  items.map((item) => (item.kind === 'item' ? item.text : item.kind));
const find = (items: readonly NativeMenuItem[], text: string) =>
  items.find((item) => item.kind === 'item' && item.text === text);

const noop = () => undefined;
const cellActions = {
  copy: noop,
  copyWithHeaders: noop,
  copyAsCsv: noop,
  copyAsInsert: noop,
  setNull: noop,
  setDefault: noop,
  deleteRows: noop,
};

describe('cellMenuItems', () => {
  const editable = {
    editable: true,
    canCopyAsInsert: false,
    selectedRows: 1,
    canSetNull: true,
    canSetDefault: false,
  };

  it('only copies in a read-only grid', () => {
    expect(labels(cellMenuItems({ ...editable, editable: false }, cellActions))).toEqual([
      'Copy',
      'Copy with Headers',
      'Copy as CSV',
    ]);
  });

  it('offers Copy as INSERT when the grid knows its table', () => {
    const items = cellMenuItems(
      { ...editable, editable: false, canCopyAsInsert: true },
      cellActions,
    );
    expect(labels(items)).toEqual(['Copy', 'Copy with Headers', 'Copy as CSV', 'Copy as INSERT']);
  });

  it('adds the edit commands in an editable grid', () => {
    expect(labels(cellMenuItems(editable, cellActions))).toEqual([
      'Copy',
      'Copy with Headers',
      'Copy as CSV',
      'separator',
      'Set to NULL',
      'Set to Default',
      'separator',
      'Delete Row',
    ]);
  });

  it('enables the edit commands by what the selection allows', () => {
    const items = cellMenuItems({ ...editable, canSetNull: false, selectedRows: 3 }, cellActions);
    expect(find(items, 'Set to NULL')).toMatchObject({ enabled: false });
    expect(find(items, 'Set to Default')).toMatchObject({ enabled: false });
    expect(find(items, 'Delete Rows')).toBeDefined();

    const inserted = cellMenuItems({ ...editable, canSetDefault: true }, cellActions);
    expect(find(inserted, 'Set to Default')).toMatchObject({ enabled: true });
  });

  it('runs the grid command of the chosen item', () => {
    const copyAsCsv = vi.fn();
    const items = cellMenuItems(editable, { ...cellActions, copyAsCsv });
    const item = find(items, 'Copy as CSV');
    if (item?.kind === 'item') {
      item.choose();
    }
    expect(copyAsCsv).toHaveBeenCalledOnce();
  });
});

describe('headerMenuItems', () => {
  const layoutActions = {
    hide: vi.fn(),
    showAll: vi.fn(),
    pin: vi.fn(),
    unpin: vi.fn(),
    findColumn: vi.fn(),
  };
  const actions = { copyName: noop, sortBy: vi.fn(), ...layoutActions };
  const plain = {
    column: 'id',
    sort: null,
    sortEnabled: true,
    canHide: true,
    hasHidden: false,
    canPin: true,
    pinned: false,
  };
  const LAYOUT_ITEMS = [
    'separator',
    'Hide Column',
    'Show All Columns',
    'Pin Column',
    'separator',
    'Find Column…',
  ];

  it('copies the name and lays out the columns when the grid cannot sort', () => {
    expect(labels(headerMenuItems(plain, actions))).toEqual(['Copy Column Name', ...LAYOUT_ITEMS]);
  });

  it('sorts by the column alone, or clears the sort', () => {
    const items = headerMenuItems(
      { ...plain, sort: [{ column: 'name', direction: 'asc' }] },
      actions,
    );
    expect(labels(items)).toEqual([
      'Copy Column Name',
      'separator',
      'Sort Ascending',
      'Sort Descending',
      'Clear Sort',
      ...LAYOUT_ITEMS,
    ]);
    for (const text of ['Sort Ascending', 'Sort Descending', 'Clear Sort']) {
      const item = find(items, text);
      if (item?.kind === 'item') {
        item.choose();
      }
    }
    expect(actions.sortBy.mock.calls).toEqual([
      [[{ column: 'id', direction: 'asc' }]],
      [[{ column: 'id', direction: 'desc' }]],
      [[]],
    ]);
  });

  it('disables sorting while edits are pending, and Clear Sort without a sort', () => {
    const pending = headerMenuItems({ ...plain, sort: [], sortEnabled: false }, actions);
    expect(find(pending, 'Sort Ascending')).toMatchObject({ enabled: false });
    const none = headerMenuItems({ ...plain, sort: [] }, actions);
    expect(find(none, 'Sort Ascending')).toMatchObject({ enabled: true });
    expect(find(none, 'Clear Sort')).toMatchObject({ enabled: false });
  });

  it('enables hiding and showing by what the layout allows', () => {
    const last = headerMenuItems({ ...plain, canHide: false, hasHidden: true }, actions);

    expect(find(last, 'Hide Column')).toMatchObject({ enabled: false });
    expect(find(last, 'Show All Columns')).toMatchObject({ enabled: true });
  });

  it('offers to unpin a pinned column, and no pinning when transposed', () => {
    const pinned = headerMenuItems({ ...plain, pinned: true }, actions);
    const transposed = headerMenuItems({ ...plain, canPin: false }, actions);

    const unpin = find(pinned, 'Unpin Column');
    if (unpin?.kind === 'item') {
      unpin.choose();
    }
    expect(layoutActions.unpin).toHaveBeenCalled();
    expect(find(pinned, 'Pin Column')).toBeUndefined();
    expect(find(transposed, 'Pin Column')).toMatchObject({ enabled: false });
  });
});
