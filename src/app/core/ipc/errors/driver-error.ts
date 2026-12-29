import { EngineKind } from '@core/ipc/common/engine-kind';

/**
 * Errors every database driver maps its native errors to (Rust `domain::DriverError`). `message` is the
 * server's or driver's text with secrets redacted; show it as detail, not as the headline.
 */
export type DriverError =
  | { kind: 'unsupportedEngine'; engine: EngineKind }
  | { kind: 'unreachable'; message: string; reason: UnreachableReason }
  | { kind: 'authenticationFailed'; message: string }
  | { kind: 'accessDenied'; message: string }
  | { kind: 'unsupportedAuthentication'; message: string }
  | { kind: 'databaseNotFound'; message: string }
  | { kind: 'tls'; message: string }
  | { kind: 'clientCertificate'; message: string }
  | { kind: 'query'; message: string; code: string | null }
  | { kind: 'cancelled' }
  | { kind: 'timedOut'; seconds: number }
  | { kind: 'connectionLost'; message: string }
  | { kind: 'sinkClosed' };

/** Why a server could not be reached (Rust `domain::UnreachableReason`): each one has a different fix. */
export type UnreachableReason = 'hostNotFound' | 'refused' | 'timedOut' | 'other';
