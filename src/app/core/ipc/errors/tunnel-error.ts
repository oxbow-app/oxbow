/**
 * Why the SSH tunnel of a connection could not be opened (Rust `tunnel::TunnelError`). `message` is the SSH
 * library's text, never a secret; show it as detail. `sshUnknownHostKey` carries the server's key so the user can
 * trust it after checking the fingerprint (`trustHostKey`); a mismatch can never be trusted from the app.
 */
export type TunnelError =
  | { kind: 'sshUnreachable'; message: string }
  | { kind: 'sshAuthFailed'; message: string }
  | { kind: 'sshKey'; message: string }
  | { kind: 'sshAgent'; message: string }
  | {
      kind: 'sshUnknownHostKey';
      host: string;
      port: number;
      algorithm: string;
      fingerprint: string;
      publicKey: string;
    }
  | {
      kind: 'sshHostKeyMismatch';
      host: string;
      port: number;
      algorithm: string;
      fingerprint: string;
    }
  | { kind: 'sshForwardRefused'; host: string; port: number; message: string }
  | { kind: 'sshKnownHosts'; message: string };
