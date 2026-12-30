// "Spielen"-Knopf: installieren, kingclient-Mods aktualisieren, Minecraft starten und überwachen.
import type { BrowserWindow } from 'electron';
import type { ChildProcess } from 'node:child_process';
import { createInterface } from 'node:readline';
import { LocalizedError } from '../shared/i18n';
import type { GameState, GameVersion, Progress, ProgressOrStatus } from '../shared/types';
import { instanceDir, openInstance } from '../core/instances';
import { selectedAccount } from './accounts';
import { launchHorizon, type OfflineLaunchOptions } from './horizon';
import { offlineCosmeticsDir } from './cosmetics';
import { offlineSkinFile } from './skin';
import { DATA_DIR, getSettings } from './store';

let versionsCache: GameVersion[] | null = null;
let child: ChildProcess | null = null;
let starting = false;
let killedByUser = false;
let state: GameState = { running: false };
const lastLines: string[] = [];

export async function getVersions(): Promise<GameVersion[]> {
  // King Client 26.3 is the native Rust client; only this version is offered.
  versionsCache ??= [{ id: '26.3', releaseTime: '2026-06-17T00:00:00+00:00', loader: null, kingclient: true }];
  return versionsCache;
}

export async function versionInfo(id: string): Promise<GameVersion> {
  const v = (await getVersions()).find((x) => x.id === id);
  if (!v) throw new LocalizedError('error.unknownVersion', { version: id });
  return v;
}

export function gameState(): GameState {
  return state;
}

export function killGame(): void {
  if (!child) return;
  killedByUser = true;
  child.kill();
}

export async function play(version: string, win: BrowserWindow, server: string | null = null): Promise<void> {
  if (child || starting) throw new LocalizedError('error.alreadyRunning');
  starting = true;
  const send = (channel: string, payload: unknown) => {
    if (!win.isDestroyed()) win.webContents.send(channel, payload);
  };
  const progress = (p: ProgressOrStatus | null) => send('progress', p);
  const log = (line: string) => {
    lastLines.push(line);
    if (lastLines.length > 300) lastLines.shift();
    send('game-log', line);
  };

  try {
    const account = selectedAccount();
    if (!account) throw new LocalizedError('error.notLoggedIn');
    if (version !== '26.3') throw new LocalizedError('error.unknownVersion', { version });
    let offline: OfflineLaunchOptions | null = null;
    if (account.type === 'offline') {
      const dir = await offlineCosmeticsDir(account);
      const skin = await offlineSkinFile(account);
      offline = { cosmeticsDir: dir, skinPath: skin?.path ?? null, skinSlim: !!skin?.slim };
    }
    child = await launchHorizon(account.name, server, log, progress, log, offline, progress);
  } finally {
    starting = false;
    progress(null);
  }

  const proc = child;

  state = { running: true, version };
  send('game-state', state);
  if (getSettings().launcherBehavior === 'hide') win.hide();

  killedByUser = false;
  const finished = (code: number | null, crashed: boolean) => {
    if (child !== proc) return;
    child = null;
    state = { running: false, exitCode: code, crashed, lastLines: crashed ? lastLines.slice(-60) : [] };
    if (!win.isDestroyed()) {
      win.show();
      send('game-state', state);
    }
  };
  // Java ließ sich gar nicht starten: dann kommt oft kein "exit" – Launcher trotzdem wieder zeigen
  proc.on('error', (e) => {
    log(`[kingclient] Could not start the game: ${e.message}`);
    finished(null, true);
  });
  proc.on('exit', (code) => finished(code, code !== 0 && code !== null && !killedByUser));
}
