// TriViewer: server slots, ID suffixes and the per-server readiness status.
//
// Peer IDs are stored as `<id>@srv1`, `<id>@srv2` or `<id>@public`. The Rust side resolves the
// suffix at connect time (src/triviewer.rs). Slot settings live in LocalConfig:
// `triviewer-srvN-host` / `triviewer-srvN-key`.

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:get/get.dart';

import 'platform_model.dart';

const String kTvSlot1 = 'srv1';
const String kTvSlot2 = 'srv2';
const String kTvSlotPublic = 'public';
const List<String> kTvSlots = [kTvSlot1, kTvSlot2, kTvSlotPublic];
const String kTvPublicHost = 'rs-ny.rustdesk.com';
const String kTvOptionFavVia = 'triviewer-fav-via';

const String kTvReady = 'ready';
// Reachable, but the server offers no key exchange, so the key can't be checked here.
const String kTvReadyUnverified = 'ready_unverified';
const String kTvUnreachable = 'unreachable';
const String kTvKeyMismatch = 'key_mismatch';
const String kTvNotConfigured = 'not_configured';
const String kTvChecking = 'checking';

String tvSlotLabel(String slot) {
  switch (slot) {
    case kTvSlot1:
      return 'Server 1';
    case kTvSlot2:
      return 'Server 2';
    case kTvSlotPublic:
      return 'Public';
  }
  return slot;
}

String tvSlotShort(String slot) {
  switch (slot) {
    case kTvSlot1:
      return 'S1';
    case kTvSlot2:
      return 'S2';
    case kTvSlotPublic:
      return 'Public';
  }
  return slot;
}

/// The slot of a stored peer ID (`123@srv1` -> `srv1`), or null.
String? tvSlotOfId(String id) {
  final i = id.lastIndexOf('@');
  if (i < 0) return null;
  final s = id.substring(i + 1);
  return kTvSlots.contains(s) ? s : null;
}

/// The ID as shown to the user: without a slot suffix.
String tvDisplayId(String id) {
  final slot = tvSlotOfId(id);
  if (slot == null) return id;
  return id.substring(0, id.length - slot.length - 1);
}

/// `id` with the slot suffix replaced (or added).
String tvWithSlot(String id, String slot) => '${tvDisplayId(id)}@$slot';

String tvSlotHost(String slot) {
  if (slot == kTvSlotPublic) return kTvPublicHost;
  return bind.mainGetLocalOption(key: 'triviewer-$slot-host').trim();
}

String tvFavVia() {
  final v = bind.mainGetLocalOption(key: kTvOptionFavVia);
  return kTvSlots.contains(v) ? v : kTvSlot1;
}

Future<void> tvSetFavVia(String slot) async {
  await bind.mainSetLocalOption(key: kTvOptionFavVia, value: slot);
}

class TriviewerStatus {
  static final RxMap<String, String> statuses =
      RxMap.from({for (final s in kTvSlots) s: kTvChecking});
  static final RxMap<String, DateTime> checkedAt = RxMap();
  static Timer? _timer;

  /// Probe all slots now and then every 60 s. Safe to call more than once.
  static void start() {
    if (_timer != null) return;
    refresh();
    _timer = Timer.periodic(const Duration(seconds: 60), (_) => refresh());
  }

  /// Probe one slot, or all of them.
  static Future<void> refresh([String? slot]) async {
    final slots = slot == null ? kTvSlots : [slot];
    await Future.wait(slots.map((s) async {
      try {
        statuses[s] = await bind.mainTriviewerProbe(slot: s);
      } catch (e) {
        debugPrint('triviewer probe $s: $e');
        statuses[s] = kTvUnreachable;
      }
      checkedAt[s] = DateTime.now();
    }));
  }

  static String of(String slot) => statuses[slot] ?? kTvChecking;

  static Color color(String status) {
    switch (status) {
      case kTvReady:
      case kTvReadyUnverified:
        return Colors.green;
      case kTvUnreachable:
      case kTvKeyMismatch:
        return Colors.orange;
      default:
        return Colors.grey;
    }
  }

  static String text(String status) {
    switch (status) {
      case kTvReady:
        return 'Ready';
      case kTvReadyUnverified:
        return 'Ready (key not checked)';
      case kTvUnreachable:
        return 'Not ready: unreachable';
      case kTvKeyMismatch:
        return 'Not ready: key mismatch';
      case kTvNotConfigured:
        return 'Not configured';
    }
    return 'Checking…';
  }
}

/// A small coloured status dot for a slot. Rebuilds when the status changes.
class TvStatusDot extends StatelessWidget {
  final String slot;
  final double size;
  const TvStatusDot({Key? key, required this.slot, this.size = 8})
      : super(key: key);

  @override
  Widget build(BuildContext context) {
    return Obx(() => Container(
          width: size,
          height: size,
          decoration: BoxDecoration(
            color: TriviewerStatus.color(TriviewerStatus.of(slot)),
            shape: BoxShape.circle,
          ),
        ));
  }
}

/// Bottom strip of the main window: one entry per server with dot, host and state.
/// Clicking an entry re-checks that server.
class TvStatusStrip extends StatelessWidget {
  const TvStatusStrip({Key? key}) : super(key: key);

  @override
  Widget build(BuildContext context) {
    final style = TextStyle(
        fontSize: 12, color: Theme.of(context).textTheme.bodySmall?.color);
    return Container(
      height: 32,
      padding: const EdgeInsets.symmetric(horizontal: 12),
      child: Row(
        children: kTvSlots.map((slot) {
          return Flexible(
            child: InkWell(
              onTap: () => TriviewerStatus.refresh(slot),
              child: Obx(() {
                final host = tvSlotHost(slot);
                final status = TriviewerStatus.of(slot);
                return Row(mainAxisSize: MainAxisSize.min, children: [
                  TvStatusDot(slot: slot),
                  const SizedBox(width: 6),
                  Flexible(
                    child: Text(
                      [
                        tvSlotLabel(slot),
                        if (host.isNotEmpty) host,
                        TriviewerStatus.text(status),
                      ].join(' · '),
                      style: style,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                ]);
              }),
            ).marginOnly(right: 20),
          );
        }).toList(),
      ),
    );
  }
}
