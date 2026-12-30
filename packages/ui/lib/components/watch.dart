part of '../ui.dart';

Widget watch<T>(Read<T> read, Widget Function(T) draw) => StreamBuilder<T>(
  stream: read.changes,
  builder: (_, _) => draw(read.current),
);
String timeLabel(int ms) =>
    '${ms ~/ 60000}:${(ms ~/ 1000 % 60).toString().padLeft(2, "0")}';
String explain(ErrorCode reason) => switch (reason) {
  ErrorCode.stale_revision =>
    'Queue changed. Review the new order and try again.',
  ErrorCode.network => 'Connection failed. Try again.',
  ErrorCode.offline => 'Offline. Choose a saved track.',
  ErrorCode.source_down => 'This source is temporarily down.',
  ErrorCode.blocked_by_provider => 'YouTube is blocking this network for now. Try mobile data or another Wi-Fi. Saved and local music still play.',
  ErrorCode.rate_limited => 'Too many requests. Try later.',
  ErrorCode.extractor_outdated => 'This source needs an update.',
  ErrorCode.unavailable => 'This version is unavailable.',
  ErrorCode.not_found => 'That item is no longer here.',
  ErrorCode.forbidden => 'Access denied.',
  ErrorCode.storage_full => 'Free some storage and try again.',
  ErrorCode.cancelled => 'Cancelled.',
  ErrorCode.invalid => 'Check your selection.',
  ErrorCode.internal => 'Something went wrong. Try again.',
  ErrorCode.needs_sign_in => 'Sign in to continue.',
  ErrorCode.server_unreachable => 'Server unreachable.',
  ErrorCode.permission_needed => 'Permission needed.',
  ErrorCode.cycle_rejected => 'These tracks would form a loop.',
  ErrorCode.needs_wifi => 'Songs are set to download only on Wi-Fi.',
  ErrorCode.unsupported => 'Coming later',
};
void notice(BuildContext c, String text) {
  ScaffoldMessenger.of(c)
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(text)));
}

Future<bool> send(BuildContext c, Future<Reply> result) async {
  final r = await result;
  if (r is Rejected) {
    if (c.mounted)
      notice(
        c,
        r.reason == ErrorCode.unavailable && r.message.isNotEmpty
            ? r.message
            : explain(r.reason),
      );
    return false;
  }
  return true;
}
