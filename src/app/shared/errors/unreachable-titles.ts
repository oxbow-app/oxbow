import { UnreachableReason } from '@core/ipc/errors/driver-error';

/** What to check for each reason a server could not be reached. A `Record`, so a new reason needs copy. */
export const UNREACHABLE_TITLES: Readonly<Record<UnreachableReason, string>> = {
  hostNotFound: 'Can’t find this host. Check how it’s spelled, and that you’re online.',
  refused: 'Nothing is listening on this port. Check the port, and that the database is running.',
  timedOut:
    'The server didn’t answer in time. Check the host, and whether a firewall or VPN is in the way.',
  other: 'Can’t reach the server. Check the host and port, and that the database is running.',
};
