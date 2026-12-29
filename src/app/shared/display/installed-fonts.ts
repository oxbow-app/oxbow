/** Text whose width differs between almost any two fonts. */
const SAMPLE = 'mmmmmmmmmmlli10OO@#';
/** Generic families a missing font falls back to; a font is installed when its text differs from one of them. */
const FALLBACKS = ['monospace', 'serif', 'sans-serif'];

/**
 * The fonts of `candidates` this system has, in order. The page cannot list fonts, so each is measured on a canvas
 * against the generic families it would fall back to: a font that is missing draws exactly like them.
 */
export function installedFonts(candidates: readonly string[]): string[] {
  const context = document.createElement('canvas').getContext('2d');
  if (context === null) {
    return [];
  }
  const width = (font: string): number => {
    context.font = `72px ${font}`;
    return context.measureText(SAMPLE).width;
  };
  const fallbackWidths = FALLBACKS.map(width);
  return candidates.filter((candidate) =>
    FALLBACKS.some(
      (fallback, index) => width(`"${candidate}", ${fallback}`) !== fallbackWidths[index],
    ),
  );
}
