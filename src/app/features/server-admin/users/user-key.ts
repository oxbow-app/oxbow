import { UserRef } from '@server-admin/ipc/server-user';

/** One key per user for the list: MySQL accounts with the same name differ by host. */
export function userKey(user: UserRef): string {
  return user.host === null ? user.name : `${user.name}@${user.host}`;
}
