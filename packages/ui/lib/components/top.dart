part of '../ui.dart';

EdgeInsets _pagePadding(BuildContext c) => EdgeInsets.fromLTRB(
  c.tokens.pageInset,
  0,
  c.tokens.pageInset,
  c.tokens.pageInset,
);

Widget _sectionHeading(BuildContext c, String name) => Semantics(
  header: true,
  child: Text(
    name,
    style: Theme.of(c).textTheme.titleLarge?.copyWith(
      fontSize: LumaTokens.sectionTitleSize,
      fontWeight: FontWeight.w800,
    ),
  ),
);

Widget top(
  BuildContext c,
  String name, {
  Widget? trailing,
  bool back = false,
  bool singleLine = false,
  Luma? settings,
}) {
  final gear = MediaQuery.sizeOf(c).width < c.tokens.desktop ? settings : null;
  return ConstrainedBox(
    constraints: const BoxConstraints(minHeight: LumaTokens.pageHeaderHeight),
    child: Row(
      children: [
        if (back)
          Transform.translate(
            offset: const Offset(-LumaTokens.headerIconOffset, 0),
            child: action('Back', Icons.arrow_back, () => _back(c)),
          ),
        Expanded(
          child: Semantics(
            header: true,
            child: Text(
              name,
              style: c.headline,
              maxLines: singleLine ? 1 : null,
              overflow: singleLine ? TextOverflow.ellipsis : null,
            ),
          ),
        ),
        if (trailing != null)
          Transform.translate(
            offset: Offset(gear == null ? LumaTokens.headerIconOffset : 0, 0),
            child: trailing,
          ),
        if (gear != null)
          Transform.translate(
            offset: const Offset(LumaTokens.headerIconOffset, 0),
            child: IconButton(
              tooltip: 'Settings',
              onPressed: () => _open(c, Slot.settings),
              icon: _settingsIcon(c, gear, Icons.settings_outlined),
            ),
          ),
      ],
    ),
  );
}

String _displayLabel(String name) {
  if (name.isEmpty) return name;
  final words = name
      .replaceAll('_', ' ')
      .replaceAllMapped(RegExp(r'[A-Z]'), (m) => ' ${m[0]!.toLowerCase()}')
      .trim();
  if (words.isEmpty) return name;
  return words[0].toUpperCase() + words.substring(1);
}
