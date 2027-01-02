import type { Cosmetic, Equipment } from './types';

export function createWardrobeSnapshot(
  name: string,
  owned: string[],
  equipped: Equipment,
  catalog: Cosmetic[],
) {
  return {
    catalogue: {
      items: catalog.map((item) => ({
        id: item.id,
        slot: item.type,
        names: {
          en_us: item.names.en ?? item.id,
          lines: { en_us: item.owned ? '' : item.unlocksAt ?? '' },
        },
      })),
    },
    me: { name, owned, equipped },
  };
}
