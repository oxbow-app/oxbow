import { Component, computed, inject, input, signal } from '@angular/core';
import { NgTemplateOutlet } from '@angular/common';
import { Tree, TreeItem, TreeItemGroup } from '@angular/aria/tree';
import { LucideChevronDown, LucideCopy } from '@lucide/angular';
import { CLIPBOARD } from '@shared/clipboard/clipboard.token';
import { jsonTreeRows } from '@row-edits/value-viewers/json-tree/json-tree-rows';
import { JsonTreeRow } from '@row-edits/value-viewers/json-tree/models/json-tree-row';
import { parseJsonTree } from '@row-edits/value-viewers/json-tree/parse-json-tree';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { SearchFieldComponent } from '@shared/search-field/search-field.component';

/**
 * A JSON value as a collapsible tree (keys in their written order, numbers exactly as written), with a
 * search that keeps the matching nodes and the path to them, and Copy Path for the selected node's
 * JSONPath (`$.items[0].name`). Read-only: the cell editor's Text view edits the value.
 */
@Component({
  selector: 'app-json-tree',
  imports: [
    NgTemplateOutlet,
    Tree,
    TreeItem,
    TreeItemGroup,
    IconButtonComponent,
    SearchFieldComponent,
    LucideChevronDown,
    LucideCopy,
  ],
  templateUrl: './json-tree.component.html',
  styleUrls: ['../../../../shared/outline/outline-rows.css', './json-tree.component.css'],
})
export class JsonTreeComponent {
  /** The JSON text. */
  readonly text = input.required<string>();

  private readonly clipboard = inject(CLIPBOARD);
  private readonly query = signal('');
  /** Nodes opened or closed by the user, by path. */
  private readonly expanded = signal<ReadonlyMap<string, boolean>>(new Map());
  private readonly selected = signal<string[]>(['$']);

  private readonly root = computed(() => parseJsonTree(this.text()));
  private readonly tree = computed(() => {
    const root = this.root();
    return root === null
      ? null
      : jsonTreeRows(root, { expanded: this.expanded(), query: this.query() });
  });
  private readonly selectedPath = computed(() => this.selected()[0] ?? null);

  private onExpandedChange(row: JsonTreeRow, expanded: boolean): void {
    if (expanded === row.expanded || this.query().trim() !== '') {
      return;
    }
    this.expanded.update((map) => new Map(map).set(row.id, expanded));
  }

  private copyPath(): void {
    const path = this.selectedPath();
    if (path !== null) {
      this.clipboard(path).catch(() => undefined);
    }
  }
}
