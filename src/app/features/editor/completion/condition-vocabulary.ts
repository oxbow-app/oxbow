import { EngineKind } from '@core/ipc/common/engine-kind';

/** A word or phrase of a condition: what it shows and what it inserts (a snippet when it has `${}`). */
export type ConditionWord = { label: string; detail?: string; snippet?: string };

const KEYWORDS: ConditionWord[] = [
  { label: 'AND' },
  { label: 'OR' },
  { label: 'NOT' },
  { label: 'IS NULL' },
  { label: 'IS NOT NULL' },
  { label: 'LIKE' },
  { label: 'NOT LIKE' },
  { label: 'IN', snippet: 'IN (${})' },
  { label: 'NOT IN', snippet: 'NOT IN (${})' },
  { label: 'BETWEEN', snippet: 'BETWEEN ${} AND ${}' },
  { label: 'EXISTS', snippet: 'EXISTS (${})' },
  { label: 'TRUE' },
  { label: 'FALSE' },
  { label: 'NULL' },
  { label: 'CASE', snippet: 'CASE WHEN ${} THEN ${} ELSE ${} END' },
];

const POSTGRES_KEYWORDS: ConditionWord[] = [
  { label: 'ILIKE' },
  { label: 'NOT ILIKE' },
  { label: 'IS DISTINCT FROM' },
  { label: 'ANY', snippet: 'ANY (${})' },
];

const MYSQL_KEYWORDS: ConditionWord[] = [
  { label: 'REGEXP' },
  { label: 'NOT REGEXP' },
  { label: 'RLIKE' },
];

const FUNCTIONS: ConditionWord[] = [
  { label: 'lower', snippet: 'lower(${})' },
  { label: 'upper', snippet: 'upper(${})' },
  { label: 'length', snippet: 'length(${})' },
  { label: 'trim', snippet: 'trim(${})' },
  { label: 'substring', snippet: 'substring(${})' },
  { label: 'concat', snippet: 'concat(${})' },
  { label: 'coalesce', snippet: 'coalesce(${})' },
  { label: 'nullif', snippet: 'nullif(${})' },
  { label: 'abs', snippet: 'abs(${})' },
  { label: 'round', snippet: 'round(${})' },
  { label: 'cast', snippet: 'cast(${} AS ${})' },
  { label: 'current_date' },
];

const POSTGRES_FUNCTIONS: ConditionWord[] = [
  { label: 'now', snippet: 'now()' },
  { label: 'date_trunc', snippet: "date_trunc('${}', ${})" },
  { label: 'extract', snippet: 'extract(${} FROM ${})' },
  { label: 'to_char', snippet: "to_char(${}, '${}')" },
  { label: 'array_length', snippet: 'array_length(${}, 1)' },
];

const MYSQL_FUNCTIONS: ConditionWord[] = [
  { label: 'now', snippet: 'now()' },
  { label: 'date_format', snippet: "date_format(${}, '${}')" },
  { label: 'curdate', snippet: 'curdate()' },
  { label: 'ifnull', snippet: 'ifnull(${}, ${})' },
  { label: 'if', snippet: 'if(${}, ${}, ${})' },
];

const SQLITE_KEYWORDS: ConditionWord[] = [{ label: 'GLOB' }];

const SQLITE_FUNCTIONS: ConditionWord[] = [
  { label: 'date', snippet: 'date(${})' },
  { label: 'datetime', snippet: 'datetime(${})' },
  { label: 'strftime', snippet: "strftime('${}', ${})" },
  { label: 'ifnull', snippet: 'ifnull(${}, ${})' },
  { label: 'iif', snippet: 'iif(${}, ${}, ${})' },
];

const ENGINE_KEYWORDS: Readonly<Record<EngineKind, readonly ConditionWord[]>> = {
  postgres: POSTGRES_KEYWORDS,
  mySql: MYSQL_KEYWORDS,
  mariaDb: MYSQL_KEYWORDS,
  sqlite: SQLITE_KEYWORDS,
};

const ENGINE_FUNCTIONS: Readonly<Record<EngineKind, readonly ConditionWord[]>> = {
  postgres: POSTGRES_FUNCTIONS,
  mySql: MYSQL_FUNCTIONS,
  mariaDb: MYSQL_FUNCTIONS,
  sqlite: SQLITE_FUNCTIONS,
};

/** The keywords and operators useful in a `WHERE` condition for the engine. */
export function conditionKeywords(engine: EngineKind): readonly ConditionWord[] {
  return [...KEYWORDS, ...ENGINE_KEYWORDS[engine]];
}

/** The common functions of a condition for the engine. */
export function conditionFunctions(engine: EngineKind): readonly ConditionWord[] {
  return [...FUNCTIONS, ...ENGINE_FUNCTIONS[engine]];
}
