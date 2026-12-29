import { EngineKind } from '@core/ipc/common/engine-kind';

export type SqlViewerOptions = {
  parent: HTMLElement;
  text: string;
  /** Picks the SQL dialect for highlighting. */
  engine: EngineKind;
  /** Wraps long lines instead of scrolling them sideways, for a viewer too narrow to scroll comfortably. */
  wrapLines: boolean;
};
