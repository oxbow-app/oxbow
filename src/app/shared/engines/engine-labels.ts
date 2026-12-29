import { EngineKind } from '@core/ipc/common/engine-kind';

/** The product name of each engine, as the UI shows it. */
export const ENGINE_LABELS: Readonly<Record<EngineKind, string>> = {
  postgres: 'PostgreSQL',
  mySql: 'MySQL',
  mariaDb: 'MariaDB',
  sqlite: 'SQLite',
};
