import { EngineKind } from '@core/ipc/common/engine-kind';
import { completionContextAt } from './completion-context';

const at = (text: string, engine: EngineKind = 'postgres') => completionContextAt(engine, text);

describe('completionContextAt', () => {
  it('reads the word being typed', () => {
    expect(at('select * from ord')).toEqual({
      from: 14,
      typed: 'ord',
      qualifier: [],
      quoted: false,
    });
  });

  it('is empty after a space', () => {
    expect(at('select ')).toMatchObject({ typed: '', qualifier: [] });
  });

  it('reads an alias before the dot', () => {
    expect(at('select o.')).toEqual({ from: 9, typed: '', qualifier: ['o'], quoted: false });
    expect(at('select o.to')).toMatchObject({ from: 9, typed: 'to', qualifier: ['o'] });
  });

  it('reads a schema and table before the word', () => {
    expect(at('select * from sales.orders.to')).toMatchObject({
      typed: 'to',
      qualifier: ['sales', 'orders'],
    });
  });

  it('reads quoted qualifiers, with spaces and doubled quotes', () => {
    expect(at('select "My Alias".')).toMatchObject({ qualifier: ['My Alias'] });
    expect(at('select "a""b".c')).toMatchObject({ typed: 'c', qualifier: ['a"b'] });
  });

  it('includes the opening quote in the typed word', () => {
    expect(at('select * from "Ord')).toEqual({
      from: 14,
      typed: '"Ord',
      qualifier: [],
      quoted: true,
    });
  });

  it('keeps going through spaces inside an open quote', () => {
    expect(at('select o."my col')).toMatchObject({
      typed: '"my col',
      qualifier: ['o'],
      quoted: true,
    });
  });

  it('uses backticks in MySQL and leaves double quotes alone', () => {
    expect(at('select * from `Ord', 'mySql')).toMatchObject({ typed: '`Ord', quoted: true });
    expect(at('select "Ord', 'mySql')).toMatchObject({ typed: 'Ord', quoted: false });
  });

  it('does not carry a quote from an earlier line', () => {
    expect(at('select "a\nfrom ord')).toMatchObject({ typed: 'ord', quoted: false });
  });

  it('does not read a qualifier through spaces', () => {
    expect(at('select o. na')).toMatchObject({ typed: 'na', qualifier: [] });
  });

  it('stops at a dot that has no name before it', () => {
    expect(at('select .x')).toMatchObject({ typed: 'x', qualifier: [] });
  });

  it('reads accented and non-Latin names', () => {
    expect(at('select * from órdenes.tot')).toMatchObject({ typed: 'tot', qualifier: ['órdenes'] });
  });
});
