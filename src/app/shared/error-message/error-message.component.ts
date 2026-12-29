import { Component, input } from '@angular/core';
import { ErrorDescription } from '@shared/errors/error-description';

/**
 * An inline error: the title in danger color and the server's detail under it, muted and in mono.
 * `<ox-error-message [error]="describeIpcError(error)" />` (compute the description in a `computed`).
 */
@Component({
  selector: 'ox-error-message',
  templateUrl: './error-message.component.html',
  styleUrl: './error-message.component.css',
  host: { role: 'alert' },
})
export class ErrorMessageComponent {
  readonly error = input.required<ErrorDescription>();
}
