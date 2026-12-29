/** Where a restore goes: a database it creates, or the one the window is connected to (which must be empty). */
export type RestoreDestination = 'new' | 'current';

/** The Restore sheet's form. */
export type RestoreDraft = {
  destination: RestoreDestination;
  /** The database to create, for `new`. */
  newDatabase: string;
  /** The target database's name, typed to confirm on a protected connection. */
  confirmation: string;
};
