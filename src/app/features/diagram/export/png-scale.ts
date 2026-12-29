/** The PNG's pixels per diagram unit: sharp on screens with a pixel ratio of 2. */
export const PNG_SCALE = 2;
/** The longest side a canvas can have in both WebKit and Chromium webviews. */
const MAX_SIDE = 16384;
/** Pixels in a whole canvas, kept well under the roughly 268 million both webview engines allow. */
const MAX_AREA = 120_000_000;

/**
 * The pixels per diagram unit a PNG of `width` × `height` units gets: `PNG_SCALE`, or the largest lower scale
 * that keeps each side within `MAX_SIDE` and the whole image within `MAX_AREA`.
 */
export function pngScale(width: number, height: number): number {
  const bySide = MAX_SIDE / Math.max(width, height);
  const byArea = Math.sqrt(MAX_AREA / (width * height));
  return Math.min(PNG_SCALE, bySide, byArea);
}
