// Connection to the King Client cosmetics Worker (Horizon /v1 API).
// The Minecraft access token goes to Mojang's session server only; the Worker gets its own session.
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { LocalizedError, translate, type Lang } from '../shared/i18n';
import type { Cosmetic, CosmeticSlot, CosmeticsState, Equipment, NewsItem, Rarity } from '../shared/types';
import { fetchJson, HttpError, postJson } from '../core/http';
import { joinSession } from '../core/microsoft';
import { deriveServerId } from '../core/workerAuth';
import { selectedAccount, validMinecraftToken } from './accounts';
import { apiUrl as api, getAccountsFile, getSettings, type StoredAccount } from './store';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) => translate(getSettings().language, key, params);
const SLOTS: CosmeticSlot[] = ['head', 'back', 'aura', 'emote'];
const ALL_SLOTS: CosmeticSlot[] = ['head', 'back', 'aura', 'emote', 'cape', 'hat', 'face', 'wings', 'pet'];
const NOTHING: Equipment = { head: null, back: null, aura: null, emote: null, cape: null, hat: null, face: null, wings: null, pet: null };

interface WorkerEntry {
  id: string;
  hash: string;
  slot: string;
  names?: Record<string, string>;
}

interface WorkerCatalogue {
  items?: WorkerEntry[];
}

interface WorkerItem {
  format?: number;
  id: string;
  slot: string;
  bone?: string;
  parts?: WorkerPart[];
  animations?: WorkerAnimation[];
  names?: Record<string, string>;
  texture?: { png?: string; width?: number; height?: number };
}

interface WorkerCube {
  origin: [number, number, number];
  size: [number, number, number];
  uv: [number, number];
  inflate?: number;
  mirror?: boolean;
}

interface WorkerPart {
  name?: string;
  cubes?: WorkerCube[];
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

interface ModelPart {
  name?: string;
  pivot?: [number, number, number];
  rotation?: [number, number, number];
  cubes?: { from: [number, number, number]; size: [number, number, number]; uv: [number, number]; inflate?: number; mirror?: boolean }[];
  animation?: { type: 'flap' | 'spin' | 'bob' | 'sway'; axis?: 'x' | 'y' | 'z'; amplitude?: number; speed?: number; phase?: number };
  emissive?: boolean;
  children?: ModelPart[];
}

interface ModelJson {
  attach: 'head' | 'body';
  textureWidth: number;
  textureHeight: number;
  parts: ModelPart[];
}

interface CachedItem {
  entry: WorkerEntry;
  raw: WorkerItem;
  model: ModelJson | null;
  textureUrl: string;
  names: Partial<Record<Lang, string>>;
}

/** Worker sessions per account and Worker address, kept in memory until the launcher closes. */
const sessions = new Map<string, { token: string; expiresAt: number }>();
const itemCaches = new Map<string, Map<string, CachedItem>>();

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

function convertNames(names: Record<string, string> | undefined): Partial<Record<Lang, string>> {
  const out: Partial<Record<Lang, string>> = {};
  for (const [key, value] of Object.entries(names ?? {})) {
    const short = key.split(/[_-]/)[0].toLowerCase() as Lang;
    if (['en', 'de', 'fr', 'es', 'tr', 'ru'].includes(short) && !out[short]) out[short] = value;
  }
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

async function loadItem(base: string, entry: WorkerEntry): Promise<CachedItem | null> {
  const cache = cacheFor(base);
  const cached = cache.get(entry.id);
  if (cached && cached.entry.hash === entry.hash) return cached;
  try {
    const raw = await fetchJson<WorkerItem>(`${base}/v1/items/${encodeURIComponent(entry.id)}?hash=${encodeURIComponent(entry.hash)}`);
    const png = raw.texture?.png ?? '';
    const bytes = Buffer.from(png, 'base64');
    const size = raw.texture?.width && raw.texture?.height ? { width: raw.texture.width, height: raw.texture.height } : pngSize(bytes);
    const textureUrl = png ? `data:image/png;base64,${png}` : '';
    const attach = raw.bone === 'head' || entry.slot === 'head' ? 'head' : 'body';
    const slot = SLOTS.find((s) => s === entry.slot) ?? null;
    const model = slot && slot !== 'emote' && raw.parts?.length ? convertModel(raw, size, attach) : null;
    const item: CachedItem = {
      entry,
      raw,
      model,
      textureUrl,
      names: convertNames(raw.names ?? entry.names),
    };
    cache.set(entry.id, item);
    return item;
  } catch {
    return null;
  }
}

/**
 * Session at the Worker. The Minecraft token goes only to Mojang: the Worker hands out a nonce,
 * we join Mojang's session server with the v2 server hash, and the Worker asks Mojang who joined.
 */
export async function cosmeticsSession(account: StoredAccount): Promise<string> {
  const key = `${account.id}@${api()}`;
  const cached = sessions.get(key);
  if (cached && cached.expiresAt - Date.now() > 60_000) return cached.token;
  const accessToken = await validMinecraftToken(account);
  const fresh = getAccountsFile().accounts.find((a) => a.id === account.id) ?? account;
  const start = await postJson<{ nonce?: string; v?: number; server_id?: string }>(`${api()}/v1/auth/start`, {});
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
  const finish = await postJson<{ session: string; expires_in?: number }>(`${api()}/v1/auth/finish`, finishBody);
  const session = { token: finish.session, expiresAt: Date.now() + (finish.expires_in ?? 3600) * 1000 };
  sessions.set(key, session);
  return session.token;
}

async function workerFetch<T>(method: string, path: string, body?: unknown, retry = true): Promise<T> {
  const account = selectedAccount();
  if (!account) throw new LocalizedError('cosmetics.loginRequired');
  if (account.type !== 'microsoft') throw new LocalizedError('cosmetics.microsoftOnly');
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

function emptyEquipped(): Equipment {
  return { ...NOTHING };
}

function parseEquipped(value: unknown): Equipment {
  const equipped = emptyEquipped();
  if (!value || typeof value !== 'object') return equipped;
  for (const slot of SLOTS) {
    const id = (value as Record<string, unknown>)[slot];
    if (typeof id === 'string' && id) equipped[slot] = id;
  }
  return equipped;
}

export async function cosmeticsState(): Promise<CosmeticsState> {
  const base = api();
  if (!base) return { online: false, catalog: [], equipped: emptyEquipped(), customCape: null, error: t('cosmetics.noServer') };

  let entries: WorkerEntry[];
  try {
    const list = await fetchJson<WorkerCatalogue>(`${base}/v1/catalogue`);
    entries = (list.items ?? []).filter((e) => e && typeof e.id === 'string' && SLOTS.includes(e.slot as CosmeticSlot));
  } catch {
    return { online: false, catalog: [], equipped: emptyEquipped(), customCape: null, error: t('cosmetics.offline') };
  }

  const loaded = (await Promise.all(entries.map((e) => loadItem(base, e)))).filter((x): x is CachedItem => x !== null);
  const catalog: Cosmetic[] = loaded.map((item) => ({
    id: item.entry.id,
    type: item.entry.slot as CosmeticSlot,
    rarity: 'common' as Rarity,
    names: item.names,
    textureUrl: item.textureUrl,
    modelUrl: item.model ? 'horizon' : null,
    thumbnailUrl: null,
  }));

  const account = selectedAccount();
  if (!account) return { online: true, catalog, equipped: emptyEquipped(), customCape: null, error: t('cosmetics.loginRequired') };
  if (account.type !== 'microsoft') {
    return { online: true, catalog, equipped: emptyEquipped(), customCape: null, error: t('cosmetics.microsoftOnly') };
  }

  try {
    const me = await workerFetch<Record<string, unknown>>('GET', '/v1/me');
    const rawEquipped = me.equipped ?? me;
    return { online: true, catalog, equipped: parseEquipped(rawEquipped), customCape: null, error: null };
  } catch (e) {
    if (e instanceof HttpError && e.status === 401) {
      return { online: true, catalog, equipped: emptyEquipped(), customCape: null, error: t('cosmetics.loginRequired') };
    }
    const details = e instanceof Error ? e.message : String(e);
    return { online: true, catalog, equipped: emptyEquipped(), customCape: null, error: t('error.server', { details }) };
  }
}

/** 3D model of an item, already converted from the Worker's Horizon format. */
export async function cosmeticModel(id: string): Promise<unknown> {
  if (!/^[a-z0-9_]+$/.test(id)) throw new Error('invalid id');
  const item = cacheFor(api()).get(id);
  if (item?.model) return item.model;
  // The catalogue call normally fills this cache; if not, ask for the catalogue once more.
  await cosmeticsState();
  const fresh = cacheFor(api()).get(id);
  if (!fresh?.model) throw new Error('model not found');
  return fresh.model;
}

export async function equip(slot: CosmeticSlot, id: string | null): Promise<CosmeticsState> {
  if (!SLOTS.includes(slot)) throw new LocalizedError('error.server', { details: `unknown slot ${slot}` });
  try {
    await workerFetch('PUT', '/v1/equipped', { slot, item: id });
  } catch (e) {
    if (e instanceof HttpError) {
      let details = e.body || String(e.status);
      try {
        const parsed = JSON.parse(e.body) as { error?: string; message?: string };
        details = parsed.error ?? parsed.message ?? details;
      } catch {
        // plain text error body
      }
      throw new LocalizedError('error.server', { details });
    }
    throw e;
  }
  return cosmeticsState();
}

/** The Worker has no custom cape upload; kept for the existing IPC surface. */
export async function uploadCape(_png: Buffer): Promise<CosmeticsState> {
  return cosmeticsState();
}

export async function removeCustomCape(): Promise<CosmeticsState> {
  return cosmeticsState();
}

export { ALL_SLOTS };

/** News items shipped with the launcher (the Worker does not serve news). */
export async function news(): Promise<NewsItem[]> {
  try {
    return JSON.parse(await readFile(join(__dirname, '..', 'renderer', 'assets', 'news', 'news.json'), 'utf8')) as NewsItem[];
  } catch {
    return [];
  }
}
