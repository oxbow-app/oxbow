import { SchemaObjectRef } from '@core/ipc/common/schema-object-ref';
import { SchemaObjects } from '@schema/ipc/schema-objects';
import {
  ObjectGroup,
  ObjectGroupItem,
  ObjectItem,
  ObjectLeafItem,
  ObjectsState,
} from '@schema/models/object-item';
import { nodeId } from './node-id';
import { splitLabel } from './split-label';

export const OBJECT_GROUP_LABELS: Readonly<Record<ObjectGroup, string>> = {
  functions: 'Functions',
  procedures: 'Procedures',
  sequences: 'Sequences',
  types: 'Types',
  events: 'Events',
};

const GROUP_ORDER: readonly ObjectGroup[] = [
  'functions',
  'procedures',
  'sequences',
  'types',
  'events',
];

/** What the Objects section builds its rows from. */
export type ObjectsContext = {
  /** Lower-cased filter text; empty when not filtering. */
  needle: string;
  /** Ids the user opened. */
  expanded: ReadonlySet<string>;
};

/** How many objects a schema has, all groups together. */
export function countObjects(objects: SchemaObjects): number {
  return (
    objects.routines.length +
    objects.sequences.length +
    objects.enums.length +
    objects.events.length
  );
}

type Entry = { ref: SchemaObjectRef; detail: string };

function entriesOf(group: ObjectGroup, objects: SchemaObjects): Entry[] {
  switch (group) {
    case 'functions':
    case 'procedures': {
      const kind = group === 'functions' ? 'function' : 'procedure';
      return objects.routines
        .filter((routine) => routine.kind === kind)
        .map((routine) => {
          const args = `(${routine.arguments})`;
          return {
            ref: { kind, name: routine.name, signature: routine.signature },
            detail: routine.returnType === null ? args : `${args} → ${routine.returnType}`,
          };
        });
    }
    case 'sequences':
      return objects.sequences.map((sequence) => ({
        ref: { kind: 'sequence', name: sequence.name },
        detail: sequence.dataType,
      }));
    case 'types':
      return objects.enums.map((type) => ({
        ref: { kind: 'enum', name: type.name },
        detail: `${type.labels.length} ${type.labels.length === 1 ? 'label' : 'labels'}`,
      }));
    case 'events':
      return objects.events.map((event) => ({
        ref: { kind: 'event', name: event.name },
        detail: event.enabled ? event.schedule : `${event.schedule} · disabled`,
      }));
  }
}

/** The group rows of one schema's loaded objects; a group with nothing to show is left out. */
function groupRows(
  schema: string,
  objects: SchemaObjects,
  context: ObjectsContext,
  depth: number,
): ObjectGroupItem[] {
  const rows: ObjectGroupItem[] = [];
  for (const group of GROUP_ORDER) {
    const children: ObjectLeafItem[] = entriesOf(group, objects)
      .filter(({ ref }) => context.needle === '' || ref.name.toLowerCase().includes(context.needle))
      .map(({ ref, detail }) => ({
        type: 'object',
        group,
        id: nodeId.object(schema, ref.kind, ref.name, ref.signature),
        label: ref.name,
        segments: splitLabel(ref.name, context.needle),
        detail,
        depth: depth + 1,
        expandable: false,
        expanded: false,
        children: [],
        object: { schema, ref },
      }));
    if (children.length === 0) {
      continue;
    }
    const id = nodeId.objectGroup(schema, group);
    const label = OBJECT_GROUP_LABELS[group];
    rows.push({
      type: 'group',
      id,
      group,
      label,
      segments: [{ text: label, match: false }],
      count: children.length,
      depth,
      expandable: true,
      expanded: context.needle !== '' || context.expanded.has(id),
      children,
    });
  }
  return rows;
}

function statusRow(schema: string, status: 'loading' | 'error', depth: number): ObjectItem {
  const label = status === 'loading' ? 'Loading…' : 'Couldn’t load objects';
  return {
    type: 'status',
    id: nodeId.objectsStatus(schema),
    label,
    segments: [{ text: label, match: false }],
    status,
    schema,
    depth,
    expandable: false,
    expanded: false,
    children: [],
  };
}

/**
 * The rows of the Objects section. A database with one schema lists its groups flat; with several, each
 * schema is a collapsible row whose objects load when it is first opened. Groups appear only when they have
 * objects (after the filter). While filtering, only schemas whose objects are loaded and match are listed.
 */
export function buildObjectsTree(
  schemas: readonly string[],
  states: Readonly<Record<string, ObjectsState>>,
  context: ObjectsContext,
): ObjectItem[] {
  const filtering = context.needle !== '';
  if (schemas.length === 1) {
    const schema = schemas[0];
    const state = states[schema];
    if (state === undefined || state.status === 'loading') {
      return filtering ? [] : [statusRow(schema, 'loading', 0)];
    }
    return state.status === 'error'
      ? [statusRow(schema, 'error', 0)]
      : groupRows(schema, state.objects, context, 0);
  }
  const rows: ObjectItem[] = [];
  for (const schema of schemas) {
    const state = states[schema];
    const id = nodeId.objectsSchema(schema);
    const open = filtering || context.expanded.has(id);
    let children: ObjectItem[] = [];
    let count: number | undefined;
    if (state?.status === 'loaded') {
      const groups = groupRows(schema, state.objects, context, 1);
      if (filtering && groups.length === 0) {
        continue;
      }
      children = groups;
      count = groups.reduce((total, group) => total + group.count, 0);
    } else if (filtering) {
      continue;
    } else if (open) {
      children = [statusRow(schema, state?.status === 'error' ? 'error' : 'loading', 1)];
    }
    rows.push({
      type: 'schema',
      id,
      schema,
      label: schema,
      segments: [{ text: schema, match: false }],
      count,
      depth: 0,
      expandable: true,
      expanded: open,
      children,
    });
  }
  return rows;
}
