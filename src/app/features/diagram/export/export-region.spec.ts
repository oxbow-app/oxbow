import { exportRegion } from '@diagram/export/export-region';

const boxes = [
  { name: 'a', x: 0, y: 0, width: 240, height: 100 },
  { name: 'b', x: 400, y: 200, width: 240, height: 100 },
];

describe('exportRegion', () => {
  it('wraps every card with a margin for the whole diagram', () => {
    expect(exportRegion('all', boxes, { x: 0, y: 0, zoom: 1 }, { width: 10, height: 10 })).toEqual({
      x: -24,
      y: -24,
      width: 688,
      height: 348,
    });
  });

  it('is the window the canvas shows, in diagram units, for the visible part', () => {
    expect(
      exportRegion('visible', boxes, { x: -100, y: -50, zoom: 0.5 }, { width: 600, height: 400 }),
    ).toEqual({ x: 200, y: 100, width: 1200, height: 800 });
  });

  it('has nothing to draw without cards or without a canvas', () => {
    const viewport = { x: 0, y: 0, zoom: 1 };
    expect(exportRegion('all', [], viewport, { width: 10, height: 10 })).toBeUndefined();
    expect(exportRegion('visible', boxes, viewport, { width: 0, height: 0 })).toBeUndefined();
  });
});
