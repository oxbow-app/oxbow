import { JsonNode } from '@row-edits/value-viewers/json-tree/models/json-node';

/** One node of the JSON tree as shown: the tree's own view model, children included. */
export type JsonTreeRow = {
  /** Its JSONPath (`$.items[0]`), unique in the tree; also what Copy Path copies. */
  id: string;
  depth: number;
  /** The key or `[index]` it sits under; `$` for the root. */
  label: string;
  /** A container's size (`{3}`, `[5]`) or a value as JSON text. */
  preview: string;
  kind: JsonNode['kind'];
  expandable: boolean;
  expanded: boolean;
  /** Its key or value holds the search text. */
  match: boolean;
  children: JsonTreeRow[];
};
