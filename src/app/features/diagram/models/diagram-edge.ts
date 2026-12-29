import { ChangeMark } from '@diagram/models/change-mark';

/** One foreign key drawn as a line from its first column to the first column it references. */
export type DiagramEdge = {
  /** The foreign key's name, unique per table. */
  id: string;
  /** How a pending change touches the foreign key; null when none does. */
  mark: ChangeMark | null;
  name: string;
  fromTable: string;
  fromColumn: number;
  toTable: string;
  toColumn: number;
  /** The SVG path, in diagram units. */
  path: string;
};
