import { SchemaObjectRef } from '@core/ipc/common/schema-object-ref';

/**
 * Whether Open Definition shows an object in a definition tab, where it can be edited and applied: functions,
 * procedures and triggers. Sequences, types and events keep the read-only sheet.
 */
export function opensInTab(kind: SchemaObjectRef['kind']): boolean {
  return kind === 'function' || kind === 'procedure' || kind === 'trigger';
}
