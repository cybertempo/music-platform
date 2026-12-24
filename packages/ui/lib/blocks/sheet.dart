part of '../ui.dart';

void _sheet(BuildContext c, Widget child) {
  final l = c.findAncestorWidgetOfExactType<LumaShell>()?.luma;
  showModalBottomSheet<void>(
    context: c,
    isScrollControlled: true,
    showDragHandle: true,
    useSafeArea: true,
    builder: (ctx) => SizedBox(
      height: MediaQuery.sizeOf(ctx).height * c.tokens.sheetFraction,
      child: ScaffoldMessenger(
        child: Scaffold(body: l == null ? child : _withWarning(l, child)),
      ),
    ),
  );
}
