import { WorkspaceTab } from './workspace-tab';

/** The template context of `WorkspaceTabContent`: `let-tab` is the tab being rendered. */
export type TabContentContext = {
  $implicit: WorkspaceTab;
};
