//! Player skins from profile `textures` properties: authlib's
//! `MinecraftServicesSessionService.unpackTextures`, vanilla's
//! `SkinManager` lookup (which texture a player shows, and when the default
//! one) and `SkinTextureDownloader.processLegacySkin`.

use horizon_protocol::rsa::{RsaPublicKey, SignatureHash};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// `Property.hasSignature` and the services key check, as authlib's
/// `SignatureState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signature {
    Unsigned,
    Signed,
    Invalid,
}

/// Authlib's `MinecraftServicesKeyInfo.validateProperty` over the services'
/// `profilePropertyKeys` (ServicesKeyType.PROFILE_PROPERTY):
/// `SHA1withRSA` over the property's value bytes, the signature base64
/// decoded. No signature is unsigned; a signature no key vouches for —
/// including while the keys are pending or missing, when the set is empty —
/// is invalid, never signed on presence alone. The answer is remembered while `keys` stay the
/// same: a frame asks for every mannequin in the level, and RSA costs far more than the rest.
pub fn verify_property(value: &str, signature: Option<&str>, keys: &[RsaPublicKey]) -> Signature {
    let Some(signature) = signature else {
        return Signature::Unsigned;
    };
    if keys.is_empty() {
        return Signature::Invalid;
    }
    let key = (value.to_owned(), signature.to_owned());
    let known = VERIFIED.with_borrow_mut(|(by, known)| {
        if by != keys {
            *by = keys.to_vec();
            *known = SkinMemo::default();
        }
        known.get(&key).copied()
    });
    if let Some(known) = known {
        return known;
    }
    let state = match base64_decode(signature) {
        Some(signature)
            if keys
                .iter()
                .any(|k| k.verify(SignatureHash::Sha1, value.as_bytes(), &signature)) =>
        {
            Signature::Signed
        }
        _ => Signature::Invalid,
    };
    let bytes = key.0.capacity() + key.1.capacity();
    VERIFIED.with_borrow_mut(|(_, known)| known.remember(key, state, bytes));
    state
}

static OFFLINE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// For a local-only client, use local skins and the normal missing-profile
/// fallback without contacting the profile or texture services.
pub fn disable_downloads() {
    OFFLINE.store(true, std::sync::atomic::Ordering::Relaxed);
}

static PROPERTY_KEYS: std::sync::OnceLock<Vec<RsaPublicKey>> = std::sync::OnceLock::new();
static PROPERTY_KEYS_STARTED: std::sync::OnceLock<()> = std::sync::OnceLock::new();

/// The services' profile-property keys, fetched once off the main thread
/// like the connection's chat keys: empty while the fetch is still out or
/// failed, so a signed property verifies as invalid until they land.
pub fn profile_property_keys() -> &'static [RsaPublicKey] {
    if OFFLINE.load(std::sync::atomic::Ordering::Relaxed) {
        return &[];
    }
    PROPERTY_KEYS_STARTED.get_or_init(|| {
        let _ = std::thread::Builder::new()
            .name("Profile property keys".into())
            .spawn(|| {
                let _ = PROPERTY_KEYS.set(fetch_profile_property_keys());
            });
    });
    PROPERTY_KEYS.get().map_or(&[], Vec::as_slice)
}

fn fetch_profile_property_keys() -> Vec<RsaPublicKey> {
    let Some(doc) = crate::auth::discovery().ok() else {
        return Vec::new();
    };
    let Some(url) = crate::auth::endpoint(&doc, "authentication", "getPublicKeys") else {
        return Vec::new();
    };
    let Some(body) = http_get(&url) else {
        return Vec::new();
    };
    parse_profile_property_keys(&body)
}

/// The `profilePropertyKeys` of a `getPublicKeys` answer; one bad key makes
/// the whole answer malformed, as authlib's parseList throws.
fn parse_profile_property_keys(body: &[u8]) -> Vec<RsaPublicKey> {
    use base64::Engine;
    let Ok(doc) = serde_json::from_slice::<serde_json::Value>(body) else {
        return Vec::new();
    };
    let Some(entries) = doc.get("profilePropertyKeys").and_then(|e| e.as_array()) else {
        return Vec::new();
    };
    entries
        .iter()
        .map(|e| {
            let text = e.get("publicKey")?.as_str()?;
            let der = base64::engine::general_purpose::STANDARD
                .decode(text)
                .ok()?;
            RsaPublicKey::from_der(&der).ok()
        })
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default()
}

/// `MinecraftProfileTextures`: the texture URLs a profile names. Empty when
/// the payload doesn't decode or names a URL outside the allowed domains.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Textures {
    pub skin: Option<String>,
    /// The skin's `metadata.model` is `slim` (`PlayerModelType.SLIM`).
    pub slim: bool,
    pub cape: Option<String>,
    pub elytra: Option<String>,
    pub signed: bool,
}

/// The `getTexture` endpoint's valid URIs in production's services discovery
/// document (`MinecraftServicesEnvironment.PROD`).
pub const TEXTURE_URIS: [&str; 2] = [
    "https://textures.minecraft.net/texture/{textureId}",
    "http://textures.minecraft.net/texture/{textureId}",
];

pub const ELY_TEXTURE_URIS: [&str; 8] = [
    "https://textures.ely.by/",
    "http://textures.ely.by/",
    "https://ely.by/storage/",
    "http://ely.by/storage/",
    "https://skinsystem.ely.by/",
    "http://skinsystem.ely.by/",
    "https://textures.minecraft.net/texture/{textureId}",
    "http://textures.minecraft.net/texture/{textureId}",
];

/// `MinecraftServicesDiscoveryService`'s valid texture URIs: the discovery
/// document's `profiles` / `getTexture` `validUris`, which
/// `MinecraftServicesSessionService.isAllowedTextureDomain` checks texture URLs
/// against. Production's document lists [`TEXTURE_URIS`], so they are used
/// without asking it; another environment (`HORIZON_API_DISCOVERY`) is asked
/// once per game, and keeps [`TEXTURE_URIS`] when its document lists none or
/// can't be fetched.
pub fn texture_uris() -> &'static [String] {
    if crate::auth::using_ely() {
        static ELY: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
        return ELY.get_or_init(|| ELY_TEXTURE_URIS.map(str::to_owned).to_vec());
    }
    static URIS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    URIS.get_or_init(|| {
        (!OFFLINE.load(std::sync::atomic::Ordering::Relaxed) && crate::auth::discovery_overridden())
            .then(|| crate::auth::discovery().ok())
            .flatten()
            .and_then(|doc| discovery_texture_uris(&doc))
            .unwrap_or_else(|| TEXTURE_URIS.map(str::to_owned).to_vec())
    })
}

/// The `profiles` / `getTexture` endpoint's `validUris` in a discovery
/// document, when it lists any.
fn discovery_texture_uris(doc: &serde_json::Value) -> Option<Vec<String>> {
    let uris: Vec<String> = doc
        .pointer("/discovery/profiles/endpoints/getTexture/validUris")?
        .as_array()?
        .iter()
        .filter_map(|u| u.as_str().map(str::to_owned))
        .collect();
    (!uris.is_empty()).then_some(uris)
}

/// `java.util.Base64.getDecoder().decode`.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    use base64::{
        Engine, alphabet,
        engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
    };
    const JAVA_DECODER_PADDED: GeneralPurpose = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(DecodePaddingMode::RequireCanonical),
    );
    const JAVA_DECODER_NO_PAD: GeneralPurpose = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(DecodePaddingMode::RequireNone),
    );
    let engine = if text.contains('=') {
        &JAVA_DECODER_PADDED
    } else {
        &JAVA_DECODER_NO_PAD
    };
    engine.decode(text).ok()
}

// Limit owned string allocations as well as table entries: obsolete, rejected profile
// payloads must not accumulate a server's worth of maximum-size properties.
const SKIN_MEMO_BYTES: usize = 4 * 1024 * 1024;
struct SkinMemo<K, V> {
    values: std::collections::HashMap<K, (V, usize)>,
    bytes: usize,
}
impl<K, V> Default for SkinMemo<K, V> {
    fn default() -> Self {
        Self {
            values: std::collections::HashMap::new(),
            bytes: 0,
        }
    }
}
impl<K: Eq + std::hash::Hash, V> SkinMemo<K, V> {
    fn get(&self, key: &K) -> Option<&V> {
        self.values.get(key).map(|(value, _)| value)
    }
    fn remember(&mut self, key: K, value: V, bytes: usize) {
        if bytes > SKIN_MEMO_BYTES {
            return;
        }
        if self.values.len() >= 4096 || bytes > SKIN_MEMO_BYTES.saturating_sub(self.bytes) {
            self.values.clear();
            self.bytes = 0;
        }
        if let Some((_, previous)) = self.values.insert(key, (value, bytes)) {
            self.bytes -= previous;
        }
        self.bytes += bytes;
    }
}
thread_local! {
    static UNPACKED: std::cell::RefCell<SkinMemo<(String, u8), Textures>> =
        std::cell::RefCell::default();
    static LOCATIONS: std::cell::RefCell<SkinMemo<(String, String), String>> =
        std::cell::RefCell::default();
    /// What `verify_property` answered for a `(value, signature)`, and the keys it asked.
    static VERIFIED: std::cell::RefCell<(
        Vec<RsaPublicKey>,
        SkinMemo<(String, String), Signature>,
    )> = std::cell::RefCell::default();
}

/// [`unpack`] with [`texture_uris`], remembered by the payload. A frame resolves every drawn
/// mannequin's skin, and decoding each one's base64 JSON again was most of that.
pub fn unpack_known(value: &str, signature: Signature) -> Textures {
    if value.len() > SKIN_MEMO_BYTES {
        return unpack(value, signature, texture_uris());
    }
    let key = (value.to_owned(), signature as u8);
    if let Some(textures) = UNPACKED.with_borrow(|known| known.get(&key).cloned()) {
        return textures;
    }
    let textures = unpack(value, signature, texture_uris());
    UNPACKED.with_borrow_mut(|known| {
        let cached = textures.clone();
        let bytes = key.0.capacity()
            + [&cached.skin, &cached.cape, &cached.elytra]
                .into_iter()
                .flatten()
                .map(String::capacity)
                .sum::<usize>();
        known.remember(key, cached, bytes);
    });
    textures
}

/// `unpackTextures(property)`: the textures of a `textures` property's
/// base64 JSON payload.
pub fn unpack(value: &str, signature: Signature, valid_uris: &[impl AsRef<str>]) -> Textures {
    let empty = Textures::default();
    let Some(json) = base64_decode(value)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
    else {
        return empty;
    };
    let Some(textures) = json.get("textures").and_then(|t| t.as_object()) else {
        return empty;
    };
    if textures.is_empty() {
        return empty;
    }
    let mut out = Textures {
        signed: signature == Signature::Signed,
        ..empty.clone()
    };
    // Authlib's MinecraftServicesSessionService validates every URL in
    // unpackTextures before returning any textures. A bad cape rejects the skin too.
    for (kind, texture) in textures {
        let Some(url) = texture.get("url").and_then(|u| u.as_str()) else {
            return empty;
        };
        let allowed = valid_uris
            .iter()
            .any(|u| url.starts_with(&u.as_ref().replace("{textureId}", "")));
        if !allowed {
            return empty;
        }
        if kind == "SKIN" {
            out.slim = texture
                .get("metadata")
                .and_then(|m| m.get("model"))
                .and_then(|m| m.as_str())
                == Some("slim");
        }
        let slot = match kind.as_str() {
            "SKIN" => &mut out.skin,
            "CAPE" => &mut out.cape,
            "ELYTRA" => &mut out.elytra,
            _ => continue,
        };
        *slot = Some(url.to_owned());
    }
    out
}

/// A `textures` property's value for `textures`: the base64 JSON payload [`unpack`] reads
/// back. It names only the texture URLs, no profile id or name, and carries no signature.
pub fn pack(textures: &Textures) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut entries = serde_json::Map::new();
    if let Some(url) = &textures.skin {
        let mut skin = serde_json::json!({ "url": url });
        if textures.slim {
            skin["metadata"] = serde_json::json!({ "model": "slim" });
        }
        entries.insert("SKIN".into(), skin);
    }
    if let Some(url) = &textures.cape {
        entries.insert("CAPE".into(), serde_json::json!({ "url": url }));
    }
    if let Some(url) = &textures.elytra {
        entries.insert("ELYTRA".into(), serde_json::json!({ "url": url }));
    }
    STANDARD.encode(serde_json::json!({ "textures": entries }).to_string())
}

/// The skin URL of a `minecraft:profile` component's property list. Player
/// heads and mannequins read their profile this way: vanilla resolves them
/// through `PlayerSkinRenderCache` into `SkinManager.get`, which applies no
/// secure filter, so the signature state does not gate the skin here.
pub fn profile_skin_url(profile: &serde_json::Value) -> Option<String> {
    let (value, _) = parse_profile(profile).textures?;
    unpack(&value, Signature::Unsigned, texture_uris()).skin
}

/// The textures of a Minecraft services `/minecraft/profile` answer: the
/// `ACTIVE` skin and cape (`MinecraftProfileResponse`). Unsigned, like the
/// local player's own textures, and only URLs under the allowed domains count.
pub fn services_profile_textures(profile: &serde_json::Value) -> Textures {
    let active = |key: &str| {
        profile
            .get(key)?
            .as_array()?
            .iter()
            .find(|t| t.get("state").and_then(|s| s.as_str()) == Some("ACTIVE"))
    };
    let skin_entry = active("skins");
    let skin = skin_entry
        .and_then(|t| t.get("url"))
        .and_then(|u| u.as_str())
        .filter(|url| {
            texture_uris()
                .iter()
                .any(|u| url.starts_with(&u.replace("{textureId}", "")))
        })
        .map(str::to_owned);
    let slim = skin_entry
        .and_then(|t| t.get("variant"))
        .and_then(|v| v.as_str())
        .is_some_and(|v| v.eq_ignore_ascii_case("slim"));
    let cape = active("capes")
        .and_then(|t| t.get("url"))
        .and_then(|u| u.as_str())
        .filter(|url| {
            texture_uris()
                .iter()
                .any(|u| url.starts_with(&u.replace("{textureId}", "")))
        })
        .map(str::to_owned);
    Textures {
        skin,
        slim,
        cape,
        elytra: None,
        signed: false,
    }
}

/// `profile_skin_url` on a block entity's `profile` NBT (`SkullBlockEntity`):
/// the same `properties` list, held as a compound. A name-only profile (a
/// string tag) has no properties and no skin URL.
pub fn profile_skin_url_nbt(profile: &horizon_core::nbt::Tag) -> Option<String> {
    let horizon_core::nbt::Tag::List(properties) = profile.get("properties")? else {
        return None;
    };
    let value = properties.iter().find_map(|p| {
        let name = nbt_text(p.get("name"))?;
        (name == "textures")
            .then(|| nbt_text(p.get("value")))
            .flatten()
    })?;
    unpack(&value, Signature::Unsigned, texture_uris()).skin
}

/// `PlayerSkin.Patch` decoded from a profile (`ResolvableProfile.skinPatch`):
/// the `texture`/`cape`/`elytra` ids and the `model` (`PlayerModelType`:
/// `true` is `slim`, `false` is `wide`).
///
/// Vanilla decodes the patch field by field (`Patch.MAP_CODEC`,
/// `optionalFieldOf` per field): a present-but-malformed field drops only
/// itself, because DFU's decode error carries a partial patch holding the
/// fields that did decode, and the readers that matter here
/// (`TagValueInput.read` behind `SkullBlockEntity`'s profile, a JSON
/// component read) yield that partial — the valid sibling fields and the
/// rest of the profile survive. Each texture is a
/// `ClientAsset.ResourceTexture`, whose codec is `Identifier.CODEC`
/// (`Identifier.parse`: namespace `[a-z0-9_.-]` and not `..`, path
/// `[a-z0-9/._-]`, a bare path naming `minecraft:`), and `model` must be
/// exactly `slim` or `wide` (the legacy services id `default` is not a codec
/// name). A non-string field drops the same way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfilePatch {
    pub texture: Option<String>,
    pub cape: Option<String>,
    pub elytra: Option<String>,
    pub slim: Option<bool>,
}

/// One patch texture field, normalized to `namespace:path`; a malformed
/// identifier (or a missing/non-string field) drops the field.
fn patch_texture(text: Option<&str>) -> Option<String> {
    text.and_then(|t| horizon_core::identifier::Identifier::parse(t).ok())
        .map(|id| id.to_string())
}

/// The patch `model` field: exactly `slim` or `wide`, as
/// `PlayerModelType.CODEC` (a `StringRepresentable` enum codec) reads it.
fn patch_model(text: Option<&str>) -> Option<bool> {
    match text {
        Some("slim") => Some(true),
        Some("wide") => Some(false),
        _ => None,
    }
}

/// `PlayerSkin.Patch.MAP_CODEC` on a skull's `profile` NBT.
pub fn profile_patch_nbt(profile: &horizon_core::nbt::Tag) -> ProfilePatch {
    let field = |key: &str| patch_texture(nbt_text(profile.get(key)).as_deref());
    ProfilePatch {
        texture: field("texture"),
        cape: field("cape"),
        elytra: field("elytra"),
        slim: patch_model(nbt_text(profile.get("model")).as_deref()),
    }
}

/// `PlayerSkin.Patch.MAP_CODEC` on a head profile's JSON form (an item's
/// `minecraft:profile` component, an equipment profile). A bare player-name
/// string is `createUnresolved`: its patch is empty.
pub fn profile_patch_json(profile: &serde_json::Value) -> ProfilePatch {
    let field = |key: &str| patch_texture(profile.get(key).and_then(|v| v.as_str()));
    ProfilePatch {
        texture: field("texture"),
        cape: field("cape"),
        elytra: field("elytra"),
        slim: patch_model(profile.get("model").and_then(|v| v.as_str())),
    }
}

/// `ResolvableProfile.skinPatch().body()` of a skull's `profile` NBT: the
/// `texture` id that replaces its skin, when it is a vanilla identifier.
pub fn profile_texture_nbt(profile: &horizon_core::nbt::Tag) -> Option<String> {
    profile_patch_nbt(profile).texture
}

/// The profile's uuid as u128: `id` as an int array (block entity NBT) or a
/// uuid string (older and component forms). Used for `DefaultPlayerSkin.get`
/// when a head's skin is not downloaded yet.
pub fn profile_uuid_nbt(profile: &horizon_core::nbt::Tag) -> Option<u128> {
    match profile.get("id")? {
        horizon_core::nbt::Tag::IntArray(v) if v.len() == 4 => Some(
            v.iter()
                .fold(0u128, |a, &w| (a << 32) | u128::from(w as u32)),
        ),
        horizon_core::nbt::Tag::String(s) => {
            let digits: String = s.to_string_lossy().chars().filter(|c| *c != '-').collect();
            u128::from_str_radix(&digits, 16).ok()
        }
        _ => None,
    }
}

pub(crate) fn nbt_text(tag: Option<&horizon_core::nbt::Tag>) -> Option<String> {
    match tag {
        Some(horizon_core::nbt::Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

include!("skins/resolver.rs");
include!("skins/processing.rs");
include!("skins/download.rs");

#[cfg(test)]
mod tests {
    #[test]
    fn ely_textures_are_accepted_only_for_the_ely_allowlist() {
        use base64::Engine;
        let encoded = |url: &str| {
            base64::engine::general_purpose::STANDARD.encode(
            serde_json::json!({"textures": {"SKIN": {"url": url, "metadata": {"model": "slim"}}, "CAPE": {"url": "https://ely.by/storage/cloaks/test.png"}}}).to_string())
        };
        let value = encoded("https://ely.by/storage/skins/test.png");
        let textures = super::unpack(&value, super::Signature::Unsigned, &super::ELY_TEXTURE_URIS);
        assert!(textures.slim && textures.skin.is_some() && textures.cape.is_some());
        assert!(
            super::unpack(&value, super::Signature::Unsigned, &super::TEXTURE_URIS)
                .skin
                .is_none()
        );
        for url in [
            "https://ely.by.evil.example/storage/skin.png",
            "https://ely.by@evil.example/storage/skin.png",
            "file:///etc/passwd",
            "http://127.0.0.1/skin.png",
        ] {
            assert!(
                super::unpack(
                    &encoded(url),
                    super::Signature::Unsigned,
                    &super::ELY_TEXTURE_URIS
                )
                .skin
                .is_none()
            );
        }
    }

    #[test]
    fn packed_textures_unpack_to_themselves() {
        let textures = super::Textures {
            skin: Some("https://textures.minecraft.net/texture/skin1".into()),
            slim: true,
            cape: Some("https://textures.minecraft.net/texture/cape2".into()),
            elytra: None,
            signed: false,
        };
        let value = super::pack(&textures);
        let back = super::unpack(&value, super::Signature::Unsigned, &super::TEXTURE_URIS);
        assert_eq!(back, textures);
        // No skin, no cape: nothing to name.
        let none = super::pack(&super::Textures::default());
        assert_eq!(
            super::unpack(&none, super::Signature::Unsigned, &super::TEXTURE_URIS),
            super::Textures::default()
        );
    }

    #[test]
    fn an_invalid_name_is_answered_without_being_cached() {
        let mut resolver = super::Resolver::new();
        let key = super::NameOrId::Name("not a name!".into());
        assert!(matches!(resolver.state(&key), super::Resolve::Done(None)));
        assert!(resolver.entries.is_empty());
    }

    #[test]
    fn the_fetch_cap_answers_pending_without_caching() {
        let mut resolver = super::Resolver::new();
        resolver
            .active
            .store(super::MAX_FETCHES, std::sync::atomic::Ordering::Relaxed);
        let key = super::NameOrId::Id(7);
        assert!(matches!(resolver.state(&key), super::Resolve::Pending));
        assert!(!resolver.entries.contains_key(&key));
        resolver
            .active
            .store(0, std::sync::atomic::Ordering::Relaxed);
    }

    #[test]
    fn the_lookup_budget_answers_pending_without_caching() {
        let mut resolver = super::Resolver::new();
        resolver.lookups = 0;
        resolver.last_lookup_refill = std::time::Instant::now() + std::time::Duration::from_secs(1);
        let key = super::NameOrId::Id(7);
        assert!(matches!(resolver.state(&key), super::Resolve::Pending));
        assert!(!resolver.entries.contains_key(&key));
    }

    #[test]
    fn new_lookups_are_paced_per_minute() {
        let mut resolver = super::Resolver::new();
        resolver.last_lookup_refill =
            std::time::Instant::now() + std::time::Duration::from_secs(60);
        for _ in 0..super::LOOKUPS_PER_MINUTE {
            assert!(resolver.take_lookup_budget());
        }
        assert!(!resolver.take_lookup_budget());
        resolver.last_lookup_refill = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_secs(2))
            .expect("the process has run for two seconds");
        assert!(resolver.take_lookup_budget());
        assert!(resolver.take_lookup_budget());
        assert!(!resolver.take_lookup_budget());
    }

    #[test]
    fn an_idle_period_refills_the_budget_once() {
        let mut resolver = super::Resolver::new();
        resolver.lookups = 0;
        let before = resolver.last_lookup_refill;
        resolver.refill_lookup_budget(std::time::Duration::from_secs(3600));
        assert_eq!(resolver.lookups, super::LOOKUPS_PER_MINUTE);
        assert_eq!(
            resolver.last_lookup_refill.duration_since(before),
            std::time::Duration::from_secs(3600),
            "the whole idle period is consumed, not just the minute the budget caps at"
        );
        for _ in 0..super::LOOKUPS_PER_MINUTE {
            assert!(resolver.take_lookup_budget());
        }
        assert!(!resolver.take_lookup_budget());
    }

    #[test]
    fn a_game_lookup_keeps_a_fetch_slot_and_skips_the_mod_budget() {
        let mut resolver = super::Resolver::new();
        resolver
            .active
            .store(super::MOD_FETCHES, std::sync::atomic::Ordering::Relaxed);
        resolver.lookups = 0;
        resolver.last_lookup_refill = std::time::Instant::now() + std::time::Duration::from_secs(1);
        assert!(
            !resolver.may_start_fetch(true),
            "mods leave the last fetch slot to the game"
        );
        assert!(
            resolver.may_start_fetch(false),
            "the game skips the mod budget and may use the last slot"
        );
        resolver
            .active
            .store(super::MAX_FETCHES, std::sync::atomic::Ordering::Relaxed);
        assert!(!resolver.may_start_fetch(false));
    }

    #[test]
    fn head_profile_cache_matches_uncached_and_is_bounded() {
        use base64::Engine;
        let mut cache = super::HeadProfiles::default();
        for (url, slim) in [
            ("https://textures.minecraft.net/texture/abc", false),
            ("https://textures.minecraft.net/texture/abc", true),
            ("https://evil.example/texture/abc", false),
        ] {
            let payload = serde_json::json!({"textures": {
                "SKIN": {"url": url, "metadata": {"model": if slim { "slim" } else { "classic" }}},
                "CAPE": {"url": "http://textures.minecraft.net/texture/cape"}
            }});
            let value = base64::engine::general_purpose::STANDARD.encode(payload.to_string());
            for signed in [false, true] {
                let mut property = serde_json::json!({"name": "textures", "value": value});
                if signed {
                    property["signature"] = serde_json::Value::Null;
                }
                let profile = serde_json::json!({"properties": [property]});
                let parsed = cache.get(&profile);
                assert_eq!(*parsed, super::prepare_head(&profile));
                let textures = super::unpack(
                    &value,
                    if signed {
                        super::Signature::Signed
                    } else {
                        super::Signature::Unsigned
                    },
                    &super::TEXTURE_URIS,
                );
                assert_eq!(textures.slim, slim && !url.contains("evil"));
                // Authlib rejects the whole payload if any URL is invalid,
                // including the allowed cape when the skin is disallowed.
                assert_eq!(textures.cape.is_some(), !url.contains("evil"));
                assert_eq!(parsed.skin.is_some(), !url.contains("evil"));
                assert!(std::sync::Arc::ptr_eq(&parsed, &cache.get(&profile)));
            }
        }
        for profile in [
            serde_json::json!({"properties": [{"name": "textures", "value": "!bad"}]}),
            serde_json::json!({"name": "Notch"}),
            serde_json::json!({}),
        ] {
            let parsed = cache.get(&profile);
            assert_eq!(*parsed, super::prepare_head(&profile));
            assert!(parsed.skin.is_none());
            assert!(std::sync::Arc::ptr_eq(&parsed, &cache.get(&profile)));
        }
        cache.entries.clear();
        for i in 0..super::MAX_HEAD_PROFILES {
            cache.get(&serde_json::json!({"id": i}));
        }
        assert_eq!(cache.entries.len(), super::MAX_HEAD_PROFILES);
        cache.get(&serde_json::json!({}));
        assert_eq!(cache.entries.len(), 1);
    }

    #[test]
    fn head_profile_nbt_cache_tracks_value_changes() {
        let mut resolver = super::Resolver::new();
        let mut tag = horizon_core::nbt::Tag::String("Notch".into());
        let first = resolver.head_profile_nbt(&tag);
        assert_eq!(*first, crate::scoreboard::tag_to_json(&tag));
        assert!(std::sync::Arc::ptr_eq(
            &first,
            &resolver.head_profile_nbt(&tag)
        ));
        tag = horizon_core::nbt::Tag::String("Alex".into());
        assert_eq!(*resolver.head_profile_nbt(&tag), serde_json::json!("Alex"));
        for i in 0..super::MAX_HEAD_PROFILES {
            resolver.head_profile_nbt(&horizon_core::nbt::Tag::Int(i as i32));
        }
        assert!(resolver.heads.nbt.len() < super::MAX_HEAD_PROFILES);
    }

    /// A profile's `texture` names a pack texture, never a file outside the
    /// packs: bad characters and `..` segments draw nothing.
    #[test]
    fn a_texture_patch_stays_inside_the_packs() {
        use super::valid_texture_id;
        assert!(valid_texture_id("ethereal", "entity/plush_blank"));
        assert!(valid_texture_id("minecraft", "entity/player/wide/steve"));
        assert!(!valid_texture_id("ethereal", "../../../secret"));
        assert!(!valid_texture_id("..", "entity/x"));
        assert!(!valid_texture_id("ethereal", "entity//x"));
        assert!(!valid_texture_id("Ethereal", "entity/x"));
        assert!(!valid_texture_id("ethereal", "entity\\x"));
        assert!(!valid_texture_id("", "entity/x"));
    }

    /// A pack reload swaps the atlas: its skin slots are blank, so a forgotten
    /// table holds nothing and hands out slots from the start again, even for
    /// skins drawn in the last frame.
    #[test]
    fn a_new_atlas_forgets_every_skin_slot() {
        use super::SkinSlots;
        let mut slots = SkinSlots::new(2);
        assert_eq!(slots.place("skins/a".into()), Some((0, None)));
        assert_eq!(slots.place("skins/b".into()), Some((1, None)));
        assert_eq!(slots.place("skins/c".into()), None);
        slots.forget();
        assert!(!slots.contains("skins/a"));
        assert!(!slots.contains("skins/b"));
        assert_eq!(slots.place("skins/c".into()), Some((0, None)));
        assert_eq!(slots.place("skins/a".into()), Some((1, None)));
    }

    /// The launcher's offline skin: a 64x64 or legacy 64x32 PNG laid out as
    /// a downloaded skin, slim only for the `slim` model; anything else is
    /// refused and the player keeps their default skin.
    #[test]
    fn offline_skins_read_like_downloaded_ones() {
        let png = |w: u32, h: u32| {
            let rgba: Vec<u8> = (0..w * h * 4).map(|i| (i % 251) as u8).collect();
            let mut out = Vec::new();
            let mut encoder = png::Encoder::new(&mut out, w, h);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&rgba)
                .unwrap();
            (out, rgba)
        };
        let dir = std::env::temp_dir().join(format!("horizon-offline-skin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("steve.png");
        for (h, model, slim) in [(64, "slim", true), (32, "classic", false), (64, "", false)] {
            let (bytes, rgba) = png(64, h);
            std::fs::write(&file, bytes).unwrap();
            let (skin, is_slim) = super::read_offline_skin(&file, model).unwrap();
            assert_eq!(skin, super::process_legacy_skin(64, h, &rgba).unwrap());
            assert_eq!(skin.len(), 64 * 64 * 4);
            assert_eq!(is_slim, slim);
        }
        std::fs::write(&file, png(32, 32).0).unwrap();
        assert!(super::read_offline_skin(&file, "slim").is_err());
        std::fs::write(&file, b"not a png").unwrap();
        assert!(super::read_offline_skin(&file, "slim").is_err());
        assert!(super::read_offline_skin(&dir.join("missing.png"), "").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cached_skins_keep_payload_signature_and_location() {
        use super::{
            Signature, Textures, cape_location, skin_location, texture_uris, unpack_known,
        };
        use base64::Engine;
        let url = texture_uris()[0].replace("{textureId}", "");
        let skin_url = format!("{url}skin");
        let cape_url = format!("{url}cape");
        let elytra_url = format!("{url}elytra");
        let json = serde_json::json!({"textures": {
            "SKIN": {"url": skin_url, "metadata": {"model": "slim"}},
            "CAPE": {"url": cape_url},
            "ELYTRA": {"url": elytra_url},
        }});
        let value = base64::engine::general_purpose::STANDARD.encode(json.to_string());
        let mut expected = Textures {
            skin: Some(skin_url),
            slim: true,
            cape: Some(cape_url),
            elytra: Some(elytra_url),
            signed: false,
        };
        let hash = "abc";
        let skin = super::location_of("skins/", hash);
        let cape = super::location_of("capes/", hash);
        for _ in 0..2 {
            for signature in [Signature::Unsigned, Signature::Signed, Signature::Invalid] {
                expected.signed = signature == Signature::Signed;
                assert_eq!(unpack_known(&value, signature), expected);
                assert_eq!(unpack_known("not base64!", signature), Textures::default());
            }
            assert_eq!(skin_location(hash), skin);
            assert_eq!(cape_location(hash), cape);
        }
    }

    #[test]
    fn cached_skins_bound_obsolete_string_allocations() {
        use super::{LOCATIONS, SKIN_MEMO_BYTES, Signature, Textures, UNPACKED};
        UNPACKED.with_borrow_mut(|memo| *memo = Default::default());
        LOCATIONS.with_borrow_mut(|memo| *memo = Default::default());
        // Each rejected payload fits Property's 32767 UTF-16-unit network limit.
        let padding = "\u{0800}".repeat(32759);
        let mut first = String::new();
        for i in 0..64 {
            let value = format!("{i:08}{padding}");
            if i == 0 {
                first = value.clone();
            }
            assert_eq!(
                super::unpack_known(&value, Signature::Unsigned),
                Textures::default()
            );
            assert_eq!(
                super::skin_location(&value),
                super::location_of("skins/", &value)
            );
        }
        UNPACKED.with_borrow(|memo| {
            let bytes: usize = memo.values.keys().map(|(value, _)| value.capacity()).sum();
            assert!(
                bytes <= SKIN_MEMO_BYTES,
                "rejected payloads retained {bytes} bytes"
            );
            assert!(
                memo.get(&(first.clone(), Signature::Unsigned as u8))
                    .is_none()
            );
        });
        LOCATIONS.with_borrow(|memo| {
            let bytes: usize = memo
                .values
                .iter()
                .map(|((prefix, hash), (location, _))| {
                    prefix.capacity() + hash.capacity() + location.capacity()
                })
                .sum();
            assert!(bytes <= SKIN_MEMO_BYTES, "locations retained {bytes} bytes");
            assert!(memo.get(&("skins/".to_owned(), first)).is_none());
        });
        // Bypassing retention is not rejecting input or changing its result.
        let huge = "!".repeat(SKIN_MEMO_BYTES + 1);
        assert_eq!(
            super::unpack_known(&huge, Signature::Unsigned),
            Textures::default()
        );
        assert_eq!(
            super::skin_location(&huge),
            super::location_of("skins/", &huge)
        );
    }

    // Set HORIZON_MEASURE_SKINS=1 and run this test with --nocapture to print the timings.
    #[test]
    fn measure_repeated_skin_lookups() {
        if std::env::var("HORIZON_MEASURE_SKINS").as_deref() != Ok("1") {
            return;
        }
        use super::{Signature, location_of, skin_location, texture_uris, unpack, unpack_known};
        use base64::Engine;
        use std::{hint::black_box, time::Instant};

        const RUNS: usize = 21;
        const CALLS: usize = 256;
        fn measure<T>(mut call: impl FnMut() -> T) -> u128 {
            let start = Instant::now();
            for _ in 0..CALLS {
                black_box(call());
            }
            start.elapsed().as_nanos() / CALLS as u128
        }

        let hash = "abcdef0123456789";
        let uri = texture_uris()[0].replace("{textureId}", "");
        let payload = serde_json::json!({"textures":{"SKIN":{
            "url":format!("{uri}{hash}"), "metadata":{"model":"slim"}
        }}});
        let value = base64::engine::general_purpose::STANDARD.encode(payload.to_string());
        let decode = || measure(|| unpack(black_box(&value), Signature::Unsigned, texture_uris()));
        let recall = || measure(|| unpack_known(black_box(&value), Signature::Unsigned));
        let compute = || measure(|| location_of("skins/", black_box(hash)));
        let lookup = || measure(|| skin_location(black_box(hash)));
        for _ in 0..2 {
            decode();
            recall();
            compute();
            lookup();
        }
        let mut samples = [[0; RUNS]; 4];
        for run in 0..RUNS {
            let (decode_ns, recall_ns, compute_ns, lookup_ns) = if run % 2 == 0 {
                (decode(), recall(), compute(), lookup())
            } else {
                let (lookup_ns, compute_ns, recall_ns, decode_ns) =
                    (lookup(), compute(), recall(), decode());
                (decode_ns, recall_ns, compute_ns, lookup_ns)
            };
            for (series, nanos) in samples
                .iter_mut()
                .zip([decode_ns, recall_ns, compute_ns, lookup_ns])
            {
                series[run] = nanos;
            }
        }
        println!("one textures payload and skin hash, {RUNS} runs of {CALLS} calls");
        for (name, mut series) in ["unpack", "unpack_cached", "location", "location_cached"]
            .into_iter()
            .zip(samples)
        {
            series.sort_unstable();
            let p95 = (RUNS * 95).div_ceil(100) - 1;
            println!(
                "{name}_ns median={} p95={} worst={}",
                series[RUNS / 2],
                series[p95],
                series[RUNS - 1]
            );
        }
    }

    /// `MinecraftServicesDiscoveryService`: another environment's document
    /// names its own texture host; one that lists none names nothing.
    #[test]
    fn texture_uris_come_from_the_discovery_document() {
        use super::{Signature, discovery_texture_uris, unpack};
        let doc = serde_json::json!({"discovery": {"profiles": {"endpoints": {"getTexture": {
            "validUris": ["https://skins.example.org/t/{textureId}"]
        }}}}});
        let uris = discovery_texture_uris(&doc).unwrap();
        assert_eq!(uris, ["https://skins.example.org/t/{textureId}"]);
        // {"textures":{"SKIN":{"url":"https://skins.example.org/t/abc"}}}
        let ours =
            "eyJ0ZXh0dXJlcyI6eyJTS0lOIjp7InVybCI6Imh0dHBzOi8vc2tpbnMuZXhhbXBsZS5vcmcvdC9hYmMifX19";
        assert_eq!(
            unpack(ours, Signature::Signed, &uris).skin.as_deref(),
            Some("https://skins.example.org/t/abc")
        );
        assert_eq!(
            unpack(ours, Signature::Signed, &super::TEXTURE_URIS).skin,
            None
        );
        let none = serde_json::json!({"discovery": {"profiles": {"endpoints": {}}}});
        assert_eq!(discovery_texture_uris(&none), None);
        let empty = serde_json::json!({"discovery": {"profiles": {"endpoints": {"getTexture": {"validUris": []}}}}});
        assert_eq!(discovery_texture_uris(&empty), None);
    }

    /// `MinecraftProfileTexture.getMetadata("model")`: `slim` marks a slim
    /// skin; no metadata is the wide (classic) model.
    #[test]
    fn a_skins_model_comes_from_its_metadata() {
        use super::{Signature, TEXTURE_URIS, unpack};
        let slim = "eyJ0ZXh0dXJlcyI6eyJTS0lOIjp7InVybCI6Imh0dHBzOi8vdGV4dHVyZXMubWluZWNyYWZ0Lm5ldC90ZXh0dXJlL2FiYyIsIm1ldGFkYXRhIjp7Im1vZGVsIjoic2xpbSJ9fX19";
        let wide = "eyJ0ZXh0dXJlcyI6eyJTS0lOIjp7InVybCI6Imh0dHBzOi8vdGV4dHVyZXMubWluZWNyYWZ0Lm5ldC90ZXh0dXJlL2FiYyJ9fX0=";
        let t = unpack(slim, Signature::Signed, &TEXTURE_URIS);
        assert_eq!(
            t.skin.as_deref(),
            Some("https://textures.minecraft.net/texture/abc")
        );
        assert!(t.slim);
        assert!(!unpack(wide, Signature::Signed, &TEXTURE_URIS).slim);
    }
    /// Authlib's `MinecraftServicesSessionService` rejects the whole profile in
    /// `unpackTextures` when any texture URL is outside the allowed origins.
    #[test]
    fn unpack_rejects_the_skin_when_another_texture_is_rejected() {
        use super::{Signature, TEXTURE_URIS, unpack};
        let mixed = "eyJ0ZXh0dXJlcyI6IHsiU0tJTiI6IHsidXJsIjogImh0dHBzOi8vdGV4dHVyZXMubWluZWNyYWZ0Lm5ldC90ZXh0dXJlL3NraW4xIn0sICJDQVBFIjogeyJ1cmwiOiAiaHR0cHM6Ly9ldmlsLmV4YW1wbGUvdGV4dHVyZS9jYXBlMSJ9fX0=";
        let t = unpack(mixed, Signature::Unsigned, &TEXTURE_URIS);
        assert_eq!(t, super::Textures::default());
    }
    #[test]
    fn profiles_parse_like_resolvable_profiles() {
        use super::{NameOrId, Signature, parse_profile};
        // A bare name is `createUnresolved`: dynamic by name, and its partial
        // id is the name's offline UUID.
        let p = parse_profile(&serde_json::json!("Notch"));
        assert_eq!(p.dynamic, Some(NameOrId::Name("Notch".into())));
        assert_eq!(p.id, horizon_protocol::crypto::offline_uuid("Notch"));
        assert!(p.textures.is_none());
        // A name-only compound resolves the same way.
        let p = parse_profile(&serde_json::json!({"name": "Notch"}));
        assert_eq!(p.dynamic, Some(NameOrId::Name("Notch".into())));
        // An id-only compound resolves by id (int array or UUID string).
        let id = 0x0123_4567_89ab_cdef_0123_4567_89ab_cdef_u128;
        let ints: Vec<i64> = [
            (id >> 96) as i32 as i64,
            (id >> 64) as i32 as i64,
            (id >> 32) as i32 as i64,
            id as i32 as i64,
        ]
        .into();
        let p = parse_profile(&serde_json::json!({"id": ints}));
        assert_eq!(p.dynamic, Some(NameOrId::Id(id)));
        let p = parse_profile(&serde_json::json!({"id": "01234567-89ab-cdef-0123-4567abcdef00"}));
        assert_eq!(
            p.dynamic,
            Some(NameOrId::Id(0x0123_4567_89ab_cdef_0123_4567_abcd_ef00))
        );
        // Name and id but no properties is Static: it never resolves, and its
        // default skin keys off the id.
        let p = parse_profile(&serde_json::json!({"name": "Notch", "id": ints}));
        assert!(p.dynamic.is_none());
        assert_eq!(p.id, id);
        // A `textures` property makes it Static (unsigned and signed).
        let p = parse_profile(&serde_json::json!({
            "properties": [{"name": "textures", "value": "v"}]
        }));
        assert!(p.dynamic.is_none());
        assert_eq!(p.textures, Some(("v".into(), Signature::Unsigned)));
        let p = parse_profile(&serde_json::json!({
            "properties": [{"name": "textures", "value": "v", "signature": "s"}]
        }));
        assert_eq!(p.textures, Some(("v".into(), Signature::Signed)));
        // Empty properties leave it dynamic.
        let p = parse_profile(&serde_json::json!({"name": "Notch", "properties": []}));
        assert_eq!(p.dynamic, Some(NameOrId::Name("Notch".into())));
    }

    #[test]
    fn services_profile_answers_give_the_active_skin_and_cape() {
        let profile = serde_json::json!({
            "skins": [
                {"state": "INACTIVE", "url": "https://textures.minecraft.net/texture/old"},
                {"state": "ACTIVE", "url": "https://textures.minecraft.net/texture/skin1", "variant": "CLASSIC"}
            ],
            "capes": [{"state": "ACTIVE", "url": "http://textures.minecraft.net/texture/cape1"}]
        });
        let t = super::services_profile_textures(&profile);
        assert_eq!(
            t.skin.as_deref(),
            Some("https://textures.minecraft.net/texture/skin1")
        );
        assert_eq!(
            t.cape.as_deref(),
            Some("http://textures.minecraft.net/texture/cape1")
        );
        assert!(!t.signed);
        let elsewhere = serde_json::json!({"skins": [{"state": "ACTIVE", "url": "https://evil.example/texture/x"}]});
        assert_eq!(
            super::services_profile_textures(&elsewhere),
            super::Textures::default()
        );
        assert_eq!(
            super::services_profile_textures(&serde_json::json!({})),
            super::Textures::default()
        );
    }

    /// `getByName` and `getProfileById` answer from the services the
    /// discovery document names; a profile resolves through both.
    #[test]
    #[ignore = "daily"]
    fn profiles_resolve_through_the_services() {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let reply = |status: &str, body: &str| {
                format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            };
            for stream in listener.incoming().take(3) {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                reader.read_line(&mut line).unwrap();
                while reader.read_line(&mut String::new()).unwrap() > 2 {}
                let body = if line.contains("/users/profiles/minecraft/") {
                    r#"{"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch"}"#
                } else if line.contains("/session/minecraft/profile/")
                    && line.contains("unsigned=false")
                {
                    r#"{"id":"069a79f444e94726a5befca90e38aaf5","name":"Notch","properties":[{"name":"textures","value":"dmFsdWU=","signature":"c2ln"}]}"#
                } else {
                    "{}"
                };
                stream.write_all(reply("200 OK", body).as_bytes()).unwrap();
            }
        });
        let doc = serde_json::json!({"discovery": {
            "profiles": {"endpoints": {"getByName": {"uri": format!("{base}/users/profiles/minecraft/{{name}}")}}},
            "session": {"endpoints": {"getProfileById": {"uri": format!("{base}/session/minecraft/profile/{{profileId}}")}}},
        }});
        let resolved =
            super::resolve_profile(&super::NameOrId::Name("Notch".into()), &doc).unwrap();
        assert_eq!(resolved.id, 0x069a_79f4_44e9_4726_a5be_fca9_0e38_aaf5);
        assert_eq!(resolved.name, "Notch");
        assert_eq!(
            resolved.properties,
            vec![(
                "textures".to_owned(),
                "dmFsdWU=".to_owned(),
                Some("c2ln".to_owned())
            )]
        );
        let by_id = super::resolve_profile(&super::NameOrId::Id(resolved.id), &doc).unwrap();
        assert_eq!(by_id.name, "Notch");
        // A discovery without `profiles`/`getByName` resolves no name.
        let doc = serde_json::json!({"discovery": {
            "session": {"endpoints": {"getProfileById": {"uri": format!("{base}/session/minecraft/profile/{{profileId}}")}}},
        }});
        assert!(super::resolve_profile(&super::NameOrId::Name("Notch".into()), &doc).is_none());
    }

    /// More skins drawn every frame than there are slots (#3829): a frame's
    /// uploads used to push out skins drawn the frame before, which then
    /// uploaded again and pushed out others, so the drawn skins went missing
    /// in turn. Those drawn keep their slots; the rest wait.
    #[test]
    fn skins_drawn_last_frame_keep_their_slots() {
        let mut d = super::Downloader::new(std::env::temp_dir().join("horizon-test-skin-slots"));
        let skins: Vec<String> = (0..6).map(|i| format!("skins/{i}")).collect();
        for (i, s) in skins.iter().enumerate() {
            d.remember(s.clone(), vec![i as u8]);
        }
        let mut slots = super::SkinSlots::new(4);
        let mut last: Option<Vec<String>> = None;
        for frame in 0..8 {
            // draw_tab_list: the downloads that finished go to the atlas.
            slots.next_frame(d.take_drawn());
            let mut uploads = 0;
            for (location, _) in d.take_ready() {
                if slots.place(location).is_some() {
                    uploads += 1;
                }
            }
            // update_remote_skins: every skin is drawn, from its slot, or
            // asked for again while it has none.
            let mut shown = Vec::new();
            for s in &skins {
                if slots.contains(s) {
                    d.drawn(s);
                    shown.push(s.clone());
                } else {
                    d.again(s);
                }
            }
            if frame >= 2 {
                assert_eq!(uploads, 0, "frame {frame} uploaded again");
                assert_eq!(Some(&shown), last.as_ref(), "frame {frame} lost a skin");
            }
            // The first frame asks for the skins; from the next, four show.
            assert_eq!(shown.len(), if frame == 0 { 0 } else { 4 });
            last = Some(shown);
        }
        // A skin no longer drawn gives up its slot to a waiting one.
        let mut slots = super::SkinSlots::new(2);
        slots.next_frame(Default::default());
        assert_eq!(slots.place("skins/a".into()), Some((0, None)));
        assert_eq!(slots.place("skins/b".into()), Some((1, None)));
        assert_eq!(slots.place("skins/c".into()), None);
        slots.next_frame(["skins/b".to_owned()].into());
        assert_eq!(
            slots.place("skins/c".into()),
            Some((0, Some("skins/a".into())))
        );
        // Stored this frame, kept through it.
        assert_eq!(slots.place("skins/d".into()), None);
        assert!(slots.contains("skins/b") && slots.contains("skins/c"));
    }

    /// A skin evicted from the atlas re-uploads (`again`), once per ask.
    #[test]
    fn evicted_skins_upload_again() {
        let mut d = super::Downloader::new(std::env::temp_dir().join("horizon-test-skins"));
        d.remember("skins/abc".into(), vec![1, 2, 3]);
        assert!(d.again("skins/abc"));
        assert!(!d.again("skins/missing"));
        // Once queued, more asks do not pile up uploads.
        assert!(d.again("skins/abc"));
        assert_eq!(
            d.take_ready(),
            vec![("skins/abc".to_owned(), vec![1, 2, 3])]
        );
        assert!(d.take_ready().is_empty());
        assert!(d.again("skins/abc"));
        assert_eq!(d.take_ready().len(), 1);
        // The first upload marks the location queued too: an `again` before
        // `take_ready` does not put the same skin in the atlas twice.
        d.queue("skins/def".into(), vec![4]);
        assert!(d.again("skins/def"));
        assert_eq!(d.take_ready(), vec![("skins/def".to_owned(), vec![4])]);
    }

    /// A cape fills the top half of a 64x64 slot; a larger one is scaled to 64x32.
    #[test]
    fn capes_fill_the_top_half_of_a_slot() {
        let at = |x: usize, y: usize| (y * 64 + x) * 4;
        let legacy = super::process_cape(22, 17, &[7; 22 * 17 * 4]).unwrap();
        assert_eq!(legacy.len(), 64 * 64 * 4);
        assert_eq!(legacy[at(21, 16)], 7);
        assert_eq!(legacy[at(22, 16)], 0);
        let mut hd = vec![0u8; 128 * 64 * 4];
        hd[(62 * 128 + 126) * 4] = 9;
        let hd = super::process_cape(128, 64, &hd).unwrap();
        assert_eq!(hd[at(63, 31)], 9);
        assert_eq!(hd[at(0, 32)], 0);
        assert!(super::process_cape(64, 32, &[0; 4]).is_none());
        let textures = super::Textures {
            cape: Some("http://textures.minecraft.net/texture/abc".into()),
            ..Default::default()
        };
        let cape = super::cape(&textures).unwrap();
        assert_eq!(
            cape["capes/".len()..],
            super::skin_location("abc")["skins/".len()..]
        );
    }

    #[test]
    fn profile_components_supply_unsigned_head_skins() {
        let value = "eyJ0ZXh0dXJlcyI6IHsiU0tJTiI6IHsidXJsIjogImh0dHBzOi8vdGV4dHVyZXMubWluZWNyYWZ0Lm5ldC90ZXh0dXJlL2FiYzEyMyJ9fX0=";
        let profile = serde_json::json!({"properties": [{"name": "textures", "value": value}]});
        assert_eq!(
            super::profile_skin_url(&profile).as_deref(),
            Some("https://textures.minecraft.net/texture/abc123")
        );
        let other = serde_json::json!({"properties": [{"name": "other", "value": value}]});
        assert_eq!(super::profile_skin_url(&other), None);
        let bad = serde_json::json!({"properties": [{"name": "textures", "value": "not base64"}]});
        assert_eq!(super::profile_skin_url(&bad), None);
        assert_eq!(super::profile_skin_url(&serde_json::json!({})), None);
    }

    /// Textures come over plain HTTP too (a local server here; https is the
    /// same request through rustls), and only 2xx answers count.
    #[test]
    #[ignore = "daily"]
    fn http_get_reads_2xx_bodies() {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming().take(2) {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                reader.read_line(&mut line).unwrap();
                while reader.read_line(&mut String::new()).unwrap() > 2 {}
                let reply: &[u8] = if line.contains("/texture/abc") {
                    b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nPNG!"
                } else {
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                };
                stream.write_all(reply).unwrap();
            }
        });
        assert_eq!(
            http_get(&format!("{base}/texture/abc")),
            Some(b"PNG!".to_vec())
        );
        assert_eq!(http_get(&format!("{base}/texture/missing")), None);
    }

    use super::*;

    #[test]
    fn skull_block_entity_profiles_supply_head_skins() {
        let value = "eyJ0ZXh0dXJlcyI6IHsiU0tJTiI6IHsidXJsIjogImh0dHBzOi8vdGV4dHVyZXMubWluZWNyYWZ0Lm5ldC90ZXh0dXJlL2FiYzEyMyJ9fX0=";
        let profile = horizon_core::nbt::parse_snbt(&format!(
            r#"{{name:"T",id:[I;-158327916,1572358581,-2125825222,-487948715],properties:[{{name:"textures",value:"{value}"}}]}}"#
        ))
        .unwrap()
        .0;
        assert_eq!(
            super::profile_skin_url_nbt(&profile).as_deref(),
            Some("https://textures.minecraft.net/texture/abc123")
        );
        assert_eq!(
            super::profile_uuid_nbt(&profile),
            Some(
                [-158327916, 1572358581, -2125825222, -487948715]
                    .iter()
                    .fold(0u128, |a, &w: &i32| (a << 32) | u128::from(w as u32))
            )
        );
        // A name-only profile (a string tag) has no properties: no url, no id.
        let named = horizon_core::nbt::Tag::String("MHF_Blaze".into());
        assert_eq!(super::profile_skin_url_nbt(&named), None);
        assert_eq!(super::profile_uuid_nbt(&named), None);
        // A uuid in string form decodes too.
        let text_id = horizon_core::nbt::parse_snbt(
            r#"{name:"T",id:"e843a1f4-0000-0001-0000-000200000003"}"#,
        )
        .unwrap()
        .0;
        assert_eq!(
            super::profile_uuid_nbt(&text_id),
            Some(u128::from_str_radix("e843a1f4000000010000000200000003", 16).unwrap())
        );
    }

    #[test]
    fn sha1_and_base64() {
        let hex: String = sha1(b"abc").iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(base64_decode("aGk=").unwrap(), b"hi");
        assert_eq!(base64_decode("aGk").unwrap(), b"hi");
        assert!(base64_decode("a").is_none());
        assert!(base64_decode("aGk=x").is_none());
        assert_eq!(
            texture_hash("http://textures.minecraft.net/texture/abc.png?x=1").unwrap(),
            "abc"
        );
    }

    /// `SkinManager.registerTextures` waits on the skin, cape and elytra
    /// together (`CompletableFuture.allOf`): a cape or elytra that cannot be
    /// fetched, or whose URL has no hash, fails the profile, and the player
    /// shows the default skin, as the skin's own failure does.
    #[test]
    fn a_failed_cape_or_elytra_shows_the_default_skin() {
        let textures = super::Textures {
            skin: Some("https://textures.minecraft.net/texture/skin1".into()),
            cape: Some("https://textures.minecraft.net/texture/cape1".into()),
            elytra: Some("https://textures.minecraft.net/texture/elytra1".into()),
            signed: true,
            slim: false,
        };
        let all_ready = super::lookup(&textures, true, |_, _| super::Download::Ready);
        assert_eq!(all_ready, Some(super::skin_location("skin1")));
        for failing in [super::Kind::Skin, super::Kind::Cape, super::Kind::Elytra] {
            let skin = super::lookup(&textures, true, |kind, _| {
                if kind == failing {
                    super::Download::Failed
                } else {
                    super::Download::Ready
                }
            });
            assert_eq!(skin, None, "{failing:?} failed");
        }
        let bad_cape_url = super::Textures {
            cape: Some("no-scheme".into()),
            ..textures.clone()
        };
        assert_eq!(
            super::lookup(&bad_cape_url, true, |_, _| super::Download::Ready),
            None
        );
    }

    /// A 1x1 PNG of `rgba`.
    fn png(rgba: [u8; 4]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&rgba).unwrap();
        writer.finish().unwrap();
        out
    }

    #[test]
    fn resource_reload_replaces_pixels_and_drops_queued_old_generation_images() {
        use horizon_assets::resource_source::{Resource, ResourceSource};
        let source = |color| {
            ResourceSource::indexed(std::collections::BTreeMap::from([(
                "assets/example/textures/player.png".into(),
                Resource::bytes(png(color)),
            )]))
        };
        let cache = std::env::temp_dir().join(format!(
            "horizon-resource-skin-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut downloads = super::Downloader::new(cache.clone());
        downloads.set_resource_root(source([255, 0, 0, 255]));
        downloads.resource("patch/player", "example", "player");
        assert_eq!(
            &downloads.image("patch/player").unwrap()[..4],
            [255, 0, 0, 255]
        );
        assert_eq!(downloads.ready.len(), 1);
        downloads.set_resource_root(source([0, 0, 255, 255]));
        assert!(downloads.image("patch/player").is_none());
        assert!(downloads.ready.is_empty());
        assert!(!downloads.queued.contains("patch/player"));
        downloads.resource("patch/player", "example", "player");
        let ready = downloads.take_ready();
        assert_eq!(ready.len(), 1);
        assert_eq!(&ready[0].1[..4], [0, 0, 255, 255]);
        assert!(
            !cache.exists(),
            "resource images never enter the URL download cache"
        );
    }

    /// A downloaded body reaches the disk cache only if it decodes; a broken
    /// cached file is fetched again and replaced. A failed fetch writes nothing.
    #[test]
    fn the_texture_cache_holds_only_what_decodes() {
        let root =
            std::env::temp_dir().join(format!("horizon-test-skin-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let body = png([7, 8, 9, 255]);
        let file = root.join("ab").join("abcdef");
        let load = |fetched: Option<&[u8]>| {
            let fetched = fetched.map(<[u8]>::to_vec);
            super::Downloader::load_texture(
                &root,
                super::Kind::Elytra,
                "abcdef",
                "https://example/texture/abc.png",
                |_| fetched.clone(),
            )
        };
        assert_eq!(load(Some(&body)), Some(vec![7, 8, 9, 255]));
        assert_eq!(std::fs::read(&file).unwrap(), body);
        // From then on the cache answers; no fetch is needed.
        assert_eq!(load(None), Some(vec![7, 8, 9, 255]));
        // A broken file is fetched again and replaced, not kept.
        std::fs::write(&file, b"<html>not a png</html>").unwrap();
        assert_eq!(load(Some(&body)), Some(vec![7, 8, 9, 255]));
        assert_eq!(std::fs::read(&file).unwrap(), body);
        // A body that does not decode is not cached at all.
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(load(Some(b"<html>not a png</html>")), None);
        assert!(!file.exists());
    }

    fn wait_state(
        d: &mut super::Downloader,
        kind: super::Kind,
        url: &str,
        want: super::Download,
    ) -> super::Download {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let state = d.state(kind, url);
            if state == want || std::time::Instant::now() > deadline {
                return state;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// A texture download that failed is tried again after the wait, instead of
    /// pinning the player to the default skin for the rest of the session.
    #[test]
    #[ignore = "daily"]
    fn a_failed_download_is_retried_after_the_wait() {
        use std::io::{BufRead, BufReader, Write};
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let body = png([1, 2, 3, 4]);
        let served = std::sync::Arc::new(AtomicUsize::new(0));
        let count = served.clone();
        std::thread::spawn(move || {
            for (i, stream) in listener.incoming().take(2).enumerate() {
                let mut stream = stream.unwrap();
                let mut line = String::new();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                reader.read_line(&mut line).unwrap();
                while reader.read_line(&mut String::new()).unwrap() > 2 {}
                count.fetch_add(1, Ordering::SeqCst);
                if i == 0 {
                    stream
                        .write_all(
                            b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .unwrap();
                } else {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    stream.write_all(head.as_bytes()).unwrap();
                    stream.write_all(&body).unwrap();
                }
            }
        });
        let root =
            std::env::temp_dir().join(format!("horizon-test-skin-retry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut d = super::Downloader::new(root);
        let url = format!("{base}/texture/retry.png");
        assert_eq!(d.state(super::Kind::Elytra, &url), super::Download::Pending);
        assert_eq!(
            wait_state(&mut d, super::Kind::Elytra, &url, super::Download::Failed),
            super::Download::Failed
        );
        // Within the wait the failure stands: no request goes out.
        assert_eq!(d.state(super::Kind::Elytra, &url), super::Download::Failed);
        assert_eq!(served.load(Ordering::SeqCst), 1);
        // After it, the download is started again and takes the good answer.
        d.retry_after = std::time::Duration::ZERO;
        assert_eq!(d.state(super::Kind::Elytra, &url), super::Download::Pending);
        assert_eq!(
            wait_state(&mut d, super::Kind::Elytra, &url, super::Download::Ready),
            super::Download::Ready
        );
        assert_eq!(served.load(Ordering::SeqCst), 2);
    }
}

#[cfg(test)]
mod processor_tests;
#[cfg(test)]
mod tests;
