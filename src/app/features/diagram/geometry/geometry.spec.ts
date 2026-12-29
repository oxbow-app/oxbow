import { cardHeight } from '@diagram/geometry/card-height';
import { DIAGRAM_METRICS } from '@diagram/geometry/diagram-metrics';
import { fitToView } from '@diagram/geometry/fit-to-view';
import { placeNewCards } from '@diagram/geometry/place-new-cards';
import { routeEdge } from '@diagram/geometry/route-edge';
import { zoomAt } from '@diagram/geometry/zoom-at';
import { TableBox } from '@diagram/models/table-box';

const box = (name: string, x: number, y: number, rows = 3): TableBox => ({
  name,
  x,
  y,
  width: DIAGRAM_METRICS.width,
  height: cardHeight(rows),
});

/** The vertical middle of row `row` of a card at `y`. */
const middle = (y: number, row: number) =>
  y + DIAGRAM_METRICS.header + (row + 0.5) * DIAGRAM_METRICS.row;

describe('routeEdge', () => {
  it('leaves from the side facing the other card, at each row', () => {
    const orders = box('orders', 400, 0);
    const users = box('users', 0, 100);

    expect(routeEdge(orders, 1, users, 0)).toBe(
      `M 400 ${middle(0, 1)} H 320 V ${middle(100, 0)} H 240`,
    );
    expect(routeEdge(users, 0, orders, 2)).toBe(
      `M 240 ${middle(100, 0)} H 320 V ${middle(0, 2)} H 400`,
    );
  });

  it('joins stacked cards, and a table that references itself, on the right', () => {
    const top = box('a', 0, 0);
    const below = box('b', 50, 300);

    expect(routeEdge(top, 0, below, 0)).toBe(
      `M 240 ${middle(0, 0)} H 310 V ${middle(300, 0)} H 290`,
    );
    expect(routeEdge(top, 0, top, 1)).toBe(`M 240 ${middle(0, 0)} H 260 V ${middle(0, 1)} H 240`);
  });
});

describe('fitToView', () => {
  it('centers every card in the canvas without zooming past 100 %', () => {
    const viewport = fitToView([box('a', 0, 0, 0)], 1000, 600);

    expect(viewport.zoom).toBe(1);
    expect(viewport.x).toBe((1000 - DIAGRAM_METRICS.width) / 2);
  });

  it('zooms out to fit a wide diagram', () => {
    const viewport = fitToView([box('a', 0, 0), box('b', 4000, 0)], 1000, 600);

    expect(viewport.zoom).toBeCloseTo((1000 - 64) / (4000 + DIAGRAM_METRICS.width));
  });

  it('is the origin at 100 % with no cards', () => {
    expect(fitToView([], 800, 600)).toEqual({ x: 0, y: 0, zoom: 1 });
  });
});

describe('zoomAt', () => {
  it('keeps the diagram point under the pointer in place, within the limits', () => {
    const viewport = zoomAt({ x: 100, y: 50, zoom: 1 }, 2, 300, 250);
    // The diagram point under (300, 250) was (200, 200); it still is.
    expect((300 - viewport.x) / viewport.zoom).toBe(200);
    expect((250 - viewport.y) / viewport.zoom).toBe(200);
    expect(zoomAt(viewport, 100, 0, 0).zoom).toBe(2);
    expect(zoomAt(viewport, 0, 0, 0).zoom).toBe(0.1);
  });
});

describe('placeNewCards', () => {
  it('puts the cards without a position in rows under the placed ones', () => {
    const cards = [
      { name: 'a', height: 100 },
      { name: 'b', height: 50 },
      { name: 'c', height: 80 },
    ];

    const added = placeNewCards(cards, { a: { x: 10, y: 20 } });

    const top = 20 + 100 + DIAGRAM_METRICS.gap * 2;
    expect(added).toEqual({
      b: { x: 10, y: top },
      c: { x: 10 + DIAGRAM_METRICS.width + DIAGRAM_METRICS.gap, y: top },
    });
  });

  it('starts at the origin when nothing is placed, and ignores positions of gone tables', () => {
    expect(placeNewCards([{ name: 'a', height: 10 }], { gone: { x: 500, y: 500 } })).toEqual({
      a: { x: 0, y: 0 },
    });
  });
});
