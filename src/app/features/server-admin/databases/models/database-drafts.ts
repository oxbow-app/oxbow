/** The New Database sheet's fields; empty `owner` or `encoding` leave the server's default. */
export type NewDatabaseDraft = {
  name: string;
  owner: string;
  encoding: string;
};

/** The Drop Database sheet's fields: the database and its name typed again. */
export type DropDatabaseDraft = {
  name: string;
  confirmation: string;
};
