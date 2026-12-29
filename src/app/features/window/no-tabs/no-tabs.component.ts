import { Component, output } from '@angular/core';
import { ButtonComponent } from '@shared/button/button.component';
import { ShortcutKeysComponent } from '@shared/platform/shortcut-keys.component';

/** The content area when every tab is closed. */
@Component({
  selector: 'app-no-tabs',
  imports: [ButtonComponent, ShortcutKeysComponent],
  templateUrl: './no-tabs.component.html',
  styleUrl: './no-tabs.component.css',
})
export class NoTabsComponent {
  readonly newQuery = output<void>();
}
