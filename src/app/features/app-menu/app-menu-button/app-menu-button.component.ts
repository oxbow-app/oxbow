import { Component, ElementRef, inject } from '@angular/core';
import { LucideMenu } from '@lucide/angular';
import { MenuIpcService } from '@core/ipc/app/menu-ipc.service';
import { MenuActionsService } from '@app-menu/menu-actions.service';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';

/**
 * The ≡ button at the top left of the window on Windows and Linux, where macOS has its menu bar: it opens the
 * app menu (File, Edit, Query, View, Help) under itself. Pressing and releasing Alt alone opens it too, the
 * Windows way to reach a menu from the keyboard.
 */
@Component({
  selector: 'ox-app-menu-button',
  imports: [IconButtonComponent, LucideMenu],
  template: `
    <button oxIconButton label="Menu" shortcut="Alt" aria-haspopup="menu" (click)="open()">
      <svg lucideMenu aria-hidden="true"></svg>
    </button>
  `,
  host: {
    '(document:keydown)': 'onKeydown($event)',
    '(document:keyup)': 'onKeyup($event)',
    '(document:mousedown)': 'onMousedown()',
  },
})
export class AppMenuButtonComponent {
  private readonly menu = inject(MenuIpcService);
  private readonly actions = inject(MenuActionsService);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  /** Alt went down with no other key or modifier, and nothing else has been pressed since. */
  private altAlone = false;

  private open(): void {
    const button = this.host.nativeElement.getBoundingClientRect();
    void this.menu
      .openAppMenu(button.left, button.bottom, this.actions.enabledActions())
      .catch(() => undefined);
  }

  private onKeydown(event: KeyboardEvent): void {
    // AltGr arrives as Ctrl+Alt on Windows; it types characters and never opens the menu.
    this.altAlone = event.key === 'Alt' && !event.ctrlKey && !event.metaKey && !event.shiftKey;
  }

  /**
   * A click ends an Alt press. A method rather than `altAlone = false` in the host binding: a listener whose
   * expression evaluates to `false` makes Angular call `preventDefault()`, and on every mousedown that kept inputs
   * from taking focus under the pointer.
   */
  private onMousedown(): void {
    this.altAlone = false;
  }

  private onKeyup(event: KeyboardEvent): void {
    if (event.key !== 'Alt' || !this.altAlone) {
      return;
    }
    this.altAlone = false;
    event.preventDefault();
    this.open();
  }
}
