import { LabelSegment } from '@schema/models/label-segment';

/** Cuts `label` into runs, marking each case-insensitive occurrence of `needle` (already lower-cased). */
export function splitLabel(label: string, needle: string): LabelSegment[] {
  if (needle === '') {
    return [{ text: label, match: false }];
  }
  const lower = label.toLowerCase();
  const segments: LabelSegment[] = [];
  let cursor = 0;
  let hit = lower.indexOf(needle);
  while (hit !== -1) {
    if (hit > cursor) {
      segments.push({ text: label.slice(cursor, hit), match: false });
    }
    segments.push({ text: label.slice(hit, hit + needle.length), match: true });
    cursor = hit + needle.length;
    hit = lower.indexOf(needle, cursor);
  }
  if (cursor < label.length) {
    segments.push({ text: label.slice(cursor), match: false });
  }
  return segments;
}
