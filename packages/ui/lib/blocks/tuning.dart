part of '../ui.dart';

Widget _tuningLink(BuildContext c, Luma l) => ListTile(
  leading: const Icon(Icons.headphones),
  title: const Text('Headphone tuning'),
  trailing: const Icon(Icons.chevron_right),
  onTap: () => _open(c, Slot.headphoneTuning),
);

Widget headphoneTuning(BuildContext c, Luma l) {
  if (!l.supports(UiCapability.headphoneTuning)) return const SizedBox.shrink();
  return watch(l.api.outputs, (outputs) {
    final output = outputs.available
        .where((o) => o.id == outputs.selected)
        .firstOrNull;
    if (output == null)
      return const Center(child: Text('Connect an audio output.'));
    return watch(
      l.api.tuning,
      (t) => _TuningPanel(l, output, t, key: ValueKey((output.id, t.mode))),
    );
  });
}

class _TuningPanel extends StatefulWidget {
  const _TuningPanel(this.l, this.output, this.t, {super.key});
  final Luma l;
  final Output output;
  final Tuning t;
  @override
  State<_TuningPanel> createState() => _TuningState();
}

String? _match(double? after, bool bass) {
  if (after == null) return null;
  final label = after < 1
      ? 'Very close match'
      : after < 2
      ? 'Close match'
      : 'Partial match';
  return bass ? '$label · Less deep bass than the original' : label;
}

class _TuningState extends State<_TuningPanel> with WidgetsBindingObserver {
  Luma get l => widget.l;
  Tuning get t => widget.t;
  final scroll = ScrollController();
  bool busy = false, choosingTarget = false, unlisted = false, held = false;
  String? device;
  HeadphoneForm? form;
  int lookup = 0;
  int suggestionRequest = 0;
  bool searchingModels = false;
  bool suggestionsFailed = false;
  bool suggestionsReady = false;
  String query = '';
  bool lookupFailed = false;
  bool get speaker =>
      t.speaker ||
      const {'speaker', 'hdmi'}.contains(widget.output.kind.toLowerCase());
  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) search('');
    });
  }

  @override
  void didUpdateWidget(_TuningPanel old) {
    super.didUpdateWidget(old);
    if (old.t.test != null && t.test == null) {
      query = '';
      choosingTarget = false;
      unlisted = false;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) topOfPage();
      });
    }
  }

  void topOfPage() {
    if (scroll.hasClients) scroll.jumpTo(0);
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state != AppLifecycleState.resumed) compare(false);
  }

  @override
  void dispose() {
    shell?.steps[Slot.headphoneTuning]?.remove(innerBack);
    WidgetsBinding.instance.removeObserver(this);
    if (l.api.outputs.current.selected == widget.output.id) {
      if (l.api.tuning.current.test != null)
        l.cmd.cancelTuningTest(commandId: l.id);
      if (l.api.hearing.current.step != null)
        l.cmd.cancelHearingCheck(commandId: l.id);
    }
    compare(false);
    scroll.dispose();
    super.dispose();
  }

  void compare(bool original) {
    if (held == original) return;
    held = original;
    l.cmd.compareTuning(commandId: l.id, original: original);
  }

  void error(Reply r) {
    if (!mounted || r is! Rejected || r.reason == ErrorCode.cancelled) return;
    if (r.reason == ErrorCode.offline) {
      ScaffoldMessenger.of(context).showSnackBar(
        SnackBar(
          content: const Text(
            'Online lookups are off or this phone has no cached copy.',
          ),
          action: SnackBarAction(
            label: 'Source status',
            onPressed: () {
              if (mounted) _open(context, Slot.sources);
            },
          ),
        ),
      );
    } else {
      notice(context, explain(r.reason));
    }
  }

  Future<void> search(String value) async {
    final seq = ++lookup;
    query = value.trim();
    searchingModels = true;
    final reply = await l.cmd.searchHeadphones(commandId: l.id, query: value);
    if (mounted && seq == lookup) {
      final failed = reply is Rejected && reply.reason != ErrorCode.cancelled;
      setState(() {
        searchingModels = false;
        lookupFailed = failed;
      });
      error(reply);
    }
  }

  Future<void> run(
    Future<Reply> Function() command, {
    VoidCallback? success,
  }) async {
    if (busy) return;
    setState(() => busy = true);
    try {
      final reply = await command();
      if (!mounted) return;
      if (reply is Ack) {
        success?.call();
      } else {
        error(reply);
      }
    } finally {
      if (mounted) setState(() => busy = false);
    }
  }

  void targets(String? model, HeadphoneForm? kind) {
    setState(() {
      device = model;
      form = kind;
      choosingTarget = true;
      unlisted = false;
      query = '';
      lookup++;
      lookupFailed = false;
      searchingModels = false;
      suggestionsReady = false;
      suggestionsFailed = false;
    });
    topOfPage();
    loadSuggestions();
  }

  // Suggestions and search share the engine's progress indicator, but neither
  // should lock the other or block applying a known target.
  Future<void> loadSuggestions() async {
    final kind = form;
    if (device == null && kind == null) return;
    final request = ++suggestionRequest;
    setState(() {
      suggestionsReady = false;
      suggestionsFailed = false;
    });
    final reply = await (kind == null
        ? l.cmd.loadTuningSuggestions(commandId: l.id, device: device)
        : l.cmd.loadTuningSuggestions(
            commandId: l.id,
            device: device,
            form: kind,
          ));
    if (!mounted || request != suggestionRequest || !choosingTarget) return;
    setState(() {
      suggestionsReady = reply is Ack;
      suggestionsFailed =
          reply is Rejected && reply.reason != ErrorCode.cancelled;
    });
    if (suggestionsFailed && query.isEmpty) error(reply);
  }

  void apply({String? target, bool mine = false}) {
    run(
      () => l.cmd.applyTuning(
        commandId: l.id,
        device: device,
        target: target,
        mine: mine,
      ),
      success: () {
        choosingTarget = false;
        query = '';
        topOfPage();
        search('');
      },
    );
  }

  _ShellState? shell;
  bool innerBack() {
    if (!mounted || t.test != null || (!choosingTarget && !unlisted))
      return false;
    reset();
    return true;
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final host = context.findAncestorStateOfType<_ShellState>();
    if (host != shell) {
      shell?.steps[Slot.headphoneTuning]?.remove(innerBack);
      shell = host;
      host?.steps.putIfAbsent(Slot.headphoneTuning, () => []).add(innerBack);
    }
  }

  void reset() {
    setState(() {
      device = null;
      choosingTarget = false;
      unlisted = false;
      form = null;
    });
    search('');
    topOfPage();
  }

  Widget title(String text) => Padding(
    padding: const EdgeInsets.only(
      top: LumaTokens.sectionGap,
      bottom: LumaTokens.headingGap,
    ),
    child: _sectionHeading(context, text),
  );
  Widget group(List<Widget> children) => Card(
    child: Padding(
      padding: EdgeInsets.all(context.tokens.spaceL),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: children,
      ),
    ),
  );
  Widget button(String label, VoidCallback? tap) =>
      FilledButton.tonal(onPressed: busy ? null : tap, child: Text(label));

  @override
  Widget build(BuildContext c) => watch(
    l.api.hearing,
    (h) => watch(
      l.api.tuningChoices,
      (choices) => watch(l.api.playback, (p) {
        final kind = widget.output.kind.toLowerCase();
        final playing = p.status == Status.playing;
        final test = t.test;
        final saved = t.current;
        final checking = h.step != null && !speaker;
        return Column(
          children: [
            Padding(
              padding: EdgeInsets.symmetric(horizontal: c.tokens.pageInset),
              child: top(c, 'Headphone tuning', back: true),
            ),
            if (busy || choices.loading)
              const LinearProgressIndicator(
                semanticsLabel: 'Working on tuning',
              ),
            Expanded(
              child: ListView(
                controller: scroll,
                padding: _pagePadding(c),
                children: [
                  Text(
                    widget.output.name,
                    style: TextStyle(
                      color: c.colors.primary,
                      fontWeight: FontWeight.bold,
                    ),
                  ),
                  if (kind == 'headphones')
                    Text(
                      'Used for any wired headphones you plug in.',
                      style: c.detail,
                    ),
                  if (test != null)
                    ...listening(test, playing)
                  else if (checking)
                    ...hearing(h)
                  else ...[
                    if (t.lastTestApplied != null)
                      group([
                        Text(
                          t.lastTestApplied! ? 'Saved your tuning' : 'You preferred the original, so nothing was changed',
                        ),
                        if (t.lastTestApplied! && saved?.estimate == false)
                          const Text(
                            'My sound now works on your other measured headphones too.',
                          ),
                      ]),
                    if (kind == 'usb' || kind == 'bluetooth')
                      SwitchListTile(
                        contentPadding: EdgeInsets.zero,
                        title: const Text('This is a speaker'),
                        subtitle: const Text(
                          'Turns off hearing help and volume warnings here.',
                        ),
                        value: t.speaker,
                        onChanged: busy
                            ? null
                            : (v) => run(
                                () => l.cmd.setTuningSpeaker(
                                  commandId: l.id,
                                  speaker: v,
                                ),
                              ),
                      ),
                    if (kind != 'speaker' && kind != 'hdmi') ...[
                      title('Which mode are your earbuds in?'),
                      Wrap(
                        spacing: context.tokens.spaceS,
                        children: [
                          for (final mode in TuningMode.values)
                            ChoiceChip(
                              label: Text(
                                [
                                  'Noise cancelling off',
                                  'Noise cancelling on',
                                  'Transparency',
                                ][mode.index],
                              ),
                              selected: mode == t.mode,
                              onSelected: busy
                                  ? null
                                  : (on) {
                                      if (on)
                                        run(
                                          () => l.cmd.setTuningMode(
                                            commandId: l.id,
                                            mode: mode,
                                          ),
                                        );
                                    },
                            ),
                        ],
                      ),
                      SizedBox(height: c.tokens.spaceS),
                      Text(
                        "$appName can't switch the mode. Change it on your earbuds, then pick the same one here. Each mode keeps its own tuning.",
                        style: c.detail,
                      ),
                    ],
                    if (saved != null && !choosingTarget && !unlisted)
                      ...savedControls(saved, playing),
                    if (saved == null && !choosingTarget && !unlisted)
                      SizedBox(height: c.tokens.spaceM),
                    if (saved == null && !choosingTarget && !unlisted)
                      Text(
                        "Set the equalizer in your earbuds' own app to neutral, so the two don't stack.",
                        style: c.detail,
                      ),
                    if (choosingTarget || saved == null || unlisted)
                      ...chooser(choices, playing),
                    if (!speaker && !choosingTarget && !unlisted) ...hearing(h),
                    c.gap,
                    Text(
                      'Switching sides or tunings may skip about 0.03 s of music.',
                      style: c.detail,
                    ),
                    Text(
                      [
                        'Measurements: AutoEq and contributors',
                        ...?saved?.sources,
                      ].join(' · '),
                      style: c.detail,
                    ),
                  ],
                ],
              ),
            ),
          ],
        );
      }),
    ),
  );
  List<Widget> savedControls(SavedTuning s, bool playing) {
    final label = s.mine ? 'My sound' : s.target ?? 'Neutral';
    final rating = s.estimate ? 'Estimate' : _match(s.afterDb, s.bassLimited);
    return [
      group([
        SwitchListTile(
          contentPadding: EdgeInsets.zero,
          title: Text(label),
          subtitle: Text(
            '${s.device ?? widget.output.name} sounds closer to $label',
          ),
          value: t.enabled,
          onChanged: busy
              ? null
              : (on) =>
                    run(() => l.cmd.setTuningEnabled(commandId: l.id, on: on)),
        ),
        if (rating != null) Text(rating, style: context.detail),
        if (t.enabled) ...[
          Listener(
            onPointerDown: (_) => compare(true),
            onPointerUp: (_) => compare(false),
            onPointerCancel: (_) => compare(false),
            child: Focus(
              onKeyEvent: (_, event) {
                if (event.logicalKey != LogicalKeyboardKey.space &&
                    event.logicalKey != LogicalKeyboardKey.enter)
                  return KeyEventResult.ignored;
                compare(event is! KeyUpEvent);
                return KeyEventResult.handled;
              },
              onFocusChange: (focused) {
                if (!focused) compare(false);
              },
              child: GestureDetector(
                onTapCancel: () => compare(false),
                onTapUp: (_) => compare(false),
                child: Semantics(
                  button: true,
                  label: 'Hold to hear Original',
                  onTap: () => compare(!held),
                  child: Container(
                    alignment: Alignment.center,
                    padding: const EdgeInsets.all(16),
                    decoration: BoxDecoration(
                      color: t.comparing
                          ? context.colors.primary
                          : context.colors.surface,
                      borderRadius: BorderRadius.circular(
                        context.tokens.radiusM,
                      ),
                    ),
                    child: Text(
                      'Original',
                      style: TextStyle(
                        color: t.comparing
                            ? context.colors.onPrimary
                            : context.colors.onSurface,
                      ),
                    ),
                  ),
                ),
              ),
            ),
          ),
          Text('Hold to compare at equal loudness.', style: context.detail),
        ],
        button('Choose a sound', () => targets(s.device, form)),
        TextButton(
          onPressed: busy
              ? null
              : () => run(
                  () => l.cmd.removeTuning(commandId: l.id),
                  success: reset,
                ),
          child: const Text('Remove tuning'),
        ),
      ]),
      ...startPrompt(
        playing,
        s.estimate || s.mine
            ? 'Repeat the listening test'
            : 'Tune it to my taste',
      ),
    ];
  }

  List<Widget> chooser(TuningChoices choices, bool playing) {
    final targeting = choosingTarget;
    final searching = query.isNotEmpty;
    Widget model(Headphone h) => ListTile(
      contentPadding: EdgeInsets.zero,
      title: Text(h.name),
      subtitle: h.source.isEmpty ? null : Text(h.source, style: context.detail),
      trailing: const Icon(Icons.chevron_right),
      onTap: busy
          ? null
          : () => targeting ? apply(target: h.name) : targets(h.name, h.form),
    );
    return [
      title(targeting ? 'What should it sound like?' : 'What are you using?'),
      if (targeting || unlisted)
        Align(
          alignment: Alignment.centerLeft,
          child: TextButton.icon(
            onPressed: busy ? null : reset,
            icon: const Icon(Icons.arrow_back),
            label: const Text('Back'),
          ),
        ),
      if (targeting && device != null) Text(device!, style: context.detail),
      if (unlisted || (targeting && device == null)) ...[
        const Text('Which type are you using?'),
        Wrap(
          spacing: context.tokens.spaceS,
          children: [
            for (final kind in HeadphoneForm.values)
              ChoiceChip(
                label: Text(['In-ear', 'Earbud', 'Over-ear'][kind.index]),
                selected: form == kind,
                onSelected: busy
                    ? null
                    : (on) {
                        if (!on) return;
                        setState(() => form = kind);
                        if (targeting) loadSuggestions();
                      },
              ),
          ],
        ),
      ],
      if (unlisted) ...[
        if (form != null) ...startPrompt(playing, 'Start listening test'),
      ] else ...[
        if (targeting) ...[
          const Text(
            'Tuning adjusts tonal balance. Soundstage and noise cancelling stay the same.',
          ),
          Wrap(
            spacing: context.tokens.spaceS,
            children: [
              if (device != null) button('Neutral', () => apply()),
              if (t.hasTaste || device == null)
                button('My sound', () => apply(mine: true)),
            ],
          ),
        ],
        TextField(
          key: ValueKey(targeting),
          onChanged: (value) {
            setState(() {
              query = value.trim();
              searchingModels = true;
            });
            search(value);
          },
          textInputAction: TextInputAction.search,
          decoration: InputDecoration(
            prefixIcon: const Icon(Icons.search),
            labelText: targeting
                ? 'Search other headphones'
                : 'Search headphones',
          ),
        ),
        if (lookupFailed && (searching || !targeting))
          button('Retry lookup', () => search(query))
        else if (searching) ...[
          if (choices.query == query && !searchingModels) ...[
            for (final h in choices.results) model(h),
            if (choices.results.isEmpty) const Text('No headphones found.'),
          ],
        ] else if (targeting) ...[
          if (suggestionsFailed) button('Retry suggestions', loadSuggestions),
          if (suggestionsReady)
            for (final item in choices.suggestions)
              ListTile(
                contentPadding: EdgeInsets.zero,
                title: Text(item.name),
                subtitle:
                    item.afterDb == null ||
                        item.beforeDb == null ||
                        device == null
                    ? null
                    : Text(_match(item.afterDb, item.bassLimited)!),
                trailing: const Icon(Icons.chevron_right),
                onTap: busy ? null : () => apply(target: item.name),
              ),
        ] else if (choices.guesses.isNotEmpty) ...[
          title('Is it one of these?'),
          for (final h in choices.guesses) model(h),
        ],
        if (!targeting)
          button(
            "Mine isn't listed",
            () => setState(() {
              unlisted = true;
              form = null;
            }),
          ),
      ],
    ];
  }
}
