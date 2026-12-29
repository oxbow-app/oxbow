import { ServerProcess } from '@server-admin/ipc/process-list';

/** A Cancel Query or Kill Session the user asked for, waiting for confirmation. */
export type StopRequest = {
  process: ServerProcess;
  action: 'cancelQuery' | 'killSession';
};
