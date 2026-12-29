import { Component, input, linkedSignal, output } from '@angular/core';
import { FormField, form, submit } from '@angular/forms/signals';
import { ButtonComponent } from '@shared/button/button.component';
import { KeepFocusDirective } from '@shared/button/keep-focus.directive';
import { FieldErrorComponent } from '@shared/field-error/field-error.component';
import { PopupButtonComponent } from '@shared/popup-button/popup-button.component';
import { SheetComponent } from '@shared/sheet/sheet.component';
import { TextFieldComponent } from '@shared/text-field/text-field.component';
import { ParameterEntry, ParametersDraft } from '@query-parameters/models/parameter-entry';
import { ParameterLabelPipe } from '@query-parameters/parameter-label.pipe';
import { parametersSchema } from '@query-parameters/parameters-schema';

/**
 * Asks for the values of the query parameters of the statements about to run, before they run: one row per
 * parameter with its value and how to send it (Text, Number or NULL). It starts from the values the tab used
 * last. Run (`↵`) sends them; Cancel or `Esc` runs nothing.
 */
@Component({
  selector: 'app-parameters-panel',
  imports: [
    SheetComponent,
    ButtonComponent,
    KeepFocusDirective,
    TextFieldComponent,
    PopupButtonComponent,
    FieldErrorComponent,
    FormField,
    ParameterLabelPipe,
  ],
  templateUrl: './parameters-panel.component.html',
  styleUrl: './parameters-panel.component.css',
})
export class ParametersPanelComponent {
  /** The parameters the statements use, in the order they appear. */
  readonly names = input.required<readonly string[]>();
  /** What the tab sent last, by name. */
  readonly remembered = input<ReadonlyMap<string, ParameterEntry>>(new Map());
  /** The values to run with, one per name. */
  readonly run = output<ParameterEntry[]>();
  readonly cancelled = output<void>();

  private readonly draft = linkedSignal<ParametersDraft>(() => ({
    entries: this.names().map(
      (name) => this.remembered().get(name) ?? { name, type: 'text', value: '' },
    ),
  }));
  private readonly form = form(this.draft, parametersSchema);

  private async submit(event: Event): Promise<void> {
    event.preventDefault();
    await submit(this.form, async () => {
      // Plain copies: the form tags its array items to track them.
      this.run.emit(this.draft().entries.map(({ name, type, value }) => ({ name, type, value })));
      return undefined;
    });
  }
}
