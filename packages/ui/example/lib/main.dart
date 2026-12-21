import 'package:app_api/app_api.dart';
import 'package:material_ui/material_ui.dart';
import 'package:app_api/testing/fake_app_api.dart';
import 'package:ui/ui.dart';

void main() {
  final fake = FakeAppApi();
  final luma = Luma(
    fake,
    (handle) => handle is SampleArt
        ? Image.asset(
            'assets/cover${handle.index}.jpg',
            package: 'ui',
            fit: BoxFit.cover,
          )
        : const Icon(Icons.music_note),
  );
  runApp(
    MaterialApp(
      debugShowCheckedModeBanner: false,
      theme: skin(Brightness.light),
      darkTheme: skin(Brightness.dark),
      themeMode: ThemeMode.dark,
      home: Scaffold(
        body: LumaShell(luma),
        floatingActionButtonLocation: FloatingActionButtonLocation.endTop,
        floatingActionButton: PopupMenuButton<String>(
          tooltip: 'Preview scenarios',
          onSelected: (v) {
            if (v == 'stale') {
              fake.rejectNextEdit();
            } else if (v == 'Provider outage') {
              fake.setOffline(false);
              fake.setProviderOutage(
                SourceDownReason.blocked_by_provider,
                retryAfter: DateTime.now()
                    .add(const Duration(minutes: 15))
                    .millisecondsSinceEpoch,
              );
            } else {
              fake.setOffline(v == 'offline');
            }
          },
          itemBuilder: (_) => [
            for (final v in ['online', 'offline', 'Provider outage', 'stale'])
              PopupMenuItem(
                value: v,
                child: Text(v == 'stale' ? 'Reject next queue edit' : v),
              ),
          ],
        ),
      ),
    ),
  );
}
