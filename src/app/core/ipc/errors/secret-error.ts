/**
 * The system's credential store (Keychain, Credential Manager, keyring) could not store, read or remove a password
 * (Rust `secrets::SecretError`).
 */
export type SecretError = { kind: 'unavailable' } | { kind: 'backend'; operation: string };
