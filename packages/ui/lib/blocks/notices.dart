part of '../ui.dart';

Widget _notices(Luma l) => Builder(
  builder: (c) => watch(l.api.notices, (items) {
    if (items.isEmpty) return const SizedBox.shrink();
    return SafeArea(
      top: false,
      child: ConstrainedBox(
        constraints: BoxConstraints(
          maxHeight: MediaQuery.sizeOf(c).height * .35,
        ),
        child: SingleChildScrollView(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              for (final n in items)
                _NoticeRow(l, n, key: ValueKey(n.noticeId)),
            ],
          ),
        ),
      ),
    );
  }),
);

class _NoticeRow extends StatefulWidget {
  const _NoticeRow(this.l, this.notice, {super.key});
  final Luma l;
  final Notice notice;
  @override
  State<_NoticeRow> createState() => _NoticeRowState();
}

class _NoticeRowState extends State<_NoticeRow> {
  VoidCallback? cancel;
  @override
  void initState() {
    super.initState();
    final end = widget.notice.expiresAt;
    if (end > 0) {
      final delay = end - DateTime.now().millisecondsSinceEpoch;
      cancel =
          Stream<int>.periodic(
            Duration(milliseconds: delay < 1 ? 1 : delay),
            (i) => i,
          ).take(1).listen((_) {
            if (mounted) dismiss();
          }).cancel;
    }
  }

  void dismiss() => widget.l.cmd.dismiss(
    commandId: widget.l.id,
    noticeId: widget.notice.noticeId,
  );
  @override
  void dispose() {
    cancel?.call();
    super.dispose();
  }

  @override
  Widget build(BuildContext c) {
    final n = widget.notice, l = widget.l;
    return Material(
      color: c.colors.surfaceContainer,
      child: Padding(
        padding: _pagePadding(c),
        child: Row(
          children: [
            Expanded(
              child: Semantics(
                liveRegion: true,
                child: Text(
                  n.textCode,
                  maxLines: 3,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
            ),
            if (n.kind == 'undo')
              TextButton(
                onPressed: () =>
                    send(c, l.cmd.undo(commandId: l.id, noticeId: n.noticeId)),
                child: const Text('Undo'),
              ),
            action('Dismiss', Icons.close, dismiss),
          ],
        ),
      ),
    );
  }
}
