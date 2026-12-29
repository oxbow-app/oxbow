import { Service, computed, inject, linkedSignal } from '@angular/core';
import { DefinitionSession } from '@definitions/definition-session';
import { DefinitionsIpcService } from '@definitions/ipc/definitions-ipc.service';
import { SchemaObjectsIpcService } from '@schema/ipc/schema-objects-ipc.service';
import { SchemaChangesService } from '@session/schema-changes.service';
import { SessionStateService } from '@session/session-state.service';
import { DefinitionTab, WorkspaceTab } from '@tabs/models/workspace-tab';
import { TabsService } from '@tabs/tabs.service';

type Entry = { tab: DefinitionTab; session: DefinitionSession };

/**
 * One `DefinitionSession` per open definition tab, keyed by the tab object (see `DiagramSessionsService`). A
 * tab with edits not applied shows the edited dot and asks before it closes, like a file tab.
 */
@Service()
export class DefinitionSessionsService {
  private readonly ipc = inject(DefinitionsIpcService);
  private readonly objects = inject(SchemaObjectsIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly tabs = inject(TabsService);
  private readonly schemaChanges = inject(SchemaChangesService);

  private readonly byId = linkedSignal<readonly WorkspaceTab[], ReadonlyMap<string, Entry>>({
    source: this.tabs.tabs,
    computation: (tabs, previous) => {
      const next = new Map<string, Entry>();
      for (const tab of tabs) {
        if (tab.kind !== 'definition') {
          continue;
        }
        const kept = previous?.value.get(tab.id);
        next.set(tab.id, kept?.tab === tab ? kept : { tab, session: this.create(tab) });
      }
      return next;
    },
  });

  /** The definition tabs with edits not applied, for the tab bar's dot. */
  readonly editedIds = computed<ReadonlySet<string>>(
    () => new Set([...this.byId()].filter(([, { session }]) => session.edited()).map(([id]) => id)),
  );

  constructor() {
    this.tabs.addCloseGuard((tabId) => this.get(tabId)?.edited() ?? false);
  }

  /** The session of the open definition tab with this id; undefined for any other id. */
  get(tabId: string): DefinitionSession | undefined {
    return this.byId().get(tabId)?.session;
  }

  private create(tab: DefinitionTab): DefinitionSession {
    return new DefinitionSession(tab.object, {
      loadDefinition: (sessionId, object) =>
        this.objects.loadObjectDefinition(sessionId, object.schema, object.ref),
      previewDefinition: (sessionId, object, script) =>
        this.ipc.previewDefinition(sessionId, object, script),
      applyDefinition: (sessionId, object, script) =>
        this.ipc.applyDefinition(sessionId, object, script),
      schemaChanged: () => this.schemaChanges.notify(),
      sessionId: () => this.sessionState.sessionId(),
    });
  }
}
