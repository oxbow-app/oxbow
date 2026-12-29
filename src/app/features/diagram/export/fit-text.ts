const ELLIPSIS = '…';

/**
 * `text` cut with an ellipsis to fit `maxWidth`, as the cards cut long names; `measure` gives a text's width
 * in the font it is drawn with. Empty when not even the ellipsis fits.
 */
export function fitText(text: string, maxWidth: number, measure: (text: string) => number): string {
  if (measure(text) <= maxWidth) {
    return text;
  }
  let length = text.length;
  while (length > 0 && measure(text.slice(0, length) + ELLIPSIS) > maxWidth) {
    length -= 1;
  }
  if (length === 0 && measure(ELLIPSIS) > maxWidth) {
    return '';
  }
  return text.slice(0, length) + ELLIPSIS;
}
