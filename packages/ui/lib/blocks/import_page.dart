part of '../ui.dart';

Widget importPage(BuildContext c, Luma l) =>
    !l.supports(UiCapability.importLink)
    ? const Center(child: Text('Import from link · Coming later'))
    : ListView(
        padding: EdgeInsets.all(c.tokens.spaceL),
        children: [
          top(c, 'Import from link'),
          c.gap,
          Text(
            'Paste a public song or playlist link. Preview before adding. Audio stays online until you choose Download.',
            style: c.detail,
          ),
          c.gap,
          _LinkForm(l),
          c.gap,
          watch(
            l.api.importPreview,
            (p) => p == null
                ? Text(
                    'Spotify playlist import · Coming later',
                    style: c.detail,
                  )
                : _Review(key: ValueKey(p.previewId), l: l, p: p),
          ),
        ],
      );
