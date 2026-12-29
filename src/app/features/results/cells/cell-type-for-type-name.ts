import { EngineKind } from '@core/ipc/common/engine-kind';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';
import { CellType } from '@shared/cells/cell-type';

const BY_NAME: Readonly<Record<string, CellType>> = {
  int: 'int',
  int2: 'int',
  int4: 'int',
  int8: 'int',
  integer: 'int',
  smallint: 'int',
  mediumint: 'int',
  bigint: 'int',
  tinyint: 'int',
  serial: 'int',
  bigserial: 'int',
  smallserial: 'int',
  year: 'int',
  float: 'float',
  float4: 'float',
  float8: 'float',
  real: 'float',
  double: 'float',
  'double precision': 'float',
  numeric: 'decimal',
  decimal: 'decimal',
  bool: 'bool',
  boolean: 'bool',
  json: 'json',
  jsonb: 'json',
  uuid: 'uuid',
  bytea: 'bytes',
  blob: 'bytes',
  tinyblob: 'bytes',
  mediumblob: 'bytes',
  longblob: 'bytes',
  binary: 'bytes',
  varbinary: 'bytes',
  date: 'date',
  time: 'time',
  'time without time zone': 'time',
  timestamp: 'timestamp',
  'timestamp without time zone': 'timestamp',
  datetime: 'timestamp',
  timestamptz: 'timestampTz',
  'timestamp with time zone': 'timestampTz',
};

/**
 * The `Cell` type a column's values arrive as, guessed from the engine's type name (`int4`, `varchar(255)`,
 * `_text`). Unknown names are text. Used when no value of the column says it. MySQL's `bit` is a number (an
 * edit sent as text would be stored as its character codes); PostgreSQL's is a bit string, kept as text.
 */
export function cellTypeForTypeName(typeName: string, engine: EngineKind | null = null): CellType {
  const name = typeName.trim().toLowerCase();
  if (name.endsWith('[]') || name.startsWith('_')) {
    return 'array';
  }
  const base = name
    .replace(/\(.*\)/, '')
    .replace(/(\s+(unsigned|signed|zerofill))+$/, '')
    .trim();
  if (base === 'bit' && engine !== null && ENGINE_TRAITS[engine].bitIsNumber) {
    return 'int';
  }
  return BY_NAME[base] ?? 'text';
}
