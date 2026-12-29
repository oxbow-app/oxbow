import { TestBed } from '@angular/core/testing';
import { Channel, InvokeArgs } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { DownloadProgress } from './download-progress';
import { UpdatesIpcService } from './updates-ipc.service';

describe('UpdatesIpcService', () => {
  let calls: { cmd: string; args: InvokeArgs | undefined }[];
  let ipc: UpdatesIpcService;

  beforeEach(() => {
    calls = [];
    ipc = TestBed.inject(UpdatesIpcService);
  });

  afterEach(() => clearMocks());

  function respond(handler: (cmd: string, args: InvokeArgs | undefined) => unknown): void {
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return handler(cmd, args);
    });
  }

  it('saves whether to check automatically', async () => {
    respond(() => ({ checkAutomatically: false }));

    await expect(ipc.setCheckAutomatically(false)).resolves.toEqual({ checkAutomatically: false });
    expect(calls).toEqual([{ cmd: 'set_check_for_updates', args: { enabled: false } }]);
  });

  it('resolves a check with null when the running version is the newest', async () => {
    respond(() => null);

    await expect(ipc.check()).resolves.toBeNull();
    expect(calls.map((call) => call.cmd)).toEqual(['check_for_update']);
  });

  it('hands the download progress to the caller as it arrives', async () => {
    const heard: DownloadProgress[] = [];
    respond((_cmd, args) => {
      const channel = (args as { onProgress: Channel<DownloadProgress> }).onProgress;
      channel.onmessage({ downloaded: 10, total: 100 });
      return null;
    });

    await ipc.download((progress) => heard.push(progress));

    expect(calls.map((call) => call.cmd)).toEqual(['download_update']);
    expect(heard).toEqual([{ downloaded: 10, total: 100 }]);
  });

  it('rejects with the typed error Rust sends', async () => {
    respond(() => {
      throw { kind: 'updateNotSigned' };
    });

    await expect(ipc.install()).rejects.toEqual({ kind: 'updateNotSigned' });
  });
});
