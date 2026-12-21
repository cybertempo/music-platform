part of '../ui.dart';

Widget action(String name, IconData icon, VoidCallback? tap, {Color? color}) =>
    IconButton(
      tooltip: name,
      icon: Icon(icon, color: color),
      onPressed: tap,
    );
