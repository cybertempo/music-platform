part of '../ui.dart';

void _open(BuildContext c, Slot s) =>
    c.findAncestorStateOfType<_ShellState>()?.open(s);
