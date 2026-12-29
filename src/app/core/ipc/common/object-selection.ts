import { SchemaObjectRef } from '@core/ipc/common/schema-object-ref';

/** A schema object and the schema it is in, as the definition commands find it. */
export type ObjectSelection = {
  schema: string;
  ref: SchemaObjectRef;
};
