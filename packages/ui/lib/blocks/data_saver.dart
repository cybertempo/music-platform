part of '../ui.dart';

const _dataSaverTitle = 'Data saver';

Widget dataSaverSettings(BuildContext c, Luma l) => _DataSaverSettings(l);

class _DataSaverSettings extends StatefulWidget {
  const _DataSaverSettings(this.l);
  final Luma l;
  @override
  State<_DataSaverSettings> createState() => _DataSaverSettingsState();
}

class _DataSaverSettingsState extends State<_DataSaverSettings> {
  bool saving = false;

  Future<void> change(DataSaverMode? mode) async {
    final l = widget.l;
    final current = l.api.dataSaver.current;
    if (saving || mode == null || !current.available || mode == current.mode)
      return;
    final playing = l.api.playback.current.status == Status.playing;
    setState(() => saving = true);
    try {
      final ok = await send(
        context,
        l.cmd.setDataSaver(commandId: l.id, mode: mode),
      );
      if (mounted && ok && playing)
        notice(context, 'Applies from the next song.');
    } finally {
      if (mounted) setState(() => saving = false);
    }
  }

  @override
  Widget build(BuildContext c) => watch(widget.l.api.dataSaver, (state) {
    if (!state.available) return const SizedBox.shrink();
    final mobile =
        state.knowsConnection || state.mode == DataSaverMode.mobileData;
    return SingleChildScrollView(
      primary: false,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const SizedBox(height: LumaTokens.sectionGap),
          _sectionHeading(c, _dataSaverTitle),
          const SizedBox(height: LumaTokens.headingGap),
          Card(
            margin: EdgeInsets.zero,
            child: RadioGroup<DataSaverMode>(
              groupValue: state.mode,
              onChanged: change,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  for (final mode in DataSaverMode.values)
                    if (mode != DataSaverMode.mobileData || mobile)
                      RadioListTile<DataSaverMode>(
                        enabled: !saving,
                        contentPadding: EdgeInsets.symmetric(
                          horizontal: c.tokens.spaceL,
                        ),
                        value: mode,
                        title: Text(switch (mode) {
                          DataSaverMode.off => 'Off',
                          DataSaverMode.mobileData => 'On mobile data',
                          DataSaverMode.always => 'Always',
                        }),
                        subtitle: switch (mode) {
                          DataSaverMode.off => const Text(
                            'Always the best quality.',
                          ),
                          DataSaverMode.mobileData => Text(
                            state.knowsConnection
                                ? "Saves data when you're not on Wi-Fi."
                                : "This device can't tell mobile data from Wi-Fi",
                          ),
                          DataSaverMode.always => null,
                        },
                      ),
                ],
              ),
            ),
          ),
          SizedBox(height: c.tokens.spaceS),
          Text(
            'Uses about half the data for music, and smaller covers. Downloaded songs stay in the best quality.',
            style: c.detail,
          ),
        ],
      ),
    );
  });
}

Widget _dataSaverIcon(BuildContext c, Luma l) => IconButton(
  tooltip: _dataSaverTitle,
  iconSize: 18,
  icon: const Icon(Icons.data_saver_on),
  onPressed: () => _sheet(
    c,
    Padding(padding: _pagePadding(c), child: l.block(Slot.dataSaver)),
  ),
);
