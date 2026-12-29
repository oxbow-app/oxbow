/** How loud a server message is: warnings stand out, everything else (notices, notes, info, log) is muted. */
export type ServerMessageLevel = 'warning' | 'error' | 'muted';

export function serverMessageLevel(severity: string): ServerMessageLevel {
  switch (severity.toUpperCase()) {
    case 'WARNING':
      return 'warning';
    case 'ERROR':
      return 'error';
    default:
      return 'muted';
  }
}
