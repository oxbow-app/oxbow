import { WorkspaceTab } from './workspace-tab';

/** The open tabs, in order, and which one is active (null only when there are none). */
export type TabList = {
  tabs: readonly WorkspaceTab[];
  activeId: string | null;
};
