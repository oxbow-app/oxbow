import { DiagramRegion } from '@diagram/export/diagram-region';
import { ChangeMark } from '@diagram/models/change-mark';
import { DiagramTheme } from '@diagram/models/diagram-theme';
import { TableBox } from '@diagram/models/table-box';

/** A column row of a card in the image. */
export type ImageColumn = {
  name: string;
  dataType: string;
  isPrimaryKey: boolean;
  isForeignKey: boolean;
  nullable: boolean;
  mark: ChangeMark | null;
};

/** A table card in the image. */
export type ImageCard = {
  box: TableBox;
  columns: readonly ImageColumn[];
  mark: ChangeMark | null;
};

/** A foreign key line in the image. */
export type ImageEdge = {
  /** The SVG path, in diagram units. */
  path: string;
  mark: ChangeMark | null;
};

/** Everything `buildDiagramSvg` draws. */
export type DiagramImage = {
  cards: readonly ImageCard[];
  edges: readonly ImageEdge[];
  region: DiagramRegion;
  theme: DiagramTheme;
  /** The width of `text` drawn in the CSS `font` (a shorthand such as `600 13px sans-serif`). */
  measure: (text: string, font: string) => number;
};
