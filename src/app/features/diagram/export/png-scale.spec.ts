import { PNG_SCALE, pngScale } from '@diagram/export/png-scale';

describe('pngScale', () => {
  it('is the full scale while the image fits', () => {
    expect(pngScale(3000, 2000)).toBe(PNG_SCALE);
    expect(pngScale(6000, 4000)).toBe(PNG_SCALE);
  });

  it('keeps the longest side within 16384 pixels', () => {
    expect(pngScale(16384, 100)).toBe(1);
  });

  it('keeps the whole image within 120 million pixels', () => {
    const scale = pngScale(8000, 8000);

    expect(scale).toBeLessThan(PNG_SCALE);
    expect(Math.round(8000 * scale) * Math.round(8000 * scale)).toBeLessThanOrEqual(120_000_000);
  });
});
