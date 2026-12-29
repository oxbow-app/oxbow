import { FileFilter } from '@core/ipc/app/file-filter';

/** The open panel's file types for a CA certificate (PEM, under its usual extensions). */
export const CERTIFICATE_FILTERS: readonly FileFilter[] = [
  { name: 'Certificate', extensions: ['pem', 'crt', 'cer'] },
];
