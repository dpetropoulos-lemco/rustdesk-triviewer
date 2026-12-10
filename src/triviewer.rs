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

// ---------------------------------------------------------------------------------------------
// Move between slots and import from a stock RustDesk install.
//
// A peer is one file, `<config>\peers\<id>.toml` (ids with forbidden chars are `base64_<b64>`).
// Both features work on whole files, so alias, password, options and the history order (the
// file's modified time) carry over unchanged. The stored password is encrypted with a key from
// this PC's machine id, which stock RustDesk and TriViewer share, so it stays valid.

use hbb_common::{
    sodiumoxide::base64,
    config::{Config, PeerConfig},
    regex::Regex,
    serde_json,
    toml,
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

fn peer_file_name(id: &str) -> String {
    let forbidden = Regex::new(r"[<>:/\\|\?\*]").map(|r| r.is_match(id)).unwrap_or(false);
    if forbidden {
        format!("base64_{}.toml", base64::encode(id, base64::Variant::Original))
    } else {
        format!("{id}.toml")
    }
}

fn peer_id_of_file(p: &Path) -> Option<String> {
    if p.extension()?.to_str()? != "toml" {
        return None;
    }
    let stem = p.file_stem()?.to_str()?;
    if let Some(b64) = stem.strip_prefix("base64_") {
        let raw = base64::decode(b64, base64::Variant::Original).ok()?;
        return Some(String::from_utf8_lossy(&raw).into_owned());
    }
    Some(stem.to_owned())
}

fn tv_peers_dir() -> PathBuf {
    Config::path("peers")
}

/// `%APPDATA%\RustDesk\config` next to `%APPDATA%\TriViewer\config`.
fn stock_config_dir() -> Option<PathBuf> {
    // peers -> config -> TriViewer -> %APPDATA%
    let appdata = tv_peers_dir().parent()?.parent()?.parent()?.to_path_buf();
    Some(appdata.join("RustDesk").join("config"))
}

fn copy_keep_mtime(from: &Path, to: &Path) -> std::io::Result<()> {
    let mtime = fs::metadata(from).and_then(|m| m.modified()).ok();
    fs::copy(from, to)?;
    if let Some(t) = mtime {
        if let Ok(f) = fs::OpenOptions::new().write(true).open(to) {
            f.set_modified(t).ok();
        }
    }
    Ok(())
}

/// Moves `<id>@<from>` to `<id>@<to>` (both slots srv1/srv2/public), replacing an existing entry,
/// and points favorites at the new id. Returns "" on success, else an error message.
pub fn move_peer(id: &str, to: &str) -> String {
    let Some(from) = slot_of_id(id) else {
        return format!("{id} is not a TriViewer server entry");
    };
    if !(is_slot_alias(to) || to == PUBLIC) || from == to {
        return format!("cannot move to {to}");
    }
    let base = &id[..id.len() - from.len() - 1];
    let new_id = format!("{base}@{to}");
    let dir = tv_peers_dir();
    let src = dir.join(peer_file_name(id));
    let dst = dir.join(peer_file_name(&new_id));
    if !src.is_file() {
        return format!("{id} has no saved settings");
    }
    // rename keeps the modified time; it replaces dst on Windows and Unix.
    if let Err(e) = fs::rename(&src, &dst) {
        return format!("move failed: {e}");
    }
    let mut fav = LocalConfig::get_fav();
    if fav.iter().any(|f| f == id) {
        let mut out: Vec<String> = Vec::with_capacity(fav.len());
        for f in fav.drain(..) {
            let f = if f == id { new_id.clone() } else { f };
            if !out.contains(&f) {
                out.push(f);
            }
        }
        LocalConfig::set_fav(out);
    }
    log::info!("triviewer: moved {id} to {new_id}");
    String::new()
}

/// Lists the PCs saved by a stock RustDesk on this PC, newest first, as JSON:
/// `{"dir": "...", "error": "", "peers": [{id, alias, hostname, username, platform,
/// has_password, fav, exists: [slots that already have it]}]}`.
pub fn list_stock_peers() -> String {
    let mut out = serde_json::json!({"dir": "", "error": "", "peers": []});
    let Some(cfg) = stock_config_dir() else {
        out["error"] = "could not find the RustDesk folder".into();
        return out.to_string();
    };
    let dir = cfg.join("peers");
    out["dir"] = dir.to_string_lossy().into_owned().into();
    let rd = match fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) => {
            out["error"] = format!("cannot read {}: {e}", dir.display()).into();
            return out.to_string();
        }
    };
    let favs = stock_favs(&cfg);
    let tv_dir = tv_peers_dir();
    let mut rows: Vec<(SystemTime, serde_json::Value)> = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        let Some(id) = peer_id_of_file(&p) else {
            continue;
        };
        let Ok(text) = fs::read_to_string(&p) else {
            continue;
        };
        let Ok(c) = toml::from_str::<PeerConfig>(&text) else {
            continue;
        };
        if c.info.platform.is_empty() {
            continue; // RustDesk itself drops these entries.
        }
        let base = stock_base_id(&id);
        let exists: Vec<&str> = [SRV1, SRV2, PUBLIC]
            .into_iter()
            .filter(|s| tv_dir.join(peer_file_name(&format!("{base}@{s}"))).is_file())
            .collect();
        let t = e.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
        rows.push((
            t,
            serde_json::json!({
                "id": id,
                "base_id": base,
                "alias": c.options.get("alias").cloned().unwrap_or_default(),
                "hostname": c.info.hostname,
                "username": c.info.username,
                "platform": c.info.platform,
                "has_password": !c.password.is_empty(),
                "fav": favs.contains(&id),
                "exists": exists,
            }),
        ));
    }
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    out["peers"] = rows.into_iter().map(|r| r.1).collect::<Vec<_>>().into();
    out.to_string()
}

/// A stock id may carry its own server (`123@host?key=..`): keep only the PC id.
fn stock_base_id(id: &str) -> String {
    id.split('@').next().unwrap_or(id).trim().to_owned()
}

fn stock_favs(cfg: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(cfg.join("RustDesk_local.toml")) else {
        return vec![];
    };
    let Ok(v) = text.parse::<toml::Value>() else {
        return vec![];
    };
    v.get("fav")
        .and_then(|f| f.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
        .unwrap_or_default()
}

/// Copies the stock peers `ids` (as listed) into `slot`, replacing existing entries. Stock
/// favorites become TriViewer favorites. Returns JSON `{"imported": n, "errors": [...]}`.
pub fn import_stock_peers(ids: Vec<String>, slot: &str) -> String {
    let mut errors: Vec<String> = Vec::new();
    let mut imported = 0;
    if !(is_slot_alias(slot) || slot == PUBLIC) {
        errors.push(format!("unknown tab {slot}"));
    } else if let Some(cfg) = stock_config_dir() {
        let src_dir = cfg.join("peers");
        let dst_dir = tv_peers_dir();
        fs::create_dir_all(&dst_dir).ok();
        let favs = stock_favs(&cfg);
        let mut tv_fav = LocalConfig::get_fav();
        for id in ids {
            let base = stock_base_id(&id);
            if base.is_empty() {
                continue;
            }
            let new_id = format!("{base}@{slot}");
            let src = src_dir.join(peer_file_name(&id));
            let dst = dst_dir.join(peer_file_name(&new_id));
            match copy_keep_mtime(&src, &dst) {
                Ok(()) => {
                    imported += 1;
                    if favs.contains(&id) && !tv_fav.contains(&new_id) {
                        tv_fav.push(new_id);
                    }
                }
                Err(e) => errors.push(format!("{id}: {e}")),
            }
        }
        LocalConfig::set_fav(tv_fav);
    } else {
        errors.push("could not find the RustDesk folder".to_owned());
    }
    serde_json::json!({"imported": imported, "errors": errors}).to_string()
}
