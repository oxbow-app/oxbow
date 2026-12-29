import { Component, inject } from '@angular/core';
import { LucideLoaderCircle } from '@lucide/angular';
import { SessionStateService } from '@session/session-state.service';

/**
 * A tab's content while the workspace shows a connection whose session is still opening (the startup reopen):
 * tables, diagrams and other tabs that read the database load once it is open.
 */
@Component({
  selector: 'app-tab-connecting',
  imports: [LucideLoaderCircle],
  templateUrl: './tab-connecting.component.html',
  styleUrl: './tab-connecting.component.css',
})
export class TabConnectingComponent {
  private readonly sessionState = inject(SessionStateService);
}
