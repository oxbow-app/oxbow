/** What a tab keyboard shortcut asks for. */
export type TabCommand =
  { kind: 'new' } | { kind: 'closeActive' } | { kind: 'select'; position: number };
