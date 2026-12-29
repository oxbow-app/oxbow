import { WorkspaceTab } from '@tabs/models/workspace-tab';

/**
 * The tabs with `id` moved to index `to` (clamped to the list). The same array comes back when the tab is
 * unknown or already there, so a no-op drop changes nothing.
 */
export function moveTab(
  tabs: readonly WorkspaceTab[],
  id: string,
  to: number,
): readonly WorkspaceTab[] {
  const from = tabs.findIndex((tab) => tab.id === id);
  const target = Math.max(0, Math.min(to, tabs.length - 1));
  if (from === -1 || from === target) {
    return tabs;
  }
  const next = [...tabs];
  const [tab] = next.splice(from, 1);
  next.splice(target, 0, tab);
  return next;
}
