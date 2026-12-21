part of '../ui.dart';

Widget top(BuildContext c, String name, [Widget? trailing]) => Row(
  children: [
    Expanded(child: Text(name, style: c.headline)),
    ?trailing,
  ],
);
