import { TlsOption } from '@connections/models/tls-option';

/** The five TLS modes, weakest first, with the copy the connection sheet shows. Same meaning as libpq's sslmode. */
export const TLS_OPTIONS: readonly TlsOption[] = [
  { mode: 'disable', label: 'Off', hint: 'The connection isn’t encrypted.' },
  {
    mode: 'prefer',
    label: 'When Available',
    hint: 'Encrypts when the server supports it. The certificate isn’t checked.',
  },
  { mode: 'require', label: 'Required', hint: 'Always encrypts. The certificate isn’t checked.' },
  {
    mode: 'verifyCa',
    label: 'Verify Certificate',
    hint: 'Always encrypts and checks the certificate against your CA file.',
  },
  {
    mode: 'verifyFull',
    label: 'Verify Certificate and Host',
    hint: 'Also checks that the certificate names this host. Without a CA file, trusted public authorities are used.',
  },
];
