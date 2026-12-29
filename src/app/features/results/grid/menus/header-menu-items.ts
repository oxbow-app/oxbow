import { SortKey } from '@core/ipc/common/sort-key';
import { NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';

/** What the header menu needs to know about the column, the grid's sort and its column layout. */
export type HeaderMenuState = {
  column: string;
  /** The sort the rows came in, or `null` when the grid cannot sort (query results). */
  sort: readonly SortKey[] | null;
  /** Sorting reloads the page, so it waits while edits are pending. */
  sortEnabled: boolean;
  /** The column is shown and is not the last one shown. */
  canHide: boolean;
  /** Some column is hidden, so Show All Columns has something to show. */
  hasHidden: boolean;
  /** Pinning applies: the grid is not transposed. */
  canPin: boolean;
  /** The column is pinned, so the menu offers to unpin it instead. */
  pinned: boolean;
};

/** The grid commands the header menu runs. */
export type HeaderMenuActions = {
  copyName: () => void;
  /** The sort to ask the owner for; an empty one clears it. */
  sortBy: (sort: SortKey[]) => void;
  hide: () => void;
  showAll: () => void;
  pin: () => void;
  unpin: () => void;
  findColumn: () => void;
};

/**
 * The native menu of a right-click on a column header: its name, sorting where the grid can sort, hiding and
 * pinning columns, and finding one.
 */
export function headerMenuItems(
  state: HeaderMenuState,
  actions: HeaderMenuActions,
): NativeMenuItem[] {
  return [
    { kind: 'item', text: 'Copy Column Name', choose: actions.copyName },
    ...sortItems(state, actions),
    { kind: 'separator' },
    { kind: 'item', text: 'Hide Column', enabled: state.canHide, choose: actions.hide },
    {
      kind: 'item',
      text: 'Show All Columns',
      enabled: state.hasHidden,
      choose: actions.showAll,
    },
    state.pinned
      ? { kind: 'item', text: 'Unpin Column', choose: actions.unpin }
      : { kind: 'item', text: 'Pin Column', enabled: state.canPin, choose: actions.pin },
    { kind: 'separator' },
    { kind: 'item', text: 'Find Column…', choose: actions.findColumn },
  ];
}

function sortItems(state: HeaderMenuState, actions: HeaderMenuActions): NativeMenuItem[] {
  if (state.sort === null) {
    return [];
  }
  const { column } = state;
  return [
    { kind: 'separator' },
    {
      kind: 'item',
      text: 'Sort Ascending',
      enabled: state.sortEnabled,
      choose: () => actions.sortBy([{ column, direction: 'asc' }]),
    },
    {
      kind: 'item',
      text: 'Sort Descending',
      enabled: state.sortEnabled,
      choose: () => actions.sortBy([{ column, direction: 'desc' }]),
    },
    {
      kind: 'item',
      text: 'Clear Sort',
      enabled: state.sortEnabled && state.sort.length > 0,
      choose: () => actions.sortBy([]),
    },
  ];
}
