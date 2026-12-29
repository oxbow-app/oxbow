/**
 * One line about the login agents use: "Agents log in as `user`, {text}". `guarded`: the login could do more than
 * agents may, and Oxbow's own checks stop it; `warning`: the same, for dropping or altering tables.
 */
export type LoginNote = {
  readonly tone: 'safe' | 'guarded' | 'warning' | 'unknown';
  readonly user: string;
  readonly text: string;
};
