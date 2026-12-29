import { DOCUMENT, DestroyRef, Service, inject } from '@angular/core';
import { NativeMenuItem, NativeMenuIpcService } from '@core/ipc/app/native-menu-ipc.service';
import { listenUntilDestroyed } from '@shared/dom/listen-until-destroyed';

/** The short native menu of a text field: the edit commands that work in it. */
const EDIT_MENU: readonly NativeMenuItem[] = [
  { kind: 'edit', command: 'Undo' },
  { kind: 'edit', command: 'Redo' },
  { kind: 'separator' },
  { kind: 'edit', command: 'Cut' },
  { kind: 'edit', command: 'Copy' },
  { kind: 'edit', command: 'Paste' },
  { kind: 'separator' },
  { kind: 'edit', command: 'SelectAll' },
];

/**
 * Replaces the webview's own context menus app-wide. A right-click that a component already handled (its
 * native menu, as on a connection) is left alone; in a text field it shows `EDIT_MENU` instead of WebKit's long
 * one (Look Up, Translate, Writing Tools…, several of which do nothing in an embedded webview); anywhere else
 * it shows nothing instead of Reload and Inspect Element.
 */
@Service()
export class ContextMenusService {
  private readonly document = inject(DOCUMENT);
  private readonly menus = inject(NativeMenuIpcService);
  private readonly destroyRef = inject(DestroyRef);

  listen(): void {
    listenUntilDestroyed(this.document, 'contextmenu', (event) => this.onContextMenu(event), {
      destroyRef: this.destroyRef,
    });
  }

  private onContextMenu(event: MouseEvent): void {
    if (event.defaultPrevented) {
      return;
    }
    event.preventDefault();
    if (isEditable(event.target)) {
      void this.menus.popup(EDIT_MENU);
    }
  }
}

function isEditable(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) {
    return false;
  }
  const field = target.closest('input, textarea, [contenteditable]:not([contenteditable="false"])');
  if (field instanceof HTMLInputElement) {
    return (
      !field.disabled &&
      !['button', 'checkbox', 'radio', 'range', 'color', 'file'].includes(field.type)
    );
  }
  return field !== null;
}
