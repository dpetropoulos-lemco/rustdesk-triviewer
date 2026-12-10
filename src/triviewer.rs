//! TriViewer: the two configurable ID-server slots, alias resolution, the readiness probe and
//! the per-server online query.
//!
//! Peer IDs carry their server as a suffix: `<id>@srv1`, `<id>@srv2` or `<id>@public`. The slots
//! live in LocalConfig (no IPC needed in a viewer), so remote windows read the same values.

use hbb_common::{
    config::{LocalConfig, RENDEZVOUS_PORT, RENDEZVOUS_SERVERS, RS_PUB_KEY},
    log,
    socket_client::connect_tcp,
    tokio,
};

pub const SRV1: &str = "srv1";
pub const SRV2: &str = "srv2";
pub const PUBLIC: &str = "public";

pub const PROBE_READY: &str = "ready";
pub const PROBE_READY_UNVERIFIED: &str = "ready_unverified";
pub const PROBE_UNREACHABLE: &str = "unreachable";
pub const PROBE_KEY_MISMATCH: &str = "key_mismatch";
pub const PROBE_NOT_CONFIGURED: &str = "not_configured";

const PROBE_TIMEOUT_MS: u64 = 8_000;

fn slot_option(slot: &str, field: &str) -> String {
    LocalConfig::get_option(&format!("triviewer-{slot}-{field}"))
        .trim()
        .to_owned()
}

#[inline]
pub fn is_slot_alias(server: &str) -> bool {
    server == SRV1 || server == SRV2
}

pub fn slot_label(slot: &str) -> &'static str {
    match slot {
        SRV1 => "Server 1",
        SRV2 => "Server 2",
        PUBLIC => "Public",
        _ => "Server",
    }
}

/// The ID server (host[:port]) and key of a slot or of `public`.
/// `None` for a slot without a host, and for anything that is not a slot.
pub fn resolve(slot: &str) -> Option<(String, String)> {
    if slot == PUBLIC {
        return Some((RENDEZVOUS_SERVERS[0].to_owned(), RS_PUB_KEY.to_owned()));
    }
    if !is_slot_alias(slot) {
        return None;
    }
    let host = slot_option(slot, "host");
    if host.is_empty() {
        return None;
    }
    Some((host, slot_option(slot, "key")))
}

pub fn not_configured_msg(slot: &str) -> String {
    format!(
        "{} is not configured. Set its ID server in Settings > Network.",
        slot_label(slot)
    )
}

/// The slot alias of a stored peer ID (`123@srv1` -> `srv1`), if it has one.
pub fn slot_of_id(id: &str) -> Option<&str> {
    let (_, server) = id.split_once('@')?;
    let server = server.split('?').next().unwrap_or_default();
    if is_slot_alias(server) || server == PUBLIC {
        Some(server)
    } else {
        None
    }
}

/// For the online query: the ID without its server part, and the ID server to ask
/// (`None` = the default server, `Some("")` = an unconfigured slot).
pub fn online_target(id: &str) -> (String, Option<String>) {
    let Some((pure, server)) = id.split_once('@') else {
        return (id.to_owned(), None);
    };
    let server = server.split('?').next().unwrap_or_default();
    let pure = pure.to_owned();
    if is_slot_alias(server) || server == PUBLIC {
        let host = resolve(server).map(|(h, _)| h).unwrap_or_default();
        (pure, Some(host))
    } else {
        (pure, Some(server.to_owned()))
    }
}

/// How long to wait for the server to open with a key exchange. Servers that support it send it
/// right after accepting; older hbbs never send one (upstream tolerates that too).
const KEY_EXCHANGE_WAIT_MS: u64 = 3_000;

/// TCP connect to the slot's ID server, then check the key against the server's opening
/// KeyExchange (its signature must verify with the slot's key).
/// Returns `ready`, `ready_unverified` (reachable, but the server offers no key exchange, so the
/// key could not be checked here), `unreachable`, `key_mismatch` or `not_configured`.
/// Under WebSocket there is no exchange either, so a connect counts as `ready_unverified`.
pub async fn probe(slot: &str) -> &'static str {
    use hbb_common::{
        protobuf::Message as _,
        rendezvous_proto::{rendezvous_message, RendezvousMessage},
        sodiumoxide::crypto::sign,
    };
    let Some((host, key)) = resolve(slot) else {
        return PROBE_NOT_CONFIGURED;
    };
    let addr = crate::common::check_port(&host, RENDEZVOUS_PORT);
    let fut = async {
        let mut conn = match connect_tcp(addr.as_str(), PROBE_TIMEOUT_MS).await {
            Ok(c) => c,
            Err(e) => {
                log::info!("triviewer probe {slot}: connect to {addr} failed: {e}");
                return PROBE_UNREACHABLE;
            }
        };
        if hbb_common::config::use_ws() {
            return PROBE_READY_UNVERIFIED;
        }
        let first = tokio::time::timeout(
            std::time::Duration::from_millis(KEY_EXCHANGE_WAIT_MS),
            conn.next(),
        )
        .await;
        let bytes = match first {
            Err(_) => {
                log::info!("triviewer probe {slot}: {addr} reachable, no key exchange offered");
                return PROBE_READY_UNVERIFIED;
            }
            Ok(Some(Ok(bytes))) => bytes,
            Ok(other) => {
                log::info!(
                    "triviewer probe {slot}: {addr} closed or failed: {:?}",
                    other.map(|r| r.err())
                );
                return PROBE_UNREACHABLE;
            }
        };
        let ex = match RendezvousMessage::parse_from_bytes(&bytes).map(|m| m.union) {
            Ok(Some(rendezvous_message::Union::KeyExchange(ex))) => ex,
            _ => {
                log::info!(
                    "triviewer probe {slot}: {addr} sent something other than a key exchange"
                );
                return PROBE_READY_UNVERIFIED;
            }
        };
        let Some(pk) = crate::common::get_rs_pk(&key) else {
            log::info!("triviewer probe {slot}: the configured key is not a valid public key");
            return PROBE_KEY_MISMATCH;
        };
        if ex.keys.len() == 1 && sign::verify(&ex.keys[0], &pk).is_ok() {
            PROBE_READY
        } else {
            log::info!(
                "triviewer probe {slot}: {addr} key exchange signature does not match the key"
            );
            PROBE_KEY_MISMATCH
        }
    };
    match tokio::time::timeout(
        std::time::Duration::from_millis(PROBE_TIMEOUT_MS + KEY_EXCHANGE_WAIT_MS + 1_000),
        fut,
    )
    .await
    {
        Ok(r) => r,
        Err(_) => PROBE_UNREACHABLE,
    }
}

/// Blocking wrapper for the FFI (flutter_rust_bridge runs non-Sync functions off the UI thread).
pub fn probe_blocking(slot: &str) -> String {
    match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt.block_on(probe(slot)).to_owned(),
        Err(e) => {
            log::error!("triviewer probe: no runtime: {e}");
            PROBE_UNREACHABLE.to_owned()
        }
    }
}
