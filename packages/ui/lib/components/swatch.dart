part of '../ui.dart';

class _Swatch extends StatelessWidget {
  const _Swatch({
    required this.profile,
    required this.selected,
    required this.onTap,
  });
  final ColourProfile profile;
  final bool selected;
  final VoidCallback onTap;
  @override
  Widget build(BuildContext c) {
    final t = c.tokens;
    final colors = c.colors;
    final shape = RoundedRectangleBorder(
      borderRadius: BorderRadius.circular(t.radiusM),
    );
    return Semantics(
      label: profile.label,
      button: true,
      selected: selected,
      onTap: onTap,
      excludeSemantics: true,
      child: Material(
        shape: shape,
        color: selected
            ? Color.alphaBlend(
                colors.primary.withValues(alpha: .10),
                colors.surfaceContainer,
              )
            : colors.surfaceContainer,
        child: InkWell(
          customBorder: shape,
          onTap: onTap,
          focusColor: colors.primary.withValues(alpha: .17),
          child: Container(
            decoration: BoxDecoration(
              borderRadius: shape.borderRadius,
              border: Border.all(
                color: selected ? colors.primary : colors.outlineVariant,
                width: selected ? t.spinnerStroke : t.hairline,
              ),
            ),
            padding: EdgeInsets.symmetric(
              horizontal: t.spaceM,
              vertical: t.railInset,
            ),
            child: Row(
              children: [
                Container(
                  width: t.brandIcon,
                  height: t.brandIcon,
                  decoration: BoxDecoration(
                    color: profile.accent,
                    shape: BoxShape.circle,
                    border: Border.all(
                      color: colors.onSurface.withValues(alpha: .22),
                    ),
                  ),
                  child: selected
                      ? Icon(
                          Icons.check_rounded,
                          color: const Color(0xff101112),
                          size: t.spinnerSize,
                        )
                      : null,
                ),
                SizedBox(width: t.spaceM),
                Expanded(
                  child: Text(
                    profile.label,
                    style: TextStyle(
                      fontSize: t.caption,
                      fontWeight: selected ? FontWeight.w800 : FontWeight.w600,
                      color: selected ? colors.primary : colors.onSurface,
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
