import { Component, input, linkedSignal, output } from '@angular/core';
import { FormField, form, submit } from '@angular/forms/signals';
import { groupNameSchema } from '@connections/groups/group-name-sheet/group-name-schema';
import { GroupNameDraft } from '@connections/groups/models/group-name-draft';
import { ButtonComponent } from '@shared/button/button.component';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { SheetComponent } from '@shared/sheet/sheet.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';

/**
 * Names a new group or renames one, in a compact sheet: `Esc` or Cancel emits `cancelled`, and a valid name
 * emits `confirmed` with the name trimmed. A blank name, or one another group has, shows under the field.
 */
@Component({
  selector: 'app-group-name-sheet',
  imports: [
    ButtonComponent,
    KeepFocusDirective,
    FieldErrorComponent,
    FormField,
    SheetComponent,
    TextFieldComponent,
  ],
  templateUrl: './group-name-sheet.component.html',
  styleUrl: './group-name-sheet.component.css',
})
export class GroupNameSheetComponent {
  readonly heading = input.required<string>();
  readonly confirmLabel = input.required<string>();
  /** The name the field starts with (the group's own when renaming). */
  readonly name = input('');
  /** The names of the other groups, which this one cannot take. */
  readonly takenNames = input<readonly string[]>([]);
  readonly busy = input(false);
  /** Why saving failed, shown above the buttons. */
  readonly error = input<string | null>(null);

  readonly confirmed = output<string>();
  readonly cancelled = output<void>();

  private readonly draft = linkedSignal<GroupNameDraft>(() => ({ name: this.name() }));
  private readonly form = form(this.draft, groupNameSchema(this.takenNames));

  private async confirm(event: Event): Promise<void> {
    event.preventDefault();
    await submit(this.form, async () => {
      this.confirmed.emit(this.draft().name.trim());
      return undefined;
    });
  }
}
