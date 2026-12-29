/** JSON text with the whitespace between tokens removed; whitespace inside strings is kept. */
export function compactJson(text: string): string {
  let compact = '';
  let inString = false;
  let escaped = false;
  for (const char of text) {
    if (inString) {
      compact += char;
      if (escaped) {
        escaped = false;
      } else if (char === '\\') {
        escaped = true;
      } else if (char === '"') {
        inString = false;
      }
      continue;
    }
    if (char === ' ' || char === '\n' || char === '\r' || char === '\t') {
      continue;
    }
    inString = char === '"';
    compact += char;
  }
  return compact;
}
