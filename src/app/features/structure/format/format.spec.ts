import { ReferentialAction, StructureColumn, TableStructure } from '@structure/ipc/table-structure';
import tableStructureFixture from '@core/ipc/testing/fixtures/table-structure.json';
import { ColumnExtraPipe } from './column-extra.pipe';
import { ColumnListPipe } from './column-list.pipe';
import { ReferentialActionPipe } from './referential-action.pipe';
import { toConstraintRows } from './to-constraint-rows';
import { TriggerEventsPipe } from './trigger-events.pipe';
import { TriggerTimingPipe } from './trigger-timing.pipe';

const column: StructureColumn = {
  name: 'id',
  dataType: 'bigint',
  nullable: false,
  default: null,
  comment: null,
  identity: null,
  generated: null,
  onUpdate: null,
  collation: null,
  isPrimaryKey: true,
};

describe('structure formatting', () => {
  it('spells referential actions as SQL', () => {
    const pipe = new ReferentialActionPipe();
    const actions: ReferentialAction[] = [
      'noAction',
      'restrict',
      'cascade',
      'setNull',
      'setDefault',
    ];

    expect(actions.map((action) => pipe.transform(action))).toEqual([
      'NO ACTION',
      'RESTRICT',
      'CASCADE',
      'SET NULL',
      'SET DEFAULT',
    ]);
  });

  it('spells trigger timings and joins events with OR', () => {
    expect(new TriggerTimingPipe().transform('insteadOf')).toBe('INSTEAD OF');
    expect(new TriggerEventsPipe().transform(['insert', 'update', 'delete'])).toBe(
      'INSERT OR UPDATE OR DELETE',
    );
  });

  it('joins key columns', () => {
    expect(new ColumnListPipe().transform(['tenant_id', 'id'])).toBe('tenant_id, id');
  });

  it('describes identity and generated columns, and nothing for plain ones', () => {
    const pipe = new ColumnExtraPipe();

    expect(pipe.transform({ ...column, identity: 'always' })).toBe('IDENTITY ALWAYS');
    expect(pipe.transform({ ...column, identity: 'autoIncrement' })).toBe('AUTO_INCREMENT');
    expect(pipe.transform({ ...column, generated: { expression: 'a * 2', stored: false } })).toBe(
      'GENERATED (a * 2) VIRTUAL',
    );
    expect(pipe.transform({ ...column, generated: { expression: '(a * 2)', stored: true } })).toBe(
      'GENERATED (a * 2) STORED',
    );
    expect(pipe.transform(column)).toBe('');
    expect(pipe.transform({ ...column, onUpdate: 'CURRENT_TIMESTAMP(3)' })).toBe(
      'ON UPDATE CURRENT_TIMESTAMP(3)',
    );
    expect(
      pipe.transform({ ...column, identity: 'autoIncrement', onUpdate: 'CURRENT_TIMESTAMP' }),
    ).toBe('AUTO_INCREMENT ON UPDATE CURRENT_TIMESTAMP');
  });

  it('puts the primary key first, then unique and check constraints', () => {
    const [orders, , view] = tableStructureFixture as TableStructure[];

    expect(toConstraintRows(orders).map((row) => row.kind)).toEqual([
      'Primary Key',
      'Unique',
      'Check',
    ]);
    expect(toConstraintRows(view)).toEqual([]);
  });
});
