import { EngineKind } from '@core/ipc/common/engine-kind';

/** What the UI needs to know about an engine's SQL and behavior, so a new engine is one entry here. */
export interface EngineTraits {
  /** Whether a database is a local file (its path in `database`) rather than something on a server. */
  readonly fileBased: boolean;
  /** Whether tables and columns can have a comment. */
  readonly comments: boolean;
  /** The type of the numbered key a new table starts with. */
  readonly newKeyType: string;
  /** Whether a database can be switched for another on the same connection. */
  readonly switchesDatabase: boolean;
  /** Whether the server has sessions, databases and users to administer (Processes, Users). */
  readonly serverAdmin: boolean;
  /** The character that quotes a name. */
  readonly identifierQuote: '"' | '`';
  /** Whether `"text"` is a string rather than a quoted name. */
  readonly doubleQuotedStrings: boolean;
  /** Whether a backslash escapes the next character inside a string. */
  readonly backslashEscapes: boolean;
  /** Whether `#` starts a comment. */
  readonly hashComments: boolean;
  /** Whether `$tag$ ... $tag$` is a string. */
  readonly dollarQuotes: boolean;
  /** Whether scripts may hold client `DELIMITER` lines. */
  readonly delimiterCommands: boolean;
  /** The `sql-formatter` language. */
  readonly formatterLanguage: 'postgresql' | 'mysql' | 'mariadb' | 'sqlite';
  /** Whether a `bit` column holds a number rather than a bit string. */
  readonly bitIsNumber: boolean;
  /** Whether a batch of schema changes that fails leaves nothing behind. */
  readonly transactionalDdl: boolean;
  /** Whether a database holds several schemas, so one of them can be backed up on its own. */
  readonly schemasInDatabase: boolean;
  /** Whether the server can create another database to restore into. */
  readonly createsDatabases: boolean;
  /** Whether a column can have a UUID type of its own, rather than keeping UUIDs as text. */
  readonly uuidType: boolean;
  /** The schema an unqualified table name resolves to, given the connection's database. */
  defaultSchema(database: string | null): string | null;
}

const MYSQL_TRAITS: EngineTraits = {
  fileBased: false,
  comments: true,
  newKeyType: 'bigint',
  switchesDatabase: true,
  serverAdmin: true,
  identifierQuote: '`',
  doubleQuotedStrings: true,
  backslashEscapes: true,
  hashComments: true,
  dollarQuotes: false,
  delimiterCommands: true,
  formatterLanguage: 'mysql',
  bitIsNumber: true,
  transactionalDdl: false,
  schemasInDatabase: false,
  createsDatabases: true,
  uuidType: false,
  defaultSchema: (database) => database,
};

/** A `Record`, so the compiler lists every place to fill in when an engine is added. */
export const ENGINE_TRAITS: Readonly<Record<EngineKind, EngineTraits>> = {
  postgres: {
    fileBased: false,
    comments: true,
    newKeyType: 'bigint',
    switchesDatabase: true,
    serverAdmin: true,
    identifierQuote: '"',
    doubleQuotedStrings: false,
    backslashEscapes: false,
    hashComments: false,
    dollarQuotes: true,
    delimiterCommands: false,
    formatterLanguage: 'postgresql',
    bitIsNumber: false,
    transactionalDdl: true,
    schemasInDatabase: true,
    createsDatabases: true,
    uuidType: true,
    defaultSchema: () => 'public',
  },
  mySql: MYSQL_TRAITS,
  // MariaDB speaks MySQL's SQL; only the formatter has a language of its own, and it has a `uuid` type (10.7).
  mariaDb: { ...MYSQL_TRAITS, formatterLanguage: 'mariadb', uuidType: true },
  sqlite: {
    fileBased: true,
    comments: false,
    // Only this exact spelling makes the key the rowid, which numbers rows by itself.
    newKeyType: 'INTEGER',
    switchesDatabase: false,
    serverAdmin: false,
    identifierQuote: '"',
    doubleQuotedStrings: false,
    backslashEscapes: false,
    hashComments: false,
    dollarQuotes: false,
    delimiterCommands: false,
    formatterLanguage: 'sqlite',
    bitIsNumber: false,
    transactionalDdl: true,
    schemasInDatabase: false,
    createsDatabases: false,
    uuidType: false,
    defaultSchema: () => 'main',
  },
};
