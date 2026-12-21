part of '../ui.dart';

class DraftSlider extends StatefulWidget {
  const DraftSlider({
    super.key,
    required this.value,
    required this.max,
    this.min = 0,
    this.divisions,
    required this.format,
    required this.commit,
    this.releaseOnly = false,
    this.integer = false,
  });
  final double value, min, max;
  final int? divisions;
  final String Function(double) format;
  final Future<Reply> Function(double) commit;
  final bool releaseOnly, integer;
  @override
  State<DraftSlider> createState() => _DraftSliderState();
}

class _DraftSliderState extends State<DraftSlider> {
  double? draft;
  bool dragging = false;
  Duration? last;
  int generation = 0;
  @override
  void didUpdateWidget(DraftSlider old) {
    super.didUpdateWidget(old);
    if (!dragging && widget.value == draft) draft = null;
  }

  Future<void> submit(double v, bool finalValue) async {
    final token = ++generation;
    final result = await widget.commit(v);
    if (!mounted || generation != token) return;
    if (result is Rejected) {
      setState(() => draft = null);
      notice(
        context,
        result.reason == ErrorCode.unavailable && result.message.isNotEmpty
            ? result.message
            : explain(result.reason),
      );
    } else if (finalValue && widget.value == v) {
      setState(() => draft = null);
    }
  }

  @override
  Widget build(BuildContext c) => Slider(
    min: widget.min,
    max: widget.max,
    divisions: widget.divisions,
    value: (draft ?? widget.value).clamp(widget.min, widget.max),
    semanticFormatterCallback: widget.format,
    onChanged: (v) {
      setState(() {
        dragging = true;
        draft = widget.integer ? v.roundToDouble() : v;
      });
      final now = SchedulerBinding.instance.currentSystemFrameTimeStamp;
      if (!widget.releaseOnly &&
          (last == null || now - last! >= c.tokens.tick)) {
        last = now;
        submit(v, false);
      }
    },
    onChangeEnd: (v) {
      setState(() {
        draft = widget.integer ? v.roundToDouble() : v;
        dragging = false;
        last = null;
      });
      submit(v, true);
    },
  );
}
