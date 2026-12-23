import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// The version this build was released as, from the release workflow
/// (`--dart-define=APP_VERSION=1.2.3`). Test builds have none and don't update
/// themselves, because their signing key can't replace a release.
const releaseVersion = String.fromEnvironment('APP_VERSION');

/// Where releases are published (free GitHub Releases, no account needed to read).
final releasesUrl = Uri.parse(
  'https://api.github.com/repos/cybertempo/music-platform/releases?per_page=20',
);

/// What the contract's `appUpdate` read shows.
typedef UpdateView = ({
  String currentVersion,
  String channel,
  String? availableVersion,
  String? notes,
  String state,
  String? reason,
});

/// A release version: `1.4.0`, or `1.5.0-beta.2` on the beta channel.
@immutable
class Version implements Comparable<Version> {
  const Version(this.major, this.minor, this.patch, [this.pre = const []]);

  final int major, minor, patch;

  /// Pre-release parts (`beta`, `2`); empty for a stable release.
  final List<String> pre;

  bool get isPrerelease => pre.isNotEmpty;

  static final _pattern = RegExp(
    r'^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$',
  );

  /// Null when [text] isn't a version (so odd tags are skipped, not fatal).
  static Version? tryParse(String text) {
    final m = _pattern.firstMatch(text.trim());
    if (m == null) return null;
    return Version(
      int.parse(m[1]!),
      int.parse(m[2]!),
      int.parse(m[3]!),
      m[4]?.split('.') ?? const [],
    );
  }

  @override
  int compareTo(Version o) {
    for (final (a, b) in [
      (major, o.major),
      (minor, o.minor),
      (patch, o.patch),
    ]) {
      if (a != b) return a.compareTo(b);
    }
    // Semantic versioning: a pre-release sorts before its release.
    if (pre.isEmpty || o.pre.isEmpty) {
      return (pre.isEmpty ? 1 : 0) - (o.pre.isEmpty ? 1 : 0);
    }
    for (var i = 0; i < pre.length && i < o.pre.length; i++) {
      final a = int.tryParse(pre[i]), b = int.tryParse(o.pre[i]);
      final c = a != null && b != null
          ? a.compareTo(b)
          : a != null
          ? -1
          : b != null
          ? 1
          : pre[i].compareTo(o.pre[i]);
      if (c != 0) return c;
    }
    return pre.length.compareTo(o.pre.length);
  }

  bool operator >(Version o) => compareTo(o) > 0;

  @override
  bool operator ==(Object other) => other is Version && compareTo(other) == 0;

  @override
  int get hashCode => Object.hash(major, minor, patch, pre.join('.'));

  @override
  String toString() =>
      '$major.$minor.$patch${pre.isEmpty ? '' : '-${pre.join('.')}'}';
}

/// One published release that this device can install.
typedef Release = ({
  Version version,
  String notes,
  Uri page,
  Uri? download,
  Uri? checksum,
});

/// Which file a platform installs, by name suffix.
String? assetSuffix(TargetPlatform p) => switch (p) {
  TargetPlatform.android => '-android.apk',
  TargetPlatform.macOS => '-macos.zip',
  TargetPlatform.windows => '-windows.zip',
  _ => null,
};

/// The newest release for [channel] (`stable`, or `beta`, which also takes
/// stable ones) from the GitHub releases list, or null when there's none.
Release? pickRelease(Object? json, String channel, TargetPlatform platform) {
  if (json is! List) return null;
  final suffix = assetSuffix(platform);
  Release? best;
  for (final r in json.whereType<Map<String, dynamic>>()) {
    if (r['draft'] == true) continue;
    final v = Version.tryParse('${r['tag_name'] ?? ''}');
    if (v == null) continue;
    final pre = r['prerelease'] == true || v.isPrerelease;
    if (pre && channel != 'beta') continue;
    if (best != null && !(v > best.version)) continue;
    Uri? asset(String end) {
      for (final a
          in (r['assets'] as List? ?? const [])
              .whereType<Map<String, dynamic>>()) {
        final name = '${a['name'] ?? ''}';
        final url = Uri.tryParse('${a['browser_download_url'] ?? ''}');
        if (name.endsWith(end) && url != null && url.scheme == 'https') {
          return url;
        }
      }
      return null;
    }

    final page = Uri.tryParse('${r['html_url'] ?? ''}');
    if (page == null || page.scheme != 'https') continue;
    best = (
      version: v,
      notes: '${r['body'] ?? ''}'.trim(),
      page: page,
      download: suffix == null ? null : asset(suffix),
      checksum: suffix == null ? null : asset('$suffix.sha256'),
    );
  }
  return best;
}

/// Everything the updater does outside Dart, so tests can replace it.
abstract interface class UpdateHost {
  Future<String> getText(Uri url);

  /// Saves [url] to [to], reporting received and total bytes (total -1 if unknown).
  Future<void> download(Uri url, File to, void Function(int, int) progress);

  /// Android: hands [apk] to the system installer. "started" or "needs_permission".
  Future<String> install(File apk);

  /// Desktop: opens [url] in the browser, where the user downloads the new version.
  Future<void> openInBrowser(Uri url);
}

/// Checks GitHub Releases for a newer version and installs it.
///
/// Only the version list is fetched automatically (once per launch and on
/// "Check for updates"); nothing is downloaded until the user taps Update. An
/// Android update is checked against its published SHA-256 before the
/// installer sees it, and Android itself refuses one signed with another key.
class Updater {
  Updater({
    required this.host,
    required this.platform,
    required this.cacheDir,
    required this.publish,
    this.current = releaseVersion,
    this.channel = 'stable',
  });

  final UpdateHost host;
  final TargetPlatform platform;
  final Directory cacheDir;
  final void Function(UpdateView) publish;
  final String current;
  String channel;

  Release? _available;
  bool _busy = false;
  late UpdateView view = _initial();

  UpdateView _initial() => Version.tryParse(current) == null
      ? _view('unsupported', reason: 'Test builds don\'t update themselves.')
      : assetSuffix(platform) == null
      ? _view('unsupported', reason: 'Updates aren\'t offered on this system.')
      : _view('up_to_date');

  bool get supported => view.state != 'unsupported';

  UpdateView _view(String state, {String? reason}) => (
    currentVersion: current.isEmpty ? 'test build' : current,
    channel: channel,
    availableVersion: _available?.version.toString(),
    notes: _available?.notes,
    state: state,
    reason: reason,
  );

  void _set(String state, {String? reason}) =>
      publish(view = _view(state, reason: reason));

  Future<void> setChannel(String value) async {
    if (value != 'stable' && value != 'beta') {
      throw ArgumentError.value(value, 'channel', 'stable or beta');
    }
    channel = value;
    _available = null;
    if (!supported) return _set('unsupported', reason: view.reason);
    await check();
  }

  /// Looks for a newer release. Failures show as state `failed` with a reason.
  Future<void> check() async {
    if (!supported || _busy) return;
    _busy = true;
    try {
      final json = jsonDecode(await host.getText(releasesUrl));
      final best = pickRelease(json, channel, platform);
      final mine = Version.tryParse(current)!;
      _available = best != null && best.version > mine ? best : null;
      _set(_available == null ? 'up_to_date' : 'available');
    } on Object catch (e) {
      _set('failed', reason: 'Couldn\'t check for updates: ${_short(e)}');
    } finally {
      _busy = false;
    }
  }

  /// Installs the available update: Android downloads, verifies and opens the
  /// installer; desktop opens the release page.
  Future<void> open() async {
    final r = _available;
    if (r == null || _busy) return;
    if (platform != TargetPlatform.android) {
      await host.openInBrowser(r.page);
      return;
    }
    final url = r.download, sum = r.checksum;
    if (url == null || sum == null) {
      return _set('failed', reason: 'This release has no Android app yet.');
    }
    _busy = true;
    try {
      _set('downloading');
      final expected = (await host.getText(sum)).trim().split(RegExp(r'\s+'));
      final dir = Directory('${cacheDir.path}/updates');
      if (dir.existsSync()) dir.deleteSync(recursive: true);
      dir.createSync(recursive: true);
      final apk = File('${dir.path}/update-${r.version}.apk');
      await host.download(url, apk, (_, _) {});
      final actual = sha256.convert(await apk.readAsBytes()).toString();
      if (expected.isEmpty || expected.first.toLowerCase() != actual) {
        apk.deleteSync();
        return _set(
          'failed',
          reason:
              'The download didn\'t match the release. Nothing was installed.',
        );
      }
      _set('ready');
      final outcome = await host.install(apk);
      if (outcome == 'needs_permission') {
        _set(
          'ready',
          reason: 'Allow "Install unknown apps" for this app, then tap Update again.',
        );
      }
    } on Object catch (e) {
      _set('failed', reason: 'Update failed: ${_short(e)}');
    } finally {
      _busy = false;
    }
  }

  static String _short(Object e) {
    final s = e is HttpException ? e.message : '$e';
    return s.length > 120 ? '${s.substring(0, 120)}…' : s;
  }
}

/// The real host: HTTPS via dart:io, the installer through a platform channel.
class IoUpdateHost implements UpdateHost {
  IoUpdateHost({HttpClient? client})
    : _client = client ?? (HttpClient()..userAgent = 'Xendale-updater');

  final HttpClient _client;
  static const _channel = MethodChannel('dev.cybertempo.xendale/update');
  static const _timeout = Duration(seconds: 20);

  Future<HttpClientResponse> _get(Uri url) async {
    if (url.scheme != 'https') throw ArgumentError('HTTPS only: $url');
    final req = await _client.getUrl(url).timeout(_timeout);
    req.headers.set(HttpHeaders.acceptHeader, 'application/vnd.github+json');
    final res = await req.close().timeout(_timeout);
    if (res.statusCode != 200) {
      await res.drain<void>();
      throw HttpException('HTTP ${res.statusCode}', uri: url);
    }
    return res;
  }

  @override
  Future<String> getText(Uri url) async =>
      (await _get(url)).transform(utf8.decoder).join();

  @override
  Future<void> download(
    Uri url,
    File to,
    void Function(int, int) progress,
  ) async {
    final res = await _get(url);
    final sink = to.openWrite();
    var got = 0;
    try {
      await for (final chunk in res.timeout(_timeout)) {
        sink.add(chunk);
        got += chunk.length;
        progress(got, res.contentLength);
      }
    } finally {
      await sink.close();
    }
  }

  @override
  Future<String> install(File apk) async =>
      await _channel.invokeMethod<String>('install', {'path': apk.path}) ??
      'started';

  @override
  Future<void> openInBrowser(Uri url) async {
    if (url.scheme != 'https') throw ArgumentError('HTTPS only: $url');
    final (cmd, args) = Platform.isMacOS
        ? ('open', [url.toString()])
        : Platform.isWindows
        ? ('explorer.exe', [url.toString()])
        : ('xdg-open', [url.toString()]);
    await Process.run(cmd, args);
  }
}
