import { SchemaDiagram } from '@diagram/ipc/schema-diagram';
import { applyPendingChanges } from '@diagram/changes/apply-pending-changes';
import { dropWithForeignKeys } from '@diagram/changes/drop-with-foreign-keys';

const key = (name: string, table: string, column: string, referencedTable: string) => ({
  name,
  schema: 'public',
  table,
  columns: [column],
  referencedSchema: 'public',
  referencedTable,
  referencedColumns: ['id'],
  onUpdate: 'noAction' as const,
  onDelete: 'noAction' as const,
});

const DIAGRAM: SchemaDiagram = {
  schema: 'public',
  tables: [],
  foreignKeys: [
    key('orders_user_fkey', 'orders', 'user_id', 'users'),
    key('payments_user_fkey', 'payments', 'user_id', 'users'),
    key('users_manager_fkey', 'users', 'manager_id', 'users'),
    key('users_team_fkey', 'users', 'team_id', 'teams'),
  ],
};

describe('dropWithForeignKeys', () => {
  it('drops a table nothing points at right away', () => {
    expect(dropWithForeignKeys(applyPendingChanges(DIAGRAM, []), 'orders')).toEqual([
      { kind: 'dropTable', table: 'orders' },
    ]);
  });

  it('asks before dropping a table other tables point at, and drops their keys first', () => {
    const request = dropWithForeignKeys(applyPendingChanges(DIAGRAM, []), 'users');

    expect(request).toEqual({
      heading: 'Drop table “users”?',
      message:
        'These 2 foreign keys use it: orders.user_id → users.id, payments.user_id → users.id. They are ' +
        'dropped too, so the tables are no longer linked; the rows in the other tables stay. Nothing ' +
        'changes in the database until you apply.',
      confirmLabel: 'Drop Table',
      changes: [
        { kind: 'dropForeignKey', table: 'orders', name: 'orders_user_fkey' },
        { kind: 'dropForeignKey', table: 'payments', name: 'payments_user_fkey' },
        { kind: 'dropTable', table: 'users' },
      ],
    });
  });

  it('counts a column’s own foreign key and the ones pointing at it', () => {
    const own = dropWithForeignKeys(applyPendingChanges(DIAGRAM, []), 'users', 'team_id');
    const target = dropWithForeignKeys(applyPendingChanges(DIAGRAM, []), 'users', 'id');

    expect(own).toMatchObject({
      heading: 'Drop column “users.team_id”?',
      confirmLabel: 'Drop Column',
      changes: [
        { kind: 'dropForeignKey', table: 'users', name: 'users_team_fkey' },
        { kind: 'dropColumn', table: 'users', column: 'team_id' },
      ],
    });
    expect(target).toMatchObject({ heading: 'Drop column “users.id”?' });
    expect('changes' in target && target.changes).toHaveLength(4);
  });

  it('leaves out keys already being dropped', () => {
    const view = applyPendingChanges(DIAGRAM, [
      { kind: 'dropForeignKey', table: 'orders', name: 'orders_user_fkey' },
      { kind: 'dropForeignKey', table: 'payments', name: 'payments_user_fkey' },
    ]);

    expect(dropWithForeignKeys(view, 'users')).toEqual([{ kind: 'dropTable', table: 'users' }]);
  });
});
