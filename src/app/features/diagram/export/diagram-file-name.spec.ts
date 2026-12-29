import { diagramFileName } from '@diagram/export/diagram-file-name';

describe('diagramFileName', () => {
  it('names the database and the schema where a database holds schemas', () => {
    expect(
      diagramFileName({
        schema: 'public',
        database: 'shop',
        schemasInDatabase: true,
        format: 'png',
      }),
    ).toBe('shop-public-diagram.png');
  });

  it('names the database alone where the schema is the database', () => {
    expect(
      diagramFileName({
        schema: 'shop',
        database: 'shop',
        schemasInDatabase: false,
        format: 'svg',
      }),
    ).toBe('shop-diagram.svg');
  });

  it('falls back to the schema when the database is not known', () => {
    expect(
      diagramFileName({
        schema: 'public',
        database: undefined,
        schemasInDatabase: true,
        format: 'png',
      }),
    ).toBe('public-diagram.png');
  });

  it('replaces characters a file name cannot hold', () => {
    expect(
      diagramFileName({ schema: 'a:b', database: 'my/db', schemasInDatabase: true, format: 'png' }),
    ).toBe('my-db-a-b-diagram.png');
  });
});
