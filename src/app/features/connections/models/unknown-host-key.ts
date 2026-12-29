import { TunnelError } from '@core/ipc/errors/tunnel-error';

/** The error of an SSH server whose host key no known hosts file records: what the trust prompt shows. */
export type UnknownHostKey = Extract<TunnelError, { kind: 'sshUnknownHostKey' }>;
