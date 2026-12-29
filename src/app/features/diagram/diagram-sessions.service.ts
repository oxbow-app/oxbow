import { Service, inject, linkedSignal } from '@angular/core';
import { DiagramIpcService } from '@diagram/ipc/diagram-ipc.service';
import { DiagramSession } from '@diagram/diagram-session';
import { autoLayout } from '@diagram/geometry/auto-layout';
import { DiagramTab, WorkspaceTab } from '@tabs/models/workspace-tab';
import { TabsService } from '@tabs/tabs.service';
import { SchemaChangesService } from '@session/schema-changes.service';
import { SessionStateService } from '@session/session-state.service';

type Entry = { tab: DiagramTab; session: DiagramSession };

/**
 * One `DiagramSession` per open diagram tab, keyed by the tab object (see `TableSessionsService`). The tab's
 * component opens the session when it first renders. Positions waiting to be written are written even after
 * the tab closes (the session's timer still runs), and right away when the workspace leaves.
 */
@Service()
export class DiagramSessionsService {
  private readonly ipc = inject(DiagramIpcService);
  private readonly sessionState = inject(SessionStateService);
  private readonly tabs = inject(TabsService);
  private readonly schemaChanges = inject(SchemaChangesService);

  private readonly byId = linkedSignal<readonly WorkspaceTab[], ReadonlyMap<string, Entry>>({
    source: this.tabs.tabs,
    computation: (tabs, previous) => {
      const next = new Map<string, Entry>();
      for (const tab of tabs) {
        if (tab.kind !== 'diagram') {
          continue;
        }
        const kept = previous?.value.get(tab.id);
        next.set(tab.id, kept?.tab === tab ? kept : { tab, session: this.create(tab) });
      }
      return next;
    },
  });

  constructor() {
    // A diagram tab with schema changes not applied asks before it closes, or before the workspace leaves.
    this.tabs.addCloseGuard((tabId) => (this.get(tabId)?.pending().length ?? 0) > 0);
    // Before the workspace leaves a connection or database, so the last move is not lost.
    this.sessionState.onLeaving(async () => {
      await Promise.all([...this.byId().values()].map(({ session }) => session.flush()));
    });
  }

  /** The session of the open diagram tab with this id; undefined for any other id. */
  get(tabId: string): DiagramSession | undefined {
    return this.byId().get(tabId)?.session;
  }

  private create(tab: DiagramTab): DiagramSession {
    const connectionId = this.sessionState.connection()?.id ?? null;
    return new DiagramSession(tab.schema, {
      loadDiagram: (sessionId, schema) => this.ipc.loadSchemaDiagram(sessionId, schema),
      loadLayout: (connectionId, schema) => this.ipc.loadDiagramLayout(connectionId, schema),
      saveLayout: (connectionId, schema, layout) =>
        this.ipc.saveDiagramLayout(connectionId, schema, layout),
      previewChanges: (sessionId, schema, changes) =>
        this.ipc.previewSchemaChanges(sessionId, schema, changes),
      applyChanges: (sessionId, schema, changes) =>
        this.ipc.applySchemaChanges(sessionId, schema, changes),
      schemaChanged: (session) => this.schemaChanges.notify(session),
      sessionId: () => this.sessionState.sessionId(),
      connectionId: () => connectionId,
      readOnly: () => this.sessionState.readOnly(),
      layout: autoLayout,
    });
  }
}
