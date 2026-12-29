import { DEFAULT_PORTS } from '@connections/draft/default-ports';
import { isVerifyMode } from '@connections/draft/is-verify-mode';
import { toClientCertificate } from '@connections/draft/to-client-certificate';
import { ConnectionDraft } from '@connections/models/connection-draft';
import { TlsMode } from '@connections/ipc/connection-config';

const POSTGRES_TLS: Readonly<Record<TlsMode, string>> = {
  disable: 'disable',
  prefer: 'prefer',
  require: 'require',
  verifyCa: 'verify-ca',
  verifyFull: 'verify-full',
};

const MYSQL_TLS: Readonly<Record<TlsMode, string>> = {
  disable: 'DISABLED',
  prefer: 'PREFERRED',
  require: 'REQUIRED',
  verifyCa: 'VERIFY_CA',
  verifyFull: 'VERIFY_IDENTITY',
};

/** The query parameters each engine's tools name the TLS files with. */
type TlsFileParams = { ca: string; cert: string; key: string };

const POSTGRES_FILES: TlsFileParams = { ca: 'sslrootcert', cert: 'sslcert', key: 'sslkey' };
const MYSQL_FILES: TlsFileParams = { ca: 'ssl-ca', cert: 'ssl-cert', key: 'ssl-key' };

/**
 * The URL that describes the draft, as `parseConnectionUrl` reads it back. It never holds the password, since it
 * stays in view and can be copied. The SSH tunnel and the query timeout are not part of a URL.
 */
export function toConnectionUrl(draft: ConnectionDraft): string {
  switch (draft.engine) {
    case 'sqlite':
      return fileUrl(draft.database.trim());
    case 'postgres':
      return serverUrl(draft, 'postgres', `sslmode=${POSTGRES_TLS[draft.tls]}`, POSTGRES_FILES);
    case 'mySql':
      return serverUrl(draft, 'mysql', `ssl-mode=${MYSQL_TLS[draft.tls]}`, MYSQL_FILES);
    case 'mariaDb':
      return serverUrl(draft, 'mariadb', `ssl-mode=${MYSQL_TLS[draft.tls]}`, MYSQL_FILES);
  }
}

function serverUrl(
  draft: ConnectionDraft,
  scheme: string,
  tls: string,
  files: TlsFileParams,
): string {
  if (saysNothing(draft)) {
    return '';
  }
  const user = draft.user.trim();
  const host = draft.host.trim() || 'localhost';
  const authority = [
    user === '' ? '' : `${encodeURIComponent(user)}@`,
    host.includes(':') ? `[${host}]` : host,
    `:${draft.port ?? DEFAULT_PORTS[draft.engine]}`,
  ].join('');
  const query = [tls, ...tlsFileParams(draft, files)].join('&');
  return `${scheme}://${authority}/${encodeURIComponent(draft.database.trim())}?${query}`;
}

/** The CA file in the verify modes, and the client certificate and key whenever TLS is on, as sent on save. */
function tlsFileParams(draft: ConnectionDraft, files: TlsFileParams): string[] {
  const caFile = draft.caFile.trim();
  const clientCertificate = toClientCertificate(draft);
  return [
    isVerifyMode(draft.tls) && caFile !== '' ? `${files.ca}=${encodeURI(caFile)}` : '',
    clientCertificate === null ? '' : `${files.cert}=${encodeURI(clientCertificate.certFile)}`,
    clientCertificate === null ? '' : `${files.key}=${encodeURI(clientCertificate.keyFile)}`,
  ].filter((param) => param !== '');
}

/** Whether the draft still holds only the form's defaults: a new form has no URL to show yet. */
function saysNothing(draft: ConnectionDraft): boolean {
  return (
    draft.user.trim() === '' &&
    draft.database.trim() === '' &&
    draft.host.trim() === 'localhost' &&
    draft.port === DEFAULT_PORTS[draft.engine] &&
    draft.tls === 'prefer'
  );
}

function fileUrl(path: string): string {
  if (path === '') {
    return '';
  }
  const encoded = encodeURI(path.replace(/\\/g, '/')).replace(/[?#]/g, encodeURIComponent);
  if (encoded.startsWith('/')) {
    return `sqlite://${encoded}`;
  }
  return /^[a-z]:\//i.test(encoded) ? `sqlite:///${encoded}` : `sqlite:${encoded}`;
}
