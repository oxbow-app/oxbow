import { TlsMode } from '@connections/ipc/connection-config';

/** A TLS mode as the connection sheet offers it: a short label for the popup and a one-line hint. */
export type TlsOption = {
  mode: TlsMode;
  label: string;
  hint: string;
};
