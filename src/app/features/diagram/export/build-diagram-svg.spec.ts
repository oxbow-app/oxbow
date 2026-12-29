import { buildDiagramSvg } from '@diagram/export/build-diagram-svg';
import { DiagramImage } from '@diagram/export/diagram-image';
import { DiagramTheme } from '@diagram/models/diagram-theme';

const theme: DiagramTheme = {
  canvas: '#eee',
  card: '#fff',
  header: '#ddd',
  border: '#ccc',
  borderStrong: '#999',
  line: '#777',
  textStrong: '#000',
  text: '#222',
  textFaint: '#888',
  primaryKey: '#fa0',
  foreignKey: '#08f',
  added: { fill: '#cfc', stroke: '#0a0' },
  edited: { fill: '#ffc', stroke: '#aa0' },
  dropped: { fill: '#fcc', stroke: '#a00' },
  fontUi: 'sans-serif',
  fontMono: 'monospace',
};

const image = (overrides: Partial<DiagramImage> = {}): DiagramImage => ({
  cards: [
    {
      box: { name: 'orders', x: 10, y: 20, width: 240, height: 100 },
      mark: null,
      columns: [
        {
          name: 'id',
          dataType: 'integer',
          isPrimaryKey: true,
          isForeignKey: false,
          nullable: false,
          mark: null,
        },
        {
          name: 'user<id>',
          dataType: 'integer',
          isPrimaryKey: false,
          isForeignKey: true,
          nullable: true,
          mark: 'added',
        },
      ],
    },
  ],
  edges: [{ path: 'M 0 0 H 10', mark: null }],
  region: { x: 0, y: 0, width: 300, height: 200 },
  theme,
  measure: (text) => text.length * 7,
  ...overrides,
});

describe('buildDiagramSvg', () => {
  it('frames the region and fills it with the theme background', () => {
    const svg = buildDiagramSvg(image());

    expect(svg).toContain('viewBox="0 0 300 200"');
    expect(svg).toContain('fill="#eee"');
  });

  it('draws each card with its columns, escaping names', () => {
    const svg = buildDiagramSvg(image());

    expect(svg).toContain('>orders</text>');
    expect(svg).toContain('>user&lt;id&gt;</text>');
    expect(svg).toContain('fill="#fa0"');
    expect(svg).toContain('fill="#08f"');
  });

  it('keeps the colors of pending changes', () => {
    expect(buildDiagramSvg(image())).toContain('fill="#cfc"');
  });

  it('draws the foreign key lines', () => {
    expect(buildDiagramSvg(image())).toContain('d="M 0 0 H 10"');
  });

  it('leaves out a type that does not fit the card', () => {
    const svg = buildDiagramSvg(image({ measure: (text) => text.length * 40 }));

    expect(svg).not.toContain('>integer</text>');
  });
});
