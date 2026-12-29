const MINUTE_MS = 60_000;
const HOUR_MS = 60 * MINUTE_MS;
const DAY_MS = 24 * HOUR_MS;

type EntryFormatters = { time: Intl.DateTimeFormat; date: Intl.DateTimeFormat };

/** One pair of formatters per locale: creating them is the slow part, and the history formats hundreds of rows. */
const formattersByLocale = new Map<string, EntryFormatters>();

/**
 * When a history entry ran, as short as it can be said: "Just now", "5 min ago", the clock time for earlier
 * today ("14:03"), "Yesterday 14:03", then the date ("Oct 19, 14:03").
 */
export function formatEntryTime(now: number, at: number, locale?: string): string {
  const age = now - at;
  if (age < MINUTE_MS) {
    return 'Just now';
  }
  if (age < HOUR_MS) {
    return `${Math.floor(age / MINUTE_MS)} min ago`;
  }
  const formatters = formattersFor(locale);
  const time = formatters.time.format(at);
  const days = daysBetween(at, now);
  if (days <= 0) {
    return time;
  }
  if (days === 1) {
    return `Yesterday ${time}`;
  }
  const date = formatters.date.format(at);
  return `${date}, ${time}`;
}

/** Calendar days from `earlier` to `later`, in local time. */
function daysBetween(earlier: number, later: number): number {
  const startOf = (ms: number) => new Date(ms).setHours(0, 0, 0, 0);
  return Math.round((startOf(later) - startOf(earlier)) / DAY_MS);
}

function formattersFor(locale: string | undefined): EntryFormatters {
  const key = locale ?? '';
  const known = formattersByLocale.get(key);
  if (known !== undefined) {
    return known;
  }
  const formatters = {
    time: new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', hour12: false }),
    date: new Intl.DateTimeFormat(locale, { month: 'short', day: 'numeric' }),
  };
  formattersByLocale.set(key, formatters);
  return formatters;
}
