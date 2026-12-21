import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:test/test.dart';

void main() {
  late FakeAppApi f;
  setUp(() {
    f = FakeAppApi();
  });
  tearDown(() => f.dispose());
  test(
    'duplicate recordings use unique entry IDs and stale edits are rejected',
    () async {
      final first = f.queue.current.entries.first;
      await f.commands.playNext(
        commandId: 'a',
        trackId: first.track.trackId,
        expectedRevision: 0,
      );
      expect(f.queue.current.entries[1].entryId, isNot(first.entryId));
      final result = await f.commands.remove(
        commandId: 'b',
        entryId: first.entryId,
        expectedRevision: 0,
      );
      expect((result as Rejected).reason, ErrorCode.stale_revision);
    },
  );
  test('offline failure does not replace the current recording', () async {
    f.setOffline(true);
    final before = f.playback.current;
    expect(
      (await f.commands.play(commandId: 'c', trackId: 't1') as Rejected).reason,
      ErrorCode.offline,
    );
    expect(f.playback.current, before);
  });
  test('later Pulse is unsupported', () async {
    expect(
      (await f.commands.setPulseMode(
        commandId: 'd',
        mode: PulseMode.periodic,
      ) as Rejected).reason,
      ErrorCode.unsupported,
    );
  });
}
