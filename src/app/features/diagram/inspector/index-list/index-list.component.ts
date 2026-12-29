import { Component, computed, input, signal } from '@angular/core';
import { FormField, form, submit } from '@angular/forms/signals';
import { LucidePlus, LucideTrash2 } from '@lucide/angular';
import { DiagramTable } from '@diagram/ipc/schema-diagram';
import { defaultConstraintName } from '@diagram/changes/default-constraint-name';
import { unusedName } from '@diagram/changes/unused-name';
import { DiagramSession } from '@diagram/diagram-session';
import { indexSchema } from '@diagram/inspector/index-list/index-schema';
import { ChangeMark } from '@diagram/models/change-mark';
import { IndexDraft } from '@diagram/models/index-draft';
import { ButtonComponent } from '@shared/button/button.component';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';
import { SwitchComponent } from '@shared/switch/switch.component';

let nextId = 0;

/**
 * The Indexes section of the inspector: the table's indexes other than the primary key's, each with Drop, and
 * Add Index, a small form that picks the columns and whether it is unique. The name is the backend's default
 * one, made unique within the table.
 */
@Component({
  selector: 'app-index-list',
  imports: [
    ButtonComponent,
    KeepFocusDirective,
    FieldErrorComponent,
    FormField,
    IconButtonComponent,
    LucidePlus,
    LucideTrash2,
    SwitchComponent,
  ],
  templateUrl: './index-list.component.html',
  styleUrls: ['../inspector-section.css', './index-list.component.css'],
})
export class IndexListComponent {
  readonly session = input.required<DiagramSession>();
  readonly table = input.required<DiagramTable>();
  /** How pending changes touch the indexes, by name. */
  readonly marks = input<ReadonlyMap<string, ChangeMark>>(new Map());
  readonly locked = input(false);

  private readonly id = `diagram-index-${nextId++}`;
  private readonly indexes = computed(() => this.table().indexes.filter((index) => !index.primary));
  private readonly adding = signal(false);

  private readonly draft = signal<IndexDraft>({ columns: [], unique: false });
  private readonly form = form(this.draft, indexSchema);

  private startAdding(): void {
    this.form().reset({ columns: [], unique: false });
    this.adding.set(true);
  }

  private toggleColumn(column: string, event: Event): void {
    const checked = (event.target as HTMLInputElement).checked;
    const columns = this.draft().columns.filter((name) => name !== column);
    this.form.columns().value.set(checked ? [...columns, column] : columns);
    this.form.columns().markAsTouched();
  }

  private async add(event: Event): Promise<void> {
    event.preventDefault();
    await submit(this.form, async () => {
      const { columns, unique } = this.draft();
      const table = this.table();
      const name = unusedName(
        defaultConstraintName(table.name, columns, unique ? 'key' : 'idx'),
        table.indexes.map((index) => index.name),
      );
      this.session().change({ kind: 'createIndex', table: table.name, name, columns, unique });
      this.adding.set(false);
      return undefined;
    });
  }

  private drop(name: string): void {
    this.session().change({ kind: 'dropIndex', table: this.table().name, name });
  }
}
