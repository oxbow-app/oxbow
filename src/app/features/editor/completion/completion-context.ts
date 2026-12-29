import { EngineKind } from '@core/ipc/common/engine-kind';
import { quoteCharacter } from './quote-identifier';

/**
 * What the user is typing at the cursor: the word (with its opening quote, if it has one) that starts at
 * `from`, and the dotted names before it. `ord` in `FROM sales.ord` has `qualifier: ['sales']`.
 */
export type CompletionContext = {
  from: number;
  typed: string;
  qualifier: string[];
  /** The word started with an opening quote. */
  quoted: boolean;
};

const WORD_CHAR = /[\p{L}\p{N}_$]/u;
const MAX_QUALIFIER_PARTS = 3;

/** Reads the context from `text`, which ends at the cursor. Positions are indexes into `text`. */
export function completionContextAt(engine: EngineKind, text: string): CompletionContext {
  const quote = quoteCharacter(engine);
  const { from, quoted } = wordStart(text, quote);
  const qualifier: string[] = [];
  let position = from;
  while (qualifier.length < MAX_QUALIFIER_PARTS && text[position - 1] === '.') {
    const part = nameEndingAt(text, position - 1, quote);
    if (part === undefined) {
      break;
    }
    qualifier.unshift(part.name);
    position = part.start;
  }
  return { from, typed: text.slice(from), qualifier, quoted };
}

/** Where the word at the end of `text` starts. Inside an unclosed quote the word runs back to the quote. */
function wordStart(text: string, quote: string): { from: number; quoted: boolean } {
  const lineStart = text.lastIndexOf('\n') + 1;
  const line = text.slice(lineStart);
  const quotes = line.split(quote).length - 1;
  if (quotes % 2 === 1) {
    return { from: lineStart + line.lastIndexOf(quote), quoted: true };
  }
  let from = text.length;
  while (from > 0 && WORD_CHAR.test(text[from - 1])) {
    from--;
  }
  return { from, quoted: false };
}

/** The plain or quoted name that ends right before `end`. */
function nameEndingAt(
  text: string,
  end: number,
  quote: string,
): { name: string; start: number } | undefined {
  if (text[end - 1] === quote) {
    const open = openingQuote(text, end - 1, quote);
    if (open === -1) {
      return undefined;
    }
    return { name: text.slice(open + 1, end - 1).replaceAll(quote + quote, quote), start: open };
  }
  let start = end;
  while (start > 0 && WORD_CHAR.test(text[start - 1])) {
    start--;
  }
  return start === end ? undefined : { name: text.slice(start, end), start };
}

/** The index of the quote that opens the quoted name closed by the quote at `close`; doubled quotes belong to the name. */
function openingQuote(text: string, close: number, quote: string): number {
  let i = close - 1;
  while (i >= 0) {
    if (text[i] !== quote) {
      i--;
    } else if (text[i - 1] === quote) {
      i -= 2;
    } else {
      return i;
    }
  }
  return -1;
}
