TEST-ONLY SSH material for the tunnel integration tests (`tests/ssh_tunnel.rs`) and the compose `sshd`
service. Nothing here protects anything: the keys were generated for these tests, are public in the repository,
and are authorized only on the throwaway container (user `oxbow`, password `oxbow`).

- `test_only_id_ed25519`: unencrypted key.
- `test_only_id_ed25519_encrypted`: the same kind of key, encrypted with the passphrase `oxbow-test`.
- `authorized/`: their public keys, which the container authorizes (`PUBLIC_KEY_DIR`).
- `sshd_config.d/forwarding.conf`: turns on `AllowTcpForwarding`, which the image disables.

Never add these keys to an agent, a real server or a real `authorized_keys`.
