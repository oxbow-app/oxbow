import { ImportSource } from '@connections/import/ipc/scan-report';

/** How the sheet names each source. */
export const SOURCE_LABELS: Record<ImportSource, string> = {
  tablePlus: 'TablePlus',
  dbeaver: 'DBeaver',
  dataGrip: 'DataGrip',
  pgpass: '~/.pgpass',
  myCnf: '~/.my.cnf',
};
