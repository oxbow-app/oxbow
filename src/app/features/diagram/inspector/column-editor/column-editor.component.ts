import { SessionStateService } from '@session/session-state.service';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { Component, computed, inject, input, output, signal } from '@angular/core';
import { ColumnDef } from '@diagram/ipc/schema-change';
import { StructureColumn } from '@structure/ipc/table-structure';
import { columnDefOf } from '@diagram/changes/column-def-of';
import { dropWithForeignKeys } from '@diagram/changes/drop-with-foreign-keys';
import { DiagramSession } from '@diagram/diagram-session';
import { ChangeMark } from '@diagram/models/change-mark';
import { DropRequest } from '@diagram/models/drop-request';
import { ButtonComponent } from '@shared/button/button.component';
import { ConfirmSheetComponent } from '@shared/confirm-sheet/confirm-sheet.component';
import { SwitchComponent } from '@shared/switch/switch.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';

let nextId = 0;

/**
 * Edits one column of the inspector's table: name, type, default, comment and whether it allows NULL, each a
 * pending schema change once the field is committed (Return or leaving it), and Drop Column, which asks first
 * when foreign keys use the column.
 */
@Component({
  selector: 'app-column-editor',
  imports: [ButtonComponent, ConfirmSheetComponent, SwitchComponent, TextFieldComponent],
  templateUrl: './column-editor.component.html',
  styleUrls: ['../inspector-section.css', './column-editor.component.css'],
})
export class ColumnEditorComponent {
  private readonly sessionState = inject(SessionStateService);
  /** Whether this engine keeps comments: the field is left out where it does not. */
  private readonly comments = computed(() => {
    const connection = this.sessionState.connection();
    return connection === null || ENGINE_TRAITS[connection.engine].comments;
  });
  readonly session = input.required<DiagramSession>();
  readonly table = input.required<string>();
  readonly column = input.required<StructureColumn>();
  readonly mark = input<ChangeMark | null>(null);
  /** Nothing can be edited (applying, a dropped table or column, a view). */
  readonly locked = input(false);

  /** The column's new name, so the list keeps it selected. */
  readonly renamed = output<string>();

  private readonly id = `diagram-column-${nextId++}`;
  /** Dropping the column needs foreign keys dropped too: the question, while it is asked. */
  private readonly dropping = signal<DropRequest | null>(null);

  private rename(event: Event): void {
    const field = event.target as HTMLInputElement;
    const name = field.value.trim();
    const column = this.column().name;
    if (name === '' || name === column) {
      field.value = column;
      return;
    }
    this.session().change({ kind: 'renameColumn', table: this.table(), column, newName: name });
    this.renamed.emit(name);
  }

  private setType(event: Event): void {
    const field = event.target as HTMLInputElement;
    const dataType = field.value.trim();
    if (dataType === '') {
      field.value = this.column().dataType;
      return;
    }
    this.alter({ dataType });
  }

  private setDefault(event: Event): void {
    const value = (event.target as HTMLInputElement).value.trim();
    this.alter({ default: value === '' ? null : value });
  }

  private setComment(event: Event): void {
    const value = (event.target as HTMLInputElement).value.trim();
    this.alter({ comment: value === '' ? null : value });
  }

  private setNullable(event: Event): void {
    this.alter({ nullable: (event.target as HTMLInputElement).checked });
  }

  private drop(): void {
    const view = this.session().view();
    if (view === null) {
      return;
    }
    const request = dropWithForeignKeys(view, this.table(), this.column().name);
    if (Array.isArray(request)) {
      this.session().change(...request);
      return;
    }
    this.dropping.set(request);
  }

  private confirmDrop(): void {
    const request = this.dropping();
    this.dropping.set(null);
    if (request !== null) {
      this.session().change(...request.changes);
    }
  }

  private alter(patch: Partial<ColumnDef>): void {
    const before = columnDefOf(this.column());
    const after = { ...before, ...patch };
    if (
      after.dataType === before.dataType &&
      after.nullable === before.nullable &&
      after.default === before.default &&
      (after.comment ?? null) === (before.comment ?? null)
    ) {
      return;
    }
    this.session().change({ kind: 'alterColumn', table: this.table(), before, after });
  }
}
