// Connection to the King Client cosmetics Worker.
// Premium accounts use the Minecraft v2 challenge; offline accounts use /v1/auth/offline and a saved key.
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { LocalizedError, translate, type Lang } from '../shared/i18n';
import type { Cosmetic, CosmeticSlot, CosmeticsState, Equipment, NewsItem, Rarity } from '../shared/types';
import { fetchJson, HttpError, postJson } from '../core/http';
import { joinSession } from '../core/microsoft';
import {
  OfflineWorkerAuthError,
  signInOfflineWorker,
  type OfflineWorkerResponse,
} from '../core/offlineWorkerAuth';
import { deriveServerId } from '../core/workerAuth';
import { createWardrobeSnapshot } from '../shared/wardrobeSnapshot';
import { selectedAccount, validMinecraftToken } from './accounts';
import {
  apiUrl as api,
  DATA_DIR,
  getAccountsFile,
  getSettings,
  offlineWorkerKey,
  saveAccountsFile,
  saveOfflineWorkerKey,
  type StoredAccount,
} from './store';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) => translate(getSettings().language, key, params);
const SLOTS: CosmeticSlot[] = ['head', 'back', 'aura', 'emote'];

interface UnlockEntry {
  id: string;
  slot: string;
  name?: string;
  unlocked?: boolean;
  unlocks_at?: string | null;
}

interface WorkerPart {
  name?: string;
  cubes?: { origin: [number, number, number]; size: [number, number, number]; uv: [number, number]; inflate?: number; mirror?: boolean }[];
  children?: WorkerPart[];
}

interface WorkerAnimation {
  part: string;
  motion?: string;
  axis?: 'x' | 'y' | 'z';
  amplitude?: number;
  period?: number;
  phase?: number;
}

interface WorkerItem {
  format?: number;
  id: string;
  slot: string;
  bone?: string;
  names?: Record<string, string>;
  parts?: WorkerPart[];
  animations?: WorkerAnimation[];
  texture?: { png?: string; width?: number; height?: number };
}

interface MeResponse {
  owned?: string[];
  equipped?: Record<string, unknown>;
  emotes?: string[];
}

interface ModelPart {
  name?: string;
  cubes?: { from: [number, number, number]; size: [number, number, number]; uv: [number, number]; inflate?: number; mirror?: boolean }[];
  animation?: { type: 'flap' | 'spin' | 'bob' | 'sway'; axis?: 'x' | 'y' | 'z'; amplitude?: number; speed?: number; phase?: number };
  children?: ModelPart[];
}

interface ModelJson {
  attach: 'head' | 'body';
  textureWidth: number;
  textureHeight: number;
  parts: ModelPart[];
}

interface CachedItem {
  entry: UnlockEntry;
  /** null when /v1/items/<id> returned 404 or an unreadable answer: the card keeps a placeholder. */
  raw: WorkerItem | null;
  model: ModelJson | null;
  textureUrl: string;
  names: Partial<Record<Lang, string>>;
}

/** Worker sessions per account and Worker address, kept in memory until the launcher closes. */
const sessions = new Map<string, { token: string; expiresAt: number }>();
const itemCaches = new Map<string, Map<string, CachedItem>>();
const unlockCaches = new Map<string, Map<string, UnlockEntry>>();

function cacheFor(base: string): Map<string, CachedItem> {
  let cache = itemCaches.get(base);
  if (!cache) {
    cache = new Map();
    itemCaches.set(base, cache);
  }
  return cache;
}

function pngSize(bytes: Buffer): { width: number; height: number } {
  if (bytes.length >= 24 && bytes.readUInt32BE(12) === 0x49484452) {
    return { width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) };
  }
  return { width: 64, height: 64 };
}

function convertNames(names: Record<string, string> | undefined, fallback?: string): Partial<Record<Lang, string>> {
  const out: Partial<Record<Lang, string>> = {};
  for (const [key, value] of Object.entries(names ?? {})) {
    const short = key.split(/[_-]/)[0].toLowerCase() as Lang;
    if (['en', 'de', 'fr', 'es', 'tr', 'ru'].includes(short) && !out[short]) out[short] = value;
  }
  if (!out.en && fallback) out.en = fallback;
  return out;
}

function motionType(motion: string | undefined): 'flap' | 'spin' | 'bob' | 'sway' {
  if (motion === 'spin') return 'spin';
  if (motion === 'bob') return 'bob';
  if (motion === 'sway') return 'sway';
  return 'flap';
}

function convertModel(item: WorkerItem, texture: { width: number; height: number }, attach: 'head' | 'body'): ModelJson {
  const animations = new Map<string, WorkerAnimation[]>();
  for (const a of item.animations ?? []) animations.set(a.part, [...(animations.get(a.part) ?? []), a]);
  const convertPart = (part: WorkerPart): ModelPart => {
    const anim = part.name ? animations.get(part.name)?.[0] : undefined;
    const out: ModelPart = {
      name: part.name,
      cubes: (part.cubes ?? []).map((cube) => ({
        from: cube.origin,
        size: cube.size,
        uv: cube.uv,
        inflate: cube.inflate ?? 0,
        mirror: cube.mirror,
      })),
      children: (part.children ?? []).map(convertPart),
    };
    if (anim) {
      const period = anim.period && anim.period > 0 ? anim.period : 40;
      out.animation = {
        type: motionType(anim.motion),
        axis: anim.axis ?? 'y',
        amplitude: anim.amplitude ?? 0,
        speed: 20 / period,
        phase: anim.phase ?? 0,
      };
    }
    return out;
  };
  return {
    attach,
    textureWidth: texture.width,
    textureHeight: texture.height,
    parts: (item.parts ?? []).map(convertPart),
  };
}

async function loadItem(base: string, entry: UnlockEntry): Promise<CachedItem> {
  const cache = cacheFor(base);
  const cached = cache.get(entry.id);
  if (cached) return cached;

  let raw: WorkerItem | null = null;
  try {
    raw = await fetchJson<WorkerItem>(`${base}/v1/items/${encodeURIComponent(entry.id)}`);
  } catch {
    // 404: the catalogue keeps the item and the UI shows a placeholder.
    raw = null;
  }
  let textureUrl = '';
  let model: ModelJson | null = null;
  const names = convertNames(raw?.names, entry.name);
  if (raw) {
    const png = raw.texture?.png ?? '';
    const bytes = Buffer.from(png, 'base64');
    const size = raw.texture?.width && raw.texture?.height ? { width: raw.texture.width, height: raw.texture.height } : pngSize(bytes);
    textureUrl = png ? `data:image/png;base64,${png}` : '';
    const attach = raw.bone === 'head' || entry.slot === 'head' ? 'head' : 'body';
    if (entry.slot !== 'emote' && textureUrl && raw.parts?.length) model = convertModel(raw, size, attach);
  }
  const item: CachedItem = { entry, raw, model, textureUrl, names };
  cache.set(entry.id, item);
  return item;
}

async function fetchUnlocks(base: string): Promise<UnlockEntry[]> {
  const raw = await fetchJson<UnlockEntry[] | { items?: UnlockEntry[] }>(`${base}/unlocks`);
  const list = Array.isArray(raw) ? raw : raw?.items ?? [];
  return list.filter((e) => e && typeof e.id === 'string' && SLOTS.includes(e.slot as CosmeticSlot));
}

function parseEquipped(value: unknown): Equipment {
  const equipped: Equipment = { head: null, back: null, aura: null, emote: null, cape: null, hat: null, face: null, wings: null, pet: null };
  if (!value || typeof value !== 'object') return equipped;
  for (const slot of SLOTS) {
    const id = (value as Record<string, unknown>)[slot];
    if (typeof id === 'string' && id) equipped[slot] = id;
  }
  return equipped;
}

function httpDetails(e: unknown): string {
  if (e instanceof HttpError) {
    try {
      const parsed = JSON.parse(e.body) as { error?: string; message?: string; detail?: string };
      return parsed.error ?? parsed.message ?? parsed.detail ?? (e.body.trim() || `HTTP ${e.status}`);
    } catch {
      return e.body.trim() || `HTTP ${e.status}`;
    }
  }
  return e instanceof Error ? e.message : String(e);
}

function failure(e: unknown): LocalizedError {
  if (e instanceof LocalizedError) return e;
  return new LocalizedError('error.server', { details: httpDetails(e) });
}

/**
 * Session at the Worker.
 * Premium (Microsoft) accounts use the v2 challenge; the Minecraft token goes only to Mojang.
 * Offline accounts use POST /v1/auth/offline: first {name} (returns a key), then {name, key}.
 */
export async function cosmeticsSession(account: StoredAccount): Promise<string> {
  const base = api();
  const key = `${account.id}@${base}`;
  const cached = sessions.get(key);
  if (cached && cached.expiresAt - Date.now() > 60_000) return cached.token;

  let token: string;
  let expiresIn: number;
  if (account.type === 'offline') {
    const fresh = getAccountsFile().accounts.find((a) => a.id === account.id) ?? account;
    try {
      const auth = await signInOfflineWorker(
        fresh.name,
        fresh.offlineWorkerKey ?? offlineWorkerKey(fresh.name),
        (body) => postJson<OfflineWorkerResponse>(`${base}/v1/auth/offline`, body),
        (workerKey) => saveOfflineWorkerKey(account.id, workerKey),
      );
      token = auth.session;
      expiresIn = auth.expiresIn;
    } catch (e) {
      if (
        e instanceof OfflineWorkerAuthError ||
        (e instanceof HttpError && [401, 403, 409].includes(e.status))
      ) {
        throw new LocalizedError('error.offlineWorker');
      }
      throw e;
    }
  } else {
    const accessToken = await validMinecraftToken(account);
    const fresh = getAccountsFile().accounts.find((a) => a.id === account.id) ?? account;
    const start = await postJson<{ nonce?: string; v?: number; server_id?: string }>(`${base}/v1/auth/start`, {});
    let serverId: string | null = null;
    let finishBody: Record<string, unknown>;
    if (start.nonce && start.v === 2) {
      serverId = deriveServerId(start.nonce);
      if (!serverId) throw new LocalizedError('error.server', { details: 'invalid challenge' });
      finishBody = { nonce: start.nonce, name: fresh.name, v: 2 };
    } else if (start.server_id) {
      serverId = start.server_id;
      finishBody = { name: fresh.name, server_id: start.server_id, v: 1 };
    } else {
      throw new LocalizedError('error.server', { details: 'unsupported sign-in' });
    }
    // Only Mojang receives the Minecraft access token.
    await joinSession(accessToken, fresh.uuid, serverId);
    const finish = await postJson<{ session: string; expires_in?: number }>(`${base}/v1/auth/finish`, finishBody);
    token = finish.session;
    expiresIn = finish.expires_in ?? 3600;
  }
  const session = { token, expiresAt: Date.now() + expiresIn * 1000 };
  sessions.set(key, session);
  return token;
}

async function workerFetch<T>(method: string, path: string, body?: unknown, retry = true): Promise<T> {
  const account = selectedAccount();
  if (!account) throw new LocalizedError('cosmetics.loginRequired');
  const token = await cosmeticsSession(account);
  const url = `${api()}${path}`;
  try {
    return await fetchJson<T>(url, {
      method,
      headers: {
        Authorization: `Bearer ${token}`,
        ...(body !== undefined ? { 'Content-Type': 'application/json' } : {}),
      },
      ...(body !== undefined ? { body: JSON.stringify(body) } : {}),
    });
  } catch (e) {
    if (e instanceof HttpError && e.status === 401 && retry) {
      sessions.delete(`${account.id}@${api()}`);
      return workerFetch<T>(method, path, body, false);
    }
    throw e;
  }
}

export async function cosmeticsState(): Promise<CosmeticsState> {
  const base = api();
  const earlyCustomCape = selectedAccount()?.type === 'offline' && selectedAccount()?.offlineCapePng
    ? `data:image/png;base64,${selectedAccount()!.offlineCapePng}`
    : null;
  if (!base) return { online: false, catalog: [], equipped: parseEquipped(null), customCape: earlyCustomCape, error: t('cosmetics.noServer'), owned: [] };

  let entries: UnlockEntry[];
  try {
    entries = await fetchUnlocks(base);
    unlockCaches.set(base, new Map(entries.map((e) => [e.id, e])));
  } catch {
    return { online: false, catalog: [], equipped: parseEquipped(null), customCape: earlyCustomCape, error: t('cosmetics.offline'), owned: [] };
  }

  const loaded = await Promise.all(entries.map((e) => loadItem(base, e)));
  let owned: string[] = [];
  let equipped = parseEquipped(null);
  let error: string | null = null;
  const selected = selectedAccount();
  const customCape = selected?.type === 'offline' && selected.offlineCapePng
    ? `data:image/png;base64,${selected.offlineCapePng}`
    : null;
  const account = selectedAccount();
  if (!account) {
    error = t('cosmetics.loginRequired');
  } else {
    try {
      const me = await workerFetch<MeResponse>('GET', '/v1/me');
      owned = Array.isArray(me.owned) ? me.owned.filter((x): x is string => typeof x === 'string') : [];
      equipped = parseEquipped(me.equipped);
    } catch (e) {
      error = e instanceof LocalizedError ? translate(getSettings().language, e.key, e.params) : t('error.server', { details: httpDetails(e) });
    }
  }
  const ownedSet = new Set(owned);
  const catalog: Cosmetic[] = loaded.map((item) => ({
    id: item.entry.id,
    type: item.entry.slot as CosmeticSlot,
    rarity: 'common' as Rarity,
    names: item.names,
    textureUrl: item.textureUrl,
    modelUrl: item.model ? 'horizon' : null,
    thumbnailUrl: null,
    locked: !ownedSet.has(item.entry.id),
    unlocksAt: item.entry.unlocks_at ?? null,
    owned: ownedSet.has(item.entry.id),
  }));
  return { online: true, catalog, equipped, customCape, error, owned };
}

export async function writeWardrobeSnapshot(account: StoredAccount): Promise<string | null> {
  if (selectedAccount()?.id !== account.id) throw new LocalizedError('error.notLoggedIn');
  const state = await cosmeticsState();
  if (selectedAccount()?.id !== account.id) throw new LocalizedError('error.notLoggedIn');
  if (!state.online || state.error) return null;

  const uuid = account.uuid.replaceAll('-', '').toLowerCase();
  if (!/^[0-9a-f]{32}$/.test(uuid)) {
    throw new Error('The selected King Client account has an invalid Minecraft UUID.');
  }
  const dir = join(DATA_DIR, 'horizon', 'wardrobe');
  await mkdir(dir, { recursive: true });
  await writeFile(
    join(dir, `${uuid}.json`),
    JSON.stringify(createWardrobeSnapshot(account.name, state.owned, state.equipped, state.catalog)),
  );
  return dir;
}

/** 3D model of an item, converted from the Worker's Horizon format. */
export async function cosmeticModel(id: string): Promise<unknown> {
  if (!/^[a-z0-9_]+$/.test(id)) throw new Error('invalid id');
  const base = api();
  const cache = cacheFor(base);
  let item = cache.get(id);
  if (!item?.model) {
    await cosmeticsState();
    item = cache.get(id);
  }
  if (!item) {
    const entry: UnlockEntry = { id, slot: unlockCaches.get(base)?.get(id)?.slot ?? 'head' };
    item = await loadItem(base, entry);
  }
  if (!item.model) throw new Error('model not found');
  return item.model;
}

export async function equip(slot: CosmeticSlot, id: string | null): Promise<CosmeticsState> {
  if (!SLOTS.includes(slot)) throw new LocalizedError('error.server', { details: `unknown slot ${slot}` });
  if (slot === 'emote') {
    if (id === null) return cosmeticsState();
    try {
      await workerFetch('POST', '/v1/emote', { emote: id });
    } catch (e) {
      throw failure(e);
    }
    const state = await cosmeticsState();
    state.equipped.emote = id;
    return state;
  }
  try {
    await workerFetch('POST', '/v1/equipped', { slot, item: id });
  } catch (e) {
    throw failure(e);
  }
  return cosmeticsState();
}

/** Redeems a code for the signed-in (premium or offline) account. */
export async function redeem(code: string): Promise<CosmeticsState> {
  const trimmed = code.trim();
  if (!trimmed) throw new LocalizedError('error.invalidCode');
  const account = selectedAccount();
  if (!account) throw new LocalizedError('cosmetics.loginRequired');
  try {
    await workerFetch('POST', '/redeem', { code: trimmed });
  } catch (e) {
    if (e instanceof HttpError && [400, 404, 409, 410, 422].includes(e.status)) throw new LocalizedError('error.invalidCode');
    throw failure(e);
  }
  return cosmeticsState();
}

/** Items other players wear: POST /v1/worn {"players"}. */
export async function worn(players: string[]): Promise<unknown> {
  return postJson(`${api()}/v1/worn`, { players });
}

/** Saves a custom cape for the selected (offline) account; online accounts have no Worker upload yet. */
export async function uploadCape(png: Buffer): Promise<CosmeticsState> {
  const account = selectedAccount();
  if (account?.type === 'offline') {
    saveAccountsFile((file) => {
      const target = file.accounts.find((a) => a.id === account.id);
      if (target) target.offlineCapePng = png.toString('base64');
    });
  }
  return cosmeticsState();
}

export async function removeCustomCape(): Promise<CosmeticsState> {
  const account = selectedAccount();
  if (account?.type === 'offline') {
    saveAccountsFile((file) => {
      const target = file.accounts.find((a) => a.id === account.id);
      if (target) delete target.offlineCapePng;
    });
  }
  return cosmeticsState();
}

/**
 * Writes the offline account's equipped Worker items as item JSON files for HORIZON_COSMETICS_LOCAL.
 * The game's local mode reads this folder without a game login; cosmetics come from the Worker.
 */
export async function offlineCosmeticsDir(account: StoredAccount): Promise<string> {
  const base = api();
  let equipped = parseEquipped(account.offlineEquipped);
  let owned: string[] = [];
  try {
    const me = await workerFetch<MeResponse>('GET', '/v1/me');
    equipped = parseEquipped(me.equipped);
    owned = Array.isArray(me.owned) ? me.owned.filter((x): x is string => typeof x === 'string') : [];
  } catch {
    // Keep the game startable with the last locally saved choice when the Worker is unreachable.
  }
  const cache = cacheFor(base);
  let entries = unlockCaches.get(base);
  if (!entries?.size) {
    try {
      const list = await fetchUnlocks(base);
      entries = new Map(list.map((e) => [e.id, e]));
      unlockCaches.set(base, entries);
    } catch {
      entries = new Map();
    }
  }
  const ids = new Set<string>();
  for (const slot of SLOTS) {
    const id = equipped[slot];
    if (id) ids.add(id);
  }
  for (const id of owned) {
    if (entries.get(id)?.slot === 'emote') ids.add(id);
  }
  const rawById = new Map<string, WorkerItem>();
  for (const id of ids) {
    let item = cache.get(id);
    if (!item) item = await loadItem(base, entries.get(id) ?? { id, slot: 'head' });
    if (item.raw) rawById.set(id, item.raw);
  }
  const dir = join(DATA_DIR, 'horizon', 'offline-cosmetics', account.id);
  await rm(dir, { recursive: true, force: true });
  await mkdir(dir, { recursive: true });
  for (const [id, raw] of rawById) {
    await writeFile(join(dir, `${id}.json`), JSON.stringify(raw));
  }
  return dir;
}

/** News items shipped with the launcher (the Worker does not serve news). */
export async function news(): Promise<NewsItem[]> {
  try {
    return JSON.parse(await readFile(join(__dirname, '..', 'renderer', 'assets', 'news', 'news.json'), 'utf8')) as NewsItem[];
  } catch {
    return [];
  }
}
