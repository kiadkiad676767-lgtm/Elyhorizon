// Downloads, prepares and starts the native 26.3 Rust King Client with cosmetics enabled.
import { app } from 'electron';
import AdmZip from 'adm-zip';
import type { ChildProcess } from 'node:child_process';
import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { copyFile, mkdir, readFile, rm, stat } from 'node:fs/promises';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { createInterface } from 'node:readline';
import { LocalizedError } from '../shared/i18n';
import type { Progress } from '../shared/types';
import { installVersion } from '../core/install';
import { downloadFile } from '../core/http';
import { apiUrl, DATA_DIR } from './store';

const VERSION = '26.3';
const PACKAGE_URL =
  'https://github.com/kiadkiad676767-lgtm/KingClient/releases/download/kng-client-v0.5.2-test/King-Client-Windows-x64-portable-0.5.2.zip';
const PACKAGE_ZIP = join(DATA_DIR, 'horizon', 'native.zip');
const NATIVE_DIR = join(DATA_DIR, 'horizon', 'native');
const RESOURCES_DIR = join(DATA_DIR, 'horizon', 'resources');
const MINECRAFT_DIR = join(DATA_DIR, 'horizon', 'minecraft');
const GAME_DIR = join(DATA_DIR, 'horizon', 'game');

interface KngConfig {
  installed_client?: string;
  prepared_resources_directory?: string;
  game_directory?: string;
}

function exeName(): string {
  return process.platform === 'win32' ? 'horizon-client.exe' : 'horizon-client';
}

function preparerName(): string {
  return process.platform === 'win32' ? 'horizon-prepare.exe' : 'horizon-prepare';
}

async function isFile(path: string): Promise<boolean> {
  try {
    return (await stat(path)).isFile();
  } catch {
    return false;
  }
}

async function readKngConfig(): Promise<KngConfig> {
  const data = app.getPath('appData');
  const home = homedir();
  const candidates = [
    join(data, 'KingClient', 'KingClient', 'launcher.json'),
    join(data, 'KingClient', 'KingClient', 'config', 'launcher.json'),
    join(data, 'KingClient', 'launcher.json'),
    join(data, 'kingclient', 'launcher.json'),
    join(home, '.config', 'kingclient', 'launcher.json'),
    join(home, '.config', 'KingClient', 'KingClient', 'launcher.json'),
  ];
  for (const file of candidates) {
    try {
      return JSON.parse(await readFile(file, 'utf8')) as KngConfig;
    } catch {
      // next location
    }
  }
  return {};
}

async function nativeExecutable(): Promise<{ exe: string; root: string } | null> {
  const config = await readKngConfig();
  const roots = [process.env.HORIZON_NATIVE_DIR, NATIVE_DIR, config.installed_client ? dirname(config.installed_client) : undefined, join(process.resourcesPath, 'horizon')];
  const direct = [process.env.HORIZON_CLIENT, config.installed_client].filter((p): p is string => Boolean(p));
  for (const exe of direct) {
    if (await isFile(exe)) return { exe, root: dirname(exe) };
  }
  for (const root of roots) {
    if (!root) continue;
    const exe = join(root, exeName());
    if (await isFile(exe)) return { exe, root };
  }
  return null;
}

async function validResources(dir: string): Promise<boolean> {
  try {
    const manifest = JSON.parse(await readFile(join(dir, 'horizon-resources.json'), 'utf8')) as { minecraft?: string };
    return manifest.minecraft === VERSION;
  } catch {
    return false;
  }
}

async function ensureNativePackage(log: (line: string) => void, progress: (p: Progress) => void): Promise<{ exe: string; root: string }> {
  const existing = await nativeExecutable();
  if (existing) return existing;
  if (process.platform !== 'win32') {
    throw new LocalizedError('error.server', { details: 'Native client not found. Set HORIZON_NATIVE_DIR or install the King Client package.' });
  }
  progress({ stage: 'stage.native', done: 0, total: 1 });
  log('[kingclient] Downloading the native 26.3 client…');
  await downloadFile({ url: PACKAGE_URL, path: PACKAGE_ZIP });
  progress({ stage: 'stage.native', done: 1, total: 1 });
  log('[kingclient] Extracting the native client…');
  await mkdir(NATIVE_DIR, { recursive: true });
  const zip = new AdmZip(PACKAGE_ZIP);
  for (const entry of zip.getEntries()) {
    const name = entry.entryName.replace(/\\/g, '/');
    const prefix = 'King-Client/';
    if (!name.startsWith(prefix)) continue;
    const rel = name.slice(prefix.length);
    if (!rel || rel.startsWith('/') || rel.includes('..')) continue;
    const target = join(NATIVE_DIR, rel);
    if (entry.isDirectory) {
      await mkdir(target, { recursive: true });
    } else {
      await mkdir(dirname(target), { recursive: true });
      await rm(target, { force: true });
      await zip.extractEntryTo(entry, dirname(target), false, true);
    }
  }
  await rm(PACKAGE_ZIP, { force: true });
  const found = await nativeExecutable();
  if (!found) throw new LocalizedError('error.server', { details: 'The native client package had no horizon-client executable.' });
  return found;
}

async function prepareResources(native: { exe: string; root: string }, log: (line: string) => void, progress: (p: Progress) => void): Promise<string> {
  const config = await readKngConfig();
  const candidates = [process.env.HORIZON_RESOURCES, config.prepared_resources_directory, RESOURCES_DIR].filter((p): p is string => Boolean(p));
  for (const dir of candidates) {
    if (await validResources(dir)) return dir;
  }

  const preparer = process.env.HORIZON_PREPARE ?? join(native.root, preparerName());
  if (!(await isFile(preparer))) throw new LocalizedError('error.server', { details: `Missing resource preparer: ${preparer}` });

  progress({ stage: 'stage.version', done: 0, total: 1 });
  await mkdir(MINECRAFT_DIR, { recursive: true });
  const lock = join(native.root, 'research-lock.json');
  if (await isFile(lock)) await copyFile(lock, join(MINECRAFT_DIR, 'research-lock.json'));
  await installVersion(MINECRAFT_DIR, VERSION, null, progress);

  progress({ stage: 'stage.prepare', done: 0, total: 1 });
  const output = RESOURCES_DIR;
  await mkdir(output, { recursive: true });
  const javaHome = join(native.root, 'runtime');
  const args = [
    '--prepare',
    '--complete',
    '--client-as-server',
    '--minecraft-dir',
    MINECRAFT_DIR,
    '--root',
    native.root,
    '--output',
    output,
    '--progress',
    'json',
  ];
  if (existsSync(javaHome)) args.push('--java-home', javaHome);
  log(`[kingclient] Preparing 26.3 resources from ${MINECRAFT_DIR}…`);
  const child = spawn(preparer, args, {
    cwd: native.root,
    env: { ...process.env, ...(existsSync(javaHome) ? { JAVA_HOME: javaHome } : {}) },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let preparerError: string | null = null;
  if (child.stdout) {
    createInterface({ input: child.stdout }).on('line', (line) => {
      try {
        const parsed = JSON.parse(line) as { message?: string; fraction?: number; error?: string };
        if (parsed.error) preparerError = parsed.error;
        else if (parsed.message) log(`[prepare] ${parsed.message}`);
        else if (typeof parsed.fraction === 'number') log(`[prepare] ${Math.round(parsed.fraction * 100)}%`);
      } catch {
        if (line.trim()) log(`[prepare] ${line}`);
      }
    });
  }
  if (child.stderr) createInterface({ input: child.stderr }).on('line', (line) => line.trim() && log(`[prepare] ${line}`));
  const code = await new Promise<number | null>((resolve) => child.on('exit', resolve));
  if (code !== 0 || !(await validResources(output))) {
    throw new LocalizedError('error.server', { details: preparerError ?? `Resource preparation failed (exit ${code})` });
  }
  progress({ stage: 'stage.prepare', done: 1, total: 1 });
  return output;
}

export async function launchHorizon(
  playerName: string,
  server: string | null,
  log: (line: string) => void,
  progress: (p: Progress) => void,
  onLine: (line: string) => void,
): Promise<ChildProcess> {
  const native = await ensureNativePackage(log, progress);
  const resources = await prepareResources(native, log, progress);
  progress({ stage: 'stage.starting', done: 1, total: 1 });
  await mkdir(GAME_DIR, { recursive: true });
  const args = ['--game-dir', GAME_DIR, '--resources', resources, '--name', playerName];
  if (server) args.push('--server', server);
  log(`[kingclient] Starting ${native.exe} (26.3 Rust) with cosmetics API ${apiUrl()}`);
  const child = spawn(native.exe, args, {
    cwd: GAME_DIR,
    env: { ...process.env, HORIZON_COSMETICS: '1', HORIZON_COSMETICS_API: apiUrl() },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  for (const stream of [child.stdout, child.stderr]) {
    if (stream) createInterface({ input: stream }).on('line', onLine);
  }
  return child;
}
