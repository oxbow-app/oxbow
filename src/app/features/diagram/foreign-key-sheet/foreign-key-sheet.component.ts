import { Component, input, linkedSignal, output } from '@angular/core';
import { FormField, form, submit } from '@angular/forms/signals';
import { defaultConstraintName } from '@diagram/changes/default-constraint-name';
import { unusedName } from '@diagram/changes/unused-name';
import { DiagramSession } from '@diagram/diagram-session';
import { linkSchema } from '@diagram/foreign-key-sheet/link-schema';
import { LinkDraft } from '@diagram/models/link-draft';
import { LinkRequest } from '@diagram/models/link-request';
import { REFERENTIAL_ACTION_OPTIONS } from '@diagram/models/referential-action-option';
import { ButtonComponent } from '@shared/button/button.component';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { SheetComponent } from '@shared/sheet/sheet.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';

/**
 * Asks for the name, ON DELETE and ON UPDATE of a foreign key dragged between two columns in the diagram, then
 * adds it to the pending changes. The name starts as the backend's default one, unique within the table.
 */
@Component({
  selector: 'app-foreign-key-sheet',
  imports: [
    ButtonComponent,
    KeepFocusDirective,
    FieldErrorComponent,
    FormField,
    PopupButtonComponent,
    SheetComponent,
    TextFieldComponent,
  ],
  templateUrl: './foreign-key-sheet.component.html',
  styleUrl: './foreign-key-sheet.component.css',
})
export class ForeignKeySheetComponent {
  readonly session = input.required<DiagramSession>();
  readonly request = input.required<LinkRequest>();

  /** The sheet is done: the key was added or the user cancelled. */
  readonly closed = output<void>();

  private readonly actions = REFERENTIAL_ACTION_OPTIONS;

  private readonly draft = linkedSignal<LinkDraft>(() => {
    const { table, column } = this.request();
    const taken = (this.session().diagram()?.foreignKeys ?? [])
      .filter((key) => key.table === table)
      .map((key) => key.name);
    return {
      name: unusedName(defaultConstraintName(table, [column], 'fkey'), taken),
      onDelete: 'noAction',
      onUpdate: 'noAction',
    };
  });
  private readonly form = form(this.draft, linkSchema);

  private async add(event: Event): Promise<void> {
    event.preventDefault();
    await submit(this.form, async () => {
      const { name, onDelete, onUpdate } = this.draft();
      const request = this.request();
      this.session().change({
        kind: 'addForeignKey',
        table: request.table,
        name: name.trim(),
        columns: [request.column],
        referencedTable: request.referencedTable,
        referencedColumns: [request.referencedColumn],
        onDelete,
        onUpdate,
      });
      this.closed.emit();
      return undefined;
    });
  }
}
