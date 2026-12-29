Throwaway TLS material for the integration tests only. `ca.crt` signs `server.crt`, which is valid for the
DNS name `localhost` only (not `127.0.0.1`), so tests can check both a trusted host and a name mismatch.
The CA key was deleted after signing; regenerate everything if the certificates expire (2036).
`other-ca.crt` is an unrelated CA that must be rejected. Never trust `ca.crt` anywhere else.

Client certificates (`make-client-certs.sh` regenerates them; the client CA's key is deleted too):
- `client-ca.crt`: the CA the compose servers trust for client certificates (PostgreSQL `ssl_ca_file`, MySQL
  `--ssl-ca`). It is separate from `ca.crt` because that CA's key no longer exists.
- `client.crt` with `client.key` (PKCS#8) or `client-pkcs1.key` (the same RSA key as PKCS#1), and `client-ec.crt`
  with `client-ec.key` (SEC1): all for the database user `oxbow_cert`.
- `client-encrypted.key`: the RSA key encrypted with the passphrase `oxbow-test`, which Oxbow refuses.
- `untrusted-client.crt` / `.key`: self-signed for `oxbow_cert`, so the servers reject it.
- `pg_hba.conf`: the compose PostgreSQL's rules; `oxbow_cert` logs in by certificate only (`hostssl … cert`).
  The tests create the `oxbow_cert` users themselves.
