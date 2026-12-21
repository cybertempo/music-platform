part of '../ui.dart';

void _sheet(BuildContext c, Widget child) => showModalBottomSheet<void>(
  context: c,
  isScrollControlled: true,
  showDragHandle: true,
  useSafeArea: true,
  builder: (ctx) => SizedBox(
    height: MediaQuery.sizeOf(ctx).height * c.tokens.sheetFraction,
    child: ScaffoldMessenger(child: Scaffold(body: child)),
  ),
);
