part of '../ui.dart';

class _Review extends StatelessWidget {
  const _Review({super.key, required this.l, required this.p});
  final Luma l;
  final ImportPreview p;
  @override
  Widget build(BuildContext c) {
    String name = p.suggestedLocalName;
    return Form(
      child: Builder(
        builder: (ctx) => Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text('${p.source} · ${p.itemCount} items', style: c.detail),
            TextFormField(
              initialValue: name,
              decoration: InputDecoration(labelText: 'Library name'),
              onSaved: (v) => name = v ?? '',
            ),
            FilledButton.tonal(
              onPressed: () async {
                Form.of(ctx).save();
                if (await send(
                      ctx,
                      l.cmd.addImportToLibrary(
                        commandId: l.id,
                        previewId: p.previewId,
                        localName: name,
                      ),
                    ) &&
                    c.mounted)
                  _open(c, Slot.library);
              },
              child: const Text('Add to Library'),
            ),
            for (final r in p.rows)
              songRow(
                c,
                l,
                r.track,
                menu: false,
                extra:
                    r.reason ??
                    (r.duplicate ? 'Already in library' : 'Available'),
              ),
          ],
        ),
      ),
    );
  }
}
