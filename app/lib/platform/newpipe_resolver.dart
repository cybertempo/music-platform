import 'dart:io';

import 'package:flutter/services.dart';

import '../src/rust/api/host.dart';

/// Connects the engine's `newpipe` resolver to NewPipeExtractor, which runs in
/// the Android side of the app (NewPipeChannel.kt). Other platforms use their
/// own resolvers, so this does nothing there.
class NewPipeResolver {
  static const channel = MethodChannel('dev.cybertempo.xendale/newpipe');

  /// Registers with the engine. Safe to call again after a hot restart.
  static Future<void> attach() async {
    if (!Platform.isAndroid) return;
    await setHostResolver(
      version: await version(),
      callback: resolve,
      fetch: fetchOverMobile,
    );
  }

  /// The version is only for reports. Not knowing it mustn't keep the resolver from the
  /// engine: each lookup asks the Android side again.
  static Future<String> version() async {
    try {
      return await channel.invokeMethod<String>('version') ?? 'newpipe';
    } on PlatformException {
      return 'newpipe';
    } on MissingPluginException {
      return 'newpipe';
    }
  }

  static Future<HostResolveReplyDto> resolve(HostResolveRequestDto req) async {
    try {
      final reply = await channel.invokeMapMethod<String, Object?>('resolve', {
        'id': req.localId,
        'codecs': [for (final c in req.preferredCodecs) c.name],
        'maxKbps': req.maxBitrateKbps,
        'overMobile': req.overMobile,
      });
      return replyFromMap(reply);
    } on PlatformException catch (e) {
      return failed(HostFailureDto.other, 'platform: ${e.code}');
    } on MissingPluginException {
      return failed(HostFailureDto.other, 'NewPipe channel missing');
    }
  }
}

/// Bytes of a stream that was looked up over mobile data.
Future<HostFetchReplyDto> fetchOverMobile(HostFetchRequestDto req) async {
  HostFetchReplyDto failed(HostFailureDto f, String message) =>
      HostFetchReplyDto.failed(failure: f, message: message);
  try {
    final m = await NewPipeResolver.channel.invokeMapMethod<String, Object?>(
      'fetchOverMobile',
      {
        'url': req.url,
        'headers': {for (final (name, value) in req.headers) name: value},
        'start': req.start,
        'end': req.end,
      },
    );
    final bytes = m?['bytes'];
    if (m?['ok'] == true && bytes is Uint8List) {
      return HostFetchReplyDto.ok(bytes);
    }
    return failed(
      _failures[m?['failure']] ?? HostFailureDto.other,
      (m?['message'] as String?) ?? '',
    );
  } on PlatformException catch (e) {
    return failed(HostFailureDto.other, 'platform: ${e.code}');
  } on MissingPluginException {
    return failed(HostFailureDto.other, 'NewPipe channel missing');
  }
}

HostResolveReplyDto failed(HostFailureDto f, String message) =>
    HostResolveReplyDto.failed(failure: f, message: message);

/// Turns the channel's map into the typed reply. Anything malformed becomes a
/// failure instead of a crash, so the engine can fall back.
HostResolveReplyDto replyFromMap(Map<String, Object?>? m) {
  if (m == null) return failed(HostFailureDto.other, 'empty reply');
  if (m['ok'] != true) {
    return failed(
      _failures[m['failure']] ?? HostFailureDto.other,
      (m['message'] as String?) ?? '',
    );
  }
  final url = m['url'];
  final codec = _codecs[m['codec']];
  if (url is! String || codec == null) {
    return failed(HostFailureDto.other, 'malformed stream reply');
  }
  final headers = (m['headers'] as Map?) ?? const {};
  return HostResolveReplyDto.ok(
    HostStreamDto(
      url: url,
      headers: [
        for (final e in headers.entries) (e.key.toString(), e.value.toString()),
      ],
      codec: codec,
      container: _containers[m['container']] ?? HostContainerDto.other,
      bitrateKbps: _int(m['bitrateKbps']),
      contentLength: _big(m['contentLength']),
      expiresAtUnixMs: _big(m['expiresAtUnixMs']),
      chunkBytes: _big(m['chunkBytes']),
      resolvedBy: (m['resolvedBy'] as String?) ?? 'newpipe',
    ),
  );
}

int? _int(Object? v) => v is int ? v : null;
BigInt? _big(Object? v) => v is int ? BigInt.from(v) : null;

const _codecs = {
  'opus': HostCodecDto.opus,
  'aac': HostCodecDto.aac,
  'mp3': HostCodecDto.mp3,
  'vorbis': HostCodecDto.vorbis,
};

const _containers = {
  'webm': HostContainerDto.webm,
  'm4a': HostContainerDto.m4A,
  'ogg': HostContainerDto.ogg,
  'mp3': HostContainerDto.mp3,
};

const _failures = {
  'network': HostFailureDto.network,
  'offline': HostFailureDto.offline,
  'rate_limited': HostFailureDto.rateLimited,
  'blocked_by_provider': HostFailureDto.blockedByProvider,
  'not_found': HostFailureDto.notFound,
  'age_restricted': HostFailureDto.ageRestricted,
  'region_blocked': HostFailureDto.regionBlocked,
  'private_or_removed': HostFailureDto.privateOrRemoved,
  'premium_only': HostFailureDto.premiumOnly,
  'extractor_outdated': HostFailureDto.extractorOutdated,
  'no_audio': HostFailureDto.noAudio,
  'other': HostFailureDto.other,
};
