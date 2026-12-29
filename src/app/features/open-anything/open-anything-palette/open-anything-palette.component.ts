import {
  Component,
  DOCUMENT,
  ElementRef,
  afterNextRender,
  computed,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import { Combobox, ComboboxPopup, ComboboxWidget } from '@angular/aria/combobox';
import { Listbox, Option } from '@angular/aria/listbox';
import {
  LucideBot,
  LucideEye,
  LucideFileCode,
  LucideLayers,
  LucideSearch,
  LucideSquareFunction,
  LucideTable2,
  LucideWorkflow,
} from '@lucide/angular';
import { SavedQueriesService } from '@queries/saved-queries.service';
import { SchemaCatalogService } from '@schema/names/schema-catalog.service';
import { TabsService } from '@tabs/tabs.service';
import { OpenAnythingItem } from '@open-anything/models/open-anything-item';
import { buildItems } from '@open-anything/build-items';
import { OpenAnythingService } from '@open-anything/open-anything.service';
import { rankItems } from '@open-anything/rank-items';
import { RoutineCatalogService } from '@open-anything/routine-catalog.service';

/**
 * Open Anything (⌘P): a floating field, centered over the dimmed window, that finds, by name, the connection's
 * tables, views, functions, procedures, saved queries and open tabs. `↵` or a click opens the chosen one (a table in its
 * tab, a routine's definition, a query in its tab); `Esc` or leaving the field closes it, giving the focus
 * back to where it was.
 */
@Component({
  selector: 'app-open-anything-palette',
  imports: [
    Combobox,
    ComboboxPopup,
    ComboboxWidget,
    Listbox,
    Option,
    LucideSearch,
    LucideTable2,
    LucideEye,
    LucideLayers,
    LucideSquareFunction,
    LucideFileCode,
    LucideWorkflow,
    LucideBot,
  ],
  templateUrl: './open-anything-palette.component.html',
  styleUrl: './open-anything-palette.component.css',
  host: { '(focusout)': 'onFocusOut($event)' },
})
export class OpenAnythingPaletteComponent {
  private readonly palette = inject(OpenAnythingService);
  private readonly tabs = inject(TabsService);
  private readonly savedQueries = inject(SavedQueriesService);
  private readonly catalog = inject(SchemaCatalogService);
  private readonly routines = inject(RoutineCatalogService);
  /** Where the focus was before ⌘P, to give it back on `Esc`. */
  private readonly returnFocus = inject(DOCUMENT).activeElement;

  private readonly query = signal('');
  private readonly items = computed(() =>
    buildItems({
      tabs: this.tabs.tabs(),
      queries: this.savedQueries.queries(),
      tree: this.catalog.schemaTree(),
      routines: this.routines.routines(),
    }),
  );
  private readonly matches = computed(() => rankItems(this.items(), this.query()));
  private readonly byId = computed(() => new Map(this.items().map((item) => [item.id, item])));
  private readonly field = viewChild.required<ElementRef<HTMLInputElement>>('field');
  private readonly panel = viewChild.required<ElementRef<HTMLElement>>('panel');

  constructor() {
    this.routines.want();
    afterNextRender(() => this.field().nativeElement.focus());
  }

  private choose(ids: readonly string[]): void {
    const item = ids[0] === undefined ? undefined : this.byId().get(ids[0]);
    if (item === undefined) {
      return;
    }
    this.palette.showing.set(false);
    this.open(item);
  }

  private open(item: OpenAnythingItem): void {
    switch (item.kind) {
      case 'tab':
        this.tabs.select(item.tab.id);
        return;
      case 'query':
        this.savedQueries.open(item.query);
        return;
      case 'table':
        this.tabs.openTable({ schema: item.schema, table: item.name }, item.tableKind);
        return;
      case 'routine':
        this.tabs.openDefinition({
          schema: item.schema,
          ref: {
            kind: item.routine.kind,
            name: item.routine.name,
            signature: item.routine.signature,
          },
        });
        return;
    }
  }

  private escape(): void {
    this.palette.showing.set(false);
    if (this.returnFocus instanceof HTMLElement) {
      this.returnFocus.focus();
    }
  }

  private onFocusOut(event: FocusEvent): void {
    const next = event.relatedTarget;
    if (next instanceof Node && this.panel().nativeElement.contains(next)) {
      return;
    }
    this.palette.showing.set(false);
  }
}
