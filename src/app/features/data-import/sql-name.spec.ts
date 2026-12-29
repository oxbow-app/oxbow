import { sqlName } from './sql-name';
import { tableNameFromPath } from './table-name-from-path';

describe('sqlName', () => {
  it('lowercases and joins words with underscores', () => {
    expect(sqlName('First Name')).toBe('first_name');
    expect(sqlName('  Price (USD) ')).toBe('price_usd');
  });

  it('keeps accented letters and guards a leading digit', () => {
    expect(sqlName('Año')).toBe('año');
    expect(sqlName('2026 sales')).toBe('_2026_sales');
  });

  it('keeps the text when nothing would be left', () => {
    expect(sqlName('***')).toBe('***');
  });
});

describe('tableNameFromPath', () => {
  it('takes the file name without folder or extension', () => {
    expect(tableNameFromPath('/Users/me/Downloads/Ventas 2026.csv')).toBe('ventas_2026');
    expect(tableNameFromPath('people.backup.json')).toBe('people_backup');
    expect(tableNameFromPath('C:\\data\\orders.xlsx')).toBe('orders');
  });
});
