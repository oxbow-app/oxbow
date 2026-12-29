import { InjectionToken } from '@angular/core';
import { ClipboardWriter } from '@shared/clipboard/clipboard-writer';

/** How the app writes copied text to the system clipboard; tests provide a fake. */
export const CLIPBOARD = new InjectionToken<ClipboardWriter>('CLIPBOARD', {
  providedIn: 'root',
  factory: () => (text) => navigator.clipboard.writeText(text),
});
