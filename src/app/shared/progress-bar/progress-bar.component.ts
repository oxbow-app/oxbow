import { Component } from '@angular/core';

/**
 * A thin accent bar on a native `<progress>`: `<progress oxProgressBar max="1" [attr.value]="done"></progress>`.
 * Without a value it is indeterminate. Give it an `aria-label`.
 */
@Component({
  selector: 'progress[oxProgressBar]',
  template: '',
  styleUrl: './progress-bar.component.css',
})
export class ProgressBarComponent {}
