import { ReferentialAction } from '@structure/ipc/table-structure';

/** The ON DELETE and ON UPDATE choices of a foreign key, as the inspector names them. */
export const REFERENTIAL_ACTION_OPTIONS: readonly { value: ReferentialAction; label: string }[] = [
  { value: 'noAction', label: 'No Action' },
  { value: 'restrict', label: 'Restrict' },
  { value: 'cascade', label: 'Cascade' },
  { value: 'setNull', label: 'Set Null' },
  { value: 'setDefault', label: 'Set Default' },
];
