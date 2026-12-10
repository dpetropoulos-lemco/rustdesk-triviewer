// TriViewer: Settings > Network cards for the two ID-server slots and the
// read-only Public row. Replaces upstream's "ID/Relay Server" dialog.
//
// Values are saved to LocalConfig (`triviewer-srvN-host` / `triviewer-srvN-key`),
// which the Rust side reads at connect time (src/triviewer.rs).

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:get/get.dart';

import '../../common.dart';
import '../../models/platform_model.dart';
import '../../models/triviewer_model.dart';

class TvServerCards extends StatefulWidget {
  const TvServerCards({Key? key}) : super(key: key);

  @override
  State<TvServerCards> createState() => _TvServerCardsState();
}

class _TvServerCardsState extends State<TvServerCards> {
  @override
  void initState() {
    super.initState();
    // Probe on window open (the main window also polls every 60 s).
    TriviewerStatus.start();
    TriviewerStatus.refresh();
  }

  @override
  Widget build(BuildContext context) {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text('ID servers',
                style: TextStyle(
                    fontSize: 13,
                    color: Theme.of(context).textTheme.bodySmall?.color))
            .marginOnly(left: 16, top: 8, bottom: 4),
        const _TvSlotCard(slot: kTvSlot1),
        const _TvSlotCard(slot: kTvSlot2),
        const _TvPublicRow(),
      ],
    );
  }
}

Widget _tvStatusLabel(String slot) {
  return Obx(() {
    final status = TriviewerStatus.of(slot);
    return Row(mainAxisSize: MainAxisSize.min, children: [
      TvStatusDot(slot: slot),
      const SizedBox(width: 6),
      Text(TriviewerStatus.text(status), style: const TextStyle(fontSize: 12)),
    ]);
  });
}

String _tvStatusDetail(String slot) {
  final status = TriviewerStatus.of(slot);
  final at = TriviewerStatus.checkedAt[slot];
  final ago = at == null
      ? ''
      : ' Checked ${DateTime.now().difference(at).inSeconds} s ago.';
  switch (status) {
    case kTvReady:
      return 'Reachable, key verified.$ago';
    case kTvReadyUnverified:
      return 'Reachable. This server does not offer a key exchange, so the key '
          'is checked only when you connect.$ago';
    case kTvUnreachable:
      return 'The ID server did not answer.$ago';
    case kTvKeyMismatch:
      return 'The server answered, but its signature does not match the key.$ago';
    case kTvNotConfigured:
      return 'Enter the ID server (and its key), then Apply.';
  }
  return 'Checking…';
}

BoxDecoration _cardDeco(BuildContext context) => BoxDecoration(
      border: Border.all(color: Theme.of(context).dividerColor),
      borderRadius: BorderRadius.circular(10),
    );

class _TvSlotCard extends StatefulWidget {
  final String slot;
  const _TvSlotCard({Key? key, required this.slot}) : super(key: key);

  @override
  State<_TvSlotCard> createState() => _TvSlotCardState();
}

class _TvSlotCardState extends State<_TvSlotCard> {
  late final TextEditingController _host;
  late final TextEditingController _key;
  final RxString _error = ''.obs;
  final RxBool _busy = false.obs;
  Timer? _ticker;

  String get _hostKey => 'triviewer-${widget.slot}-host';
  String get _keyKey => 'triviewer-${widget.slot}-key';

  @override
  void initState() {
    super.initState();
    _host = TextEditingController(
        text: bind.mainGetLocalOption(key: _hostKey).trim());
    _key = TextEditingController(
        text: bind.mainGetLocalOption(key: _keyKey).trim());
    // Keep the "checked N s ago" text fresh.
    _ticker = Timer.periodic(const Duration(seconds: 5), (_) {
      if (mounted) setState(() {});
    });
  }

  @override
  void dispose() {
    _ticker?.cancel();
    _host.dispose();
    _key.dispose();
    super.dispose();
  }

  bool get _dirty =>
      _host.text.trim() != bind.mainGetLocalOption(key: _hostKey).trim() ||
      _key.text.trim() != bind.mainGetLocalOption(key: _keyKey).trim();

  Future<void> _apply() async {
    final host = _host.text.trim();
    final key = _key.text.trim();
    _error.value = '';
    if (host.isNotEmpty) {
      final err = await bind.mainTestIfValidServer(
          server: host, testWithProxy: true);
      if (err.isNotEmpty) {
        _error.value = translate(err);
        return;
      }
    }
    await bind.mainSetLocalOption(key: _hostKey, value: host);
    await bind.mainSetLocalOption(key: _keyKey, value: key);
    _host.text = host;
    _key.text = key;
    await _test();
  }

  Future<void> _test() async {
    _busy.value = true;
    try {
      await TriviewerStatus.refresh(widget.slot);
    } finally {
      _busy.value = false;
      if (mounted) setState(() {});
    }
  }

  @override
  Widget build(BuildContext context) {
    final slot = widget.slot;
    return Container(
      margin: const EdgeInsets.symmetric(horizontal: 16, vertical: 6),
      padding: const EdgeInsets.all(12),
      decoration: _cardDeco(context),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(children: [
            Text(tvSlotLabel(slot),
                style: const TextStyle(fontWeight: FontWeight.bold)),
            const Spacer(),
            _tvStatusLabel(slot),
          ]),
          const SizedBox(height: 10),
          Row(children: [
            Expanded(
              flex: 5,
              child: TextField(
                controller: _host,
                decoration: const InputDecoration(
                  labelText: 'ID server',
                  hintText: 'host or host:port (default port 21116)',
                  isDense: true,
                ),
                onChanged: (_) => setState(() {}),
              ),
            ),
            const SizedBox(width: 12),
            Expanded(
              flex: 5,
              child: TextField(
                controller: _key,
                decoration: const InputDecoration(
                  labelText: 'Key',
                  isDense: true,
                ),
                onChanged: (_) => setState(() {}),
              ),
            ),
          ]),
          Obx(() => _error.value.isEmpty
              ? const SizedBox.shrink()
              : Text(_error.value,
                      style: const TextStyle(color: Colors.red, fontSize: 12))
                  .marginOnly(top: 6)),
          const SizedBox(height: 10),
          Row(children: [
            Expanded(
              child: Obx(() {
                // Re-read when the status changes.
                TriviewerStatus.of(slot);
                return Text(
                  _dirty
                      ? 'Not applied yet.'
                      : _tvStatusDetail(slot),
                  style: TextStyle(
                      fontSize: 12,
                      color: Theme.of(context).textTheme.bodySmall?.color),
                );
              }),
            ),
            Obx(() => TextButton(
                  onPressed: _busy.value ? null : _test,
                  child: const Text('Test'),
                )),
            const SizedBox(width: 6),
            Obx(() => ElevatedButton(
                  onPressed: _busy.value ? null : _apply,
                  child: const Text('Apply'),
                )),
          ]),
        ],
      ),
    );
  }
}

class _TvPublicRow extends StatelessWidget {
  const _TvPublicRow({Key? key}) : super(key: key);

  @override
  Widget build(BuildContext context) {
    return Container(
      margin: const EdgeInsets.symmetric(horizontal: 16, vertical: 6),
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
      decoration: _cardDeco(context),
      child: Row(children: [
        Expanded(
          child: Text(
            'Public server: $kTvPublicHost, built-in key. Nothing to set.',
            style: const TextStyle(fontSize: 13),
          ),
        ),
        InkWell(
          onTap: () => TriviewerStatus.refresh(kTvSlotPublic),
          child: _tvStatusLabel(kTvSlotPublic),
        ),
      ]),
    );
  }
}
