import { Service, inject } from '@angular/core';
import { TableLinkClick } from '@editor/models/table-link';
import { SchemaCatalogService } from '@schema/names/schema-catalog.service';
import { TableViewsService } from '@structure/table-views.service';
import { TabsService } from '@tabs/tabs.service';

/**
 * Opens the table a ⌘-click in the SQL editor named: its tab (a view's, with its own icon), on its rows, or on
 * its structure with ⌥, like the sidebar's Open and Open Structure.
 */
@Service()
export class TableLinkOpenerService {
  private readonly tabs = inject(TabsService);
  private readonly views = inject(TableViewsService);
  private readonly catalog = inject(SchemaCatalogService);

  open({ schema, table, structure }: TableLinkClick): void {
    const kind =
      this.catalog
        .schemaTree()
        ?.schemas.find((node) => node.name === schema)
        ?.tables.find((node) => node.name === table)?.kind ?? 'table';
    const tab = this.tabs.openTable({ schema, table }, kind);
    if (structure) {
      this.views.show(tab.id, 'structure');
    }
  }
}
