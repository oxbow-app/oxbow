import { McpLoginPrivileges } from '@mcp/ipc/mcp-login-privileges';
import { McpQueryAccess } from '@mcp/ipc/mcp-status';
import { LoginNote } from '@mcp/users/mcp-login-note/login-note';

/**
 * What to say about the login agents use, when it can do more than the connection lets agents ask for (changing
 * rows while queries are Read Only, dropping or altering tables always). Oxbow already stops that, so the note says
 * so first, and adds that a user with fewer grants has the database stop it too, which holds even if a statement
 * slipped past Oxbow's checks. Only dropping or altering tables, the costlier slip, is a warning.
 */
export function toLoginNote(privileges: McpLoginPrivileges, queries: McpQueryAccess): LoginNote {
  const changesTables = privileges.changesTables === true;
  const risky = [
    privileges.writesRows === true && queries !== 'readWrite' ? 'change rows' : null,
    changesTables ? 'drop or alter tables' : null,
  ].filter((power) => power !== null);
  if (risky.length > 0) {
    return {
      tone: changesTables ? 'warning' : 'guarded',
      user: privileges.user,
      text: `who can ${risky.join(' and ')}. Oxbow doesn’t let agents do that, and a user with fewer grants has the database refuse it too.`,
    };
  }
  if (privileges.writesRows === null || privileges.changesTables === null) {
    return {
      tone: 'unknown',
      user: privileges.user,
      text: 'who gets part of its grants through roles, which Oxbow can’t read.',
    };
  }
  return {
    tone: 'safe',
    user: privileges.user,
    text:
      queries === 'readWrite'
        ? 'who can change rows but not drop or alter tables.'
        : 'who can only read.',
  };
}
