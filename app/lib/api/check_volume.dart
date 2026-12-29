import 'dart:async';
import 'dart:convert';
import 'dart:io';

import '../platform/phone_volume.dart';

/// Looks after the phone's volume during a hearing check. The listener sets it for the
/// beeps, often louder than for music, so:
/// - the music stays muted until the volume is back where it was;
/// - it is put back when the check ends, however it ends. If the headphones are gone by
///   then, or the app was closed in the middle, it is put back the next time they are
///   used: every device has a volume of its own.
class CheckVolume {
  CheckVolume(
    this._phone, {
    required this.mute,
    required this.unmute,
    required this.onRead,
    required this.onFailed,
    this.file,
    this.every = const Duration(milliseconds: 500),
  });

  final PhoneVolume? _phone;
  final Future<void> Function() mute;
  final Future<void> Function() unmute;

  /// The volume now, from 0 to 1, whenever it is looked at. `moved`: it isn't what it was
  /// the last time.
  final void Function(double volume, {required bool moved}) onRead;

  /// The volume couldn't be put back.
  final void Function() onFailed;

  /// Remembers what to put back if the app is closed during a check.
  final File? file;
  final Duration every;

  Timer? _timer;
  bool _running = false;
  VolumeStep? _before;
  VolumeStep? _last;

  /// The most each output may be at after the check: what it was before.
  late final _owed = _load();

  /// One thing at a time: a new check must not start while the last one is cleaned up.
  Future<void> _turn = Future.value();
  Future<void> _next(Future<void> Function() f) {
    final done = _turn.then((_) => f());
    _turn = done.catchError((_) {});
    return done;
  }

  bool get running => _running;

  Future<void> begin() => _next(() async {
    if (_running) return;
    _running = true;
    await mute();
    final v = _before = _last = await _read();
    if (v == null) return;
    _owe(v.output, v.step);
    onRead(v.step / v.top, moved: false);
    _timer = Timer.periodic(every, (_) => unawaited(_next(_look)));
  });

  Future<void> end() => _next(() async {
    if (!_running) return;
    _timer?.cancel();
    final before = _before;
    final now = await _read();
    if (before != null && now?.output == before.output) {
      await _lower(now!, before.step);
      _owe(before.output, null);
    }
    _before = _last = null;
    _running = false;
    await unmute();
  });

  /// The sound moved to another output, or the app has just started.
  Future<void> outputChanged() => _next(() async {
    if (_running) return;
    final now = await _read();
    final owed = _owed[now?.output];
    if (now == null || owed == null) return;
    await _lower(now, owed);
    _owe(now.output, null);
  });

  /// Looks at the volume now. False if the sound goes to another output than before.
  Future<bool> look() async {
    var same = true;
    await _next(() async => same = await _look());
    return same;
  }

  Future<bool> _look() async {
    final before = _before;
    if (!_running || before == null) return true;
    final v = await _read();
    if (v == null) return true;
    // Another output has a volume of its own. The check ends as soon as the app is told.
    if (v.output != before.output) return false;
    final moved = v.step != _last?.step;
    _last = v;
    onRead(v.step / v.top, moved: moved);
    return true;
  }

  void _owe(String output, int? owed) {
    if (owed == null) {
      if (_owed.remove(output) == null) return;
    } else {
      _owed[output] = owed;
    }
    try {
      file?.writeAsStringSync(jsonEncode(_owed), flush: true);
    } on FileSystemException {
      // Still remembered until the app closes.
    }
  }

  Map<String, int> _load() {
    try {
      return Map<String, int>.from(jsonDecode(file!.readAsStringSync()) as Map);
    } on Object {
      return {}; // Nothing to put back.
    }
  }

  Future<VolumeStep?> _read() async {
    try {
      return await _phone?.read();
    } on Object {
      return null;
    }
  }

  /// Never the other way: if the listener turned it down, that is what they want.
  Future<void> _lower(VolumeStep now, int step) async {
    if (now.step <= step) return;
    try {
      await _phone?.set(step);
    } on Object {
      onFailed();
    }
  }
}
