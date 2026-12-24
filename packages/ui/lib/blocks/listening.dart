part of '../ui.dart';

extension _Listening on _TuningState {
  List<Widget> startPrompt(bool playing, String label) => [
    const Text(
      'Play a song with bass and vocals. Try a different song about every five questions.',
    ),
    button(
      label,
      playing
          ? () => run(
              () => l.cmd.startTuningTest(commandId: l.id),
              success: topOfPage,
            )
          : null,
    ),
  ];
  List<Widget> listening(TuningTest test, bool playing) {
    final prompt = switch (test.focus) {
      TuningFocus.bass => 'Listen to the bass.',
      TuningFocus.warmth => 'Listen for warmth.',
      TuningFocus.voices => 'Focus on the voices.',
      TuningFocus.treble => 'Focus on the higher notes.',
      TuningFocus.finalCheck => 'Final check · Up to three comparisons.',
    };
    return [
      title('Question ${test.round + 1}, up to ${test.rounds}'),
      LinearProgressIndicator(value: (test.round + 1) / test.rounds),
      context.gap,
      Text(prompt),
      if (!playing) const Text('Resume music to continue.'),
      if (test.round > 0 && test.round % 5 == 0)
        const Text('Try another song with bass and vocals.'),
      context.gap,
      Row(
        children: [
          for (final side in TuningSide.values)
            Expanded(
              child: Padding(
                padding: const EdgeInsets.all(4),
                child: Semantics(
                  selected: test.side == side,
                  child: FilledButton(
                    style: FilledButton.styleFrom(
                      minimumSize: const Size(0, 82),
                      backgroundColor: test.side == side
                          ? context.colors.primary
                          : context.colors.surfaceContainer,
                      foregroundColor: test.side == side
                          ? context.colors.onPrimary
                          : context.colors.onSurface,
                    ),
                    onPressed: !playing || busy
                        ? null
                        : () => run(
                            () => l.cmd.playTuningTestSide(
                              commandId: l.id,
                              side: side,
                            ),
                          ),
                    child: Text(
                      side.name.toUpperCase(),
                      style: const TextStyle(
                        fontWeight: FontWeight.w800,
                        fontSize: 24,
                      ),
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
      for (final answer in TuningAnswer.values)
        button(
          ['A is better', 'B is better', 'No difference'][answer.index],
          playing
              ? () => run(
                  () => l.cmd.answerTuningTest(commandId: l.id, answer: answer),
                )
              : null,
        ),
      Wrap(
        alignment: WrapAlignment.spaceBetween,
        children: [
          TextButton(
            onPressed: busy || !playing || test.round == 0
                ? null
                : () => run(() => l.cmd.undoTuningTestAnswer(commandId: l.id)),
            child: const Text('Back'),
          ),
          TextButton(
            onPressed: busy
                ? null
                : () => run(() => l.cmd.cancelTuningTest(commandId: l.id)),
            child: const Text('Close'),
          ),
        ],
      ),
    ];
  }
}
