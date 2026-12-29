import { pngScale } from '@diagram/export/png-scale';

/**
 * Draws a standalone SVG document (without `foreignObject`, so the canvas stays readable) of `width` ×
 * `height` units as a PNG at `pngScale`, which is lower for very large diagrams. Rejects when the webview
 * cannot draw or encode it.
 */
export async function svgToPng(svg: string, width: number, height: number): Promise<Uint8Array> {
  const scale = pngScale(width, height);
  const image = await loadImage(svg);
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(width * scale));
  canvas.height = Math.max(1, Math.round(height * scale));
  const context = canvas.getContext('2d');
  if (context === null) {
    throw new Error('the canvas has no 2D context');
  }
  context.drawImage(image, 0, 0, canvas.width, canvas.height);
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'));
  if (blob === null) {
    throw new Error('the canvas could not encode a PNG');
  }
  return new Uint8Array(await blob.arrayBuffer());
}

function loadImage(svg: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => reject(new Error('the diagram could not be drawn as an image'));
    image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  });
}
