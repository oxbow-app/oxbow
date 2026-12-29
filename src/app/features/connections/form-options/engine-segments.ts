import { EngineKind } from '@core/ipc/common/engine-kind';
import { ENGINE_LABELS } from '@shared/engines/engine-labels';
import { Segment } from '@shared/segmented-control/models/segment';

/** The engine picker's options. */
export const ENGINE_SEGMENTS: readonly Segment<EngineKind>[] = [
  { value: 'postgres', label: ENGINE_LABELS.postgres },
  { value: 'mySql', label: ENGINE_LABELS.mySql },
  { value: 'mariaDb', label: ENGINE_LABELS.mariaDb },
  { value: 'sqlite', label: ENGINE_LABELS.sqlite },
];
