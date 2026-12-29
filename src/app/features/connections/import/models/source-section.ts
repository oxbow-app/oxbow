import { ConnectionConfig } from '@connections/ipc/connection-config';
import { ImportSource } from '@connections/import/ipc/scan-report';

/** One found connection as the sheet lists it: what it is, and short tags for what the import brings or not. */
export type FoundRow = {
  key: string;
  config: ConnectionConfig;
  tags: string[];
};

/** One source in the Import Connections sheet: its name, what it says, and its connections. */
export type SourceSection = {
  source: ImportSource;
  label: string;
  notes: string[];
  connections: FoundRow[];
};
