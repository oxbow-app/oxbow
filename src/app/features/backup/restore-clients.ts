import { EngineKind } from '@core/ipc/common/engine-kind';

/** The engine's own command-line client, which also restores an Oxbow backup (after `gunzip`). */
export const RESTORE_CLIENTS: Readonly<Record<EngineKind, string>> = {
  postgres: 'psql',
  mySql: 'mysql',
  mariaDb: 'mariadb',
  sqlite: 'sqlite3',
};
