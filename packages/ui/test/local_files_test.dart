import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

void main() {
  late FakeAppApi f;
  setUp(() => f = FakeAppApi());
  tearDown(() => f.dispose());
  Future<void> launch(WidgetTester t) async {
    await t.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: Luma(f, (_) => const SizedBox()).block(Slot.library),
        ),
      ),
    );
    await tap(t, 'Local files');
  }

  Future<void> press(WidgetTester t, String label) async {
    await t.ensureVisible(find.text(label));
    await t.pumpAndSettle();
    await tap(t, label);
  }

  testWidgets(
    'permission denial opens Android settings, cancellation stays silent',
    (t) async {
      await launch(t);
      f.folderPickerResult = const Rejected(ErrorCode.cancelled);
      await tap(t, 'Add folder');
      expect(find.byType(SnackBar), findsNothing);
      f.folderPickerResult = const Rejected(ErrorCode.permission_needed);
      await tap(t, 'Add folder');
      await tap(t, 'Allow music access');
      expect(f.openedSetting, 'localFiles');
      f.folderPickerResult = const Ack();
      await tap(t, 'Add folder');
      expect(find.text('Allow music access'), findsNothing);
      final id = f.localFolders.current.single.folderId;
      await press(t, 'Rescan');
      expect(f.rescannedFolder, id);
      await press(t, 'Remove');
      await tap(t, 'Cancel');
      expect(f.localFolders.current.single.folderId, id);
      await press(t, 'Remove');
      await tap(t, 'Remove folder');
      expect(f.localFolders.current, isEmpty);
    },
  );
  testWidgets('live folder state shows access and scan progress', (t) async {
    await launch(t);
    f.setLocalFolders([
      (
        folderId: 'f',
        displayLabel: 'Music',
        trackCount: 3,
        lastScan: null,
        scanning: true,
        progress: 0.35,
        errors: ['permission_needed'],
      ),
    ]);
    await t.pumpAndSettle();
    expect(find.text('Scanning… 35%'), findsOneWidget);
    await press(t, 'Allow music access');
    expect(f.openedSetting, 'localFiles');
  });
}

Future<void> tap(WidgetTester t, String label) async {
  await t.tap(find.text(label));
  await t.pumpAndSettle();
}
