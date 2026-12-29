import { SchemaTree } from '@core/ipc/sessions/schema/schema-tree';
import { toSchemaNames } from './to-schema-names';

const tree: SchemaTree = {
  schemas: [
    {
      name: 'public',
      tables: [
        { name: 'orders', kind: 'table' },
        { name: 'paid_orders', kind: 'view' },
      ],
    },
    { name: 'audit', tables: [] },
  ],
};

describe('toSchemaNames', () => {
  it('lists the name of every table and view by schema', () => {
    expect(toSchemaNames(tree, 'public')).toEqual({
      defaultSchema: 'public',
      schemas: { public: ['orders', 'paid_orders'], audit: [] },
    });
  });

  it('leaves out a default schema the tree does not have', () => {
    expect(toSchemaNames(tree, 'shop').defaultSchema).toBeUndefined();
    expect(toSchemaNames(tree, null).defaultSchema).toBeUndefined();
  });
});
