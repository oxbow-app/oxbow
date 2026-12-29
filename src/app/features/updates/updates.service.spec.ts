import { TestBed } from '@angular/core/testing';
import { AvailableUpdate } from '@updates/ipc/available-update';
import { DownloadProgress } from '@updates/ipc/download-progress';
import { UpdatesIpcService } from '@updates/ipc/updates-ipc.service';
import { SessionStateService } from '@session/session-state.service';
import { UpdatesService } from '@updates/updates.service';

const UPDATE: AvailableUpdate = { version: '0.2.0', currentVersion: '0.1.1', notes: null };

describe('UpdatesService', () => {
  let ipc: {
    preferences: ReturnType<typeof vi.fn>;
    check: ReturnType<typeof vi.fn>;
    download: ReturnType<typeof vi.fn>;
    install: ReturnType<typeof vi.fn>;
  };
  let sessionState: { connected: ReturnType<typeof vi.fn>; leave: ReturnType<typeof vi.fn> };
  let updates: UpdatesService;

  beforeEach(() => {
    vi.useFakeTimers();
    ipc = {
      preferences: vi.fn().mockResolvedValue({ checkAutomatically: true }),
      check: vi.fn().mockResolvedValue(UPDATE),
      download: vi.fn().mockResolvedValue(undefined),
      install: vi.fn().mockResolvedValue(undefined),
    };
    sessionState = { connected: vi.fn().mockReturnValue(false), leave: vi.fn().mockResolvedValue(true) };
    TestBed.configureTestingModule({
      providers: [
        { provide: UpdatesIpcService, useValue: ipc },
        { provide: SessionStateService, useValue: sessionState },
      ],
    });
    updates = TestBed.inject(UpdatesService);
  });

  afterEach(() => vi.useRealTimers());

  it('shows a new version the automatic check finds', async () => {
    updates.start();
    await vi.advanceTimersByTimeAsync(0);

    expect(updates.state()).toEqual({ kind: 'available', update: UPDATE });
  });

  it('does not look for updates when Settings turned it off', async () => {
    ipc.preferences.mockResolvedValue({ checkAutomatically: false });

    updates.start();
    await vi.advanceTimersByTimeAsync(0);

    expect(ipc.check).not.toHaveBeenCalled();
    expect(updates.state()).toEqual({ kind: 'idle' });
  });

  it('checks again a day later', async () => {
    ipc.check.mockResolvedValueOnce(null);
    updates.start();
    await vi.advanceTimersByTimeAsync(0);

    await vi.advanceTimersByTimeAsync(24 * 60 * 60 * 1000);

    expect(ipc.check).toHaveBeenCalledTimes(2);
    expect(updates.state()).toEqual({ kind: 'available', update: UPDATE });
  });

  it('says nothing when an automatic check fails', async () => {
    ipc.check.mockRejectedValue({ kind: 'updateCheckFailed' });

    updates.start();
    await vi.advanceTimersByTimeAsync(0);

    expect(updates.state()).toEqual({ kind: 'idle' });
  });

  it('says so when a check from the menu finds nothing new', async () => {
    ipc.check.mockResolvedValue(null);

    await updates.checkNow();

    expect(updates.state()).toEqual({ kind: 'upToDate' });
  });

  it('describes a failed check from the menu', async () => {
    ipc.check.mockRejectedValue({ kind: 'updateCheckFailed' });

    await updates.checkNow();

    expect(updates.state()).toMatchObject({ kind: 'failed', update: null });
  });

  it('downloads, then installs when there is no workspace to leave', async () => {
    await updates.checkNow();

    await updates.install();

    expect(ipc.download).toHaveBeenCalledTimes(1);
    expect(ipc.install).toHaveBeenCalledTimes(1);
    expect(updates.state()).toEqual({ kind: 'installing', update: UPDATE });
  });

  it('shows the download progress', async () => {
    let report: (progress: DownloadProgress) => void = () => undefined;
    let finish: () => void = () => undefined;
    ipc.download.mockImplementation((onProgress: (progress: DownloadProgress) => void) => {
      report = onProgress;
      return new Promise<void>((resolve) => (finish = resolve));
    });
    await updates.checkNow();

    const installing = updates.install();
    report({ downloaded: 25, total: 100 });

    expect(updates.state()).toEqual({ kind: 'downloading', update: UPDATE, fraction: 0.25 });
    finish();
    await installing;
  });

  it('leaves the workspace before installing, asking about unsaved edits', async () => {
    sessionState.connected.mockReturnValue(true);
    await updates.checkNow();

    await updates.install();

    expect(sessionState.leave).toHaveBeenCalledTimes(1);
    expect(ipc.install).toHaveBeenCalledTimes(1);
  });

  it('keeps the downloaded update ready when the user keeps unsaved edits', async () => {
    sessionState.connected.mockReturnValue(true);
    sessionState.leave.mockResolvedValue(false);
    await updates.checkNow();

    await updates.install();

    expect(ipc.install).not.toHaveBeenCalled();
    expect(updates.state()).toEqual({ kind: 'ready', update: UPDATE });
  });

  it('does not download again when installing a ready update', async () => {
    sessionState.connected.mockReturnValue(true);
    sessionState.leave.mockResolvedValueOnce(false);
    await updates.checkNow();
    await updates.install();

    await updates.install();

    expect(ipc.download).toHaveBeenCalledTimes(1);
    expect(ipc.install).toHaveBeenCalledTimes(1);
  });

  it('keeps the update after a failed download, so Try Again downloads it', async () => {
    ipc.download.mockRejectedValueOnce({ kind: 'updateDownloadFailed' });
    await updates.checkNow();
    await updates.install();
    expect(updates.state()).toMatchObject({ kind: 'failed', update: UPDATE });

    await updates.retry();

    expect(ipc.download).toHaveBeenCalledTimes(2);
    expect(ipc.install).toHaveBeenCalledTimes(1);
  });

  it('hides the notice on Later', async () => {
    await updates.checkNow();

    updates.dismiss();

    expect(updates.state()).toEqual({ kind: 'idle' });
  });
});
