import { Component, computed, input, signal } from '@angular/core';
import { FormField, form, submit } from '@angular/forms/signals';
import { LucidePlus, LucideTrash2 } from '@lucide/angular';
import { DiagramTable } from '@diagram/ipc/schema-diagram';
import { defaultConstraintName } from '@diagram/changes/default-constraint-name';
import { foreignKeyId } from '@diagram/changes/foreign-key-id';
import { unusedName } from '@diagram/changes/unused-name';
import { DiagramSession } from '@diagram/diagram-session';
import { foreignKeySchema } from '@diagram/inspector/foreign-key-list/foreign-key-schema';
import { ForeignKeyDraft } from '@diagram/models/foreign-key-draft';
import { REFERENTIAL_ACTION_OPTIONS } from '@diagram/models/referential-action-option';
import { ButtonComponent } from '@shared/button/button.component';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';

let nextId = 0;

/**
 * The Foreign Keys section of the inspector: the keys the table declares, each with Drop, and Add Foreign Key,
 * a small form for a one-column key to a table of the same schema. The name is the backend's default one, made
 * unique within the table.
 */
@Component({
  selector: 'app-foreign-key-list',
  imports: [
    ButtonComponent,
    KeepFocusDirective,
    FieldErrorComponent,
    FormField,
    IconButtonComponent,
    LucidePlus,
    LucideTrash2,
    PopupButtonComponent,
  ],
  templateUrl: './foreign-key-list.component.html',
  styleUrls: ['../inspector-section.css', './foreign-key-list.component.css'],
})
export class ForeignKeyListComponent {
  readonly session = input.required<DiagramSession>();
  readonly table = input.required<DiagramTable>();
  readonly locked = input(false);

  private readonly id = `diagram-foreign-key-${nextId++}`;
  private readonly actions = REFERENTIAL_ACTION_OPTIONS;
  private readonly adding = signal(false);

  /** The keys this table declares, with how a pending change touches each. */
  private readonly keys = computed(() => {
    const marks = this.session().view()?.foreignKeys;
    const table = this.table().name;
    return (this.session().diagram()?.foreignKeys ?? [])
      .filter((key) => key.table === table)
      .map((key) => ({ key, mark: marks?.get(foreignKeyId(table, key.name)) ?? null }));
  });

  /** The tables a new key can point at: every table of the schema not about to be dropped. */
  private readonly targets = computed(() => {
    const marks = this.session().view()?.tables;
    return this.session()
      .tables()
      .filter((table) => table.kind === 'table' && marks?.get(table.name) !== 'dropped');
  });

  private readonly draft = signal<ForeignKeyDraft>(emptyDraft());
  private readonly form = form(this.draft, foreignKeySchema);

  /** The columns of the referenced table, its primary key first. */
  private readonly targetColumns = computed(() => {
    const target = this.targets().find((table) => table.name === this.draft().referencedTable);
    if (target === undefined) {
      return [];
    }
    return [...target.columns].sort((a, b) => Number(b.isPrimaryKey) - Number(a.isPrimaryKey));
  });

  private startAdding(): void {
    this.form().reset(emptyDraft());
    this.adding.set(true);
  }

  /** A new referenced table: its first primary key column, the usual target. */
  private pickTable(event: Event): void {
    const name = (event.target as HTMLSelectElement).value;
    const target = this.targets().find((table) => table.name === name);
    const key = target?.columns.find((column) => column.isPrimaryKey);
    this.form.referencedColumn().value.set(key?.name ?? '');
  }

  private async add(event: Event): Promise<void> {
    event.preventDefault();
    await submit(this.form, async () => {
      const draft = this.draft();
      const table = this.table().name;
      const name = unusedName(
        defaultConstraintName(table, [draft.column], 'fkey'),
        this.keys().map(({ key }) => key.name),
      );
      this.session().change({
        kind: 'addForeignKey',
        table,
        name,
        columns: [draft.column],
        referencedTable: draft.referencedTable,
        referencedColumns: [draft.referencedColumn],
        onDelete: draft.onDelete,
        onUpdate: draft.onUpdate,
      });
      this.adding.set(false);
      return undefined;
    });
  }

  private drop(name: string): void {
    this.session().change({ kind: 'dropForeignKey', table: this.table().name, name });
  }
}

function emptyDraft(): ForeignKeyDraft {
  return {
    column: '',
    referencedTable: '',
    referencedColumn: '',
    onDelete: 'noAction',
    onUpdate: 'noAction',
  };
}
