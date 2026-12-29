#!/bin/sh
# Regenerates the throwaway client certificates for the TLS client-certificate tests. Run from this folder.
# Works with OpenSSL and LibreSSL. The client CA's key is deleted at the end, like the server CA's.
set -eu

DAYS=3650
EXT=$(mktemp)
trap 'rm -f "$EXT" client-ca.key ./*.csr ./*.srl' EXIT

# A CA of its own for client certificates: `ca.crt`'s key no longer exists, and the servers trust client
# certificates by this file only (`ssl_ca_file` in PostgreSQL, `--ssl-ca` in MySQL).
printf 'basicConstraints=critical,CA:TRUE\nkeyUsage=critical,keyCertSign,cRLSign\n' >"$EXT"
openssl req -new -newkey rsa:2048 -nodes -keyout client-ca.key -out client-ca.csr -subj "/CN=Oxbow Test Client CA"
openssl x509 -req -in client-ca.csr -signkey client-ca.key -days "$DAYS" -sha256 -extfile "$EXT" -out client-ca.crt

printf 'basicConstraints=CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=clientAuth\n' >"$EXT"

# RSA client certificate for the database user `oxbow_cert`, with its key as PKCS#8 and as PKCS#1.
openssl genrsa -out client-pkcs1.key 2048
openssl pkcs8 -topk8 -nocrypt -in client-pkcs1.key -out client.key
openssl req -new -key client.key -out client.csr -subj "/CN=oxbow_cert"
openssl x509 -req -in client.csr -CA client-ca.crt -CAkey client-ca.key -CAcreateserial -days "$DAYS" -sha256 \
  -extfile "$EXT" -out client.crt

# EC (P-256) client certificate for the same user, with its key in SEC1 (`BEGIN EC PRIVATE KEY`).
openssl ecparam -name prime256v1 -genkey -noout -out client-ec.key
openssl req -new -key client-ec.key -out client-ec.csr -subj "/CN=oxbow_cert"
openssl x509 -req -in client-ec.csr -CA client-ca.crt -CAkey client-ca.key -CAcreateserial -days "$DAYS" -sha256 \
  -extfile "$EXT" -out client-ec.crt

# The RSA key encrypted with the passphrase `oxbow-test`, which Oxbow refuses with a clear message.
openssl pkcs8 -topk8 -v2 aes-256-cbc -passout pass:oxbow-test -in client-pkcs1.key -out client-encrypted.key

# A self-signed certificate with the right user name that no server trusts. Signed from a request with the
# extensions file, since a bare `req -x509` makes a version 1 certificate in LibreSSL, which rustls refuses.
openssl req -new -newkey rsa:2048 -nodes -keyout untrusted-client.key -out untrusted-client.csr \
  -subj "/CN=oxbow_cert"
openssl x509 -req -in untrusted-client.csr -signkey untrusted-client.key -days "$DAYS" -sha256 -extfile "$EXT" \
  -out untrusted-client.crt
