import { FileFilter } from '@core/ipc/app/file-filter';

/** The open panel's file types for a TLS client key (PEM, under its usual extensions). */
export const PRIVATE_KEY_FILTERS: readonly FileFilter[] = [
  { name: 'Private Key', extensions: ['key', 'pem'] },
];
