import { AdminRefusal } from '@core/ipc/errors/admin-refusal';

/** What each administration refusal tells the user; nothing was sent to the server. */
export const ADMIN_REFUSALS: Readonly<Record<AdminRefusal, string>> = {
  noServer: 'This connection opens a file, so it has no server sessions, databases or users.',
  invalidUserName:
    'Use up to 32 letters, digits and underscores for the name, starting with a letter.',
  invalidDatabaseName: 'Enter a database name the server can keep (up to 63 characters).',
  invalidHost: 'Enter the host the user connects from, or % for any host.',
  emptyPassword: 'Enter a password.',
  invalidPrivileges: 'Choose at least one privilege.',
  unsupportedScope: 'This server has no privileges on that kind of object.',
  unknownEncoding: 'Choose one of the listed encodings.',
  emptyScope: 'Choose what the privileges apply to.',
  currentDatabase: 'That’s the database in use. Switch to another one first.',
  systemDatabase: 'That database belongs to the server, so Oxbow doesn’t drop it.',
  processEnded: 'That session had already ended.',
};
