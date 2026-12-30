import 'dart:async';
import 'dart:io';

import 'package:app_api/app_api.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:ui/ui.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  setUpAll(() async {
    for (final f in [
      'Manrope',
      'NotoSansMalayalam',
      'NotoSansTamil',
      'NotoSansDevanagari',
      'NotoSansKRLabel',
      'NotoSansArabicLabel',
      'NotoSansJPLabel',
      'NotoSansTeluguLabel',
      'NotoSansKannadaLabel',
      'NotoSansGurmukhiLabel',
      'NotoSansBengaliLabel',
      'NotoSansGujaratiLabel',
    ]) {
      await (FontLoader(
        'packages/ui/$f',
      )..addFont(rootBundle.load('assets/$f.ttf'))).load();
    }
    await (FontLoader(
      'MaterialIcons',
    )..addFont(rootBundle.load('fonts/MaterialIcons-Regular.otf'))).load();
  });
  for (final profile in [
    ColourProfile.lime,
    ColourProfile.sky,
    ColourProfile.rose,
  ]) {
    for (final oled in [false, true]) {
      for (final player in [true, false]) {
        final name =
            '${profile.name}-${oled ? 'oled' : 'dark'}-${player ? 'player' : 'row'}';
        testWidgets('colour profile $name', (t) async {
          final api = FakeAppApi();
          addTearDown(api.dispose);
          final l = Luma(
            api,
            (h) => Image.asset(
              'assets/cover${(h as SampleArt).index}.jpg',
              fit: BoxFit.cover,
            ),
          );
          t.view.devicePixelRatio = 1;
          t.view.physicalSize = Size(390, player ? 844 : 156);
          addTearDown(t.view.reset);
          await t.pumpWidget(
            MaterialApp(
              debugShowCheckedModeBanner: false,
              theme: skin(Brightness.dark, oled: oled, profile: profile),
              home: Scaffold(
                body: player
                    ? l.block(Slot.player)
                    : Builder(
                        builder: (c) => Padding(
                          padding: EdgeInsets.all(c.tokens.spaceL),
                          child: l.parts.queueRow(c, l, api.queue.current, 0),
                        ),
                      ),
              ),
            ),
          );
          await t.runAsync(
            () => precacheImage(
              const AssetImage('assets/cover2.jpg'),
              t.element(find.byType(Scaffold)),
            ),
          );
          await t.pumpAndSettle();
          await expectLater(
            find.byType(Scaffold),
            matchesGoldenFile('goldens/profiles/$name.png'),
          );
        }, tags: ['golden']);
      }
    }
  }
  test('UI boundary', () {
    for (final f
        in Directory('lib')
            .listSync(recursive: true)
            .whereType<File>()
            .where((f) => f.path.endsWith('.dart'))) {
      final imports = RegExp(r'''(?:import|export)\s+['"]([^'"]+)['"]''')
          .allMatches(f.readAsStringSync());
      for (final i in imports) {
        expect(
          i[1],
          matches(RegExp(r'^package:(flutter|material_ui|app_api)/')),
          reason: f.path,
        );
      }
    }
  });
  final parts = <String, Block>{
    'saverMobile': dataSaverSettings,
    'saverAlways': dataSaverSettings,
    'saverPlayer': player,
    'playlistPicker': (c, l) => l.parts.playlistPicker(l, samples[6]),
    'linkedPlaylists': (c, l) => SingleChildScrollView(
      child: l.parts.linkedPlaylists(c, l, l.api.queue.current),
    ),
    'queueLoop': queuePage,
    'queueStop': queuePage,
    'momentStarting': momentPage,
    'momentLoose': momentPage,
    'momentSongs': momentPage,
    'momentPicks': momentPage,
    'momentMini': mini,
    'momentPlayer': player,
    'tasteArtists': tasteSetup,
    'searchResults': searchPage,
    'searchMenu': searchPage,
    'queueMenu': queuePage,
    'tuningSaved': headphoneTuning,
    'listeningTest': headphoneTuning,
    'hearingCheck': headphoneTuning,
    'songDetails': (c, l) => songDetails(l, samples.first),
    'noCrashes': crashReports,
    'readyUpdate': appUpdates,
    'albumPane': (c, l) => albumPane(
      l,
      l.api
          .artist(samples.first.artists.first.artistId)
          .current!
          .appearsOn
          .single
          .id,
    ),
    'artistPane': (c, l) => artistPane(l, samples.first.artists.first.artistId),
    'playlistPane': (c, l) => playlistPane(l, 'drive'),
    'artwork': (c, l) =>
        l.parts.artwork(c, l, l.api.playback.current.track!, 160),
    'meta': (c, l) => l.parts.meta(c, l, l.api.playback.current.track!, true),
    'playButton': (c, l) => l.parts.playButton(c, l, l.api.playback.current),
    'transport': (c, l) => l.parts.transport(c, l, l.api.playback.current),
    'volume': (c, l) => l.parts.volume(c, l, l.api.playback.current),
    'seekBar': (c, l) => l.parts.seekBar(c, l, l.api.playback.current),
    'queueRow': (c, l) => l.parts.queueRow(c, l, l.api.queue.current, 0),
    'searchGroup': (c, l) =>
        l.parts.searchGroup(c, l, l.api.search.current.groups.first),
    'versionPicker': (c, l) => l.parts.versionPicker(
      c,
      l,
      l.api.playback.current.track!,
      VersionKind.original,
    ),
    'endControl': (c, l) => l.parts.endControl(c, l, l.api.queue.current),
  };
  for (final name in [...Slot.values.map((s) => s.name), ...parts.keys]) {
    final slot = Slot.values.where((s) => s.name == name).firstOrNull;
    for (final wide in [false, true]) {
      for (final brightness in Brightness.values) {
        testWidgets('$name ${brightness.name} ${wide ? 'desktop' : 'phone'}', (
          tester,
        ) async {
          final api = FakeAppApi();
          addTearDown(api.dispose);
          if (name.startsWith('saver')) {
            await api.commands.setDataSaver(
              commandId: 'mode',
              mode: name == 'saverAlways'
                  ? DataSaverMode.always
                  : DataSaverMode.mobileData,
            );
            api.setOnMobileData(true);
          }
          if (name == 'linkedPlaylists' || name == 'queueLoop') {
            for (final p in api.library.current.playlists)
              await api.commands.linkPlaylist(
                commandId: p.playlistId,
                playlistId: p.playlistId,
              );
          }
          if (name == 'queueLoop' || name == 'queueStop') {
            final q = api.queue.current;
            await api.commands.setQueuePoint(
              commandId: 'point',
              expectedRevision: q.revision,
              point: (
                entryId: q.entries[2].entryId,
                kind: name == 'queueLoop'
                    ? QueuePointKind.loopTo
                    : QueuePointKind.stopAfter,
              ),
            );
          }
          if (name == 'momentSongs') {
            await api.commands.startMomentFromSongs(
              commandId: 'picked',
              trackIds: [for (final t in samples.take(3)) t.trackId],
            );
            await api.commands.pause(commandId: 'paused');
          }
          if (name == 'momentStarting')
            api.showMomentStatus(MomentStatus.starting);
          if (name == 'momentPicks')
            await api.commands.startMomentFromSongs(
              commandId: 'waiting',
              trackIds: [],
            );
          if (['momentLoose', 'momentPlayer', 'momentMini'].contains(name))
            api.showLooseMoment(
              'Gentle music on a quiet evening with friends after a long day by the sea',
            );
          if (name == 'tasteSetup' || name == 'tasteArtists') {
            api.startTasteSetup();
            await api.commands.setTasteLanguages(
              commandId: 'lang',
              codes: ['ml', 'ta'],
            );
          }
          if ([
            'headphoneTuning',
            'tuningSaved',
            'listeningTest',
            'hearingCheck',
          ].contains(name)) {
            await api.commands.selectOutput(commandId: 'bt', outputId: 'bt');
            if (name == 'tuningSaved')
              await api.commands.applyTuning(
                commandId: 'setup',
                device: 'Studio One',
                target: 'Reference Open',
              );
            if (name == 'listeningTest') {
              await api.commands.resume(commandId: 'play');
              await api.commands.startTuningTest(commandId: 'test');
            }
            if (name == 'hearingCheck')
              await api.commands.startHearingCheck(commandId: 'check');
          }
          if (name == 'appUpdates')
            api.setAppUpdate(
              'available',
              version: '0.2.0',
              notes: 'Playback improvements',
            );
          if (name == 'readyUpdate')
            api.setAppUpdate(
              'ready',
              version: '0.2.0',
              reason: 'Allow Xendale to install unknown apps, then tap Update again.',
            );
          if (name == 'crashReports')
            api.setCrashes([
              'Closed unexpectedly (native crash) · 2026-12-22 17:31',
              'Closed unexpectedly · 2026-12-21 09:12',
            ]);
          if (name == 'noCrashes') api.setCrashes([]);
          if (name == 'localFiles')
            api.setLocalFolders([
              (
                folderId: 'f1',
                displayLabel: 'Music',
                trackCount: 153,
                lastScan: null,
                scanning: false,
                progress: 1.0,
                errors: <String>[],
              ),
              (
                folderId: 'f2',
                displayLabel: 'Recordings',
                trackCount: 0,
                lastScan: null,
                scanning: false,
                progress: 0.0,
                errors: ['permission_needed'],
              ),
            ]);
          if (name == 'searchResults' || name == 'searchMenu')
            await api.commands.search(
              commandId: 'results',
              query: 'Mazha',
              kind: SearchKind.all,
            );
          if (name == 'sources') api.setOffline(true);
          if (name == 'eq')
            await api.commands.selectEqPreset(
              commandId: 'eq',
              name: 'Bass boost',
            );
          if (name == 'importLink')
            await api.commands.previewImport(
              commandId: 'fixture',
              link: Uri.https('example.invalid', 'playlist').toString(),
            );
          final l = Luma(
            api,
            (h) => Image.asset(
              'assets/cover${(h as SampleArt).index}.jpg',
              fit: BoxFit.cover,
            ),
            capabilities: {
              UiCapability.queuePoints,
              UiCapability.linkedPlaylists,
              UiCapability.dislikes,
              UiCapability.createPlaylist,
              UiCapability.headphoneTuning,
              UiCapability.loudnessWarning,
              if (name == 'importLink') UiCapability.importLink,
            },
          );
          tester.view.devicePixelRatio = 1;
          tester.view.physicalSize = Size(
            wide ? 1120 : 384,
            name == 'mini'
                ? 120
                : wide
                ? 844
                : 845,
          );
          addTearDown(tester.view.reset);
          Future<void> paint(double scale) async {
            await tester.pumpWidget(
              MaterialApp(
                debugShowCheckedModeBanner: false,
                theme: skin(brightness),
                home: Builder(
                  builder: (c) => MediaQuery(
                    data: MediaQuery.of(c)
                        .copyWith(textScaler: TextScaler.linear(scale)),
                    child: Scaffold(
                      body: Align(
                        alignment: Alignment.topCenter,
                        child: ConstrainedBox(
                          constraints: BoxConstraints(
                            maxWidth: wide
                                ? (name == 'desktop' ? 1120 : 760)
                                : 390,
                          ),
                          child: slot == null
                              ? Builder(builder: (c) => parts[name]!(c, l))
                              : l.block(slot),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            );
            await tester.pumpAndSettle();
          }

          await paint(1);
          if (name == 'tasteArtists') {
            await tester.tap(find.text('Next'));
            await tester.pumpAndSettle();
            await api.commands.setTasteArtist(
              commandId: 'artist',
              artistId: api.taste.current.artists.first.artistId,
              on: true,
            );
            await tester.pumpAndSettle();
          }
          if (name == 'crashReports' || name == 'noCrashes') {
            await tester.tap(find.text('Crash reports'));
            await tester.pumpAndSettle();
          }
          final label = const {
            'volume': 'Volume',
            'seekBar': 'Playback position',
            'versionPicker': 'Version picker',
            'queueRow': 'Mazha',
          }[name];
          if (label != null)
            expect(find.bySemanticsLabel(RegExp(label)), findsWidgets);
          await tester.runAsync(() async {
            await Future.wait([
              for (int i = 0; i < 8; i++)
                precacheImage(
                  AssetImage('assets/cover$i.jpg'),
                  tester.element(find.byType(Scaffold)),
                ),
            ]);
          });
          await tester.pumpAndSettle();
          final menu = name == 'searchMenu' || name == 'queueMenu';
          if (menu) {
            await tester.tap(find.byTooltip(RegExp('More options for')).first);
            await tester.pumpAndSettle();
            expect(
              find.text('Like').evaluate().isNotEmpty ||
                  find.text('Unlike').evaluate().isNotEmpty,
              isTrue,
            );
          }
          await expectLater(
            menu ? find.byType(MaterialApp) : find.byType(Scaffold),
            matchesGoldenFile(
              'goldens/$name-${wide ? 'desktop' : 'phone'}-${brightness.name}.png',
            ),
          );
          if (name == 'queue' && !wide) {
            tester.view.physicalSize = const Size(360, 640);
            await paint(2);
            await expectLater(
              find.byType(Scaffold),
              matchesGoldenFile(
                'goldens/queue-compact-large-${brightness.name}.png',
              ),
            );
          }
          if (menu) {
            Navigator.of(tester.element(find.byType(Scaffold))).pop();
            await tester.pumpAndSettle();
          }
          if (name == 'mini') tester.view.physicalSize = const Size(360, 260);
          await paint(2);
          if (name == 'listeningTest')
            await api.commands.pause(commandId: 'stop');
          expect(tester.takeException(), isNull);
        }, tags: ["golden"]);
      }
    }
  }
  testWidgets('search groups versions, play next handles stale revision', (
    t,
  ) async {
    final api = FakeAppApi();
    addTearDown(api.dispose);
    await t.pumpWidget(
      MaterialApp(home: LumaShell(Luma(api, (_) => const SizedBox()))),
    );
    await t.tap(find.byTooltip('Search'));
    await t.pumpAndSettle();
    await t.enterText(find.byType(TextFormField), 'Mazha');
    await t.pump(const Duration(milliseconds: 300));
    await t.pumpAndSettle();
    expect(api.search.current.groups.single.versions.length, 2);
    api.rejectNextEdit();
    await t.tap(find.byTooltip('More options for മഴ').first);
    await t.pumpAndSettle();
    await t.tap(find.text('Play next'));
    await t.pumpAndSettle();
    expect(find.textContaining('Queue changed'), findsOneWidget);
  });

  testWidgets('seek retains draft until a newer sample', (t) async {
    final f = FakeAppApi()..deferSeek = true;
    addTearDown(f.dispose);
    final l = Luma(f, (_) => const SizedBox());
    await t.pumpWidget(
      MaterialApp(
        theme: skin(Brightness.dark, oled: true),
        home: Scaffold(body: l.block(Slot.player)),
      ),
    );
    await t.pumpAndSettle();
    Slider seek() => t.widget<Slider>(find.byType(Slider).first);
    seek().onChanged!(90000);
    seek().onChangeEnd!(90000);
    await t.pump();
    expect(seek().value, 90000);
    expect(f.playback.current.positionMs, 42000);
    await t.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 3)),
    );
    f.flushSeek();
    await t.pumpAndSettle();
    expect(f.playback.current.positionMs, 90000);
    await f.commands.seekBy(commandId: 'update', ms: 5000);
    await t.pumpAndSettle();
    expect(seek().value, 95000);
  });
  testWidgets('semantics debugger and fallback playlist picker', (t) async {
    final f = FakeAppApi();
    addTearDown(f.dispose);
    final l = Luma(f, (_) => const SizedBox());
    await t.pumpWidget(
      MaterialApp(
        showSemanticsDebugger: true,
        home: Scaffold(
          body: Builder(
            builder: (c) => l.parts.endControl(c, l, f.queue.current),
          ),
        ),
      ),
    );
    await t.pumpAndSettle();
    expect(t.takeException(), isNull);
    await t.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: Builder(
            builder: (c) => l.parts.endControl(c, l, f.queue.current),
          ),
        ),
      ),
    );
    await t.pumpAndSettle();
    await t.tap(find.text('When the queue ends'));
    await t.pumpAndSettle();
    await t.tap(find.text('Play fallback playlist'));
    await t.pumpAndSettle();
    final revision = f.queue.current.revision;
    await f.commands.setShuffle(
      commandId: 'during-picker',
      expectedRevision: revision,
      mode: Shuffle.tracks,
    );
    await t.pumpAndSettle();
    expect(f.queue.current.revision, greaterThan(revision));
    await t.tap(find.text('Slow mornings'));
    await t.pumpAndSettle();
    expect(f.queue.current.playlistId, 'slow');
  });

  testWidgets('desktop keyboard controls and lyrics panel', (t) async {
    t.view.devicePixelRatio = 1;
    t.view.physicalSize = const Size(1200, 850);
    addTearDown(t.view.reset);
    final f = FakeAppApi();
    addTearDown(f.dispose);
    await t.pumpWidget(
      MaterialApp(
        theme: skin(Brightness.light),
        home: LumaShell(Luma(f, (_) => const SizedBox())),
      ),
    );
    await t.pumpAndSettle();
    await t.sendKeyEvent(LogicalKeyboardKey.arrowRight);
    await t.pump();
    expect(f.playback.current.positionMs, 52000);
    await t.sendKeyEvent(LogicalKeyboardKey.space);
    await t.pump();
    expect(f.playback.current.status, Status.playing);
    await t.sendKeyEvent(LogicalKeyboardKey.space);
    await t.pumpAndSettle();
    await t.tap(find.text('Lyrics'));
    await t.pumpAndSettle();
    expect(find.textContaining('quiet road'), findsOneWidget);
  });

  testWidgets('periodic sample before seek ack cannot release draft', (
    t,
  ) async {
    final f = FakeAppApi()
      ..deferSeek = true
      ..seekGate = Completer<Reply>();
    addTearDown(f.dispose);
    final l = Luma(f, (_) => const SizedBox(), nextId: () => 'test-id');
    await t.pumpWidget(MaterialApp(home: Scaffold(body: l.block(Slot.player))));
    await t.pumpAndSettle();
    Slider seek() => t.widget<Slider>(find.byType(Slider).first);
    seek().onChanged!(90000);
    seek().onChangeEnd!(90000);
    await t.runAsync(
      () => Future<void>.delayed(const Duration(milliseconds: 4)),
    );
    f.samplePosition(43000);
    await t.pumpAndSettle();
    expect(seek().value, 90000);
    f.seekGate!.complete(const Ack());
    await t.pumpAndSettle();
    expect(seek().value, 90000);
    f.flushSeek();
    await t.pumpAndSettle();
    expect(seek().value, 90000);
  });
  testWidgets('draft slider bounds drag traffic and waits for confirmation', (
    t,
  ) async {
    final calls = <double>[];
    Future<void> paint(double v, {bool release = false}) async {
      await t.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: DraftSlider(
              value: v,
              max: 100,
              releaseOnly: release,
              format: (v) => '$v',
              commit: (v) async {
                calls.add(v);
                return const Ack();
              },
            ),
          ),
        ),
      );
    }

    await paint(0);
    Slider slider() => t.widget<Slider>(find.byType(Slider));
    for (int i = 1; i <= 50; i++) {
      slider().onChanged!(i.toDouble());
    }
    slider().onChangeEnd!(50);
    await paint(20);
    expect(calls, [1, 50]);
    expect(slider().value, 50);
    await paint(50);
    await paint(55, release: true);
    expect(slider().value, 55);
    slider().onChanged!(69);
    expect(calls.length, 2);
    slider().onChangeEnd!(69);
    expect(calls.last, 69);
  });
  test('skin can replace individual roles', () {
    const base = LumaTokens();
    final skin = base.copyWith(spaceM: 21);
    expect(skin.spaceM, 21);
    expect(skin.radiusM, base.radiusM);
  });

  testWidgets('create a playlist with a button and reject blank names', (
    t,
  ) async {
    final f = FakeAppApi();
    addTearDown(f.dispose);
    await t.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: Luma(
            f,
            (_) => const SizedBox(),
            capabilities: const {UiCapability.createPlaylist},
          ).block(Slot.library),
        ),
      ),
    );
    await t.tap(find.byTooltip('Create playlist'));
    await t.pumpAndSettle();
    await t.enterText(find.byType(TextField), '   ');
    await t.pump();
    expect(
      t
          .widget<FilledButton>(find.widgetWithText(FilledButton, 'Create'))
          .onPressed,
      isNull,
    );
    await t.enterText(find.byType(TextField), ' Evening ');
    await t.pump();
    await t.tap(find.text('Create'));
    await t.pumpAndSettle();
    expect(f.library.current.playlists.last.title, 'Evening');
  });

  testWidgets('synced lyrics use offset and follow the sampled position', (
    t,
  ) async {
    final f = FakeAppApi();
    addTearDown(f.dispose);
    await t.pumpWidget(
      MaterialApp(
        home: MediaQuery(
          data: const MediaQueryData(disableAnimations: true),
          child: Scaffold(
            body: Luma(
              f,
              (_) => const SizedBox(),
              capabilities: const {UiCapability.lyricsOffset},
            ).block(Slot.lyrics),
          ),
        ),
      ),
    );
    await t.pumpAndSettle();
    String active() {
      final row = t.widget<ListTile>(
        find.byWidgetPredicate((w) => w is ListTile && w.selected),
      );
      return (row.title as Text).data!;
    }

    expect(active(), contains('quiet road'));
    await t.tap(find.byTooltip('Lyrics later by 100 milliseconds'));
    await t.pumpAndSettle();
    expect(find.text('100 ms'), findsOneWidget);
    expect(active(), contains('Streetlights'));
    f.samplePosition(60000);
    await t.pumpAndSettle();
    expect(active(), contains('morning'));
  });
}
