part of '../ui.dart';

const _momentShort = 'Moment';
const _momentName = '$_momentShort mode';
const _waitingForSong = 'Play a song to set the moment';

String _momentTitle(Moment m) =>
    m.text ??
    (m.picks.isEmpty
        ? _waitingForSong
        : "Like ${m.picks.map((p) => p.title).join(', ')}");

// A replacement start hides the previous status, even after its sheet closes.
final _replacingMoment = Expando<bool>();
bool _returnsToMusic(Luma l) {
  final status = l.api.moment.current.status;
  return status == MomentStatus.on ||
      (status == MomentStatus.starting && _replacingMoment[l.api] == true);
}

String? _momentReason(ErrorCode? code) => switch (code) {
  null || ErrorCode.cancelled => null,
  ErrorCode.invalid => 'Add a mood, a style, a language or an artist',
  ErrorCode.not_found => 'No songs found for this moment.',
  _ => _homeReason(code),
};

Future<bool> _endMoment(BuildContext c, Luma l) async {
  final returning = _returnsToMusic(l);
  final result = await l.cmd.stopMoment(commandId: l.id);
  if (!c.mounted) return false;
  if (result is Rejected) {
    if (result.reason != ErrorCode.cancelled)
      notice(c, _homeReason(result.reason));
    return false;
  }
  if (returning) notice(c, 'Back to your music');
  return true;
}

Widget _momentControl(
  BuildContext c,
  Luma l, {
  bool mini = false,
  bool home = false,
}) => watch(l.api.moment, (m) {
  final active = m.status == MomentStatus.on;
  final starting = m.status == MomentStatus.starting;
  if (m.status == MomentStatus.unavailable || (mini && !active && !starting))
    return const SizedBox.shrink();
  void show() => _sheet(c, l.block(Slot.moment));
  final stop = starting ? 'Cancel $_momentName' : 'Stop $_momentName';
  if (home)
    return Padding(
      padding: EdgeInsets.symmetric(
        horizontal: c.tokens.pageInset,
        vertical: c.tokens.spaceS,
      ),
      child: Material(
        color: active ? c.colors.primaryContainer : c.colors.surfaceContainer,
        borderRadius: BorderRadius.circular(c.tokens.radiusL),
        child: ListTile(
          contentPadding: EdgeInsets.symmetric(horizontal: c.tokens.spaceL),
          leading: Icon(Icons.auto_awesome, color: c.colors.primary),
          title: const Text(_momentName),
          subtitle: active
              ? Text(
                  _momentTitle(m),
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                )
              : starting
              ? const Text('Starting…')
              : null,
          trailing: active || starting
              ? action(stop, Icons.close, () => _endMoment(c, l))
              : const Icon(Icons.chevron_right),
          onTap: show,
        ),
      ),
    );
  if (active || starting)
    return Tooltip(
      message: '$stop · ${starting ? 'Starting…' : _momentTitle(m)}',
      child: Semantics(
        label: stop,
        child: SizedBox(
          height: 48,
          width: mini ? 86 : 104,
          child: FilledButton(
            style: FilledButton.styleFrom(
              padding: const EdgeInsets.symmetric(horizontal: 8),
            ),
            onPressed: () => _endMoment(c, l),
            child: FittedBox(
              fit: BoxFit.scaleDown,
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(
                    starting
                        ? 'Starting…'
                        : mini
                        ? _momentShort
                        : _momentName,
                  ),
                  const SizedBox(width: 4),
                  const Icon(Icons.close, size: 16),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  return action(_momentName, Icons.auto_awesome_outlined, show);
});

Widget momentPage(BuildContext c, Luma l) => _MomentSheet(l);

class _MomentSheet extends StatefulWidget {
  const _MomentSheet(this.l);
  final Luma l;
  @override
  State<_MomentSheet> createState() => _MomentSheetState();
}

class _MomentSheetState extends State<_MomentSheet> {
  Luma get l => widget.l;
  final text = TextEditingController();
  final scroll = ScrollController();
  final chosen = <String>{};
  bool busy = false, stopping = false;
  int generation = 0;
  String? failure;
  @override
  void initState() {
    super.initState();
    failure = _momentReason(l.api.moment.current.error);
  }

  @override
  void dispose() {
    scroll.dispose();
    text.dispose();
    super.dispose();
  }

  void preview(String value) {
    setState(() => failure = null);
    l.cmd.previewMoment(commandId: l.id, text: value);
  }

  Future<void> start([List<String>? ids]) async {
    if (busy) return;
    final token = ++generation;
    // The active summary disappears while starting. Keep Cancel in reach.
    if (scroll.hasClients) scroll.jumpTo(0);
    final messenger =
        ScaffoldMessenger.maybeOf(Navigator.of(context).context) ??
        ScaffoldMessenger.of(context);
    _replacingMoment[l.api] = l.api.moment.current.status == MomentStatus.on;
    setState(() {
      busy = true;
      failure = null;
    });
    final reply = await (ids == null
        ? l.cmd.startMoment(commandId: l.id, text: text.text.trim())
        : l.cmd.startMomentFromSongs(commandId: l.id, trackIds: ids));
    if (generation != token) return;
    final message = reply is Rejected ? _momentReason(reply.reason) : null;
    if (!mounted || ModalRoute.isCurrentOf(context) == false) {
      if (message != null && messenger.mounted)
        messenger.showSnackBar(SnackBar(content: Text(message)));
      if (mounted) setState(() => busy = false);
      return;
    }
    setState(() {
      busy = false;
      failure = message;
    });
    if (reply is Rejected) return;
    close(ids != null && ids.isEmpty ? _waitingForSong : null);
  }

  void close(String? message) {
    final nav = Navigator.of(context);
    final scaffold = ScaffoldMessenger.maybeOf(nav.context);
    if (ModalRoute.isCurrentOf(context) == true && nav.canPop()) nav.pop();
    if (message != null) {
      final messenger = scaffold ?? ScaffoldMessenger.of(context);
      messenger.showSnackBar(SnackBar(content: Text(message)));
    }
  }

  Future<void> stop() async {
    if (stopping) return;
    final returning = _returnsToMusic(l);
    setState(() => stopping = true);
    final reply = await l.cmd.stopMoment(commandId: l.id);
    if (!mounted) return;
    setState(() => stopping = false);
    if (reply is Rejected) {
      if (reply.reason != ErrorCode.cancelled)
        setState(() => failure = _homeReason(reply.reason));
      return;
    }
    generation++;
    setState(() => busy = false);
    if (returning) close('Back to your music');
  }

  Widget tags(List<String> labels) => Wrap(
    spacing: 8,
    children: [for (final label in labels) Chip(label: Text(label))],
  );

  @override
  Widget build(BuildContext c) => watch(l.api.moment, (m) {
    if (m.status == MomentStatus.unavailable) return const SizedBox.shrink();
    final starting = busy || m.status == MomentStatus.starting;
    final active = m.status == MomentStatus.on;
    final empty = text.text.trim().isEmpty;
    return ListView(
      controller: scroll,
      padding: _pagePadding(c),
      children: [
        top(c, _momentName),
        if (active) ...[
          _sectionHeading(c, _momentTitle(m)),
          if (m.understood.isNotEmpty) tags(m.understood),
          if (m.loose)
            Text(
              'Nothing matched exactly, so these are close',
              style: c.detail,
            ),
          if (m.text == null && m.picks.isNotEmpty)
            tags([for (final song in m.picks) song.title]),
          if (!starting)
            OutlinedButton(
              onPressed: stopping ? null : stop,
              child: const Text('Stop $_momentName'),
            ),
          const SizedBox(height: LumaTokens.sectionGap),
        ],
        TextField(
          controller: text,
          enabled: !starting,
          onChanged: preview,
          textInputAction: TextInputAction.done,
          minLines: 1,
          maxLines: 3,
          decoration: InputDecoration(
            labelText: "What's the moment?",
            border: OutlineInputBorder(
              borderRadius: BorderRadius.circular(c.tokens.searchRadius),
            ),
            focusedBorder: OutlineInputBorder(
              borderRadius: BorderRadius.circular(c.tokens.searchRadius),
              borderSide: BorderSide(color: c.colors.primary, width: 2),
            ),
          ),
        ),
        c.gap,
        if (!empty && m.preview.isNotEmpty) tags(m.preview),
        if (failure != null || (!empty && m.preview.isEmpty && !starting))
          Semantics(
            liveRegion: true,
            child: Text(
              failure ?? 'Add a mood, a style, a language or an artist',
              style: c.detail,
            ),
          ),
        FilledButton(
          onPressed: starting || empty ? null : () => start(),
          child: Text(starting ? 'Starting…' : 'Play'),
        ),
        if (starting)
          TextButton(
            onPressed: stopping ? null : stop,
            child: const Text('Cancel'),
          ),
        const SizedBox(height: LumaTokens.sectionGap),
        _sectionHeading(c, 'Examples'),
        Wrap(
          spacing: 8,
          children: [
            for (final example in m.examples)
              ActionChip(
                label: Text(example),
                onPressed: starting
                    ? null
                    : () {
                        text.text = example;
                        preview(example);
                        start();
                      },
              ),
          ],
        ),
        const SizedBox(height: LumaTokens.sectionGap),
        _sectionHeading(c, 'Or start with songs'),
        watch(
          l.api.playback,
          (p) => p.track == null || p.status != Status.playing
              ? const SizedBox.shrink()
              : ListTile(
                  leading: const Icon(Icons.music_note),
                  title: const Text('Like this song'),
                  onTap: starting ? null : () => start([p.track!.trackId]),
                ),
        ),
        ListTile(
          leading: const Icon(Icons.playlist_add),
          title: const Text("I'll pick the first songs"),
          onTap: starting ? null : () => start([]),
        ),
        watch(
          l.api.queue,
          (q) => q.entries.length < 2
              ? const SizedBox.shrink()
              : ListTile(
                  leading: const Icon(Icons.checklist),
                  title: const Text('Choose from queue'),
                  onTap: starting ? null : pick,
                ),
        ),
        const SizedBox(height: LumaTokens.sectionGap),
        Text(
          "Songs played in a moment don't change your recommendations.",
          style: c.detail,
        ),
      ],
    );
  });

  Future<void> pick() async {
    final ids = await showDialog<List<String>>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, update) => watch(l.api.queue, (q) {
          final tracks = {for (final e in q.entries) e.track.trackId: e.track};
          final selected = chosen.where(tracks.containsKey).toList();
          return AlertDialog(
            title: const Text('Choose up to 5 songs'),
            content: SizedBox(
              width: 400,
              height: MediaQuery.sizeOf(ctx).height * .45,
              child: ListView.builder(
                itemCount: q.entries.length,
                itemBuilder: (_, i) {
                  final song = q.entries[i].track;
                  final id = song.trackId;
                  return CheckboxListTile(
                    title: Text(song.title),
                    value: chosen.contains(id),
                    onChanged: !chosen.contains(id) && selected.length >= 5
                        ? null
                        : (v) => update(() {
                            if (v == true) {
                              chosen.add(id);
                            } else {
                              chosen.remove(id);
                            }
                          }),
                  );
                },
              ),
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.pop(ctx),
                child: const Text('Cancel'),
              ),
              FilledButton(
                onPressed: selected.isEmpty
                    ? null
                    : () => Navigator.pop(ctx, selected),
                child: const Text('Start a moment'),
              ),
            ],
          );
        }),
      ),
    );
    if (mounted && ids != null) start(ids);
  }
}
