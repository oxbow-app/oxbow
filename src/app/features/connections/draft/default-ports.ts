import { EngineKind } from '@core/ipc/common/engine-kind';

/** Each engine's standard port, filled in for a new connection and when the engine changes. */
export const DEFAULT_PORTS: Readonly<Record<EngineKind, number>> = {
  postgres: 5432,
  mySql: 3306,
  mariaDb: 3306,
  sqlite: 0,
};
