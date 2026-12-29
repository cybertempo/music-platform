import 'dart:convert';
import 'dart:typed_data';

/// Turns Android's record of a native crash into text a person can read.
///
/// Android 12+ hands an app its own crash as a protobuf "tombstone"
/// (`system/core/debuggerd/proto/tombstone.proto`). The threads in it come in no
/// particular order, so cutting it short can lose the only one that matters: the
/// thread that crashed. Here that thread always comes first and in full.
///
/// Returns null when [bytes] isn't a tombstone. A record that was cut short gives
/// whatever could be read, and says if the crashed thread isn't in it.
String? tombstoneText(Uint8List bytes) {
  final t = _Message.read(bytes);
  final tid = t.number(6);
  final signal = t.message(10);
  if (tid == null || signal == null) return null;

  final threads = [for (final entry in t.messages(16)) ?entry.message(2)];
  final maps = t.messages(17);
  final crashed = threads.where((x) => x.number(1) == tid).firstOrNull;
  final b = StringBuffer();

  final hasAddress = signal.number(8) == 1;
  final address = signal.number(9) ?? 0;
  b.writeln(
    [
      'signal ${signal.number(1) ?? 0} (${signal.text(2) ?? '?'})',
      'code ${signal.number(3) ?? 0} (${signal.text(4) ?? '?'})',
      if (hasAddress) 'fault address ${_hex(address)}',
    ].join(', '),
  );
  if (hasAddress && maps.isNotEmpty) {
    b.writeln('fault address is in: ${_mappingAt(maps, address)}');
  }
  if (t.text(14) case final m? when m.isNotEmpty) b.writeln('abort: $m');
  for (final c in t.messages(15)) {
    if (c.text(1) case final m?) b.writeln('cause: $m');
  }
  if (t.number(20) case final s?) b.writeln('app had been running for ${s}s');
  b.writeln('build: ${t.text(2) ?? '?'}');

  if (crashed == null) {
    b.writeln('crashed thread: $tid (not in this record)');
  } else {
    b.writeln('crashed thread: ${crashed.text(2) ?? '?'} ($tid)');
    for (final (i, f) in crashed.messages(4).indexed) {
      b.writeln('  #${'$i'.padLeft(2, '0')} ${_frame(f)}');
    }
    for (final n in crashed.texts(7)) {
      b.writeln('  note: $n');
    }
    final registers = [
      for (final r in crashed.messages(3))
        '${r.text(1)}=${_hex(r.number(2) ?? 0)}',
    ];
    if (registers.isNotEmpty) b.writeln('registers: ${registers.join(' ')}');
  }

  // The last thing the app and its libraries logged before the crash.
  final logs = [for (final l in t.messages(18)) ...l.messages(2)];
  if (logs.isNotEmpty) {
    b.writeln('last log lines:');
    for (final l in logs.skip(
      logs.length > _maxLogs ? logs.length - _maxLogs : 0,
    )) {
      b.writeln('  ${l.text(1)} ${l.number(3)} ${l.text(5)}: ${l.text(6)}');
    }
  }

  final others = threads.where((x) => x.number(1) != tid).toList();
  if (others.isNotEmpty) {
    b.writeln('other threads (${others.length}):');
    for (final x in others) {
      final top = x.messages(4).firstOrNull;
      b.writeln(
        '  ${x.text(2) ?? '?'} (${x.number(1)})'
        '${top == null ? '' : ': ${top.text(4) ?? _frame(top)}'}',
      );
    }
  }
  return b.toString();
}

const _maxLogs = 40;

/// `pc 0x1234 /path/lib.so (offset 0x…) (function+12) (BuildId: …)`: enough to
/// look the address up in the same build later, when no function name is known.
String _frame(_Message f) => [
  'pc ${_hex(f.number(1) ?? 0)}',
  f.text(6) ?? '<unknown>',
  if (f.number(7) case final o? when o != 0) '(offset ${_hex(o)})',
  if (f.text(4) case final n? when n.isNotEmpty) '($n+${f.number(5) ?? 0})',
  if (f.text(8) case final id? when id.isNotEmpty) '(BuildId: $id)',
].join(' ');

String _mappingAt(List<_Message> maps, int address) {
  for (final m in maps) {
    final begin = m.number(1) ?? 0;
    if (address >= begin && address < (m.number(2) ?? 0)) {
      final name = m.text(7) ?? '';
      return '${name.isEmpty ? '<unnamed memory>' : name}'
          ' +${_hex(address - begin)}';
    }
  }
  return 'no mapped memory';
}

/// Unsigned, although Dart's integers are signed.
String _hex(int v) => '0x${BigInt.from(v).toUnsigned(64).toRadixString(16)}';

/// Just enough of a protobuf reader for the above: fields by number, no schema.
class _Message {
  _Message._(this._fields);

  /// Whatever can't be read (a record cut short, or not protobuf) ends the
  /// message; the fields before it are kept.
  factory _Message.read(Uint8List b) {
    final fields = <int, List<Object>>{};
    var at = 0;

    int? varint() {
      var v = 0;
      for (var shift = 0; shift < 70 && at < b.length; shift += 7) {
        final byte = b[at++];
        if (shift < 64) v |= (byte & 0x7f) << shift;
        if (byte < 0x80) return v;
      }
      return null;
    }

    while (at < b.length) {
      final tag = varint();
      if (tag == null) break;
      final Object value;
      switch (tag & 7) {
        case 0:
          final v = varint();
          if (v == null) return _Message._(fields);
          value = v;
        case 2:
          final n = varint();
          if (n == null || n < 0) return _Message._(fields);
          final end = n > b.length - at ? b.length : at + n;
          value = Uint8List.sublistView(b, at, end);
          at = end;
        case 1 || 5: // Fixed-size numbers: tombstones have none, so skip.
          at += tag & 7 == 1 ? 8 : 4;
          continue;
        default:
          return _Message._(fields);
      }
      (fields[tag >>> 3] ??= []).add(value);
    }
    return _Message._(fields);
  }

  final Map<int, List<Object>> _fields;

  Iterable<Uint8List> _blocks(int n) =>
      (_fields[n] ?? const []).whereType<Uint8List>();

  int? number(int n) => (_fields[n] ?? const []).whereType<int>().lastOrNull;
  Iterable<String> texts(int n) =>
      _blocks(n).map((b) => utf8.decode(b, allowMalformed: true));
  String? text(int n) => texts(n).lastOrNull;
  List<_Message> messages(int n) => [
    for (final b in _blocks(n)) _Message.read(b),
  ];
  _Message? message(int n) => messages(n).lastOrNull;
}
