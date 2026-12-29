import { ObjectSelection } from '@core/ipc/common/object-selection';
import { SchemaObjects } from '@schema/ipc/schema-objects';
import { LabelSegment } from './label-segment';

/** The sections a schema's objects are listed in, in display order. */
export type ObjectGroup = 'functions' | 'procedures' | 'sequences' | 'types' | 'events';

/** What every row of the objects tree has. */
type ObjectItemBase = {
  id: string;
  label: string;
  segments: LabelSegment[];
  depth: number;
  expandable: boolean;
  expanded: boolean;
  children: ObjectItem[];
};

/** A schema row, when the database has several; `count` is known once its objects have loaded. */
export type ObjectSchemaItem = ObjectItemBase & { type: 'schema'; schema: string; count?: number };

/** Functions, Procedures, Sequences, Types or Events of one schema. */
export type ObjectGroupItem = ObjectItemBase & { type: 'group'; group: ObjectGroup; count: number };

/** One function, procedure, sequence, enum type or event. `detail` is the muted text after the name. */
export type ObjectLeafItem = ObjectItemBase & {
  type: 'object';
  group: ObjectGroup;
  detail: string;
  object: ObjectSelection;
};

/** The placeholder while a schema's objects load or after they failed to. */
export type ObjectStatusItem = ObjectItemBase & {
  type: 'status';
  status: 'loading' | 'error';
  schema: string;
};

export type ObjectItem = ObjectSchemaItem | ObjectGroupItem | ObjectLeafItem | ObjectStatusItem;

/** Where the lazy load of one schema's objects stands. */
export type ObjectsState =
  { status: 'loading' } | { status: 'error' } | { status: 'loaded'; objects: SchemaObjects };
