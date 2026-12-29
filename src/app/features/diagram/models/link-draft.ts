import { ReferentialAction } from '@structure/ipc/table-structure';

/** The New Foreign Key sheet: the key's name and what it does when the referenced row changes. */
export type LinkDraft = {
  name: string;
  onDelete: ReferentialAction;
  onUpdate: ReferentialAction;
};
