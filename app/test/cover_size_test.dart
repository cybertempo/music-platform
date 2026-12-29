import 'package:app_api/testing/fake_app_api.dart';
import 'package:flutter_cache_manager/flutter_cache_manager.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:music_app/api/value.dart';
import 'package:music_app/artwork.dart';
import 'package:music_app/cover_size.dart';
import 'package:ui/ui.dart';

const pic = 'https://yt3.googleusercontent.com/UAA-RHT1_go';
const full = '$pic=w1200-h1200-l90-rj';

/// Records what is asked for; nothing ever arrives.
class NoNetwork extends Fake implements BaseCacheManager, ImageCacheManager {
  final asked = <String>[];
  @override
  Stream<FileResponse> getFileStream(
    String url, {
    String? key,
    Map<String, String>? headers,
    bool? withProgress,
  }) {
    asked.add(url);
    return const Stream.empty();
  }

  @override
  Stream<FileResponse> getImageFile(
    String url, {
    String? key,
    Map<String, String>? headers,
    bool? withProgress,
    int? maxHeight,
    int? maxWidth,
  }) => getFileStream(url);
}

void main() {
  test('fetches what the screen can show', () {
    // OnePlus 15R: 3.5 pixels per point. A song row, a home tile, the player.
    expect(coverPx(50 * 3.5, savingData: false), 226);
    expect(coverPx(160 * 3.5, savingData: false), 544);
    expect(coverPx(1060, savingData: false), 1200);
    expect(coverPx(3000, savingData: false), 1200);
    expect(coverPx(double.infinity, savingData: false), 1200);
  });

  test('data saver halves it', () {
    expect(coverPx(50 * 3.5, savingData: true), 120);
    expect(coverPx(1060, savingData: true), 544);
    expect(coverPx(double.infinity, savingData: true), 544);
  });

  test('resizes only covers whose server has sizes', () {
    expect(resizedCover(full, 226), '$pic=w226-h226-l90-rj');
    expect(
      resizedCover('$pic=w1200-h500-p-l90-rj', 544),
      '$pic=w544-h227-p-l90-rj',
    );
    expect(resizedCover('$pic=s1200', 226), '$pic=s226');
    for (final url in [
      'https://i.ytimg.com/vi/abc/hq720.jpg',
      'https://covers.example/a=w60-h60',
      'https://evilgoogleusercontent.com/a=w60-h60',
      '$pic=rj',
      '',
    ]) {
      expect(resizedCover(url, 226), url);
    }
  });

  Future<List<String>> drawn(
    WidgetTester tester,
    double size, {
    bool saving = false,
  }) async {
    // The image cache would answer for the test before.
    PaintingBinding.instance.imageCache
      ..clear()
      ..clearLiveImages();
    final net = NoNetwork();
    final covers = Covers(() => saving, cache: net);
    await tester.pumpWidget(
      MediaQuery(
        data: const MediaQueryData(devicePixelRatio: 3.5),
        child: Directionality(
          textDirection: TextDirection.ltr,
          child: Center(
            child: SizedBox.square(
              dimension: size,
              child: covers.draw(const UrlArt(full)),
            ),
          ),
        ),
      ),
    );
    return net.asked;
  }

  testWidgets('the player shows a full cover over the list one', (t) async {
    expect(
      await drawn(t, 303),
      unorderedEquals([full, '$pic=w226-h226-l90-rj']),
    );
  });
  testWidgets('the player screen itself asks for the full cover', (t) async {
    PaintingBinding.instance.imageCache
      ..clear()
      ..clearLiveImages();
    final api = FakeAppApi();
    addTearDown(api.dispose);
    final net = NoNetwork();
    final covers = Covers(() => false, cache: net);
    t.view.devicePixelRatio = 3.5;
    t.view.physicalSize = const Size(1272, 2800);
    addTearDown(t.view.reset);
    final l = Luma(api, (_) => covers.draw(const UrlArt(full)));
    await t.pumpWidget(MaterialApp(home: Scaffold(body: l.block(Slot.player))));
    expect(net.asked, contains(full));
    await t.pumpWidget(const SizedBox());
  });
  testWidgets('a local picture is decoded near the size it is drawn', (
    t,
  ) async {
    final covers = Covers(() => true, cache: NoNetwork());
    await t.pumpWidget(
      MediaQuery(
        data: const MediaQueryData(devicePixelRatio: 3.5),
        child: Directionality(
          textDirection: TextDirection.ltr,
          child: Center(
            child: SizedBox.square(
              dimension: 50,
              child: covers.draw(const UrlArt('file:///nowhere/a.jpg')),
            ),
          ),
        ),
      ),
    );
    final image = t.widget<Image>(find.byType(Image)).image as ResizeImage;
    expect((image.width, image.policy), (452, ResizeImagePolicy.fit));
  });
  testWidgets('a song row fetches only a small one', (t) async {
    expect(await drawn(t, 50), ['$pic=w226-h226-l90-rj']);
  });
  testWidgets('data saver asks for less', (t) async {
    expect(await drawn(t, 50, saving: true), ['$pic=w120-h120-l90-rj']);
  });
}
