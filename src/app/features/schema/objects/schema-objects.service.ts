import { Injectable, computed, effect, inject, linkedSignal, untracked } from '@angular/core';
import { SchemaObjectsIpcService } from '@schema/ipc/schema-objects-ipc.service';
import { ObjectItem, ObjectsState } from '@schema/models/object-item';
import { SchemaBrowserService } from '@schema/schema-browser.service';
import { buildObjectsTree, countObjects } from '@schema/tree/build-objects-tree';
import { nodeId } from '@schema/tree/node-id';

/**
 * The sidebar's Objects section: the routines, sequences, enum types and events of each schema, behind
 * `SchemaBrowserService`'s session, filter and expansion. A schema's objects load the first time it shows:
 * at once for a database with one schema, when its row is opened with several. A refresh (or another session)
 * starts over.
 */
@Injectable()
export class SchemaObjectsService {
  private readonly browser = inject(SchemaBrowserService);
  private readonly ipc = inject(SchemaObjectsIpcService);

  private readonly states = linkedSignal<string, Readonly<Record<string, ObjectsState>>>({
    source: this.browser.generation,
    computation: () => ({}),
  });

  /** The schemas whose objects are wanted now. */
  private readonly wanted = computed(() => {
    const names = this.browser.schemaNames();
    return names.length === 1
      ? names
      : names.filter((name) => this.browser.isExpanded(nodeId.objectsSchema(name)));
  });

  readonly rows = computed<ObjectItem[]>(() =>
    buildObjectsTree(this.browser.schemaNames(), this.states(), {
      needle: this.browser.needle(),
      expanded: this.browser.expandedIds(),
    }),
  );

  /** Objects across the loaded schemas, for the section header; undefined while nothing has loaded. */
  readonly count = computed(() => this.countOf(this.states(), this.browser.needle()));

  /** False for a one-schema database with no routines, sequences, types or events: nothing to show. */
  readonly visible = computed(() => {
    const names = this.browser.schemaNames();
    if (names.length === 0) {
      return false;
    }
    const state = names.length === 1 ? this.states()[names[0]] : undefined;
    return !(state?.status === 'loaded' && countObjects(state.objects) === 0);
  });

  constructor() {
    effect(() => {
      const loaded = this.states();
      const missing = this.wanted().filter((schema) => !(schema in loaded));
      untracked(() => missing.forEach((schema) => void this.load(schema)));
    });
  }

  async load(schema: string): Promise<void> {
    const sessionId = this.browser.sessionId();
    if (sessionId === null) {
      return;
    }
    const loading: ObjectsState = { status: 'loading' };
    this.states.update((all) => ({ ...all, [schema]: loading }));
    const settle = (state: ObjectsState): void => {
      // A refresh or a session switch in the meantime made this answer stale.
      if (this.states()[schema] === loading) {
        this.states.update((all) => ({ ...all, [schema]: state }));
      }
    };
    try {
      settle({ status: 'loaded', objects: await this.ipc.loadSchemaObjects(sessionId, schema) });
    } catch {
      settle({ status: 'error' });
    }
  }

  private countOf(
    states: Readonly<Record<string, ObjectsState>>,
    needle: string,
  ): number | undefined {
    const loaded = Object.values(states).filter((state) => state.status === 'loaded');
    if (loaded.length === 0) {
      return undefined;
    }
    if (needle === '') {
      return loaded.reduce((total, state) => total + countObjects(state.objects), 0);
    }
    return this.rows().reduce(
      (total, row) =>
        total + (row.type === 'schema' ? (row.count ?? 0) : row.type === 'group' ? row.count : 0),
      0,
    );
  }
}
