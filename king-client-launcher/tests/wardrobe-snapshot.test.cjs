const test = require('node:test');
const assert = require('node:assert/strict');
const { createWardrobeSnapshot } = require('../dist/shared/wardrobeSnapshot.js');

test('creates the native wardrobe catalog and account snapshot', () => {
  const equipped = { head: 'crown', back: null, aura: null, emote: null, cape: null, hat: null, face: null, wings: null, pet: null };
  const catalog = [{
    id: 'crown',
    type: 'head',
    rarity: 'rare',
    thumbnailUrl: null,
    names: { en: 'Crown' },
    textureUrl: '',
    modelUrl: null,
    locked: false,
    unlocksAt: null,
    owned: true,
  }];

  assert.deepEqual(createWardrobeSnapshot('Player', ['crown'], equipped, catalog), {
    catalogue: {
      items: [{
        id: 'crown',
        slot: 'head',
        names: { en_us: 'Crown', lines: { en_us: '' } },
      }],
    },
    me: { name: 'Player', owned: ['crown'], equipped },
  });
});
