import { EngineKind } from '@core/ipc/common/engine-kind';
import { ENGINE_TRAITS } from '@shared/engines/engine-traits';

/** Words a name cannot be used as without quotes, in either engine (a shared, conservative list). */
const RESERVED = new Set(
  (
    'all analyse analyze and any array as asc asymmetric both case cast check collate column constraint create ' +
    'cross current_date current_time current_timestamp current_user default deferrable desc distinct do else end ' +
    'except false fetch for foreign from grant group having in index initially inner intersect into is join key ' +
    'leading left like limit localtime localtimestamp natural not null offset on only or order outer overlaps ' +
    'placing primary references returning right select session_user set some symmetric table then to trailing ' +
    'true union unique update user using values when where window with'
  ).split(' '),
);

/**
 * MySQL 8.4's reserved words (the `(R)` entries of the manual's keyword list) that the shared list lacks.
 * Many are common column names (`rank`, `range`, `rows`, `condition`, `interval`, `change`), which MySQL
 * refuses unquoted.
 */
const MYSQL_RESERVED = new Set(
  (
    'accessible add alter asensitive before between bigint binary blob by call cascade change char character ' +
    'condition continue convert cube cume_dist cursor database databases day_hour day_microsecond day_minute ' +
    'day_second dec decimal declare delayed delete dense_rank describe deterministic distinctrow div double drop ' +
    'dual each elseif empty enclosed escaped exists exit explain first_value float float4 float8 force fulltext ' +
    'function generated get grouping groups high_priority hour_microsecond hour_minute hour_second if ignore ' +
    'infile inout insensitive insert int int1 int2 int3 int4 int8 integer interval io_after_gtids ' +
    'io_before_gtids iterate json_table keys kill lag last_value lateral lead leave linear lines load lock long ' +
    'longblob longtext loop low_priority manual master_bind master_ssl_verify_server_cert match maxvalue ' +
    'mediumblob mediumint mediumtext middleint minute_microsecond minute_second mod modifies no_write_to_binlog ' +
    'nth_value ntile numeric of optimize optimizer_costs option optionally out outfile over parallel partition ' +
    'percent_rank precision procedure purge qualify range rank read reads read_write real recursive regexp ' +
    'release rename repeat replace require resignal restrict return revoke rlike row rows row_number schema ' +
    'schemas second_microsecond sensitive separator show signal smallint spatial specific sql sqlexception ' +
    'sqlstate sqlwarning sql_big_result sql_calc_found_rows sql_small_result ssl starting stored straight_join ' +
    'system terminated tinyblob tinyint tinytext trigger undo unlock unsigned usage use utc_date utc_time ' +
    'utc_timestamp varbinary varchar varcharacter varying virtual while write xor year_month zerofill'
  ).split(' '),
);

/** Reserved words each engine adds to the shared list. */
const ENGINE_RESERVED: Readonly<Record<EngineKind, ReadonlySet<string>>> = {
  postgres: new Set(),
  mySql: MYSQL_RESERVED,
  mariaDb: MYSQL_RESERVED,
  sqlite: new Set([
    'abort',
    'attach',
    'autoincrement',
    'commit',
    'delete',
    'detach',
    'drop',
    'exists',
    'glob',
    'if',
    'insert',
    'isnull',
    'notnull',
    'pragma',
    'regexp',
    'rollback',
    'transaction',
    'vacuum',
  ]),
};

/** The names each engine reads back unchanged without quotes. */
const PLAIN_NAME: Readonly<Record<EngineKind, RegExp>> = {
  postgres: /^[a-z_][a-z0-9_$]*$/,
  mySql: /^[A-Za-z_][A-Za-z0-9_$]*$/,
  mariaDb: /^[A-Za-z_][A-Za-z0-9_$]*$/,
  sqlite: /^[A-Za-z_][A-Za-z0-9_$]*$/,
};

/** Whether `name` must be quoted to be read back as the same identifier: odd characters, a reserved word, or (PostgreSQL) capitals. */
export function needsQuotes(engine: EngineKind, name: string): boolean {
  const word = name.toLowerCase();
  return !PLAIN_NAME[engine].test(name) || RESERVED.has(word) || ENGINE_RESERVED[engine].has(word);
}

/** `name` quoted for the engine, always: `"My Table"` in PostgreSQL, `` `My Table` `` in MySQL. */
export function quoteIdentifier(engine: EngineKind, name: string): string {
  const quote = quoteCharacter(engine);
  return quote + name.replaceAll(quote, quote + quote) + quote;
}

/** `name` as the user should write it: quoted only when it has to be. */
export function formatIdentifier(engine: EngineKind, name: string): string {
  return needsQuotes(engine, name) ? quoteIdentifier(engine, name) : name;
}

export function quoteCharacter(engine: EngineKind): string {
  return ENGINE_TRAITS[engine].identifierQuote;
}
