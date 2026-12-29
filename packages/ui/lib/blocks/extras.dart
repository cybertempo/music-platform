part of '../ui.dart';

class _Extras extends StatefulWidget {
  const _Extras(this.l);
  final Luma l;
  @override
  State<_Extras> createState() => _ExtrasState();
}

class _ExtrasState extends State<_Extras> {
  // This is the scope of a command, not a persisted preference.
  bool existing = false;
  @override
  Widget build(BuildContext c) => watch(
    widget.l.api.downloadSettings,
    (d) => Column(
      children: [
        CheckboxListTile(
          value: existing,
          onChanged: (v) => setState(() => existing = v!),
          secondary: const Icon(Icons.download_done),
          title: const Text('Apply to songs already downloaded'),
          subtitle: existing
              ? const Text('May fetch missing extras or remove saved copies.')
              : null,
        ),
        for (final kind in ExtraKind.values)
          SwitchListTile(
            secondary: Icon(
              const [
                Icons.image_outlined,
                Icons.lyrics_outlined,
                Icons.info_outline,
                Icons.graphic_eq,
                Icons.radio,
                Icons.album_outlined,
              ][kind.index],
            ),
            title: Text(extrasNames[kind.index]),
            value: d.extras[kind]!,
            onChanged: (v) async {
              final apply = existing;
              if (apply && !v) {
                final yes = await showDialog<bool>(
                  context: c,
                  builder: (d) => AlertDialog(
                    title: Text('Remove ${extrasNames[kind.index]}?'),
                    content: const Text('Existing audio will stay offline.'),
                    actions: [
                      TextButton(
                        onPressed: () => Navigator.pop(d, false),
                        child: const Text('Cancel'),
                      ),
                      TextButton(
                        onPressed: () => Navigator.pop(d, true),
                        child: const Text('Remove'),
                      ),
                    ],
                  ),
                );
                if (yes != true || !c.mounted) return;
              }
              if (c.mounted)
                send(
                  c,
                  widget.l.cmd.setOfflineExtra(
                    commandId: widget.l.id,
                    kind: kind,
                    on: v,
                    applyToExisting: apply,
                  ),
                );
            },
          ),
      ],
    ),
  );
}
