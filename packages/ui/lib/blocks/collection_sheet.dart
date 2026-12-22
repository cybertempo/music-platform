part of '../ui.dart';

void _openResult(BuildContext c, Luma l, MediaItem item) {
  final id = item.id;
  if (item.kind == MediaKind.track) {
    send(c, l.cmd.play(commandId: l.id, trackId: item.track?.trackId ?? id));
    return;
  }
  // Start once per tap. Rebuilds and the route animation reuse this future.
  final request = switch (item.kind) {
    MediaKind.artist => l.cmd.openArtist(commandId: l.id, artistId: id),
    MediaKind.album => l.cmd.openAlbum(commandId: l.id, albumId: id),
    MediaKind.playlist => l.cmd.openPlaylist(commandId: l.id, playlistId: id),
    MediaKind.track => throw StateError('Tracks play directly'),
  };
  _sheet(
    c,
    FutureBuilder<Reply>(
      future: request,
      builder: (ctx, snapshot) {
        final reply = snapshot.data;
        if (snapshot.hasError || reply is Rejected) {
          final code = reply is Rejected ? reply.reason : ErrorCode.internal;
          return Center(
            child: SingleChildScrollView(
              padding: EdgeInsets.all(ctx.tokens.spaceL),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(item.title, style: ctx.headline),
                  ctx.gap,
                  Semantics(
                    liveRegion: true,
                    child: Text(explain(code), textAlign: TextAlign.center),
                  ),
                  ctx.gap,
                  TextButton(
                    onPressed: () => Navigator.pop(ctx),
                    child: const Text('Close'),
                  ),
                ],
              ),
            ),
          );
        }
        if (reply == null) return _loadingCollection(item.title);
        return switch (item.kind) {
          MediaKind.artist => artistPane(l, id),
          MediaKind.album => albumPane(l, id),
          MediaKind.playlist => playlistPane(l, id),
          MediaKind.track => const SizedBox.shrink(),
        };
      },
    ),
  );
}

Widget _loadingCollection(String title) =>
    Center(child: CircularProgressIndicator(semanticsLabel: 'Loading $title'));
