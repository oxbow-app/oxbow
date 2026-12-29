import { FoundConnection, ScanReport } from '@connections/import/ipc/scan-report';
import { toSourceSections } from '@connections/import/to-source-sections';

const found = (key: string, source: FoundConnection['source']): FoundConnection => ({
  key,
  source,
  config: {
    id: '',
    name: key,
    engine: 'postgres',
    host: 'db',
    port: 5432,
    user: 'app',
    database: null,
    tls: 'prefer',
    caFile: null,
    clientCertificate: null,
    secretRef: null,
    ssh: null,
    queryTimeoutSeconds: null,
    readOnly: false,
  },
  password: 'none',
  duplicateOf: null,
});

describe('toSourceSections', () => {
  it('lists the sources that are there, with their notes in words and their connections', () => {
    const report: ScanReport = {
      sources: [
        { source: 'tablePlus', present: false, notes: [] },
        {
          source: 'dbeaver',
          present: true,
          notes: [{ kind: 'passwordsUnreadable' }, { kind: 'unsupportedEngines', count: 2 }],
        },
        { source: 'pgpass', present: true, notes: [{ kind: 'unreadable', file: '.pgpass' }] },
      ],
      connections: [
        found('a', 'dbeaver'),
        { ...found('b', 'dbeaver'), duplicateOf: 'Prod', password: 'unreadable' },
      ],
    };

    const sections = toSourceSections(report);

    expect(sections.map((section) => section.label)).toEqual(['DBeaver', '~/.pgpass']);
    expect(sections[0].connections.map((connection) => connection.key)).toEqual(['a', 'b']);
    expect(sections[0].connections[1].tags).toEqual(['Saved as “Prod”', 'Without Password']);
    expect(sections[0].notes[1]).toBe(
      '2 connections to databases Oxbow doesn’t support yet aren’t listed.',
    );
    expect(sections[1].notes).toEqual([
      '.pgpass couldn’t be read, so its connections aren’t listed.',
    ]);
  });
});
