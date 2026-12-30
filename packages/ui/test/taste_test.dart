import 'dart:async';

import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

class _Delayed extends FakeAppApi {
  @override
  late final _DelayedCommands commands = _DelayedCommands(super.commands);
}

class _DelayedCommands implements Commands {
  _DelayedCommands(this.real);
  final Commands real;
  final pending = Completer<Reply>();
  List<String> order = [];
  @override
  Future<Reply> setTasteLanguages({
    required String commandId,
    required List<String> codes,
  }) {
    order = codes;
    return real.setTasteLanguages(commandId: commandId, codes: codes);
  }

  @override
  Future<Reply> loadTasteArtists({required String commandId}) =>
      real.loadTasteArtists(commandId: commandId);
  @override
  Future<Reply> finishTasteSetup({required String commandId}) async {
    await real.finishTasteSetup(commandId: commandId);
    return pending.future;
  }

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

class _Unavailable extends FakeAppApi {
  @override
  final taste = _Missing();
}

class _Missing implements Read<Taste> {
  @override
  Taste get current => (
    status: TasteStatus.unavailable,
    languages: [],
    artists: [],
    pickedArtists: [],
    loading: false,
    query: '',
    error: null,
  );
  @override
  Stream<Taste> get changes => const Stream.empty();
}

void main() {
  Future<void> launch(
    WidgetTester t,
    FakeAppApi api, {
    double scale = 1,
    double width = 384,
    double height = 845,
  }) async {
    addTearDown(api.dispose);
    t.view.devicePixelRatio = 1;
    t.view.physicalSize = Size(width, height);
    addTearDown(t.view.reset);
    await t.pumpWidget(
      MaterialApp(
        theme: skin(Brightness.dark),
        home: Builder(
          builder: (c) => MediaQuery(
            data: MediaQuery.of(c)
                .copyWith(textScaler: TextScaler.linear(scale)),
            child: LumaShell(Luma(api, (_) => const SizedBox())),
          ),
        ),
      ),
    );
    await t.pumpAndSettle();
  }

  Future<void> tap(WidgetTester t, String label) async {
    if (find.text(label).evaluate().isEmpty) {
      await t.scrollUntilVisible(
        find.text(label),
        160,
        scrollable: find.byType(Scrollable).first,
      );
    }
    await t.ensureVisible(find.text(label).first);
    await t.pumpAndSettle();
    await t.tap(find.text(label).first);
    await t.pumpAndSettle();
  }

  Future<void> settings(WidgetTester t) async {
    await t.tap(find.byTooltip('Settings'));
    await t.pumpAndSettle();
  }

  for (final scale in [1.0, 2.0]) {
    testWidgets('artist search stays visible above keyboard at scale $scale', (
      t,
    ) async {
      await launch(
        t,
        FakeAppApi()..startTasteSetup(),
        width: 360,
        height: 640,
        scale: scale,
      );
      await tap(t, 'Next');
      final field = find.byType(TextField);
      await t.scrollUntilVisible(
        field,
        120,
        scrollable: find.byType(Scrollable).first,
      );
      await t.pumpAndSettle();
      await t.showKeyboard(field);
      final editable = t.state<EditableTextState>(find.byType(EditableText));
      t.testTextInput.enterText('Mi');
      await t.pumpAndSettle();
      addTearDown(t.view.resetViewInsets);
      t.view.viewInsets = const FakeViewPadding(bottom: 290);
      await t.pumpAndSettle();
      void visible(Finder target) {
        final rect = t.getRect(target);
        expect(rect.top, greaterThanOrEqualTo(0));
        expect(rect.bottom, lessThanOrEqualTo(350));
        expect(rect.left, greaterThanOrEqualTo(0));
        expect(rect.right, lessThanOrEqualTo(360));
      }

      visible(field);
      expect(
        t.state<EditableTextState>(find.byType(EditableText)),
        same(editable),
      );
      expect(editable.widget.focusNode.hasFocus, isTrue);
      expect(editable.widget.controller.text, 'Mi');
      expect(find.text('Done'), findsNothing);
      expect(find.text('Which artists do you like?'), findsNothing);
      if (scale == 1) visible(find.byType(ClipOval).first);
      t.view.resetViewInsets();
      await t.pumpAndSettle();
      expect(find.text('Done'), findsOneWidget);
      expect(editable.widget.focusNode.hasFocus, isTrue);
      expect(editable.widget.controller.text, 'Mi');
    });
  }

  testWidgets(
    'first launch, selection, artist search, clearing, inner Back and done',
    (t) async {
      final f = FakeAppApi()..startTasteSetup();
      await launch(t, f);
      expect(find.text('Home'), findsNothing);
      expect(
        t.widget<PopScope<Object?>>(find.byType(PopScope<Object?>)).canPop,
        isTrue,
      );
      await tap(t, 'Malayalam');
      expect(f.taste.current.languages.singleWhere((e) => e.picked).code, 'ml');
      await tap(t, 'Next');
      expect(
        t.widget<PopScope<Object?>>(find.byType(PopScope<Object?>)).canPop,
        isFalse,
      );
      await t.enterText(find.byType(TextField), 'no-match');
      await t.pumpAndSettle();
      expect(find.textContaining('No artists found'), findsOneWidget);
      await t.enterText(find.byType(TextField), 'Mira');
      await t.pumpAndSettle();
      await tap(t, 'Mira Vale');
      await t.tap(find.byTooltip('Clear search'));
      await t.pumpAndSettle();
      expect(f.taste.current.query, '');
      expect(
        f.taste.current.artists.firstWhere((a) => a.name == 'Mira Vale').picked,
        isTrue,
      );
      await t.binding.handlePopRoute();
      await t.pumpAndSettle();
      expect(find.text('Next'), findsOneWidget);
      await tap(t, 'Next');
      await tap(t, 'Done');
      expect(find.text('Home'), findsOneWidget);
      expect(f.taste.current.status, TasteStatus.done);
    },
  );
  for (final artists in [false, true]) {
    testWidgets('skip at artists=$artists and edit skipped choices', (t) async {
      final f = FakeAppApi()..startTasteSetup();
      await launch(t, f);
      if (artists) await tap(t, 'Next');
      await tap(t, 'Skip');
      expect(f.taste.current.status, TasteStatus.skipped);
      await settings(t);
      await tap(t, 'Your music taste');
      await tap(t, 'Close');
      expect(find.byIcon(Icons.favorite_outline), findsOneWidget);
      expect(find.text('Next'), findsNothing);
      expect(f.taste.current.status, TasteStatus.skipped);
    });
  }
  testWidgets('edit completed setup, system Back and Close leave it done', (
    t,
  ) async {
    final f = FakeAppApi();
    await launch(t, f);
    await settings(t);
    await tap(t, 'Your music taste');
    await t.binding.handlePopRoute();
    await t.pumpAndSettle();
    expect(find.byIcon(Icons.favorite_outline), findsOneWidget);
    expect(find.text('Next'), findsNothing);
    await tap(t, 'Your music taste');
    await tap(t, 'Next');
    await tap(t, 'Close');
    expect(f.taste.current.status, TasteStatus.done);
    expect(find.byIcon(Icons.favorite_outline), findsOneWidget);
    expect(find.text('Next'), findsNothing);
  });
  testWidgets('unavailable feature has no launch or settings row', (t) async {
    await launch(t, _Unavailable());
    await settings(t);
    final list = find.byType(Scrollable).first;
    await t.scrollUntilVisible(find.text('Lyrics'), 200, scrollable: list);
    await t.pumpAndSettle();
    expect(find.text('Your music taste'), findsNothing);
    await t.scrollUntilVisible(find.text('About'), 200, scrollable: list);
    expect(find.text('About'), findsOneWidget);
  });
  testWidgets('offline retry uses the current search and never blocks Done', (
    t,
  ) async {
    final f = FakeAppApi()
      ..startTasteSetup()
      ..tasteError = ErrorCode.offline;
    await launch(t, f);
    await tap(t, 'Next');
    expect(find.text('Offline'), findsOneWidget);
    await t.enterText(find.byType(TextField), 'Mira');
    await t.pumpAndSettle();
    f.tasteError = null;
    await tap(t, 'Retry');
    expect(f.taste.current.query, 'Mira');
    expect(find.text('Mira Vale'), findsOneWidget);
    f.tasteError = ErrorCode.offline;
    await t.enterText(find.byType(TextField), 'offline');
    await t.pumpAndSettle();
    await tap(t, 'Done');
    expect(find.text('Home'), findsOneWidget);
  });
  testWidgets(
    'newest code last, early done status waits, Continue releases after 5 seconds',
    (t) async {
      final f = _Delayed()..startTasteSetup();
      await launch(t, f);
      await tap(t, 'Tamil');
      await tap(t, 'Hindi');
      await tap(t, 'Malayalam');
      expect(f.commands.order, ['ta', 'hi', 'ml']);
      await tap(t, 'Next');
      await t.tap(find.text('Done'));
      await t.pump();
      await t.pump(const Duration(seconds: 4));
      expect(find.text('Getting your music ready'), findsOneWidget);
      expect(find.text('Continue'), findsNothing);
      await t.pump(const Duration(seconds: 1));
      await t.tap(find.text('Continue'));
      await t.pumpAndSettle();
      expect(find.text('Home'), findsOneWidget);
      f.commands.pending.complete(const Ack());
      await t.pumpAndSettle();
      expect(find.text('Home'), findsOneWidget);
    },
  );
  for (final (width, height, scale) in [
    (320.0, 845.0, 2.0),
    (360.0, 640.0, 1.0),
    (360.0, 640.0, 2.0),
    (384.0, 845.0, 2.0),
    (1120.0, 845.0, 2.0),
  ]) {
    testWidgets('setup $width x $height at scale $scale', (t) async {
      await launch(
        t,
        FakeAppApi()..startTasteSetup(),
        scale: scale,
        width: width,
        height: height,
      );
      await tap(t, 'Next');
      expect(find.text('Done'), findsOneWidget);
      await tap(t, 'Done');
      expect(t.takeException(), isNull);
    });
  }
}
