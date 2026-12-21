part of '../ui.dart';

/// Build only the viewport plus Flutter's cache, even for very long snapshots.
Widget _lazyRows({
  required EdgeInsets padding,
  required List<Widget> header,
  required int count,
  required IndexedWidgetBuilder row,
  List<Widget> footer = const [],
}) => ListView.builder(
  padding: padding,
  itemCount: header.length + count + footer.length,
  itemBuilder: (c, i) {
    if (i < header.length) return header[i];
    final offset = i - header.length;
    return offset < count ? row(c, offset) : footer[offset - count];
  },
);
