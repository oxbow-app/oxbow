import { Component, computed, inject, input } from '@angular/core';
import { LucideCog, LucideRefreshCw, LucideSquareFunction, LucideZap } from '@lucide/angular';
import { DefinitionSessionsService } from '@definitions/definition-sessions.service';
import { ButtonComponent } from '@shared/button/button.component';
import { DefinitionTab } from '@tabs/models/workspace-tab';

/**
 * The toolbar of a definition tab: which object it edits (schema, the table of a trigger, name) and Reload,
 * which reads the definition from the database again while the tab has no edits.
 */
@Component({
  selector: 'app-definition-toolbar',
  imports: [ButtonComponent, LucideCog, LucideRefreshCw, LucideSquareFunction, LucideZap],
  templateUrl: './definition-toolbar.component.html',
  styleUrl: './definition-toolbar.component.css',
})
export class DefinitionToolbarComponent {
  private readonly sessions = inject(DefinitionSessionsService);

  readonly tab = input.required<DefinitionTab>();

  private readonly session = computed(() => this.sessions.get(this.tab().id));
  /** `schema`, then the trigger's table, the qualifier before the name. */
  private readonly qualifier = computed(() => {
    const { schema, ref } = this.tab().object;
    return ref.table === undefined ? `${schema}.` : `${schema}.${ref.table}.`;
  });
  private readonly canReload = computed(() => {
    const session = this.session();
    return (
      session !== undefined &&
      session.ready() &&
      !session.edited() &&
      session.status().kind !== 'loading' &&
      session.applying().kind !== 'applying'
    );
  });
}
