import { parseConnectionUrl } from '@connections/draft/parse-connection-url';

function fields(url: string) {
  const result = parseConnectionUrl(url);
  if (!result.ok) {
    throw new Error(result.message);
  }
  return result.fields;
}

function message(url: string): string {
  const result = parseConnectionUrl(url);
  return result.ok ? '' : result.message;
}

describe('parseConnectionUrl', () => {
  it('reads every part of a PostgreSQL URL', () => {
    expect(fields('postgres://ana:secret@db.example.com:6543/shop?sslmode=verify-full')).toEqual({
      engine: 'postgres',
      host: 'db.example.com',
      port: 6543,
      user: 'ana',
      password: 'secret',
      database: 'shop',
      tls: 'verifyFull',
      caFile: '',
      clientCertFile: '',
      clientKeyFile: '',
    });
  });

  it('uses the engine’s port and usual TLS when the URL leaves them out', () => {
    expect(fields('mysql://root@localhost/app')).toMatchObject({
      engine: 'mySql',
      port: 3306,
      tls: 'prefer',
    });
    expect(fields('postgresql://db.example.com').port).toBe(5432);
  });

  it('defaults to localhost without a host', () => {
    expect(fields('postgres:///shop')).toMatchObject({ host: 'localhost', database: 'shop' });
  });

  it('decodes percent-encoded credentials and database', () => {
    expect(fields('postgres://a%40b:p%2Fss%23@h/my%20db')).toMatchObject({
      user: 'a@b',
      password: 'p/ss#',
      database: 'my db',
    });
  });

  it('keeps a password that is not valid percent-encoding', () => {
    expect(fields('postgres://a:100%@h/db').password).toBe('100%');
  });

  it('takes an IPv6 host without its brackets', () => {
    expect(fields('postgres://u@[::1]:5433/db')).toMatchObject({ host: '::1', port: 5433 });
  });

  it('takes the JDBC prefix, driver suffixes and credentials in the query', () => {
    expect(fields('jdbc:postgresql://h:5432/db?user=ana&password=pw')).toMatchObject({
      engine: 'postgres',
      user: 'ana',
      password: 'pw',
    });
    expect(fields('mysql+pymysql://u@h/db').engine).toBe('mySql');
    expect(fields('postgres://h?dbname=shop').database).toBe('shop');
    expect(fields('mariadb://u@h/db').engine).toBe('mariaDb');
  });

  it('reads a plus sign in a query password as itself', () => {
    expect(fields('postgres://h/db?password=a+b').password).toBe('a+b');
  });

  it('accepts a user with no host after it', () => {
    expect(fields('postgres://ana@/shop')).toMatchObject({ user: 'ana', host: 'localhost' });
    expect(fields('postgres://ana@/shop?host=db.example.com').host).toBe('db.example.com');
  });

  it('reads the TLS spellings of each ecosystem', () => {
    expect(fields('mysql://h/db?ssl-mode=VERIFY_IDENTITY').tls).toBe('verifyFull');
    expect(fields('mysql://h/db?ssl-mode=REQUIRED').tls).toBe('require');
    expect(fields('mysql://h/db?ssl=true').tls).toBe('require');
    expect(fields('postgres://h/db?sslmode=disable').tls).toBe('disable');
    expect(fields('mysql://h/db?ssl={"rejectUnauthorized":true}').tls).toBe('verifyFull');
    expect(fields('postgres://h/db?sslmode=verify-ca&sslrootcert=/ca.pem')).toMatchObject({
      tls: 'verifyCa',
      caFile: '/ca.pem',
    });
    expect(fields('postgres://h/db?sslcert=/c.crt&sslkey=/c.key')).toMatchObject({
      clientCertFile: '/c.crt',
      clientKeyFile: '/c.key',
    });
    expect(fields('mysql://h/db?ssl-cert=/c.crt&ssl-key=/c.key')).toMatchObject({
      clientCertFile: '/c.crt',
      clientKeyFile: '/c.key',
    });
  });

  it('refuses a TLS value it cannot read rather than weakening the connection', () => {
    expect(message('postgres://h/db?sslmode=strict')).toContain('TLS');
    expect(message('postgres://h/db?sslmode=constructor')).toContain('TLS');
  });

  it('reads SQLite file URLs', () => {
    for (const url of [
      'sqlite:///data/app.db',
      'sqlite:////data/app.db',
      'sqlite:/data/app.db',
      'file:/data/app.db',
      'file:///data/app.db',
      'file://localhost/data/app.db',
      'sqlite:///data/app.db?mode=ro',
    ]) {
      expect(fields(url)).toMatchObject({ engine: 'sqlite', database: '/data/app.db' });
    }
    expect(fields('sqlite:///C:/data/app.db').database).toBe('C:/data/app.db');
    expect(fields('file:./dev.db').database).toBe('./dev.db');
    expect(fields('sqlite:///my%20app.db').database).toBe('/my app.db');
  });

  it('refuses a SQLite URL without a file', () => {
    expect(message('sqlite::memory:')).toContain('file');
    expect(message('sqlite://')).toContain('file');
  });

  it('refuses what it cannot connect to', () => {
    expect(message('hello')).toContain('Enter a URL');
    expect(message('mongodb://h/db')).toContain('mongodb');
    expect(message('postgres://a:1,b:2/db')).toContain('several hosts');
    expect(message('postgres://u@/db?host=/var/run/postgresql')).toContain('socket');
    expect(message('postgres://u:p/ss@h/db')).toContain('percent-encoding');
    expect(message('postgres://h:99999/db')).toContain('percent-encoding');
  });
});
