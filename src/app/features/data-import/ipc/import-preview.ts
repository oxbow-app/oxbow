import { Cell } from '@core/ipc/common/cell';
import { ImportFormat } from './import-format';
import { Separator } from './separator';
import { TextEncoding } from './text-encoding';

/** A first look at a file to import (Rust `import::ImportPreview`). */
export type ImportPreview = {
  format: ImportFormat;
  /** CSV and TSV: the separator in use, detected unless the options gave one. */
  separator: Separator | null;
  /** CSV and TSV: the encoding in use, detected unless the options gave one. */
  encoding: TextEncoding | null;
  /** Excel: every sheet, and the one shown. */
  sheets: string[];
  sheet: string | null;
  columns: PreviewColumn[];
  /** The types a new table's column can be given, as the session's engine names them, to pick from. */
  typeChoices: string[];
  /** The first rows, one cell per column. */
  rows: Cell[][];
  /** How many rows the types were inferred from: all of them, unless `moreRows`. */
  sampledRows: number;
  moreRows: boolean;
};

/** One file column and the type a new table would give it (Rust `import::PreviewColumn`). */
export type PreviewColumn = {
  name: string;
  kind: ValueKind;
  /** The kind as the session's engine names it (`bigint`, `decimal(6,2)`). */
  suggestedType: string;
};

/** The kind of value a file column holds, as the preview inferred it (Rust `import::ValueKind`). */
export type ValueKind =
  | 'integer'
  | 'bigInteger'
  | 'decimal'
  | 'float'
  | 'boolean'
  | 'date'
  | 'time'
  | 'timestamp'
  | 'timestampTz'
  | 'json'
  | 'text';
