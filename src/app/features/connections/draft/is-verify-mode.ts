import { TlsMode } from '@connections/ipc/connection-config';

/** The modes that check the server certificate, and so take a CA file. */
export function isVerifyMode(mode: TlsMode): boolean {
  return mode === 'verifyCa' || mode === 'verifyFull';
}
