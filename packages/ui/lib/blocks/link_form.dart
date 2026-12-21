part of '../ui.dart';

class _LinkForm extends StatefulWidget {
  const _LinkForm(this.l);
  final Luma l;
  @override
  State<_LinkForm> createState() => _LinkState();
}

class _LinkState extends State<_LinkForm> {
  final url = TextEditingController();
  LinkKind? hint;
  @override
  void dispose() {
    url.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext c) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      TextField(
        controller: url,
        autocorrect: false,
        enableSuggestions: false,
        decoration: InputDecoration(
          labelText: 'Share link',
          border: OutlineInputBorder(),
        ),
      ),
      Wrap(
        spacing: c.tokens.spaceS,
        children: [
          for (final v in [null, LinkKind.song, LinkKind.playlist])
            ChoiceChip(
              label: Text(v?.name ?? 'Auto'),
              selected: hint == v,
              onSelected: (_) => setState(() => hint = v),
            ),
        ],
      ),
      FilledButton(
        onPressed: () async {
          if (await send(
                c,
                widget.l.cmd.previewImport(
                  commandId: widget.l.id,
                  link: url.text,
                  kindHint: hint,
                ),
              ) &&
              mounted)
            url.clear();
        },
        child: const Text('Preview import'),
      ),
    ],
  );
}
