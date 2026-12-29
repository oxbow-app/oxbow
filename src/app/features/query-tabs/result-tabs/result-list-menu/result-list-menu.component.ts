import { Component, input, output } from '@angular/core';
import { Menu, MenuContent, MenuItem, MenuTrigger } from '@angular/aria/menu';
import { LucideChevronDown } from '@lucide/angular';
import { StatementResult } from '@query-tabs/models/statement-result';
import { ResultStatusIconComponent } from '@query-tabs/result-tabs/result-status-icon/result-status-icon.component';
import { IconButtonComponent } from '@shared/icon-button/icon-button.component';

/**
 * Every result of the run in one list, with how each ended, for when their tabs do not fit: the way to reach a
 * hidden result without a wheel or a trackpad, and to find the one that failed among many. An HTML menu because
 * a native one cannot show the colored status icons.
 */
@Component({
  selector: 'app-result-list-menu',
  imports: [
    Menu,
    MenuContent,
    MenuItem,
    MenuTrigger,
    IconButtonComponent,
    LucideChevronDown,
    ResultStatusIconComponent,
  ],
  templateUrl: './result-list-menu.component.html',
  styleUrl: './result-list-menu.component.css',
})
export class ResultListMenuComponent {
  readonly results = input.required<readonly StatementResult[]>();
  readonly selectedId = input.required<string>();
  readonly chosen = output<string>();

  private choose(id: string | undefined): void {
    if (id !== undefined) {
      this.chosen.emit(id);
    }
  }
}
