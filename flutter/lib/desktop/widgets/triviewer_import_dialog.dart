// TriViewer: import PCs saved by a stock RustDesk on this PC into a server tab.
import 'dart:convert';

import 'package:bot_toast/bot_toast.dart';
import 'package:flutter/material.dart';

import '../../common.dart';
import '../../models/platform_model.dart';
import '../../models/triviewer_model.dart';

class _StockPeer {
  final String id;
  final String baseId;
  final String alias;
  final String hostname;
  final String username;
  final bool hasPassword;
  final bool fav;
  final List<String> exists;

  _StockPeer.fromJson(Map<String, dynamic> j)
      : id = j['id'] ?? '',
        baseId = j['base_id'] ?? '',
        alias = j['alias'] ?? '',
        hostname = j['hostname'] ?? '',
        username = j['username'] ?? '',
        hasPassword = j['has_password'] == true,
        fav = j['fav'] == true,
        exists = List<String>.from(j['exists'] ?? const []);
}

void showTvImportDialog(String slot) async {
  final raw = await bind.mainTriviewerListStockPeers();
  Map<String, dynamic> data = {};
  try {
    data = jsonDecode(raw) as Map<String, dynamic>;
  } catch (_) {}
  final String dir = data['dir'] ?? '';
  final String error = data['error'] ?? '';
  final peers = ((data['peers'] as List?) ?? const [])
      .map((e) => _StockPeer.fromJson(e as Map<String, dynamic>))
      .toList();
  final selected = <String>{};
  final label = tvSlotLabel(slot);
  var importing = false;

  gFFI.dialogManager.show((setState, close, context) {
    submit() async {
      if (selected.isEmpty || importing) return;
      importing = true;
      final res = await bind.mainTriviewerImportStockPeers(
          ids: peers
              .where((p) => selected.contains(p.id))
              .map((p) => p.id)
              .toList(),
          slot: slot);
      Map<String, dynamic> r = {};
      try {
        r = jsonDecode(res) as Map<String, dynamic>;
      } catch (_) {}
      final List errors = r['errors'] ?? const [];
      bind.mainLoadRecentPeers();
      bind.mainLoadFavPeers();
      close();
      if (errors.isEmpty) {
        showToast('Imported ${r['imported'] ?? 0} PC(s) into $label');
      } else {
        BotToast.showText(
            contentColor: Colors.red,
            duration: const Duration(seconds: 8),
            text:
                'Imported ${r['imported'] ?? 0}. Failed: ${errors.join('; ')}');
      }
    }

    final small = Theme.of(context).textTheme.bodySmall;
    final allSelected = peers.isNotEmpty && selected.length == peers.length;

    Widget list;
    if (error.isNotEmpty) {
      list = Text(error, style: const TextStyle(color: Colors.orange));
    } else if (peers.isEmpty) {
      list = const Text('No saved PCs were found.');
    } else {
      list = Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          CheckboxListTile(
            dense: true,
            controlAffinity: ListTileControlAffinity.leading,
            contentPadding: EdgeInsets.zero,
            value: allSelected,
            title: Text('Select all (${peers.length})'),
            onChanged: (v) => setState(() {
              selected.clear();
              if (v == true) selected.addAll(peers.map((p) => p.id));
            }),
          ),
          const Divider(height: 1),
          ConstrainedBox(
            constraints: const BoxConstraints(maxHeight: 360),
            child: ListView(
              shrinkWrap: true,
              children: peers.map((p) {
                final title =
                    p.alias.isNotEmpty ? '${p.alias}  (${p.baseId})' : p.baseId;
                final details = <String>[
                  if (p.hostname.isNotEmpty) p.hostname,
                  if (p.username.isNotEmpty) p.username,
                  if (p.hasPassword) 'password saved',
                  if (p.fav) 'favorite',
                  if (p.exists.contains(slot))
                    'will replace the entry in $label',
                  if (p.baseId != p.id) 'was ${p.id}',
                ];
                return CheckboxListTile(
                  dense: true,
                  controlAffinity: ListTileControlAffinity.leading,
                  contentPadding: EdgeInsets.zero,
                  value: selected.contains(p.id),
                  title: Text(title),
                  subtitle: details.isEmpty
                      ? null
                      : Text(details.join(' · '), style: small),
                  onChanged: (v) => setState(() {
                    if (v == true) {
                      selected.add(p.id);
                    } else {
                      selected.remove(p.id);
                    }
                  }),
                );
              }).toList(),
            ),
          ),
        ],
      );
    }

    return CustomAlertDialog(
      title: Text('Import from RustDesk into $label'),
      contentBoxConstraints: const BoxConstraints(minWidth: 520, maxWidth: 620),
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            'These are the PCs saved by the regular RustDesk on this computer. '
            'Tick the ones to copy into the $label tab. Names, saved passwords, '
            'settings and favorites come along; an entry that already exists in '
            '$label is replaced. RustDesk itself is not changed.',
          ),
          if (dir.isNotEmpty) ...[
            const SizedBox(height: 4),
            SelectableText('Folder: $dir', style: small),
          ],
          const SizedBox(height: 4),
          Text(
            'Saved passwords only work on the PC where RustDesk saved them.',
            style: small,
          ),
          const SizedBox(height: 8),
          list,
        ],
      ),
      actions: [
        dialogButton('Cancel', onPressed: close, isOutline: true),
        dialogButton(
          'Import${selected.isEmpty ? '' : ' (${selected.length})'}',
          icon: const Icon(Icons.download_rounded),
          onPressed: selected.isEmpty ? null : submit,
        ),
      ],
      onSubmit: submit,
      onCancel: close,
    );
  });
}
