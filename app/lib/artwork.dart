import 'dart:io';

import 'package:app_api/app_api.dart';
import 'package:material_ui/material_ui.dart';

import 'api/value.dart';

/// Draws artwork for the Luma screens: `https://` from the network (cached by
/// Flutter's image cache), `file://` from disk (local music, saved songs).
Widget artwork(ArtworkHandle? handle) {
  final placeholder = Builder(
    builder: (c) => ColoredBox(
      color: Theme.of(c).colorScheme.surfaceContainer,
      child: Icon(
        Icons.music_note,
        color: Theme.of(c).colorScheme.onSurfaceVariant,
      ),
    ),
  );
  if (handle is! UrlArt) return placeholder;
  final uri = Uri.tryParse(handle.url);
  if (uri == null) return placeholder;
  final Widget image = switch (uri.scheme) {
    'https' => Image.network(
      handle.url,
      fit: BoxFit.cover,
      errorBuilder: (_, _, _) => placeholder,
    ),
    'file' => Image.file(
      File(uri.toFilePath()),
      fit: BoxFit.cover,
      errorBuilder: (_, _, _) => placeholder,
    ),
    // Plain http is refused everywhere in the app.
    _ => placeholder,
  };
  return Semantics(excludeSemantics: true, child: image);
}
