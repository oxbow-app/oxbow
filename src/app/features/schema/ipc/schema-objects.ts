/** What a schema holds besides tables and views (Rust `domain::SchemaObjects`); a list the engine lacks is empty. */
export type SchemaObjects = {
  routines: RoutineInfo[];
  sequences: SequenceInfo[];
  enums: EnumTypeInfo[];
  events: EventInfo[];
};

/** A PostgreSQL enum type (Rust `domain::EnumTypeInfo`). */
export type EnumTypeInfo = {
  name: string;
  /** In declaration order. */
  labels: string[];
};

/** A MySQL scheduled event (Rust `domain::EventInfo`). */
export type EventInfo = {
  name: string;
  schedule: string;
  enabled: boolean;
};

/** A function or procedure of a schema (Rust `domain::RoutineInfo`). */
export type RoutineInfo = {
  name: string;
  kind: 'function' | 'procedure';
  /** The argument list as declared, for display; empty when there are none. */
  arguments: string;
  /** What tells overloads apart (PostgreSQL); sent back unchanged to load the definition. */
  signature: string;
  /** Null for procedures. */
  returnType: string | null;
  language: string;
};

/** A PostgreSQL sequence (Rust `domain::SequenceInfo`); numbers are strings because a bigint overflows a JS number. */
export type SequenceInfo = {
  name: string;
  dataType: string;
  increment: string;
  lastValue: string | null;
  ownedBy: string | null;
};
