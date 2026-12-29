import { ObjectSelection } from '@core/ipc/common/object-selection';

/** The id of the tab editing `object`'s definition, so opening the same object twice focuses its tab. */
export function definitionTabId({ schema, ref }: ObjectSelection): string {
  return `definition:${ref.kind}:${schema}.${ref.table ?? ''}.${ref.name}(${ref.signature ?? ''})`;
}
