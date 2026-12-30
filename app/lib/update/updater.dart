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

  /// Android: checks that [apk] is a newer version of this app from the same maker, and
  /// hands it to the system installer. "started", "needs_permission" or one of
  /// [installRefusals].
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

  /// The download that was checked last, kept so that installing it can be tried again
  /// without a network: after allowing installs, or after closing Android's dialog.
  ({Version version, String digest, File apk})? _staged;

  /// What is going on now, if anything. Another channel starts over, and whatever was
  /// going on is then out of date: it may not show or install anything any more.
  Object? _running;
  int _downloads = 0;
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
    _staged = null;
    _running = null;
    if (!supported) return _set('unsupported', reason: view.reason);
    await check();
  }

  /// Looks for a newer release. Failures show as state `failed` with a reason.
  Future<void> check() async {
    if (!supported || _running != null) return;
    final me = _running = Object();
    try {
      final json = jsonDecode(await host.getText(releasesUrl));
      if (me != _running) return;
      final best = pickRelease(json, channel, platform);
      final mine = Version.tryParse(current)!;
      _available = best != null && best.version > mine ? best : null;
      _set(_available == null ? 'up_to_date' : 'available');
    } on Object catch (e) {
      if (me != _running) return;
      _set('failed', reason: 'Couldn\'t check for updates: ${_short(e)}');
    } finally {
      if (me == _running) _running = null;
    }
  }

  /// Installs the available update: Android downloads, verifies and opens the
  /// installer; desktop opens the release page.
  Future<void> open() async {
    final r = _available;
    if (r == null || _running != null) return;
    if (platform != TargetPlatform.android) {
      await host.openInBrowser(r.page);
      return;
    }
    final me = _running = Object();
    try {
      final apk = await _stagedFor(r) ?? await _download(r, me);
      if (me != _running) return;
      _set('ready');
      final outcome = await host.install(apk);
      if (me != _running) return;
      final refused = installRefusals[outcome];
      if (outcome == 'needs_permission') {
        _set(
          'ready',
          reason: 'Allow "Install unknown apps" for this app, then tap Update again.',
        );
      } else if (refused != null) {
        _discard();
        _set('failed', reason: '$refused Nothing was installed.');
      }
    } on _NotUsable catch (e) {
      if (me == _running) _set('failed', reason: e.reason);
    } on Object catch (e) {
      if (me == _running) _set('failed', reason: 'Update failed: ${_short(e)}');
    } finally {
      if (me == _running) _running = null;
    }
  }

  /// The checked download of [r], if it is there and still what was checked.
  Future<File?> _stagedFor(Release r) async {
    final s = _staged;
    if (s == null || s.version != r.version) return null;
    try {
      if (await _digest(s.apk) == s.digest) return s.apk;
    } on FileSystemException {
      // Gone, for example because the system cleared the cache.
    }
    return null;
  }

  Future<File> _download(Release r, Object me) async {
    void stillWanted() {
      if (me != _running) throw const _NotUsable('Another channel was chosen.');
    }

    stillWanted();
    final url = r.download, sum = r.checksum;
    if (url == null || sum == null) {
      throw const _NotUsable('This release has no Android app yet.');
    }
    _set('downloading');
    final text = await host.getText(sum);
    stillWanted();
    final expected = text.trim().split(RegExp(r'\s+')).first.toLowerCase();
    _discard();
    // Its own file each time: a download given up may still be writing to its one.
    final apk = File('${_dir.path}/update-${r.version}-${++_downloads}.apk');
    _dir.createSync(recursive: true);
    try {
      await host.download(url, apk, (_, _) => stillWanted());
      final actual = await _digest(apk);
      stillWanted();
      if (expected != actual) {
        throw const _NotUsable(
          'The download didn\'t match the release. Nothing was installed.',
        );
      }
    } on Object {
      // A newer download may be using the folder by now, so only this file goes then.
      if (me == _running) {
        _discard();
      } else if (apk.existsSync()) {
        apk.deleteSync();
      }
      rethrow;
    }
    _staged = (version: r.version, digest: expected, apk: apk);
    return apk;
  }

  Directory get _dir => Directory('${cacheDir.path}/updates');

  /// At start: deletes the package this version was installed from, which Android leaves
  /// behind. A newer one from the last day stays: its installer may still be open.
  void clearInstalled() {
    try {
      if (!_dir.existsSync()) return;
      final mine = Version.tryParse(current);
      final dayAgo = DateTime.now().subtract(const Duration(days: 1));
      for (final f in _dir.listSync().whereType<File>()) {
        final name = RegExp(r'update-(.+)-\d+\.apk$').firstMatch(f.path);
        final version = Version.tryParse(name?.group(1) ?? '');
        final pending =
            mine != null &&
            version != null &&
            version > mine &&
            f.lastModifiedSync().isAfter(dayAgo);
        if (!pending) f.deleteSync();
      }
    } on FileSystemException {
      // Only tidying up: tried again next time.
    }
  }

  /// Deletes what was downloaded.
  void _discard() {
    _staged = null;
    if (_dir.existsSync()) _dir.deleteSync(recursive: true);
  }

  /// Read in pieces: an app package is too large to hold in memory for this.
  static Future<String> _digest(File f) async =>
      (await sha256.bind(f.openRead()).first).toString();

  static String _short(Object e) {
    final s = e is HttpException ? e.message : '$e';
    return s.length > 120 ? '${s.substring(0, 120)}…' : s;
  }
}

/// Why the Android side (UpdateInstaller.kt) won't hand a file to the installer.
const installRefusals = {
  'refused_unreadable': 'The downloaded app can\'t be read.',
  'refused_package': 'The download is a different app.',
  'refused_older': 'The download is not newer than the installed version.',
  'refused_signer': 'The download isn\'t signed by this app\'s maker.',
};

/// The update can't be used, for a [reason] the listener is shown.
class _NotUsable implements Exception {
  const _NotUsable(this.reason);
  final String reason;
}

/// The real host: HTTPS via dart:io, the installer through a platform channel.
///
/// A server that stalls or never stops sending must not keep the updater busy or fill the
/// phone, so everything has a time and a size limit.
class IoUpdateHost implements UpdateHost {
  IoUpdateHost({
    HttpClient? client,
    this.idle = const Duration(seconds: 20),
    this.textTime = const Duration(seconds: 60),
    this.downloadTime = const Duration(hours: 1),
    this.maxText = 4 * 1024 * 1024,
    this.maxDownload = 512 * 1024 * 1024,
  }) : _client = client ?? (HttpClient()..userAgent = 'Xendale-updater');

  final HttpClient _client;

  /// The longest wait for an answer, or for more of it.
  final Duration idle;
  final Duration textTime, downloadTime;
  final int maxText, maxDownload;
  static const _channel = MethodChannel('dev.cybertempo.xendale/update');

  /// The answer to a GET, in pieces, with its length (-1 if unknown).
  Future<(Stream<List<int>>, int)> _get(
    Uri url, {
    required int max,
    required Duration time,
  }) async {
    if (url.scheme != 'https') throw ArgumentError('HTTPS only: $url');
    final clock = Stopwatch()..start();
    final req = await _client.getUrl(url).timeout(idle);
    req.headers.set(HttpHeaders.acceptHeader, 'application/vnd.github+json');
    final res = await req.close().timeout(idle);
    if (res.statusCode != 200) {
      // Closes the connection; the text of an error isn't worth waiting for.
      unawaited(res.listen((_) {}).cancel());
      throw HttpException('HTTP ${res.statusCode}', uri: url);
    }
    Stream<List<int>> body() async* {
      var got = 0;
      await for (final chunk in res.timeout(idle)) {
        got += chunk.length;
        if (got > max) throw HttpException('The answer is too large', uri: url);
        if (clock.elapsed > time) {
          throw TimeoutException('The server is too slow', time);
        }
        yield chunk;
      }
    }

    return (body(), res.contentLength);
  }

  @override
  Future<String> getText(Uri url) async {
    final (body, _) = await _get(url, max: maxText, time: textTime);
    return utf8.decodeStream(body);
  }

  @override
  Future<void> download(
    Uri url,
    File to,
    void Function(int, int) progress,
  ) async {
    final (body, length) = await _get(
      url,
      max: maxDownload,
      time: downloadTime,
    );
    if (length > maxDownload) {
      throw HttpException('The download is too large', uri: url);
    }
    final file = await to.open(mode: FileMode.write);
    try {
      var got = 0;
      // One piece at a time: the next is read only once this one is written.
      await for (final chunk in body) {
        await file.writeFrom(chunk);
        got += chunk.length;
        progress(got, length);
      }
    } finally {
      await file.close();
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
