part of '../ui.dart';

String _length(int ms) {
  final hours = ms ~/ 3600000;
  if (hours == 0) return timeLabel(ms);
  final minutes = (ms ~/ 60000 % 60).toString().padLeft(2, '0');
  final seconds = (ms ~/ 1000 % 60).toString().padLeft(2, '0');
  return '$hours:$minutes:$seconds';
}

Widget _collectionHeader(
  BuildContext c,
  Luma l, {
  required ArtworkHandle? art,
  required String title,
  required String subtitle,
  String? romanized,
  IconData fallback = Icons.album_outlined,
  void Function(bool)? play,
}) {
  final t = c.tokens;
  return Padding(
    padding: EdgeInsets.only(bottom: t.spaceL),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(t.radiusM),
              child: SizedBox.square(
                dimension: c.large ? t.thumbnail : t.largeArt,
                child: art == null
                    ? ColoredBox(
                        color: c.colors.surfaceContainer,
                        child: Icon(
                          fallback,
                          color: c.colors.primary,
                          size: t.brandIcon,
                        ),
                      )
                    : l.art(art),
              ),
            ),
            c.gap,
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Semantics(
                    header: true,
                    child: Text(title, style: c.headline),
                  ),
                  if (romanized != null)
                    Text(romanized, style: TextStyle(color: c.colors.primary)),
                  SizedBox(height: t.spaceXs),
                  Text(subtitle, style: c.detail),
                ],
              ),
            ),
          ],
        ),
        if (play != null) ...[
          c.gap,
          Wrap(
            spacing: t.spaceM,
            runSpacing: t.spaceS,
            children: [
              FilledButton.icon(
                onPressed: () => play(false),
                icon: const Icon(Icons.play_arrow_rounded),
                label: const Text('Play'),
              ),
              OutlinedButton.icon(
                onPressed: () => play(true),
                icon: const Icon(Icons.shuffle),
                label: const Text('Shuffle'),
              ),
            ],
          ),
        ],
      ],
    ),
  );
}
