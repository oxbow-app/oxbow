/** One schema object whose definition is asked for (Rust `domain::SchemaObjectRef`). */
export type SchemaObjectRef = {
  kind: 'function' | 'procedure' | 'sequence' | 'enum' | 'event' | 'trigger';
  name: string;
  /** A routine's `RoutineInfo.signature`, to pick one overload. */
  signature?: string;
  /** A trigger's table: PostgreSQL trigger names are only unique per table. */
  table?: string;
};
