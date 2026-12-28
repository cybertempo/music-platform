import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

/// Tells Android whether Back has somewhere to go inside the app.
///
/// Flutter sends this only when the answer changes. The engine outlives the
/// activity here (MainActivity), so an activity Android recreates starts out not
/// knowing, and Back would leave the app from any page. This remembers the last
/// answer and repeats it every time the app comes to the front.
class SystemBack with WidgetsBindingObserver {
  bool _canGoBack = false;
  bool _ready = false;

  void attach() {
    final binding = WidgetsBinding.instance;
    binding.addObserver(this);
    final state = binding.lifecycleState;
    if (state != null) didChangeAppLifecycleState(state);
  }

  void detach() => WidgetsBinding.instance.removeObserver(this);

  /// For [WidgetsApp.onNavigationNotification], which this replaces.
  bool onNavigation(NavigationNotification notification) {
    _canGoBack = notification.canHandlePop;
    if (_ready) _send();
    return true;
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    // Detached: there is no activity to tell.
    _ready = state != AppLifecycleState.detached;
    if (state == AppLifecycleState.resumed) _send();
  }

  void _send() => SystemNavigator.setFrameworkHandlesBack(_canGoBack);
}
