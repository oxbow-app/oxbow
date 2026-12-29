const pad = (value: number): string => String(value).padStart(2, '0');

/** `2026-11-10` and `14`, `32`, `05` of `date`, in the computer's own time zone. */
function parts(date: Date): { day: string; time: [string, string, string] } {
  return {
    day: `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`,
    time: [pad(date.getHours()), pad(date.getMinutes()), pad(date.getSeconds())],
  };
}

/**
 * The name of a backup made at `date`: `2026-11-10 14.32.05.sql.gz`. Dots between the time's parts, since a
 * colon cannot be in a file name on every system; the names sort by date.
 */
export function backupFileName(date: Date): string {
  const { day, time } = parts(date);
  return `${day} ${time.join('.')}.sql.gz`;
}

/** `date` for the backup file's header: `2026-11-10 14:32:05`, local time. */
export function backupCreatedText(date: Date): string {
  const { day, time } = parts(date);
  return `${day} ${time.join(':')}`;
}
