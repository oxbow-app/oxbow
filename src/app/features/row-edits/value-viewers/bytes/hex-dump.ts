/** Bytes per line of the dump. */
const BYTES_PER_LINE = 16;
/** Lines shown at most; a longer value ends with a line saying how much more there is. */
const MAX_LINES = 4096;

/**
 * A classic hex dump of a `bytes` value (lowercase hex): per line, the offset, 16 bytes in hex in two groups
 * of 8, and the printable ASCII characters (a dot for the rest).
 *
 *     00000000  89 50 4e 47 0d 0a 1a 0a  00 00 00 0d 49 48 44 52  .PNG........IHDR
 */
export function hexDump(hex: string): string {
  const size = hex.length / 2;
  const lineCount = Math.ceil(size / BYTES_PER_LINE);
  const lines: string[] = [];
  for (let line = 0; line < Math.min(lineCount, MAX_LINES); line++) {
    const start = line * BYTES_PER_LINE;
    const bytes = Array.from({ length: Math.min(BYTES_PER_LINE, size - start) }, (_, i) =>
      parseInt(hex.slice((start + i) * 2, (start + i) * 2 + 2), 16),
    );
    lines.push(dumpLine(start, bytes));
  }
  if (lineCount > MAX_LINES) {
    const rest = size - MAX_LINES * BYTES_PER_LINE;
    lines.push(`… ${rest.toLocaleString('en-US')} more bytes`);
  }
  return lines.join('\n');
}

function dumpLine(offset: number, bytes: readonly number[]): string {
  const cells = Array.from({ length: BYTES_PER_LINE }, (_, i) =>
    i < bytes.length ? bytes[i].toString(16).padStart(2, '0') : '  ',
  );
  const hexPart = `${cells.slice(0, 8).join(' ')}  ${cells.slice(8).join(' ')}`;
  const ascii = bytes
    .map((byte) => (byte >= 0x20 && byte < 0x7f ? String.fromCharCode(byte) : '.'))
    .join('');
  return `${offset.toString(16).padStart(8, '0')}  ${hexPart}  ${ascii}`;
}
