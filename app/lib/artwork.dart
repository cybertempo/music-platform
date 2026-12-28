import 'dart:io';

import 'package:app_api/app_api.dart';
import 'package:cached_network_image/cached_network_image.dart';
import 'package:flutter_cache_manager/flutter_cache_manager.dart';
import 'package:material_ui/material_ui.dart';

import 'api/value.dart';
import 'cover_size.dart';

/// Draws artwork for the Luma screens: `https://` from the network, kept on disk so a
/// cover is downloaded once; `file://` from disk (local music, saved songs).
///
/// Each cover is fetched at the size it is drawn, in the screen's real pixels, so it is
/// sharp in the player without lists downloading full-size pictures.
class Covers {
  Covers(this._savingData, {BaseCacheManager? cache})
    : _cache =
          cache ?? CacheManager(Config('covers', maxNrOfCacheObjects: 1000));

  /// Whether data saver is active: covers come at about half the resolution.
  final bool Function() _savingData;
  final BaseCacheManager _cache;

  Widget draw(ArtworkHandle? handle) {
    const placeholder = _NoCover();
    if (handle is! UrlArt) return placeholder;
    final uri = Uri.tryParse(handle.url);
    if (uri == null) return placeholder;
    final Widget image = switch (uri.scheme) {
      'https' => LayoutBuilder(
        builder: (c, box) => _network(
          handle.url,
          coverPx(
            box.biggest.shortestSide * MediaQuery.devicePixelRatioOf(c),
            savingData: _savingData(),
          ),
        ),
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

  /// While a big cover loads, or if it can't, the list-sized one shows: it is usually
  /// on disk already.
  Widget _network(String url, int px) {
    final sized = resizedCover(url, px);
    final small = resizedCover(url, listCoverPx);
    final meanwhile = px > listCoverPx && small != sized
        ? _network(url, listCoverPx)
        : const _NoCover();
    return CachedNetworkImage(
      imageUrl: sized,
      cacheManager: _cache,
      fit: BoxFit.cover,
      width: double.infinity,
      height: double.infinity,
      fadeInDuration: const Duration(milliseconds: 150),
      fadeOutDuration: Duration.zero,
      placeholder: (_, _) => meanwhile,
      errorWidget: (_, _, _) => meanwhile,
    );
  }
}

class _NoCover extends StatelessWidget {
  const _NoCover();

  @override
  Widget build(BuildContext c) => ColoredBox(
    color: Theme.of(c).colorScheme.surfaceContainer,
    child: Icon(
      Icons.music_note,
      color: Theme.of(c).colorScheme.onSurfaceVariant,
    ),
  );
}
