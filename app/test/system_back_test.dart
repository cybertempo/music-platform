import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:music_app/platform/system_back.dart';

void main() {
  testWidgets('a recreated activity is told again that Back stays in the app', (
    t,
  ) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    final sent = <Object?>[];
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (call) async {
        if (call.method == 'SystemNavigator.setFrameworkHandlesBack') {
          sent.add(call.arguments);
        }
        return null;
      },
    );
    final back = SystemBack()..attach();
    void state(AppLifecycleState s) => back.didChangeAppLifecycleState(s);

    state(AppLifecycleState.resumed);
    sent.clear();
    back.onNavigation(const NavigationNotification(canHandlePop: true));
    expect(sent, [true]);

    // The activity goes away while music plays, and a new one is made.
    state(AppLifecycleState.detached);
    sent.clear();
    back.onNavigation(const NavigationNotification(canHandlePop: true));
    expect(sent, isEmpty, reason: 'no activity to tell');
    state(AppLifecycleState.resumed);
    expect(sent, [true]);

    back.onNavigation(const NavigationNotification(canHandlePop: false));
    expect(sent.last, false);
    back.detach();
    debugDefaultTargetPlatformOverride = null;
  });
}
