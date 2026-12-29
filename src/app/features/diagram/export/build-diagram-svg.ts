import { DIAGRAM_METRICS } from '@diagram/geometry/diagram-metrics';
import { DiagramImage, ImageCard, ImageColumn, ImageEdge } from '@diagram/export/diagram-image';
import { escapeXml } from '@diagram/export/escape-xml';
import { fitText } from '@diagram/export/fit-text';
import { ChangeMark } from '@diagram/models/change-mark';
import { DiagramPaint, DiagramTheme } from '@diagram/models/diagram-theme';

/** The card's corner radius, the app's `--radius-md`. */
const RADIUS = 6;
/** Space at the card's sides, and between its columns of text. */
const PAD = 8;
/** The key column's width, as the cards' icon column. */
const KEY_WIDTH = 16;
const KEY_DOT = 3;
const TEXT_SIZE = 13;

/**
 * The diagram as a standalone SVG document: the cards and foreign key lines of `image.region`, drawn from the
 * model with the theme's colors (not copied from the page, so the file does not depend on its CSS or fonts).
 * Keys are a colored dot and the table or view kind is left out; the colors of pending changes are kept.
 */
export function buildDiagramSvg(image: DiagramImage): string {
  const { region, theme } = image;
  const view = `${region.x} ${region.y} ${region.width} ${region.height}`;
  return [
    `<svg xmlns="http://www.w3.org/2000/svg" width="${region.width}" height="${region.height}" viewBox="${view}">`,
    defs(theme),
    `<rect x="${region.x}" y="${region.y}" width="${region.width}" height="${region.height}" fill="${theme.canvas}"/>`,
    ...image.edges.map((edge) => edgeElement(edge, theme)),
    ...image.cards.map((card, index) => cardElement(card, index, image)),
    '</svg>',
  ].join('\n');
}

function defs(theme: DiagramTheme): string {
  return `<defs>
<marker id="many" viewBox="0 0 8 8" refX="4" refY="4" markerWidth="8" markerHeight="8"><circle cx="4" cy="4" r="2.5" fill="${theme.line}"/></marker>
<marker id="one" viewBox="0 0 8 12" refX="7" refY="6" markerWidth="8" markerHeight="12" orient="auto"><path d="M 7 1 V 11" stroke="${theme.line}" stroke-width="1.5" fill="none"/></marker>
</defs>`;
}

function edgeElement(edge: ImageEdge, theme: DiagramTheme): string {
  const stroke = edge.mark === 'added' ? theme.added.stroke : theme.line;
  const color = edge.mark === 'dropped' ? theme.dropped.stroke : stroke;
  const dashes = edge.mark === 'dropped' ? ' stroke-dasharray="4 4"' : '';
  return `<path d="${edge.path}" fill="none" stroke="${color}" stroke-width="1.25"${dashes} marker-start="url(#many)" marker-end="url(#one)"/>`;
}

function paintOf(mark: ChangeMark | null, theme: DiagramTheme): DiagramPaint | undefined {
  if (mark === null) {
    return undefined;
  }
  return { added: theme.added, edited: theme.edited, dropped: theme.dropped }[mark];
}

function cardElement(card: ImageCard, index: number, image: DiagramImage): string {
  const { theme, measure } = image;
  const { x, y, width, height } = card.box;
  const clip = `card-${index}`;
  const paint = paintOf(card.mark, theme);
  const headerFill = card.mark === 'edited' ? theme.header : (paint?.fill ?? theme.header);
  const stroke = card.mark === null ? theme.borderStrong : (paint?.stroke ?? theme.borderStrong);
  const textX = x + PAD + KEY_WIDTH + PAD;
  const headerFont = `600 ${TEXT_SIZE}px ${theme.fontUi}`;
  const title = fitText(card.box.name, width - (textX - x) - PAD, (text) =>
    measure(text, headerFont),
  );
  const struck = card.mark === 'dropped' ? ' text-decoration="line-through"' : '';
  return [
    `<g>`,
    `<clipPath id="${clip}"><rect x="${x}" y="${y}" width="${width}" height="${height}" rx="${RADIUS}"/></clipPath>`,
    `<g clip-path="url(#${clip})">`,
    `<rect x="${x}" y="${y}" width="${width}" height="${height}" fill="${theme.card}"/>`,
    `<rect x="${x}" y="${y}" width="${width}" height="${DIAGRAM_METRICS.header}" fill="${headerFill}"/>`,
    `<path d="M ${x} ${y + DIAGRAM_METRICS.header} H ${x + width}" stroke="${theme.border}"/>`,
    ...card.columns.map((column, row) => columnElement(card, column, row, image)),
    `</g>`,
    `<rect x="${x}" y="${y}" width="${width}" height="${height}" rx="${RADIUS}" fill="none" stroke="${stroke}"/>`,
    `<text x="${textX}" y="${y + DIAGRAM_METRICS.header / 2}" dominant-baseline="central" font-family="${escapeXml(theme.fontUi)}" font-size="${TEXT_SIZE}" font-weight="600" fill="${theme.textStrong}"${struck}>${escapeXml(title)}</text>`,
    `</g>`,
  ].join('\n');
}

function columnElement(
  card: ImageCard,
  column: ImageColumn,
  row: number,
  image: DiagramImage,
): string {
  const { theme, measure } = image;
  const { x, y, width } = card.box;
  const top = y + DIAGRAM_METRICS.header + row * DIAGRAM_METRICS.row;
  const middle = top + DIAGRAM_METRICS.row / 2;
  const paint = paintOf(column.mark, theme);
  const nameFont = `${column.nullable ? 400 : 500} ${TEXT_SIZE}px ${theme.fontUi}`;
  const typeFont = `${TEXT_SIZE}px ${theme.fontMono}`;
  const nameX = x + PAD + KEY_WIDTH + PAD;
  const right = x + width - PAD;
  const name = fitText(column.name, right - nameX, (text) => measure(text, nameFont));
  const typeRoom = right - (nameX + measure(name, nameFont) + PAD);
  const type = fitText(column.dataType, typeRoom, (text) => measure(text, typeFont));
  const struck = column.mark === 'dropped' ? ' text-decoration="line-through"' : '';
  const background =
    paint === undefined
      ? ''
      : `<rect x="${x}" y="${top}" width="${width}" height="${DIAGRAM_METRICS.row}" fill="${paint.fill}"/>`;
  return [
    background,
    keyDot(column, x + PAD + KEY_WIDTH / 2, middle, theme),
    `<text x="${nameX}" y="${middle}" dominant-baseline="central" font-family="${escapeXml(theme.fontUi)}" font-size="${TEXT_SIZE}" font-weight="${column.nullable ? 400 : 500}" fill="${theme.text}"${struck}>${escapeXml(name)}</text>`,
    type === ''
      ? ''
      : `<text x="${right}" y="${middle}" text-anchor="end" dominant-baseline="central" font-family="${escapeXml(theme.fontMono)}" font-size="${TEXT_SIZE}" fill="${theme.textFaint}">${escapeXml(type)}</text>`,
  ]
    .filter((part) => part !== '')
    .join('\n');
}

function keyDot(column: ImageColumn, x: number, y: number, theme: DiagramTheme): string {
  if (column.isPrimaryKey) {
    return `<circle cx="${x}" cy="${y}" r="${KEY_DOT}" fill="${theme.primaryKey}"/>`;
  }
  if (column.isForeignKey) {
    return `<circle cx="${x}" cy="${y}" r="${KEY_DOT}" fill="${theme.foreignKey}"/>`;
  }
  return '';
}
