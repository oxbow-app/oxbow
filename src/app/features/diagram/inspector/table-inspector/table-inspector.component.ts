import { SessionStateService } from '@session/session-state.service';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { Component, computed, inject, input, linkedSignal, signal } from '@angular/core';
import { Listbox, Option } from '@angular/aria/listbox';
import { LucideKeyRound, LucidePlus, LucideTrash2 } from '@lucide/angular';
import { SchemaChange } from '@diagram/ipc/schema-change';
import { dropWithForeignKeys } from '@diagram/changes/drop-with-foreign-keys';
import { unusedName } from '@diagram/changes/unused-name';
import { DiagramSession } from '@diagram/diagram-session';
import { ColumnEditorComponent } from '@diagram/inspector/column-editor/column-editor.component';
import { ForeignKeyListComponent } from '@diagram/inspector/foreign-key-list/foreign-key-list.component';
import { IndexListComponent } from '@diagram/inspector/index-list/index-list.component';
import { ChangeMark } from '@diagram/models/change-mark';
import { DropRequest } from '@diagram/models/drop-request';
import { ConfirmSheetComponent } from '@shared/confirm-sheet/confirm-sheet.component';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';

let nextId = 0;

/**
 * The panel beside the diagram for the selected table: its name and comment, its columns (select one to edit
 * it), its indexes and its foreign keys. Dropping a table other tables point at asks first, and drops their
 * foreign keys with it. Every edit is a pending schema change of the session; nothing reaches the
 * database until Apply. A view, a table about to be dropped, or a batch being applied is shown read-only.
 */
@Component({
  selector: 'app-table-inspector',
  imports: [
    ColumnEditorComponent,
    ConfirmSheetComponent,
    ForeignKeyListComponent,
    IconButtonComponent,
    IndexListComponent,
    Listbox,
    LucideKeyRound,
    LucidePlus,
    LucideTrash2,
    Option,
    TextFieldComponent,
  ],
  templateUrl: './table-inspector.component.html',
  styleUrls: ['../inspector-section.css', './table-inspector.component.css'],
  host: {
    role: 'complementary',
    '[attr.aria-label]': '"Table " + tableName()',
  },
})
export class TableInspectorComponent {
  private readonly sessionState = inject(SessionStateService);
  /** Whether this engine keeps comments: the field is left out where it does not. */
  private readonly comments = computed(() => {
    const connection = this.sessionState.connection();
    return connection === null || ENGINE_TRAITS[connection.engine].comments;
  });
  readonly session = input.required<DiagramSession>();
  readonly tableName = input.required<string>();

  private readonly id = `diagram-inspector-${nextId++}`;
  /** Dropping the table needs its foreign keys dropped too: the question, while it is asked. */
  private readonly dropping = signal<DropRequest | null>(null);

  private readonly table = computed(() =>
    this.session()
      .tables()
      .find((table) => table.name === this.tableName()),
  );
  private readonly mark = computed<ChangeMark | null>(
    () => this.session().view()?.tables.get(this.tableName()) ?? null,
  );
  private readonly columnMarks = computed<ReadonlyMap<string, ChangeMark>>(
    () => this.session().view()?.columns.get(this.tableName()) ?? new Map(),
  );
  private readonly indexMarks = computed<ReadonlyMap<string, ChangeMark>>(
    () => this.session().view()?.indexes.get(this.tableName()) ?? new Map(),
  );
  private readonly isView = computed(() => this.table()?.kind !== 'table');
  private readonly locked = computed(
    () => !this.session().editable() || this.mark() === 'dropped' || this.isView(),
  );

  /** The column being edited, as the listbox holds it (zero or one); none when another table is selected. */
  private readonly selectedColumns = linkedSignal<string, string[]>({
    source: this.tableName,
    computation: () => [],
  });
  private readonly column = computed(() => {
    const [name] = this.selectedColumns();
    return this.table()?.columns.find((column) => column.name === name);
  });

  private rename(event: Event): void {
    const field = event.target as HTMLInputElement;
    const name = field.value.trim();
    const table = this.tableName();
    if (name === '' || name === table) {
      field.value = table;
      return;
    }
    this.session().change({ kind: 'renameTable', table, newName: name });
    this.session().selected.set(name);
  }

  private setComment(event: Event): void {
    const comment = (event.target as HTMLInputElement).value.trim() || null;
    if (comment === (this.table()?.comment ?? null)) {
      return;
    }
    this.session().change({ kind: 'setTableComment', table: this.tableName(), comment });
  }

  private drop(): void {
    const view = this.session().view();
    if (view === null) {
      return;
    }
    const request = dropWithForeignKeys(view, this.tableName());
    if (Array.isArray(request)) {
      this.dropNow(request);
      return;
    }
    this.dropping.set(request);
  }

  private confirmDrop(): void {
    const request = this.dropping();
    this.dropping.set(null);
    if (request !== null) {
      this.dropNow(request.changes);
    }
  }

  private dropNow(changes: SchemaChange[]): void {
    const wasNew = this.mark() === 'added';
    this.session().change(...changes);
    if (wasNew) {
      this.session().selected.set(null);
    }
  }

  private addColumn(): void {
    const table = this.table();
    if (table === undefined) {
      return;
    }
    const name = unusedName(
      'column',
      table.columns.map((column) => column.name),
    );
    this.session().change({
      kind: 'addColumn',
      table: table.name,
      column: {
        name,
        dataType: 'text',
        nullable: true,
        default: null,
        autoIncrement: false,
        onUpdate: null,
        comment: null,
        collation: null,
      },
    });
    this.selectedColumns.set([name]);
  }

  private columnRenamed(name: string): void {
    this.selectedColumns.set([name]);
  }
}
