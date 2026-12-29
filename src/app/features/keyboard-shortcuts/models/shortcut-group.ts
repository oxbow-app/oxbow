/** A titled part of the Keyboard Shortcuts list. */
export type ShortcutGroup = {
  readonly title: string;
  readonly shortcuts: readonly Shortcut[];
};

/** One documented shortcut, written as in `formatShortcut`; `pc` is set where Windows and Linux use another key. */
export type Shortcut = {
  readonly action: string;
  readonly keys: string;
  readonly pc?: string;
};
