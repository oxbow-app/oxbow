import { cellTypeForTypeName } from '@results/cells/cell-type-for-type-name';

describe('cellTypeForTypeName', () => {
  it.each([
    ['int4', 'int'],
    ['BIGINT', 'int'],
    ['int unsigned', 'int'],
    ['float8', 'float'],
    ['double precision', 'float'],
    ['numeric(10,2)', 'decimal'],
    ['bool', 'bool'],
    ['jsonb', 'json'],
    ['uuid', 'uuid'],
    ['bytea', 'bytes'],
    ['varbinary(16)', 'bytes'],
    ['date', 'date'],
    ['time', 'time'],
    ['datetime', 'timestamp'],
    ['timestamptz', 'timestampTz'],
    ['_int4', 'array'],
    ['text[]', 'array'],
    ['varchar(255)', 'text'],
    ['order_status', 'text'],
    ['int unsigned zerofill', 'int'],
    ['decimal(10,2) unsigned', 'decimal'],
    ['datetime(6)', 'timestamp'],
    ['tinyint(1)', 'int'],
  ])('reads %s as %s', (typeName, type) => {
    expect(cellTypeForTypeName(typeName)).toBe(type);
  });

  it('reads bit as a number in MySQL and as text in PostgreSQL', () => {
    expect(cellTypeForTypeName('bit(8)', 'mySql')).toBe('int');
    expect(cellTypeForTypeName('bit', 'mySql')).toBe('int');
    expect(cellTypeForTypeName('bit(8)', 'postgres')).toBe('text');
    expect(cellTypeForTypeName('bit')).toBe('text');
  });
});
