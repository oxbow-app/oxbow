/**
 * A name that needs no quoting in SQL, from a header or a file name: `First Name` → `first_name`,
 * `Ventas 2026.csv` → `ventas_2026`. Letters with accents are kept; anything else becomes `_`. A name that
 * would start with a digit gets a leading `_`; one with nothing left keeps the original text.
 */
export function sqlName(text: string): string {
  const name = text
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{N}_]+/gu, '_')
    .replace(/^_+|_+$/g, '');
  if (name === '') {
    return text.trim();
  }
  return /^\p{N}/u.test(name) ? `_${name}` : name;
}
