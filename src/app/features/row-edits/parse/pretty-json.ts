import { compactJson } from './compact-json';

/**
 * JSON indented by two spaces for editing, or the text unchanged when it is not JSON or when indenting it
 * would change it: JavaScript rounds big numbers, rewrites `1.0` as `1` and drops repeated keys, so the text
 * is reformatted only when parsing it loses nothing.
 */
export function prettyJson(text: string): string {
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    return text;
  }
  if (JSON.stringify(parsed) !== compactJson(text)) {
    return text;
  }
  return JSON.stringify(parsed, null, 2);
}
