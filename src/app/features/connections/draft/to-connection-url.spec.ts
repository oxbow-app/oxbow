import { parseConnectionUrl } from '@connections/draft/parse-connection-url';
import { toConnectionUrl } from '@connections/draft/to-connection-url';
import { toDraft } from '@connections/draft/to-draft';
import { ConnectionDraft } from '@connections/models/connection-draft';

function draft(changes: Partial<ConnectionDraft>): ConnectionDraft {
  return { ...toDraft(null), ...changes };
}

describe('toConnectionUrl', () => {
  it('describes a server connection, without its password', () => {
    expect(
      toConnectionUrl(
        draft({ user: 'oxbow', password: 'secret', port: 54329, database: 'bookshop' }),
      ),
    ).toBe('postgres://oxbow@localhost:54329/bookshop?sslmode=prefer');
  });

  it('is empty while the form holds only its defaults', () => {
    expect(toConnectionUrl(draft({}))).toBe('');
    expect(toConnectionUrl(draft({ engine: 'mySql', port: 3306 }))).toBe('');
    expect(toConnectionUrl(draft({ name: 'Production' }))).toBe('');
    expect(toConnectionUrl(draft({ port: 5433 }))).toBe(
      'postgres://localhost:5433/?sslmode=prefer',
    );
  });

  it('uses each engine’s spelling of TLS', () => {
    expect(
      toConnectionUrl(draft({ engine: 'mySql', port: 3306, host: 'h', tls: 'verifyFull' })),
    ).toBe('mysql://h:3306/?ssl-mode=VERIFY_IDENTITY');
  });

  it('adds the CA file only where it is used', () => {
    expect(toConnectionUrl(draft({ tls: 'verifyCa', caFile: '/ca.pem' }))).toContain(
      'sslrootcert=/ca.pem',
    );
    expect(toConnectionUrl(draft({ tls: 'require', caFile: '/ca.pem' }))).not.toContain('ca.pem');
  });

  it('adds the client certificate and key whenever TLS is on', () => {
    const pair = { clientCertFile: '/c.crt', clientKeyFile: '/c.key' };
    expect(toConnectionUrl(draft({ tls: 'require', ...pair }))).toContain(
      'sslmode=require&sslcert=/c.crt&sslkey=/c.key',
    );
    expect(toConnectionUrl(draft({ engine: 'mySql', tls: 'prefer', ...pair }))).toContain(
      'ssl-cert=/c.crt&ssl-key=/c.key',
    );
    expect(toConnectionUrl(draft({ tls: 'disable', ...pair }))).not.toContain('c.crt');
  });

  it('writes SQLite files', () => {
    const file = (database: string) => toConnectionUrl(draft({ engine: 'sqlite', database }));
    expect(file('/data/my app.db')).toBe('sqlite:///data/my%20app.db');
    expect(file('C:\\data\\app.db')).toBe('sqlite:///C:/data/app.db');
    expect(file('./dev.db')).toBe('sqlite:./dev.db');
    expect(file('')).toBe('');
  });

  it('reads back as the same connection', () => {
    const drafts = [
      draft({ host: '::1', user: 'a@b', database: 'my db', tls: 'verifyFull' }),
      draft({ engine: 'mySql', port: 3307, user: 'root', database: 'shop', tls: 'disable' }),
      draft({ tls: 'verifyCa', caFile: '/etc/my ca.pem', database: 'db' }),
      draft({ tls: 'require', clientCertFile: '/c/app.crt', clientKeyFile: '/c/app.key' }),
    ];
    for (const original of drafts) {
      expect(parseConnectionUrl(toConnectionUrl(original))).toEqual({
        ok: true,
        fields: {
          engine: original.engine,
          host: original.host,
          port: original.port,
          user: original.user,
          password: '',
          database: original.database,
          tls: original.tls,
          caFile: original.caFile,
          clientCertFile: original.clientCertFile,
          clientKeyFile: original.clientKeyFile,
        },
      });
    }
    expect(
      parseConnectionUrl(toConnectionUrl(draft({ engine: 'sqlite', database: '/a b/c?d#e.db' }))),
    ).toMatchObject({ ok: true, fields: { engine: 'sqlite', database: '/a b/c?d#e.db' } });
  });
});
