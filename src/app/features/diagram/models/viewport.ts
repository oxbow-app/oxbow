/**
 * What part of the diagram the canvas shows: the diagram point drawn at the canvas's top left corner is
 * `(-x / zoom, -y / zoom)`, so a diagram point `p` lands at `p * zoom + (x, y)` on screen.
 */
export type Viewport = {
  x: number;
  y: number;
  zoom: number;
};
