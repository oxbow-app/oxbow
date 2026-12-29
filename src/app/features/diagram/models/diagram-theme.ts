/** A fill and the stroke that goes with it. */
export type DiagramPaint = {
  fill: string;
  stroke: string;
};

/** The colors and fonts a diagram image is drawn with: the app's tokens in the current theme, resolved. */
export type DiagramTheme = {
  canvas: string;
  card: string;
  header: string;
  border: string;
  borderStrong: string;
  line: string;
  textStrong: string;
  text: string;
  textFaint: string;
  primaryKey: string;
  foreignKey: string;
  added: DiagramPaint;
  edited: DiagramPaint;
  dropped: DiagramPaint;
  fontUi: string;
  fontMono: string;
};
