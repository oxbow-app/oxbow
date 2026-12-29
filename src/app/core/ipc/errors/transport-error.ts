/**
 * Frontend-only: the call never reached a command or Tauri rejected it before (unknown command, arguments
 * that do not deserialize). Tauri reports these as plain strings, kept here as `message`.
 */
export type TransportError = { kind: 'transport'; message: string };
