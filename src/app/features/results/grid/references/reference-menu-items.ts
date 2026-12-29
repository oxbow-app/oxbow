import { NativeMenuItem } from '@core/ipc/app/native-menu-ipc.service';
import { GridValue } from '@shared/cells/grid-value';
import { linkRequest } from '@results/grid/references/link-request';
import {
  ReferenceLink,
  ReferenceLinks,
  RowsRequest,
} from '@results/grid/references/models/row-references';

/** The row a cell menu was opened on: the row's values and the cell's column. */
export type ReferenceRow = {
  values: readonly GridValue[];
  col: number;
};

/**
 * The cell menu's foreign key items: Open Referenced Row when the cell's column belongs to a foreign key (a
 * submenu by table when it belongs to several), and Show Referencing Rows ▸ <table> for every foreign key
 * pointing at the row. An item is disabled while a value it needs is NULL or unset. Empty when the grid has no
 * foreign keys around it.
 */
export function referenceMenuItems(
  links: ReferenceLinks,
  row: ReferenceRow,
  open: (request: RowsRequest) => void,
): NativeMenuItem[] {
  const outgoing = links.outgoing.filter((link) => link.key.some(({ col }) => col === row.col));
  const items: NativeMenuItem[] = [];
  if (outgoing.length === 1) {
    items.push(item('Open Referenced Row', linkRequest(outgoing[0], row.values), open));
  }
  if (outgoing.length > 1) {
    items.push({
      kind: 'submenu',
      text: 'Open Referenced Row',
      items: outgoing.map((link) =>
        item(label(link, outgoing), linkRequest(link, row.values), open),
      ),
    });
  }
  if (links.incoming.length > 0) {
    items.push({
      kind: 'submenu',
      text: 'Show Referencing Rows',
      items: links.incoming.map((link) =>
        item(label(link, links.incoming), linkRequest(link, row.values), open),
      ),
    });
  }
  return items.length === 0 ? [] : [{ kind: 'separator' }, ...items];
}

function item(
  text: string,
  request: RowsRequest | null,
  open: (request: RowsRequest) => void,
): NativeMenuItem {
  return {
    kind: 'item',
    text,
    enabled: request !== null,
    choose: () => {
      if (request !== null) {
        open(request);
      }
    },
  };
}

/** The table's name, with the key's columns when another link in the list is to the same table. */
function label(link: ReferenceLink, links: readonly ReferenceLink[]): string {
  const sameTable = links.filter((other) => other.table.table === link.table.table).length;
  return sameTable > 1 ? `${link.table.table} (${link.columns.join(', ')})` : link.table.table;
}
