part of '../ui.dart';

Future<void> _exportReport(BuildContext c, Luma l) async {
  final desktop = switch (Theme.of(c).platform) {
    TargetPlatform.macOS ||
    TargetPlatform.windows ||
    TargetPlatform.linux => true,
    _ => false,
  };
  final result = await l.cmd.exportDiagnostics(commandId: l.id);
  if (!c.mounted) return;
  if (result is Rejected) {
    if (result.reason != ErrorCode.cancelled) notice(c, explain(result.reason));
    return;
  }
  notice(
    c,
    desktop ? 'Crash report saved' : 'Crash report copied — paste it to Claude',
  );
}

Widget crashReports(BuildContext c, Luma l) => watch(l.api.diagnostics, (
  diagnostics,
) {
  if (diagnostics case Supported(:final value)) {
    return Card(
      margin: EdgeInsets.only(top: c.tokens.spaceM),
      child: ExpansionTile(
        // Its own storage slot: without a key it reads the page's scroll offset.
        key: const PageStorageKey('crashReports'),
        tilePadding: EdgeInsets.symmetric(horizontal: c.tokens.spaceL),
        leading: const Icon(Icons.bug_report_outlined),
        title: const Text('Crash reports'),
        onExpansionChanged: (open) {
          if (open) send(c, l.cmd.runDiagnostics(commandId: l.id));
        },
        expandedCrossAxisAlignment: CrossAxisAlignment.stretch,
        childrenPadding: EdgeInsets.fromLTRB(
          c.tokens.spaceM,
          0,
          c.tokens.spaceM,
          c.tokens.spaceM,
        ),
        children: [
          for (final row in value)
            Padding(
              padding: EdgeInsets.only(bottom: c.tokens.spaceS),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Icon(
                    row.pass ? Icons.check_circle_outline : Icons.error_outline,
                    color: row.pass ? c.colors.primary : c.colors.error,
                  ),
                  SizedBox(width: c.tokens.spaceS),
                  Expanded(
                    child: Text(
                      row.pass && value.length == 1
                          ? 'No crashes recorded'
                          : row.detail,
                    ),
                  ),
                ],
              ),
            ),
          Align(
            alignment: Alignment.centerLeft,
            child: OutlinedButton.icon(
              icon: const Icon(Icons.copy_outlined),
              onPressed: () => _exportReport(c, l),
              label: const Text('Copy crash report'),
            ),
          ),
        ],
      ),
    );
  }
  return const SizedBox.shrink();
});
