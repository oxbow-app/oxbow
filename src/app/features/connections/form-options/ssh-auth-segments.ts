import { SshAuth } from '@connections/ipc/connection-config';
import { Segment } from '@shared/segmented-control/models/segment';

/** The SSH authentication picker's options. */
export const SSH_AUTH_SEGMENTS: readonly Segment<SshAuth['method']>[] = [
  { value: 'password', label: 'Password' },
  { value: 'privateKey', label: 'Key File' },
  { value: 'agent', label: 'SSH Agent' },
];
