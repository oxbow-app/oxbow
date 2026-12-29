import { ConnectionDraft } from '@connections/models/connection-draft';
import { ClientCertificate } from '@connections/ipc/connection-config';

/**
 * The client certificate to save or test from a valid draft, or null when TLS is off or the fields are empty.
 * The paths are trimmed. The schema only lets a draft through with both paths or neither.
 */
export function toClientCertificate(draft: ConnectionDraft): ClientCertificate | null {
  const certFile = draft.clientCertFile.trim();
  const keyFile = draft.clientKeyFile.trim();
  if (draft.tls === 'disable' || certFile === '' || keyFile === '') {
    return null;
  }
  return { certFile, keyFile };
}
