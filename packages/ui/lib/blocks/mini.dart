part of '../ui.dart';

Widget mini(BuildContext c, Luma l) => watch(l.api.playback, (p) {
  final track = p.track;
  if (track == null) return const SizedBox.shrink();
  final error = p.status == Status.error;
  final busy = p.status == Status.loading || p.status == Status.buffering;
  final playing = p.status == Status.playing;
  final info = [
    ?track.romanizedTitle,
    ...track.artists.map((a) => a.name),
  ].join(' · ');
  return Material(
    color: c.colors.surfaceContainer,
    borderRadius: BorderRadius.circular(c.tokens.miniRadius),
    clipBehavior: Clip.antiAlias,
    child: SizedBox(
      height: LumaTokens.rowHeight,
      child: Stack(
        children: [
          Positioned.fill(
            child: Row(
              children: [
                Expanded(
                  child: InkWell(
                    onTap: () => _open(c, Slot.player),
                    child: Padding(
                      padding: EdgeInsets.only(left: c.tokens.spaceS),
                      child: Row(
                        children: [
                          _artwork(c, l, track, LumaTokens.miniCoverSize),
                          SizedBox(width: c.tokens.spaceM),
                          Expanded(
                            child: MediaQuery.withClampedTextScaling(
                              maxScaleFactor: 1.3,
                              child: error
                                  ? Semantics(
                                      liveRegion: true,
                                      child: Text(
                                        _failure(p),
                                        maxLines: 2,
                                        overflow: TextOverflow.ellipsis,
                                      ),
                                    )
                                  : Column(
                                      mainAxisAlignment:
                                          MainAxisAlignment.center,
                                      crossAxisAlignment:
                                          CrossAxisAlignment.start,
                                      children: [
                                        Text(
                                          track.title,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: const TextStyle(
                                            fontWeight: FontWeight.w800,
                                            fontSize: 15,
                                            height: 1.3,
                                          ),
                                        ),
                                        Text(
                                          info,
                                          maxLines: 1,
                                          overflow: TextOverflow.ellipsis,
                                          style: c.detail.copyWith(height: 1.3),
                                        ),
                                      ],
                                    ),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
                if (error)
                  action('Retry', Icons.refresh, () => _retry(c, l, p))
                else ...[
                  if (busy)
                    SizedBox.square(
                      dimension: 48,
                      child: Center(
                        child: SizedBox.square(
                          dimension: c.tokens.spinnerSize,
                          child: CircularProgressIndicator(
                            semanticsLabel: _displayLabel(p.status.name),
                            strokeWidth: c.tokens.spinnerStroke,
                          ),
                        ),
                      ),
                    )
                  else
                    action(
                      playing ? 'Pause' : 'Play',
                      playing ? Icons.pause : Icons.play_arrow,
                      () => send(
                        c,
                        playing
                            ? l.cmd.pause(commandId: l.id)
                            : l.cmd.resume(commandId: l.id),
                      ),
                    ),
                  action(
                    'Next',
                    Icons.skip_next,
                    () => send(c, l.cmd.next(commandId: l.id)),
                  ),
                ],
              ],
            ),
          ),
          Positioned(
            left: 0,
            right: 0,
            bottom: 0,
            child: _Position(p: p, l: l, compact: true),
          ),
        ],
      ),
    ),
  );
});
