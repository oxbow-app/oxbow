import { DEFAULT_PORTS } from '@connections/draft/default-ports';
import { ConnectionDraft } from '@connections/models/connection-draft';
import { TlsMode } from '@connections/ipc/connection-config';
import { EngineKind } from '@core/ipc/common/engine-kind';

/** The draft fields a connection URL decides. */
export type ConnectionUrlFields = Pick<
  ConnectionDraft,
  | 'engine'
  | 'host'
  | 'port'
  | 'user'
  | 'password'
  | 'database'
  | 'tls'
  | 'caFile'
  | 'clientCertFile'
  | 'clientKeyFile'
>;

export type ConnectionUrlResult =
  { ok: true; fields: ConnectionUrlFields } | { ok: false; message: string };

const SERVER_ENGINES: Readonly<Record<string, EngineKind>> = {
  postgres: 'postgres',
  postgresql: 'postgres',
  mysql: 'mySql',
  mariadb: 'mariaDb',
};

const TLS_VALUES: Readonly<Record<string, TlsMode>> = {
  disable: 'disable',
  disabled: 'disable',
  false: 'disable',
  allow: 'prefer',
  prefer: 'prefer',
  preferred: 'prefer',
  require: 'require',
  required: 'require',
  true: 'require',
  'verify-ca': 'verifyCa',
  verify_ca: 'verifyCa',
  'verify-full': 'verifyFull',
  verify_identity: 'verifyFull',
  'verify-identity': 'verifyFull',
};

const TLS_PARAMS = ['sslmode', 'ssl-mode', 'ssl_mode', 'ssl', 'tls'];
const CA_PARAMS = ['sslrootcert', 'ssl-ca', 'sslca'];
const CERT_PARAMS = ['sslcert', 'ssl-cert'];
const KEY_PARAMS = ['sslkey', 'ssl-key'];

/**
 * Reads a connection URL as tools and hosting providers write it. Takes the `jdbc:` prefix and a driver suffix
 * (`postgresql+asyncpg://`), libpq's user, password and dbname parameters, and the CA, client certificate and key paths. Anything else in the query is ignored,
 * except that a TLS value it cannot read is an error: dropping it could silently weaken the connection.
 */
export function parseConnectionUrl(text: string): ConnectionUrlResult {
  const url = text.trim().replace(/^jdbc:/i, '');
  const scheme = /^([a-z][a-z0-9.-]*)(\+[a-z0-9_.-]+)?:/i.exec(url);
  if (scheme === null) {
    return invalid('Enter a URL such as postgres://user:password@host:5432/database.');
  }
  const name = scheme[1].toLowerCase();
  const rest = url.slice(scheme[0].length);
  if (name === 'sqlite' || name === 'sqlite3' || name === 'file') {
    return parseFileUrl(rest);
  }
  const engine = SERVER_ENGINES[name];
  if (engine === undefined) {
    return invalid(`Oxbow can’t connect to “${name}” URLs.`);
  }
  return parseServerUrl(engine, rest);
}

function parseServerUrl(engine: EngineKind, rest: string): ConnectionUrlResult {
  const authority = /^\/\/[^/?#]*/.exec(rest)?.[0] ?? '';
  if (authority.slice(authority.lastIndexOf('@') + 1).includes(',')) {
    return invalid('URLs with several hosts aren’t supported. Enter just one.');
  }
  // libpq reads + as itself, where URLSearchParams would read a space.
  const params = new URLSearchParams(/\?([^#]*)/.exec(rest)?.[1].replace(/\+/g, '%2B') ?? '');
  const hostParam = params.get('host') ?? '';
  if (hostParam.startsWith('/')) {
    return invalid('Unix socket URLs aren’t supported. Enter a host name or IP address.');
  }
  let parsed: URL;
  try {
    // The scheme is fixed because `new URL` only needs one it treats as generic. It also refuses `user@` with no
    // host after it, which libpq reads as the default host.
    parsed = new URL(`oxbow:${rest.replace(/^(\/\/[^/?#]*@)(?=[/?#]|$)/, '$1localhost')}`);
  } catch {
    return invalid(
      'This URL can’t be read. Characters like / or # in the password need percent-encoding.',
    );
  }
  const tls = tlsFrom(params);
  if (tls === undefined) {
    return invalid('This URL’s TLS setting isn’t one Oxbow knows.');
  }
  return {
    ok: true,
    fields: {
      engine,
      host: hostParam || parsed.hostname.replace(/^\[|\]$/g, '') || 'localhost',
      port: parsed.port === '' ? DEFAULT_PORTS[engine] : Number(parsed.port),
      user: decoded(parsed.username) || (params.get('user') ?? ''),
      password: decoded(parsed.password) || (params.get('password') ?? ''),
      database:
        decoded(parsed.pathname.replace(/^\//, '')) ||
        (params.get('dbname') ?? params.get('database') ?? ''),
      tls,
      caFile: firstParam(params, CA_PARAMS) ?? '',
      clientCertFile: firstParam(params, CERT_PARAMS) ?? '',
      clientKeyFile: firstParam(params, KEY_PARAMS) ?? '',
    },
  };
}

/** Accepts `file:/a.db`, `sqlite:///a.db`, SQLAlchemy's `sqlite:////a.db` and `sqlite:///C:/a.db`. */
function parseFileUrl(rest: string): ConnectionUrlResult {
  const path = decoded(
    rest
      .replace(/[?#].*$/, '')
      .replace(/^\/\/(localhost(?=\/))?/, '')
      .replace(/^\/\/+/, '/')
      .replace(/^\/([a-z]:[/\\])/i, '$1'),
  );
  if (path === '' || path === ':memory:') {
    return invalid('This URL doesn’t name a database file.');
  }
  return {
    ok: true,
    fields: {
      engine: 'sqlite',
      host: 'localhost',
      port: DEFAULT_PORTS.sqlite,
      user: '',
      password: '',
      database: path,
      // A file ignores it; this is what a server engine starts from if the user switches to one.
      tls: 'prefer',
      caFile: '',
      clientCertFile: '',
      clientKeyFile: '',
    },
  };
}

/** The URL's TLS mode, the usual default without one, or undefined for a value it cannot read. */
function tlsFrom(params: URLSearchParams): TlsMode | undefined {
  const value = firstParam(params, TLS_PARAMS)?.trim().toLowerCase();
  if (value === undefined) {
    return 'prefer';
  }
  // Node drivers and PlanetScale write `ssl={"rejectUnauthorized":true}`.
  const rejectUnauthorized = /"?rejectunauthorized"?\s*:\s*(true|false)/.exec(value);
  if (rejectUnauthorized !== null) {
    return rejectUnauthorized[1] === 'true' ? 'verifyFull' : 'require';
  }
  return Object.hasOwn(TLS_VALUES, value) ? TLS_VALUES[value] : undefined;
}

function firstParam(params: URLSearchParams, names: readonly string[]): string | undefined {
  const name = names.find((candidate) => params.has(candidate));
  return name === undefined ? undefined : (params.get(name) ?? undefined);
}

/** Percent-decodes, leaving text that is not valid encoding as written (a password may hold a bare %). */
function decoded(text: string): string {
  try {
    return decodeURIComponent(text);
  } catch {
    return text;
  }
}

function invalid(message: string): ConnectionUrlResult {
  return { ok: false, message };
}
