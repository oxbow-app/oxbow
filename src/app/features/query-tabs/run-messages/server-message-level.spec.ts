import { serverMessageLevel } from './server-message-level';

describe('serverMessageLevel', () => {
  it('stands out warnings from either engine', () => {
    expect(serverMessageLevel('WARNING')).toBe('warning');
    expect(serverMessageLevel('Warning')).toBe('warning');
  });

  it('marks MySQL errors', () => {
    expect(serverMessageLevel('Error')).toBe('error');
  });

  it('mutes notices, notes, info, debug and log', () => {
    for (const severity of ['NOTICE', 'Note', 'INFO', 'DEBUG', 'LOG']) {
      expect(serverMessageLevel(severity)).toBe('muted');
    }
  });
});
