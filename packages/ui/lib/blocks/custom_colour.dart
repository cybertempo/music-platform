part of '../ui.dart';

const customColourKey = 'appearance.customColour';
Color? _parseAccent(Object? hex) =>
    hex is String && RegExp(r'^#[0-9a-fA-F]{6}$').hasMatch(hex)
    ? Color(0xff000000 | int.parse(hex.substring(1), radix: 16))
    : null;
Color? customAccent(Map<String, Object> prefs) =>
    prefs[colourProfileKey] == 'custom'
    ? _parseAccent(prefs[customColourKey])
    : null;
String _hex(Color c) =>
    '#${c.toARGB32().toRadixString(16).substring(2).toUpperCase()}';

Color readableAccent(Color picked) {
  return _readableTone(HSLColor.fromColor(picked));
}

Color _readableTone(HSLColor hsl) {
  for (var l = hsl.lightness; l < 1; l += 1 / 255) {
    final c = Color(hsl.withLightness(l).toColor().toARGB32());
    final bg = Color.alphaBlend(
      c.withValues(alpha: .1),
      const Color(0xff1c1e20),
    );
    if ((c.computeLuminance() + .05) / (bg.computeLuminance() + .05) >= 4.5)
      return c;
  }
  return const Color(0xffffffff);
}

final _spectrum = SweepGradient(
  colors: [
    for (int i = 0; i <= 6; i++)
      HSLColor.fromAHSL(1, (i * 60) % 360, 1, .5).toColor(),
  ],
);

Future<void> _chooseColour(BuildContext c, Luma l, Color initial) async {
  final colour = await showModalBottomSheet<Color>(
    context: c,
    useSafeArea: true,
    isScrollControlled: true,
    enableDrag: false,
    backgroundColor: c.colors.surfaceContainer,
    showDragHandle: true,
    builder: (_) => _Picker(initial),
  );
  if (colour == null || !c.mounted) return;
  final ok = await send(
    c,
    l.cmd.setUiPref(commandId: l.id, key: customColourKey, value: _hex(colour)),
  );
  if (ok && c.mounted)
    await send(
      c,
      l.cmd.setUiPref(commandId: l.id, key: colourProfileKey, value: 'custom'),
    );
}

class _Picker extends StatefulWidget {
  const _Picker(this.initial);
  final Color initial;
  @override
  State<_Picker> createState() => _PickerState();
}

class _PickerState extends State<_Picker> {
  bool sliders = false;
  late Color raw = widget.initial;
  late HSLColor tone = HSLColor.fromColor(raw);
  double minimum(double h, double s) =>
      HSLColor.fromColor(_readableTone(HSLColor.fromAHSL(1, h, s, 0)))
          .lightness;

  void change(double h, double s, double b) {
    final floor = minimum(h, s);
    setState(() {
      tone = HSLColor.fromAHSL(1, h, s, b.clamp(floor, 1));
      raw = _readableTone(tone);
    });
  }

  Future<void> edit() async {
    String value = _hex(raw);
    final picked = await showDialog<Color>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, update) => AlertDialog(
          title: const Text('Colour code'),
          content: TextFormField(
            initialValue: value,
            autofocus: true,
            decoration: InputDecoration(
              labelText: '#RRGGBB',
              errorText: _parseAccent(value) == null
                  ? 'Enter six hexadecimal digits'
                  : null,
            ),
            onChanged: (v) =>
                update(() => value = v.startsWith('#') ? v : '#$v'),
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(ctx),
              child: const Text('Cancel'),
            ),
            FilledButton(
              onPressed: _parseAccent(value) == null
                  ? null
                  : () => Navigator.pop(ctx, _parseAccent(value)),
              child: const Text('Preview'),
            ),
          ],
        ),
      ),
    );
    if (picked != null && mounted)
      setState(() {
        raw = picked;
        tone = HSLColor.fromColor(raw);
      });
  }

  @override
  Widget build(BuildContext c) {
    final h = tone.hue, s = tone.saturation;
    final min = minimum(h, s);
    final accent = readableAccent(raw);
    final light = Theme.of(c).brightness == Brightness.light;
    final preview = light ? _lightPrimary(tone, custom: true) : accent;
    final ink = light ? const Color(0xffffffff) : const Color(0xff101112);
    Widget slider(
      String name,
      double v,
      double low,
      double high,
      ValueChanged<double> set,
    ) => Row(
      children: [
        Expanded(flex: 2, child: Text(name, style: c.detail)),
        const SizedBox(width: 8),
        Expanded(
          flex: 5,
          child: Semantics(
            label: name,
            child: Stack(
              alignment: Alignment.center,
              children: [
                if (name == 'Brightness')
                  Container(
                    height: 12,
                    decoration: BoxDecoration(
                      borderRadius: BorderRadius.circular(12),
                      gradient: LinearGradient(
                        colors: [
                          tone.withLightness(low).toColor(),
                          tone.withLightness((1 + low) / 2).toColor(),
                          const Color(0xffffffff),
                        ],
                      ),
                    ),
                  ),
                SliderTheme(
                  data: SliderTheme.of(c).copyWith(
                    padding: const EdgeInsets.symmetric(vertical: 14),
                    thumbColor: preview,
                    trackHeight: name == 'Brightness' ? 0 : 4,
                  ),
                  child: Slider(
                    key: ValueKey(name),
                    min: low,
                    max: high,
                    value: v.clamp(low, high),
                    activeColor: preview,
                    semanticFormatterCallback: (x) => name == 'Hue'
                        ? '${x.round()} degrees'
                        : '${(x * 100).round()} percent',
                    onChanged: set,
                  ),
                ),
              ],
            ),
          ),
        ),
      ],
    );
    return SafeArea(
      child: SingleChildScrollView(
        padding: EdgeInsets.fromLTRB(
          20,
          0,
          20,
          20 + MediaQuery.viewInsetsOf(c).bottom,
        ),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            GestureDetector(
              behavior: HitTestBehavior.opaque,
              onVerticalDragEnd: (e) {
                if ((e.primaryVelocity ?? 0) > 300) Navigator.pop(c);
              },
              child: Row(
                children: [
                  const Expanded(
                    child: Text(
                      'Choose your own colour',
                      style: TextStyle(
                        fontSize: 18,
                        fontWeight: FontWeight.w800,
                      ),
                    ),
                  ),
                  IconButton(
                    tooltip: 'Hue and saturation',
                    isSelected: sliders,
                    onPressed: () => setState(() => sliders = !sliders),
                    icon: Icon(Icons.tune),
                  ),
                ],
              ),
            ),
            const SizedBox(height: 8),
            if (!sliders)
              Center(
                child: SizedBox.square(
                  dimension: 232,
                  child: LayoutBuilder(
                    builder: (_, d) {
                      void pick(Offset p) {
                        final delta = p - d.biggest.center(Offset.zero);
                        change(
                          (delta.direction * 180 / 3.141592653589793) % 360,
                          (delta.distance * 2 / d.maxWidth).clamp(0, 1),
                          tone.lightness,
                        );
                      }

                      return GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onPanDown: (e) => pick(e.localPosition),
                        onPanUpdate: (e) => pick(e.localPosition),
                        child: CustomPaint(
                          key: const ValueKey('wheel'),
                          painter: _Wheel(h, s),
                        ),
                      );
                    },
                  ),
                ),
              ),
            const SizedBox(height: 12),
            slider(
              'Brightness',
              tone.lightness,
              min,
              1,
              (v) => change(h, s, v),
            ),
            if (sliders) ...[
              slider('Hue', h, 0, 360, (v) => change(v, s, tone.lightness)),
              slider(
                'Saturation',
                s,
                0,
                1,
                (v) => change(h, v, tone.lightness),
              ),
            ],
            Container(
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(
                color: c.colors.surface,
                borderRadius: BorderRadius.circular(16),
              ),
              child: Wrap(
                spacing: 12,
                runSpacing: 8,
                crossAxisAlignment: WrapCrossAlignment.center,
                alignment: WrapAlignment.spaceBetween,
                children: [
                  CircleAvatar(
                    backgroundColor: preview,
                    foregroundColor: ink,
                    child: Icon(Icons.play_arrow),
                  ),
                  Column(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Text(
                        'Now playing',
                        style: TextStyle(
                          color: preview,
                          fontWeight: FontWeight.bold,
                        ),
                      ),
                      const SizedBox(height: 6),
                      SizedBox(
                        width: 106,
                        child: LinearProgressIndicator(
                          value: .7,
                          color: preview,
                        ),
                      ),
                    ],
                  ),
                  TextButton.icon(
                    onPressed: edit,
                    icon: Icon(Icons.edit, size: 16),
                    label: Text(_hex(raw)),
                  ),
                ],
              ),
            ),
            if (!light && accent.toARGB32() != raw.toARGB32())
              const Text('Made a little lighter so text stays readable'),
            const SizedBox(height: 12),
            Wrap(
              alignment: WrapAlignment.end,
              spacing: 12,
              children: [
                TextButton(
                  onPressed: () => Navigator.pop(c),
                  child: const Text('Cancel'),
                ),
                FilledButton(
                  style: FilledButton.styleFrom(
                    backgroundColor: preview,
                    foregroundColor: ink,
                  ),
                  onPressed: () => Navigator.pop(c, raw),
                  child: const Text('Use this colour'),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

class _Wheel extends CustomPainter {
  const _Wheel(this.h, this.s);
  final double h, s;
  @override
  void paint(Canvas canvas, Size size) {
    final center = size.center(Offset.zero), r = size.shortestSide / 2;
    final rect = Offset.zero & size;
    canvas.drawCircle(
      center,
      r,
      Paint()..shader = _spectrum.createShader(rect),
    );
    canvas.drawCircle(
      center,
      r,
      Paint()
        ..shader = const RadialGradient(
          colors: [Color(0xffbfbfbf), Color(0x00ffffff)],
        ).createShader(rect),
    );
    final cursor =
        center + Offset.fromDirection(h * 3.141592653589793 / 180, r * s);
    for (final color in [const Color(0x55000000), const Color(0xffffffff)])
      canvas.drawCircle(
        cursor,
        11,
        Paint()
          ..style = PaintingStyle.stroke
          ..strokeWidth = (color.a == 1 ? 3 : 5)
          ..color = color,
      );
  }

  @override
  bool shouldRepaint(_Wheel old) => old.h != h || old.s != s;
}
