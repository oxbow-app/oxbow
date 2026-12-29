import { DISPLAY_TEXT_LIMIT } from '@results/cells/format/display-text-limit';

/** Folds a value onto one line (newlines become `↵`, tabs a space) and cuts it at the display limit. */
export function truncateText(text: string, limit: number = DISPLAY_TEXT_LIMIT): string {
  const head = text.length > limit * 2 ? text.slice(0, limit * 2) : text;
  const oneLine = head.replace(/\r\n|\r|\n/g, '↵').replace(/\t/g, ' ');
  if (oneLine.length <= limit && head.length === text.length) {
    return oneLine;
  }
  return `${oneLine.slice(0, limit)}…`;
}
