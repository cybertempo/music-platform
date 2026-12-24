part of '../ui.dart';

extension _Hearing on _TuningState {
  List<Widget> hearing(HearingCheck h) {
    final step = h.step;
    final result = switch (h.problem) {
      HearingProblem.tooLoud => 'Turn the volume down a little and start again',
      HearingProblem.tooQuiet => 'Turn it up a little and start again',
      HearingProblem.guessing =>
        'Some answers came without a beep. Take your time and try again',
      null => switch (h.helps) {
        true => 'Your weaker ear now gets a little help',
        false => 'Your ears hear about the same, so nothing was changed.',
        null => null,
      },
    };
    return [
      title('Hearing check'),
      if (step != null) ...[
        Text(
          '${h.rightEar ? "Right" : "Left"} ear · Step ${step + 1} of ${h.steps}',
        ),
        LinearProgressIndicator(
          value: h.steps > 0 ? (step / h.steps).clamp(0.0, 1.0) : 0.0,
        ),
        title('Did you hear the beeps?'),
        const Text(
          'Some questions are silent on purpose. “No” is a normal answer.',
        ),
        for (final heard in [true, false])
          button(
            heard ? 'Yes' : 'No',
            () => run(
              () => l.cmd.answerHearingCheck(commandId: l.id, heard: heard),
            ),
          ),
        button(
          'Play again',
          () => run(() => l.cmd.replayHearingBeep(commandId: l.id)),
        ),
        TextButton(
          onPressed: busy
              ? null
              : () => run(
                  () => l.cmd.cancelHearingCheck(commandId: l.id),
                  success: topOfPage,
                ),
          child: const Text('Close'),
        ),
      ] else ...[
        if (result != null) Text(result),
        if (h.largeDifference)
          const Text(
            "One ear heard much less. Check that both buds fit well and repeat it. If it stays, it's worth seeing an audiologist.",
          ),
        if (h.saved) ...[
          if (h.helps != false)
            SwitchListTile(
              contentPadding: EdgeInsets.zero,
              title: const Text('Hearing help'),
              value: h.enabled,
              onChanged: busy
                  ? null
                  : (on) => run(
                      () => l.cmd.setHearingHelp(commandId: l.id, on: on),
                    ),
            ),
          TextButton(
            onPressed: busy
                ? null
                : () => run(() => l.cmd.removeHearingCheck(commandId: l.id)),
            child: const Text('Remove hearing check'),
          ),
        ],
        const Text(
          "Find a quiet place. Set the volume to about half and don't change it during the check. Takes about three minutes.",
        ),
        Text(
          'Optional. This is not a medical test. Music will pause for three short beeps.',
          style: context.detail,
        ),
        button(
          'Start hearing check',
          () => run(
            () => l.cmd.startHearingCheck(commandId: l.id),
            success: topOfPage,
          ),
        ),
      ],
    ];
  }
}
