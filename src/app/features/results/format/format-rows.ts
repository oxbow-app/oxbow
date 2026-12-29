const COUNT = new Intl.NumberFormat('en-US');

/** "1 row", "1,234 rows"; with `affected`, "3 rows affected". */
export function formatRows(count: number, affected = false): string {
  const noun = count === 1 ? 'row' : 'rows';
  const text = `${COUNT.format(count)} ${noun}`;
  return affected ? `${text} affected` : text;
}
